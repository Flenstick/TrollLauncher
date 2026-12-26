//! Мост к окну на языке Blood. Вся работа (сборки, аккаунты, загрузки, запуск игры) остаётся в `App`,
//! окно — отдельный процесс: в его stdin идут события (JSON по строке), из stdout приходят команды.
//!
//! `App` написан под egui, поэтому каждый оборот цикла — пустой проход egui без окна: в нём `App`
//! разбирает сообщения движка, а команды окна выполняются с настоящим `Ui`. После прохода `publish`
//! собирает разделы состояния и отправляет только изменившиеся.

mod dialogs;
mod editor;
mod pics;
mod settings;
mod sheet;

use crate::app::{App, Page, fmt_ago, fmt_played};
use crate::backend::Pick;
use crate::pages::browse::{SORTS, TYPES};
use crate::theme::*;
use dialogs::{Extra, Menu};
use eframe::egui::{self, OutputCommand, RawInput, Ui, ViewportCommand, ViewportId};
use serde_json::{Value, json};
use sheet::{Fields, Sheet};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// Окно на Blood с библиотекой и картинками (tar.zst); пусто, если собрано без него.
const UI: &[u8] = include_bytes!(env!("BLOOD_UI"));

pub enum In {
    Line(String),
    Send(Value),
    Wake,
    Eof,
}

fn classic() -> ! {
    let exe = std::env::current_exe().unwrap_or_else(|_| "trolllauncher".into());
    let exe = PathBuf::from(exe.to_string_lossy().trim_end_matches(" (deleted)").to_string());
    let e = Command::new(exe).arg("--classic").exec();
    eprintln!("не удалось открыть прежнее окно: {e}");
    std::process::exit(1);
}

/// Распаковать окно рядом с кешем; папка названа по содержимому, поэтому после обновления она новая.
fn unpack() -> std::io::Result<PathBuf> {
    if let Some(d) = std::env::var_os("TL_BLOOD_UI") {
        return Ok(d.into());
    }
    use sha2::{Digest, Sha256};
    let id: String = Sha256::digest(UI).iter().take(8).map(|b| format!("{b:02x}")).collect();
    let root = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("trolllauncher-ui");
    let dir = root.join(&id);
    if !dir.join("ready").exists() {
        let tmp = root.join(format!("{id}.{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp)?;
        tar::Archive::new(zstd::Decoder::new(UI)?).unpack(&tmp)?;
        std::fs::write(tmp.join("ready"), "")?;
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&tmp, &dir)?;
    }
    // прежние версии окна
    for e in std::fs::read_dir(&root)?.flatten() {
        if e.file_name().to_string_lossy() != id.as_str() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    Ok(dir)
}

fn spawn(dir: &Path) -> std::io::Result<Child> {
    Command::new(dir.join("trolllauncher-blood"))
        .current_dir(dir)
        .env("LD_LIBRARY_PATH", match std::env::var("LD_LIBRARY_PATH") {
            Ok(v) if !v.is_empty() => format!("{}:{v}", dir.display()),
            _ => dir.display().to_string(),
        })
        .env("TLB_PIPE", "1")
        .env("TLB_ASSETS", dir.join("assets"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
}

/// Открыть окно на Blood и не возвращаться, пока его не закроют. Возвращается, только если
/// нового окна нет или оно выключено, — тогда откроется прежнее.
pub fn run() {
    if UI.is_empty() && std::env::var_os("TL_BLOOD_UI").is_none() {
        // в 2.3.0 окно было вшито: убрать распакованную копию
        if let Some(d) = dirs::data_dir() {
            let _ = std::fs::remove_dir_all(d.join("trolllauncher-ui"));
        }
        return;
    }
    if !crate::prefs::load().blood {
        return;
    }
    let mut child = match unpack().and_then(|d| spawn(&d)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("новое окно не открылось: {e}");
            return;
        }
    };
    let (tx, rx) = channel();
    let stdout = child.stdout.take().expect("stdout");
    let to = tx.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if to.send(In::Line(line)).is_err() {
                return;
            }
        }
        let _ = to.send(In::Eof);
    });
    let input = child.stdin.take().expect("stdin");
    // «я открылось» приходит, когда окно уже нарисовано
    let ready = loop {
        match rx.recv_timeout(Duration::from_secs(20)) {
            Ok(In::Line(l)) if l.contains("\"ready\"") => break true,
            Ok(In::Line(_) | In::Send(_) | In::Wake) => {}
            Ok(In::Eof) | Err(_) => break false,
        }
    };
    if !ready {
        let _ = child.kill();
        let _ = child.wait();
        eprintln!("новое окно не открылось — открываю прежнее");
        return;
    }
    let Ok(mut b) = Bridge::new(input, tx) else { classic() };
    let bye = b.serve(&rx);
    drop(b);
    let ok = child.wait().is_ok_and(|s| s.success());
    if !bye && !ok {
        classic();
    }
    std::process::exit(0);
}

struct Bridge {
    ctx: egui::Context,
    app: App,
    out: std::io::BufWriter<ChildStdin>,
    sent: HashMap<&'static str, String>,
    start: Instant,
    pics: pics::Pics,
    fields: Fields,
    x: Extra,
    pick: settings::Picker,
    dlg: String,
    menu: Option<(Menu, f64, f64)>,
    menu_n: u64,
    dl_open: bool,
    /// Страница, о которой знает окно
    told: Page,
    tab: u64,
    last_log: f64,
    ed_sent: Vec<crate::skinedit::Px>,
    ed_open: bool,
    skin_files: HashMap<String, (usize, String)>,
    cat: Option<(String, u64, String)>,
    soon: bool,
    bye: bool,
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}
fn num(v: &Value, k: &str) -> usize {
    v.get(k).and_then(Value::as_u64).unwrap_or(0) as usize
}
fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

impl Bridge {
    fn new(input: ChildStdin, tx: Sender<In>) -> std::io::Result<Self> {
        let ctx = egui::Context::default();
        let wake = tx.clone();
        let app = App::build(&ctx);
        ctx.set_request_repaint_callback(move |i| {
            if i.delay.is_zero() {
                let _ = wake.send(In::Wake);
            }
        });
        let pics = pics::Pics::new(tx)?;
        pics.bytes.lock().unwrap().insert(crate::backend::SFATM_ICON.into(), crate::backend::SFATM_ICON_BYTES);
        Ok(Self {
            told: app.page.clone(),
            ctx,
            app,
            out: std::io::BufWriter::new(input),
            sent: HashMap::new(),
            start: Instant::now(),
            pics,
            fields: Fields::default(),
            x: Extra::default(),
            pick: settings::Picker::default(),
            dlg: String::new(),
            menu: None,
            menu_n: 0,
            dl_open: false,
            tab: 0,
            last_log: 0.0,
            ed_sent: vec![],
            ed_open: false,
            skin_files: HashMap::new(),
            cat: None,
            soon: false,
            bye: false,
        })
    }

    /// Возвращает `true`, если окно закрыл человек.
    fn serve(&mut self, rx: &Receiver<In>) -> bool {
        self.send(&json!({"e": "hello", "v": env!("CARGO_PKG_VERSION"), "os": std::env::consts::OS, "arch": std::env::consts::ARCH}));
        loop {
            let mut cmds = vec![];
            let wait = Duration::from_millis(if self.soon || crate::sfupdate::downloading() || self.app.update_stage == 1 {
                120
            } else if self.app.calm() {
                1000
            } else {
                500
            });
            let mut next = match rx.recv_timeout(wait) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return self.bye,
            };
            while let Some(m) = next {
                match m {
                    In::Line(l) => cmds.extend(serde_json::from_str::<Value>(&l).ok()),
                    In::Send(v) => self.send(&v),
                    In::Wake => {}
                    In::Eof => return self.bye,
                }
                next = rx.try_recv().ok();
            }
            self.turn(cmds);
            if self.bye || self.out.flush().is_err() {
                return self.bye;
            }
            // несколько сообщений движка подряд — один оборот
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    fn send(&mut self, v: &Value) {
        let _ = serde_json::to_writer(&mut self.out, v);
        let _ = self.out.write_all(b"\n");
    }

    fn part(&mut self, name: &'static str, mut v: Value) {
        v["e"] = name.into();
        let s = v.to_string();
        if self.sent.get(name) != Some(&s) {
            let _ = self.out.write_all(s.as_bytes());
            let _ = self.out.write_all(b"\n");
            self.sent.insert(name, s);
        }
    }

    fn turn(&mut self, cmds: Vec<Value>) {
        let ctx = self.ctx.clone();
        let input = RawInput { time: Some(self.start.elapsed().as_secs_f64()), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
        let mut cmds = Some(cmds);
        let out = ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            self.app.tick(ui);
            self.app.resolve_pending_font(&ctx);
            for c in cmds.take().into_iter().flatten() {
                self.command(ui, &c);
            }
            self.search(App::now(ui));
            if self.app.page != self.told {
                self.told = self.app.page.clone();
                let (p, id) = page_no(&self.told);
                let v = json!({"e": "nav", "p": p, "id": id, "s": self.app.settings_section});
                self.send(&v);
            }
            self.publish(ui);
        });
        for c in out.platform_output.commands {
            match c {
                OutputCommand::CopyText(t) => self.send(&json!({"e": "copy", "t": t})),
                OutputCommand::OpenUrl(u) => crate::sys::open(u.url),
                _ => {}
            }
        }
        if let Some(v) = out.viewport_output.get(&ViewportId::ROOT) {
            for c in &v.commands {
                if let ViewportCommand::Minimized(m) = c {
                    self.send(&json!({"e": "win", "min": m}));
                }
            }
        }
    }

    // ───────────────────────── команды окна ─────────────────────────

    fn command(&mut self, ui: &Ui, c: &Value) {
        let now = App::now(ui);
        let ctx = ui.ctx().clone();
        let id = text(c, "id").to_string();
        match text(c, "do") {
            "quit" => self.bye = true,
            "pic" => self.pics.load(text(c, "n").into(), text(c, "src").into(), num(c, "w") as u32, num(c, "h") as u32, flag(c, "fit")),
            "page" => {
                let p = match num(c, "p") {
                    0 => Page::Home,
                    1 => Page::Library,
                    2 => Page::Browse,
                    3 => Page::Skins,
                    4 => Page::Settings,
                    _ => Page::Instance(id),
                };
                if let Some(s) = c.get("s").and_then(Value::as_u64) {
                    self.app.settings_section = s as usize;
                    self.settings_opened();
                }
                self.told = p.clone();
                if p != self.app.page {
                    self.tab = 0;
                    self.app.on_enter(&p);
                    self.app.page = p;
                }
            }
            "tab" => {
                self.tab = num(c, "t") as u64;
                if let Page::Instance(id) = &self.app.page {
                    match self.tab {
                        1 => self.app.be.load_screens(id.clone()),
                        2 => self.app.be.load_log(id.clone()),
                        _ => self.app.be.load_content(id.clone()),
                    }
                }
            }
            "play" => {
                // «Остановить» шлёт то же самое; второе нажатие «Играть» во время запуска ничего не делает
                if self.app.is_running(&id) || !self.app.is_launching(&id, now) {
                    self.app.play(ui, &id);
                }
            }
            "stop" => {
                if self.app.is_running(&id) {
                    self.app.play(ui, &id);
                }
            }
            "hz" => self.app.go(ui, Page::Instance(id)),
            "new" => self.app.create.open = true,
            "import" => {
                self.app.import_open = true;
                self.app.cf_key_edit.clear();
            }
            "update" => {
                self.app.update_dialog = self.app.update.is_some();
                if self.app.update_stage == 2 {
                    crate::update::restart();
                }
            }
            "order" => {
                let live: Vec<String> = self.app.instances.iter().map(|i| i.id.clone()).collect();
                if self.app.prefs.reorder_sidebar(&live, text(c, "a"), text(c, "b"), flag(c, "after")) {
                    crate::prefs::save(&self.app.prefs);
                }
            }
            "sel" => self.app.select(&id),
            "act" => self.app.prism_action(ui, &id, num(c, "k") as u8),
            "fold" => {
                let l = &mut self.app.prefs.prism_collapsed;
                match l.iter().position(|x| *x == id) {
                    Some(p) => drop(l.remove(p)),
                    None => l.push(id),
                }
                crate::prefs::save(&self.app.prefs);
            }
            "inst" => match text(c, "k") {
                "folder" => self.app.be.open_folder(id),
                "set" => self.app.open_inst_settings(&id),
                "icon" => self.app.be.pick(Pick::InstanceIcon(id)),
                "reload" => self.app.be.load_content(id),
                "log" => self.app.be.load_log(id),
                "updates" => {
                    let files: Vec<String> = self.app.content.get(&id).into_iter().flatten().filter(|r| r.has_update).map(|r| r.file_path.clone()).collect();
                    let run = self.app.running.contains_key(&id);
                    self.app.be.update_content(id, files, run);
                }
                _ => {}
            },
            "mod" => {
                let f = text(c, "f").to_string();
                match text(c, "k") {
                    "on" => dialogs::set_enabled(&mut self.app, &id, &f, flag(c, "v")),
                    "up" => {
                        let run = self.app.running.contains_key(&id);
                        self.app.be.update_content(id, vec![f], run);
                    }
                    _ => {
                        if let Some(r) = self.app.content.get(&id).and_then(|l| l.iter().find(|r| r.file_path == f)).cloned() {
                            self.app.open_mod_info(&id, &r);
                        }
                    }
                }
            }
            "find" => self.browse(c, now),
            "hit" => {
                if let Some(h) = self.app.hits.iter().find(|h| h.project_id == id).cloned() {
                    if text(c, "k") == "install" { self.app.install_hit(&h, now) } else { self.app.open_project(&h) }
                }
            }
            "skin" => self.skin(ui, c, id),
            "look" => self.look(&ctx, c),
            "files" => {
                let list = c.get("l").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).collect();
                self.app.take_files(now, list);
            }
            "url" => crate::sys::open(text(c, "u")),
            "menu" => self.open_menu(c, id),
            "dl" => self.dl_open = flag(c, "on"),
            "close" => match text(c, "w") {
                "menu" => self.menu = None,
                "dl" => self.dl_open = false,
                "ed" => self.app.skin_edit = None,
                _ => dialogs::close(&mut self.app, &mut self.x),
            },
            "edit" => {
                if let Some(ed) = self.app.skin_edit.as_mut() {
                    editor::stroke(ed, c);
                }
            }
            "ev" => self.event(ui, c, id),
            _ => {}
        }
    }

    /// Нажатие в окошке, меню, настройках: проходим его описание с этим событием.
    fn event(&mut self, ui: &Ui, c: &Value, id: String) {
        let ev = Some((id, c.get("v").cloned().unwrap_or(Value::Null)));
        let mut copy = None;
        match text(c, "w") {
            "dlg" if text(c, "k") == self.dlg => {
                let mut s = Sheet::new(&mut self.fields, ev);
                dialogs::dialog(&mut self.app, &mut s, &mut self.x, ui);
                copy = s.copy.take();
            }
            "menu" => {
                if let Some((m, x, y)) = self.menu.take() {
                    let mut s = Sheet::new(&mut self.fields, ev);
                    let next = dialogs::menu(&mut self.app, &mut s, &m, ui);
                    if let Some(n) = next {
                        self.menu = Some((n, x, y));
                        self.menu_n += 1;
                    } else if !s.hit {
                        self.menu = Some((m, x, y));
                    }
                }
            }
            "set" => {
                let mut s = Sheet::new(&mut self.fields, ev);
                settings::section(&mut self.app, &mut s, &mut self.pick, ui);
                copy = s.copy.take();
            }
            "dl" => {
                let mut s = Sheet::new(&mut self.fields, ev);
                dialogs::downloads(&mut self.app, &mut s);
                copy = s.copy.take();
            }
            "cf" => {
                let mut s = Sheet::new(&mut self.fields, ev);
                dialogs::cf_key_panel(&mut self.app, &mut s);
            }
            "ed" => {
                if let Some(mut ed) = self.app.skin_edit.take() {
                    let mut s = Sheet::new(&mut self.fields, ev);
                    if !editor::sheet(&mut self.app, &mut s, &mut ed, &mut self.pick) {
                        self.app.skin_edit = Some(ed);
                    }
                }
            }
            _ => {}
        }
        if let Some(t) = copy {
            self.send(&json!({"e": "copy", "t": t}));
        }
    }

    fn settings_opened(&mut self) {
        match self.app.settings_section {
            2 => {
                self.app.java = None;
                self.app.be.load_java();
            }
            3 => self.app.be.current_launcher_dir(),
            crate::app::ACCOUNTS_SECTION => self.app.be.load_users(),
            _ => {}
        }
    }

    fn open_menu(&mut self, c: &Value, id: String) {
        let m = match text(c, "m") {
            "inst" => Menu::Inst(id),
            "avatar" => Menu::Avatar(id),
            "side" => Menu::Side(id),
            "tile" => Menu::Tile(id),
            "export" => Menu::Export(id),
            "mod" => Menu::Mod(id, text(c, "f").into()),
            "skin" => Menu::Skin(id, false),
            "skin-more" => Menu::Skin(id, true),
            _ => return,
        };
        let n = |k: &str| c.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        self.menu = Some((m, n("x"), n("y")));
        self.menu_n += 1;
    }

    fn browse(&mut self, c: &Value, now: f64) {
        let a = &mut self.app;
        for (k, v) in c.as_object().into_iter().flatten() {
            let n = v.as_u64().unwrap_or(0) as usize;
            match k.as_str() {
                "src" => {
                    a.browse_source = n.min(1);
                    a.browse_cats.clear();
                    a.hits.clear();
                    a.browse_sig.clear();
                }
                "kind" => {
                    a.browse_tab = n.min(TYPES.len() - 1);
                    a.browse_cats.clear();
                }
                "sort" => a.browse_sort = n.min(SORTS.len() - 1),
                "match" => a.browse_match = v.as_bool().unwrap_or(true),
                "q" => {
                    a.browse_query = v.as_str().unwrap_or_default().into();
                    a.browse_edit_at = now;
                }
                "target" => {
                    let id = v.as_str().unwrap_or_default().to_string();
                    a.installed.clear();
                    a.be.installed_ids(id.clone());
                    a.browse_target = Some(id);
                    a.browse_sig.clear();
                }
                "cat" => {
                    let id = v.as_str().unwrap_or_default().to_string();
                    if !a.browse_cats.remove(&id) {
                        a.browse_cats.insert(id);
                    }
                }
                "reset" => a.browse_cats.clear(),
                "more" if !a.browse_loading => a.run_search(now, true),
                _ => {}
            }
        }
    }

    /// Поиск и категории — как на странице «Обзор»: через 0,35 с после ввода.
    fn search(&mut self, now: f64) {
        self.soon = false;
        let a = &mut self.app;
        if a.page != Page::Browse || !a.ready || (a.browse_source == 1 && a.prefs.cf_key.trim().is_empty()) {
            return;
        }
        let (src, pt) = (if a.browse_source == 1 { "cf" } else { "" }, TYPES[a.browse_tab].1);
        let key = format!("{src}|{pt}");
        if !a.categories.contains_key(&key) {
            a.categories.insert(key, vec![]);
            a.be.load_categories(src, pt, a.prefs.cf_key.clone());
        }
        let sig = format!("{}|{}|{}|{:?}|{}|{}|{:?}", a.browse_query.trim(), a.browse_tab, a.browse_sort, a.browse_target, a.browse_match, a.browse_source, a.browse_cats);
        if sig != a.browse_sig {
            if now - a.browse_edit_at > 0.35 {
                a.browse_sig = sig;
                a.run_search(now, false);
            } else {
                self.soon = true;
            }
        }
    }

    fn skin(&mut self, ui: &Ui, c: &Value, id: String) {
        let a = &mut self.app;
        let item = a.skins.iter().find(|s| s.id == id).cloned();
        match text(c, "k") {
            "sel" => a.skin_sel = Some(id),
            "wear" => match (a.default_account().cloned(), item) {
                (Some(acc), Some(s)) => a.be.equip_skin(acc, s),
                (None, _) => {
                    a.settings_section = crate::app::ACCOUNTS_SECTION;
                    a.go(ui, Page::Settings);
                }
                _ => {}
            },
            "fav" => {
                if let Some(s) = item {
                    a.be.update_skin(id, None, Some(!s.favorite), None);
                }
            }
            "slim" => a.be.update_skin(id, None, None, Some(flag(c, "v"))),
            "edit" => a.open_skin_editor(item.as_ref()),
            "nick" => a.nick.open = true,
            "png" => a.be.pick(Pick::SkinFile),
            "sfatm" => a.be.import_sfatm_skins(),
            _ => {}
        }
    }

    fn look(&mut self, ctx: &egui::Context, c: &Value) {
        let p = &mut self.app.prefs;
        match text(c, "k") {
            "preset" => {
                if let Some(pr) = crate::look::preset(text(c, "v")) {
                    crate::look::FONTS.start(ctx);
                    self.app.font_pending = !crate::look::apply_preset(p, pr);
                }
            }
            "theme" => {
                p.theme = text(c, "v").into();
                p.accent = None;
                p.custom_colors = CustomColors::default();
            }
            "accent" => {
                p.accent = num(c, "v").checked_sub(1);
                p.custom_colors.accent = None;
            }
            "cat" => p.cat_off = !p.cat_off,
            _ => return,
        }
        self.app.apply_look(ctx);
    }

    // ───────────────────────── состояние для окна ─────────────────────────

    fn publish(&mut self, ui: &Ui) {
        let now = App::now(ui);
        self.pub_prefs();
        self.pub_instances(now);
        self.pub_page(now);
        self.pub_accounts();
        self.pub_skins();
        self.pub_sheets(ui);
        self.pub_editor();
        for t in std::mem::take(&mut self.app.toasts) {
            self.send(&json!({"e": "toast", "t": t.text, "bad": t.error}));
        }
        let a = &self.app;
        let up = a.update.as_ref().map(|u| match a.update_stage {
            2 => "Перезапустить".to_string(),
            1 => "Обновляю…".to_string(),
            _ => format!("Обновить до {}", u.version),
        });
        let badge = a.jobs.len() + a.installing.len() + crate::sfupdate::badge();
        let v = json!({"badge": badge, "up": up.unwrap_or_default(), "ready": a.ready, "err": a.init_error, "calm": a.calm()});
        self.part("state", v);
    }

    fn pub_prefs(&mut self) {
        self.pub_cat();
        let p = &self.app.prefs;
        let c = p.custom_colors.palette(theme_index(&p.theme), p.accent);
        let pal = json!([c.bg, c.content, c.panel, c.raised, c.hover, c.border, c.input, c.text, c.dim, c.faint, c.green, c.yellow, c.blue, c.danger, c.accent]);
        // свой файл: «file:/путь», системный — четыре файла «путь#номер»
        let files: Vec<String> = match p.font.strip_prefix("file:") {
            Some(f) => vec![f.to_string(); 4],
            None => p.font_files.clone(),
        };
        let nav = crate::look::NAVS.iter().position(|(n, _)| *n == p.nav).unwrap_or(0);
        let icons: HashMap<&str, String> = match p.icons.strip_prefix("pack:") {
            Some(name) => icon_files(name),
            None => HashMap::new(),
        };
        let v = json!({
            "preset": p.preset, "theme": p.theme, "accent": p.accent.map_or(0, |a| a + 1), "pal": pal,
            "nav": nav, "round": p.round, "dense": p.density,
            "icons": p.icons, "tint": p.icon_tint, "pack": icons, "font": p.font, "files": files,
            "motion": p.animations, "scale": p.scale, "scroll": p.scroll_speed,
            "cat": self.cat.as_ref().map(|c| c.2.clone()).unwrap_or_default(), "cat_on": !p.cat_off, "cat_op": p.cat_opacity, "cat_fit": p.cat_fit,
            "tile": p.prism_tile, "picons": p.prism_icons == "theme", "news": p.prism_news, "status": p.prism_status, "catbtn": p.prism_cat_button,
            "folded": p.prism_collapsed, "sel": p.prism_sel,
        });
        self.part("prefs", v);
    }

    /// Выбранный котик картинкой PNG (встроенные лежат внутри программы).
    fn pub_cat(&mut self) {
        let want = (self.app.prefs.cat.clone(), self.app.cat_seed);
        if self.cat.as_ref().is_some_and(|c| (c.0.as_str(), c.1) == (want.0.as_str(), want.1)) {
            return;
        }
        let img = self.app.cats.iter().find(|c| c.id == want.0).and_then(|c| c.image(want.1));
        let data = img.and_then(|i| match i.bytes {
            Some(b) => Some(b.to_vec()),
            None => std::fs::read(i.uri.trim_start_matches("file://")).ok(),
        });
        let file = data.and_then(|d| pics::convert(&d, 1200, 1200, true)).and_then(|png| self.pics.keep(&png)).unwrap_or_default();
        self.cat = Some((want.0, want.1, file));
    }

    fn pub_instances(&mut self, now: f64) {
        let a = &self.app;
        let list: Vec<Value> = a
            .instances
            .iter()
            .chain(a.horizon.iter())
            .map(|i| {
                let g = a.group_of(i);
                let gn = if g == "horizon" { "Horizon (Rust)".into() } else { a.group_name(&g) };
                json!({
                    "id": i.id, "name": i.name, "ver": i.game_version, "loader": i.loader, "icon": i.icon.as_ref().filter(|p| Path::new(p).exists()),
                    "last": i.last_played.map_or(0, |t| t.timestamp()), "day": i.last_played.map_or(String::new(), |t| t.with_timezone(&chrono::Local).format("%d.%m.%Y %H:%M").to_string()), "ago": fmt_ago(i.last_played), "secs": i.played_secs, "played": fmt_played(i.played_secs),
                    "made": i.created.timestamp(), "gid": g, "group": gn, "busy": i.installing, "hz": crate::horizon::is_horizon(&i.id),
                    "fav": i.groups.iter().any(|g| g == "group:favorites"),
                })
            })
            .collect();
        let live: Vec<String> = a.instances.iter().map(|i| i.id.clone()).collect();
        let side = a.prefs.sidebar_ids(&live);
        let groups: Vec<Value> = a.groups.iter().map(|(i, n)| json!([i, n])).collect();
        let mut run: Vec<Value> = a.running.iter().map(|(i, t)| json!({"id": i, "up": true, "since": t.timestamp()})).collect();
        run.extend(a.horizon_procs.iter().map(|(i, (_, t))| json!({"id": i, "up": true, "since": t.timestamp()})));
        run.extend(a.launching.keys().filter(|i| a.is_launching(i, now)).map(|i| json!({"id": i, "up": false, "since": 0})));
        run.sort_by_key(|v| (v["since"].as_i64(), v["id"].to_string()));
        self.part("inst", json!({"l": list, "side": side, "groups": groups}));
        self.part("run", json!({"l": run}));
    }

    fn pub_page(&mut self, now: f64) {
        match self.app.page.clone() {
            Page::Browse => {
                let a = &self.app;
                let hits: Vec<Value> = a
                    .hits
                    .iter()
                    .map(|h| {
                        let st = if a.installing.contains(&h.project_id) { 1 } else if a.installed.contains(&h.project_id) && h.project_type != "modpack" { 2 } else { 0 };
                        json!({
                            "id": h.project_id, "t": h.title, "d": h.description, "by": h.author, "dl": h.downloads, "fl": h.follows,
                            "icon": h.icon_url, "tags": h.display_categories, "date": h.date_modified, "st": st,
                        })
                    })
                    .collect();
                let src = if a.browse_source == 1 { "cf" } else { "" };
                let cats: Vec<Value> = a.categories.get(&format!("{src}|{}", TYPES[a.browse_tab].1)).into_iter().flatten().map(|c| json!([c.id, c.name, c.group])).collect();
                let v = json!({
                    "l": hits, "total": a.hits_total, "wait": a.browse_loading, "err": a.browse_error, "src": a.browse_source,
                    "kind": a.browse_tab, "sort": a.browse_sort, "match": a.browse_match, "target": a.browse_target, "on": a.browse_cats, "q": a.browse_query,
                });
                self.part("hits", v);
                self.part("cats", json!({"l": cats}));
                let cf = self.app.browse_source == 1 && self.app.prefs.cf_key.trim().is_empty();
                let rows = if cf {
                    let mut s = Sheet::new(&mut self.fields, None);
                    dialogs::cf_key_panel(&mut self.app, &mut s);
                    s.rows()
                } else {
                    vec![]
                };
                self.part("cf", json!({"c": rows}));
            }
            Page::Instance(id) => {
                if self.tab == 2 && self.app.is_running(&id) && now - self.last_log > 2.0 {
                    self.last_log = now;
                    self.app.be.load_log(id.clone());
                }
                let a = &self.app;
                let rows: Option<Vec<Value>> = a.content.get(&id).map(|l| {
                    l.iter()
                        .map(|r| json!({"f": r.file_path, "t": r.name, "by": r.author, "v": r.version, "on": r.enabled, "up": r.has_update, "icon": r.icon_url, "kind": r.kind}))
                        .collect()
                });
                let shots: Vec<String> = a.screens.get(&id).into_iter().flatten().map(|p| p.display().to_string()).collect();
                let log: Vec<&str> = a.logs.get(&id).map(|l| l.lines().collect()).unwrap_or_default();
                let (c, s, l) = (json!({"id": id, "ready": rows.is_some(), "l": rows.unwrap_or_default()}), json!({"id": id, "l": shots}), json!({"id": id, "l": log}));
                self.part("content", c);
                match self.tab {
                    1 => self.part("shots", s),
                    2 => self.part("log", l),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn pub_accounts(&mut self) {
        let a = &self.app;
        let v = match a.default_account() {
            Some(x) => json!({"nick": x.name, "kind": if x.elyby { "Ely.by" } else { "Microsoft" }, "worn": a.equipped_skin_of(x), "n": a.accounts.len()}),
            None => json!({"nick": "", "kind": "", "worn": null, "n": 0}),
        };
        self.part("acc", v);
    }

    fn pub_skins(&mut self) {
        let mut list = vec![];
        for s in &self.app.skins {
            // содержимое скина могло смениться при том же id
            let sum = s.png.iter().fold(s.png.len(), |a, b| a.wrapping_mul(31).wrapping_add(*b as usize));
            let old = self.skin_files.get(&s.id).filter(|f| f.0 == sum).map(|f| f.1.clone());
            let file = match old {
                Some(f) => f,
                None => {
                    let f = self.pics.keep(&s.png).unwrap_or_default();
                    self.skin_files.insert(s.id.clone(), (sum, f.clone()));
                    f
                }
            };
            list.push(json!({"id": s.id, "t": s.name, "slim": s.slim, "fav": s.favorite, "f": file}));
        }
        let sel = self.app.skin_sel.clone();
        self.part("skins", json!({"l": list, "sel": sel}));
    }

    fn pub_sheets(&mut self, ui: &Ui) {
        let mut s = Sheet::new(&mut self.fields, None);
        let d = dialogs::dialog(&mut self.app, &mut s, &mut self.x, ui);
        let [top, body, foot] = s.parts();
        let v = match d {
            Some((k, w)) => {
                self.dlg = k.clone();
                json!({"k": k, "w": w, "top": top, "c": body, "foot": foot})
            }
            None => {
                self.dlg.clear();
                json!({"k": ""})
            }
        };
        self.part("dlg", v);

        let mut v = json!({"n": 0});
        if let Some((m, x, y)) = &self.menu {
            let mut s = Sheet::new(&mut self.fields, None);
            dialogs::menu(&mut self.app, &mut s, m, ui);
            let rows = s.rows();
            if rows.is_empty() { self.menu = None } else { v = json!({"n": self.menu_n, "x": x, "y": y, "c": rows}) }
        }
        self.part("menu", v);

        if self.app.page == Page::Settings {
            let mut s = Sheet::new(&mut self.fields, None);
            settings::section(&mut self.app, &mut s, &mut self.pick, ui);
            let v = json!({"s": self.app.settings_section, "c": s.rows()});
            self.part("set", v);
        }
        let mut rows = vec![];
        if self.dl_open {
            let mut s = Sheet::new(&mut self.fields, None);
            dialogs::downloads(&mut self.app, &mut s);
            rows = s.rows();
        }
        let v = json!({"on": self.dl_open, "c": rows});
        self.part("dl", v);
    }

    fn pub_editor(&mut self) {
        let Some(mut ed) = self.app.skin_edit.take() else {
            if self.ed_open {
                self.ed_open = false;
                self.ed_sent.clear();
                self.part("ed", json!({"on": false}));
            }
            return;
        };
        self.ed_open = true;
        let mut s = Sheet::new(&mut self.fields, None);
        editor::sheet(&mut self.app, &mut s, &mut ed, &mut self.pick);
        let [top, side, _] = s.parts();
        self.part("ed", json!({"on": true, "top": top, "c": side, "s": editor::state(&ed)}));
        match editor::diff(&self.ed_sent, &ed.composed).filter(|_| !self.ed_sent.is_empty()) {
            Some(d) if d.is_empty() => {}
            Some(d) => self.send(&json!({"e": "edpx", "d": d})),
            None => {
                if let Some(f) = self.pics.keep(&ed.png()) {
                    self.send(&json!({"e": "edpx", "f": f}));
                }
            }
        }
        self.ed_sent.clone_from(&ed.composed);
        self.app.skin_edit = Some(ed);
    }
}

fn page_no(p: &Page) -> (u8, &str) {
    match p {
        Page::Home => (0, ""),
        Page::Library => (1, ""),
        Page::Browse => (2, ""),
        Page::Skins => (3, ""),
        Page::Settings => (4, ""),
        Page::Instance(id) => (5, id),
    }
}

/// Свой набор иконок: имя иконки → файл.
fn icon_files(pack: &str) -> HashMap<&'static str, String> {
    let dir = crate::look::icons_dir().join(pack);
    let mut out = HashMap::new();
    for (_, name) in crate::widgets::ICON_NAMES {
        for ext in ["png", "svg", "webp", "jpg", "jpeg", "gif"] {
            let p = dir.join(format!("{name}.{ext}"));
            if p.exists() {
                out.insert(name, p.display().to_string());
                break;
            }
        }
    }
    out
}
