//! Разделы настроек строками для окна на Blood (те же, что pages/settings.rs).

use super::sheet::{Look, Sheet};
use crate::app::App;
use crate::backend::Pick;
use crate::theme::*;
use eframe::egui::{self, Ui};
use theseus::prelude::JvmPreset;

/// Выбор цвета: квадратик раскрывает тон, насыщенность, яркость и код.
#[derive(Default)]
pub struct Picker {
    open: Option<String>,
    hsv: [f32; 3],
    hex: String,
}

fn to_hsv(c: u32) -> [f32; 3] {
    let h = egui::ecolor::Hsva::from(hex(c));
    [h.h * 360.0, h.s * 100.0, h.v * 100.0]
}
fn from_hsv(h: [f32; 3]) -> u32 {
    rgb(egui::ecolor::Hsva::new(h[0] / 360.0, h[1] / 100.0, h[2] / 100.0, 1.0).into())
}

impl Picker {
    pub fn show(&mut self, s: &mut Sheet, name: &str, c: u32) {
        let mine = self.open.as_deref() == Some(name);
        if s.swatch(name, c, mine) {
            self.open = (!mine).then(|| name.to_string());
            self.hsv = to_hsv(c);
            self.hex = format!("#{c:06x}");
        }
    }
    /// Ползунки под строкой, если открыт именно этот цвет.
    pub fn body(&mut self, s: &mut Sheet, name: &str, c: u32) -> Option<u32> {
        if self.open.as_deref() != Some(name) {
            return None;
        }
        if from_hsv(self.hsv) != c {
            self.hsv = to_hsv(c);
        }
        if u32::from_str_radix(self.hex.trim_start_matches('#'), 16) != Ok(c) {
            self.hex = format!("#{c:06x}");
        }
        let mut out = None;
        s.card("input", |s| {
            for (i, (t, max, suf)) in [("Тон", 360.0, "°"), ("Насыщенность", 100.0, " %"), ("Яркость", 100.0, " %")].into_iter().enumerate() {
                s.row(|s| {
                    s.text(format!("{t:<13}"), 12.5, "mono", "dim");
                    if s.slider(&format!("{name}/{t}"), &mut self.hsv[i], (0.0, max), 1.0, 0, suf).0 {
                        out = Some(from_hsv(self.hsv));
                    }
                });
            }
            s.row(|s| {
                s.text(format!("{:<13}", "Код"), 12.5, "mono", "dim");
                if s.field_as(&format!("{name}/hex"), &mut self.hex, "#2f2cf8", 110.0, "mono").changed {
                    let t = self.hex.trim().trim_start_matches('#');
                    if t.len() == 6
                        && let Ok(v) = u32::from_str_radix(t, 16)
                    {
                        out = Some(v);
                        self.hsv = to_hsv(v);
                    }
                }
            });
        });
        out
    }
}

fn ok(app: &mut App, ui: &Ui, text: impl Into<String>) {
    app.toast(ui, text, crate::widgets::Icon::Check);
}

pub fn section(app: &mut App, s: &mut Sheet, pick: &mut Picker, ui: &Ui) {
    match app.settings_section {
        0 => look(app, s, pick, ui),
        1 => perf(app, s),
        2 => java(app, s),
        3 => folders(app, s),
        crate::app::ACCOUNTS_SECTION => accounts(app, s),
        _ => about(app, s),
    }
}

/// Всё, что ниже плиток макетов, тем и акцента: их окно рисует само.
fn look(app: &mut App, s: &mut Sheet, pick: &mut Picker, ui: &Ui) {
    let ctx = ui.ctx().clone();
    crate::look::FONTS.start(&ctx);
    if app.icon_packs.is_none() {
        app.icon_packs = Some(crate::look::pack_names().into_iter().map(|n| (n.clone(), crate::look::icon_style(&ctx, &format!("pack:{n}"), app.prefs.icon_tint))).collect());
    }
    let mut changed = false;

    // ── свои цвета
    let mut c = app.prefs.custom_colors;
    let eff = c.palette(theme_index(&app.prefs.theme), app.prefs.accent);
    s.text("Свои цвета", 14.5, "s", "text");
    s.dim("Поверх темы. Нажмите на квадратик, чтобы выбрать цвет.");
    for (name, slot, v) in [
        ("Акцент", &mut c.accent, eff.accent),
        ("Фон страниц", &mut c.content, eff.content),
        ("Панели меню", &mut c.sidebar, eff.bg),
        ("Карточки", &mut c.cards, eff.panel),
        ("Кнопки и всплывающие окна", &mut c.controls, eff.raised),
        ("Поля ввода", &mut c.input, eff.input),
        ("Текст", &mut c.text, eff.text),
    ] {
        s.row(|s| {
            pick.show(s, name, v);
            s.text(name, 13.0, "r", "text");
            if slot.is_some() && s.btn_h(&format!("Как в теме: {name}"), "", Look::Ghost, 27.0) {
                *slot = None;
            }
        });
        if let Some(n) = pick.body(s, name, v) {
            *slot = Some(n);
        }
    }
    if c != CustomColors::default() && s.btn_h("Сбросить свои цвета", "", Look::Secondary, 30.0) {
        c = CustomColors::default();
    }
    if app.prefs.custom_colors != c {
        app.prefs.custom_colors = c;
        changed = true;
    }
    s.line();

    // ── меню и форма
    s.set("Меню", "Где кнопки разделов: узкая панель, панель с подписями, тулбар сверху или док снизу", |s| {
        let mut i = crate::look::NAVS.iter().position(|(n, _)| *n == app.prefs.nav).unwrap_or(0);
        let names: Vec<&str> = crate::look::NAVS.iter().map(|(_, l)| *l).collect();
        if s.seg("nav", &names, &mut i) {
            app.prefs.nav = crate::look::NAVS[i].0;
            changed = true;
        }
    });
    if app.prefs.nav == crate::look::Nav::Prism {
        s.text("Макет Prism Launcher", 14.5, "s", "text");
        s.set("Иконки", "Пиксельные, как в Prism, или иконки лаунчера в выбранном ниже стиле", |s| {
            let mut i = usize::from(app.prefs.prism_icons == "theme");
            if s.seg("prism-icons", &["Как в Prism", "Стиль лаунчера"], &mut i) {
                app.prefs.prism_icons = if i == 1 { "theme".into() } else { "pixel".into() };
                changed = true;
            }
        });
        s.set("Размер иконок сборок", "Плитки в сетке экземпляров", |s| {
            const S: [f32; 4] = [32.0, 48.0, 64.0, 80.0];
            let mut i = S.iter().position(|v| (*v - app.prefs.prism_tile).abs() < 1.0).unwrap_or(1);
            if s.seg("prism-tile", &["32", "48", "64", "80"], &mut i) {
                app.prefs.prism_tile = S[i];
                changed = true;
            }
        });
        for (t, d, v) in [
            ("Строка новостей", "Версия лаунчера и «Больше новостей» под сеткой", &mut app.prefs.prism_news),
            ("Строка статуса", "Версия Minecraft, последний запуск и время в игре выбранной сборки", &mut app.prefs.prism_status),
            ("Кнопка котика", "Включать и прятать котика с тулбара", &mut app.prefs.prism_cat_button),
        ] {
            s.set(t, d, |s| changed |= s.toggle(t, v));
        }
    }
    s.set("Скругление углов", "0 % — квадратные, как в Prism и Minecraft", |s| {
        let mut pct = app.prefs.round * 100.0;
        if s.slider("round", &mut pct, (0.0, 200.0), 5.0, 0, " %").0 {
            app.prefs.round = pct / 100.0;
            changed = true;
        }
    });
    s.set("Плотность", "Отступы между элементами", |s| {
        const D: [f32; 3] = [0.8, 1.0, 1.2];
        let mut i = if app.prefs.density < 0.9 { 0 } else if app.prefs.density < 1.1 { 1 } else { 2 };
        if s.seg("density", &["Компактно", "Обычно", "Просторно"], &mut i) {
            app.prefs.density = D[i];
            changed = true;
        }
    });

    // ── иконки
    s.text("Иконки", 14.5, "s", "text");
    s.dim("Встроенные стили или свой набор картинок (PNG/SVG) из папки иконок.");
    let mut ids: Vec<String> = crate::look::ICON_STYLES.iter().map(|x| x.0.to_string()).collect();
    let mut names: Vec<String> = crate::look::ICON_STYLES.iter().map(|x| x.1.to_string()).collect();
    for (n, _) in app.icon_packs.iter().flatten() {
        ids.push(format!("pack:{n}"));
        names.push(n.clone());
    }
    let mut i = ids.iter().position(|x| *x == app.prefs.icons).unwrap_or(0);
    let hit = if names.len() <= 6 {
        s.seg("icons", &names.iter().map(String::as_str).collect::<Vec<_>>(), &mut i)
    } else {
        s.combo("icons", &names[i].clone(), &names, 300.0, &mut i)
    };
    if hit {
        app.prefs.icons = ids[i].clone();
        changed = true;
    }
    let mut reload = false;
    s.row(|s| {
        if s.btn("Создать свой набор", "plus", Look::Primary) {
            match crate::look::make_template() {
                Ok(dir) => {
                    crate::sys::open(&dir);
                    reload = true;
                }
                Err(e) => ok(app, ui, format!("Не удалось: {e}")),
            }
        }
        if s.btn("Папка иконок", "folder", Look::Secondary) {
            let d = crate::look::icons_dir();
            let _ = std::fs::create_dir_all(&d);
            crate::sys::open(&d);
        }
        if s.btn("Обновить", "refresh", Look::Secondary) {
            reload = true;
        }
    });
    if app.prefs.icons.starts_with("pack:") || app.icon_packs.as_ref().is_some_and(|p| !p.is_empty()) {
        s.set("Красить свои иконки в цвет темы", "Выключите для цветных картинок", |s| reload |= s.toggle("icon-tint", &mut app.prefs.icon_tint));
    }
    if reload {
        app.icon_packs = None;
        crate::look::reload_icons(&ctx, &app.prefs);
        crate::prefs::save(&app.prefs);
    }

    // ── шрифт
    s.text("Шрифт", 14.5, "s", "text");
    s.dim("Встроенные, любой шрифт с кириллицей из системы или свой файл TTF/OTF.");
    s.row(|s| {
        let mut keys: Vec<(String, Vec<String>)> = vec![(crate::look::FONT_INTER.into(), vec![]), (crate::look::FONT_PIXEL.into(), vec![]), (crate::look::FONT_MONO.into(), vec![])];
        let mut names: Vec<String> = ["Inter  · встроенный", "Pixelify Sans — пиксельный  · встроенный", "Hack — моноширинный  · встроенный"].map(String::from).to_vec();
        for f in crate::look::FONTS.get().iter().flat_map(|l| l.iter()) {
            keys.push((format!("sys:{}", f.name), f.files()));
            names.push(f.name.clone());
        }
        let mut i = keys.iter().position(|k| k.0 == app.prefs.font).unwrap_or(usize::MAX);
        if s.combo("font", &crate::look::font_label(&app.prefs.font), &names, 300.0, &mut i) {
            (app.prefs.font, app.prefs.font_files) = keys[i].clone();
            changed = true;
        }
        if s.btn("Свой файл…", "plus", Look::Secondary) {
            app.be.pick(Pick::FontFile);
        }
    });
    s.card("panel", |s| {
        s.text("Играть на TrollLand", 20.0, "b", "text");
        s.text("Съешь же ещё этих мягких французских булок, да выпей чаю. 0123456789", 14.0, "r", "text");
        s.text("Сборки · Моды · Скины — полужирный и средний", 13.0, "s", "dim");
    });
    s.line();

    // ── котики
    let none = crate::cats::NONE_ID;
    let mut ids = vec![none.to_string()];
    let mut names = vec!["Без котика".to_string()];
    for c in &app.cats {
        ids.push(c.id.clone());
        names.push(if c.origin.is_empty() { c.name.clone() } else { format!("{}  · {}", c.name, c.origin) });
    }
    let mut i = ids.iter().position(|x| *x == app.prefs.cat).unwrap_or(usize::MAX);
    let cur = names.get(i).cloned().unwrap_or_else(|| app.prefs.cat.clone());
    s.set("Набор котиков", "Картинка в углу окна, как в Prism Launcher", |s| {
        if s.combo("cat", &cur, &names, 300.0, &mut i) {
            app.prefs.cat = ids[i].clone();
            app.prefs.cat_off = false;
            changed = true;
        }
    });
    s.row(|s| {
        if s.btn("Свой котик…", "plus", Look::Primary) {
            app.be.pick(Pick::CatImage);
        }
        if s.btn("Открыть папку", "folder", Look::Secondary) {
            let d = crate::cats::own_dir();
            let _ = std::fs::create_dir_all(&d);
            crate::sys::open(&d);
        }
        if s.btn("Перезагрузить все", "refresh", Look::Secondary) {
            app.cats = crate::cats::scan();
            app.cat_seed = app.cat_seed.wrapping_add(1);
            let n = app.cats.len();
            ok(app, ui, format!("Наборов котиков: {n}"));
        }
    });
    s.faint("«Свой котик…» — выбрать картинку или GIF. Можно и папкой с картинками в папке котиков; котики из Prism подхватываются сами.");
    if app.prefs.cat != none {
        s.set("Прозрачность котика", "100 % — непрозрачный", |s| {
            let mut v = app.prefs.cat_opacity as f32;
            if s.slider("cat-op", &mut v, (0.0, 100.0), 5.0, 0, " %").0 {
                app.prefs.cat_opacity = v as u8;
                changed = true;
            }
        });
        s.set("Размещение", "Как CatFit в Prism", |s| changed |= s.seg("cat-fit", &crate::cats::FITS, &mut app.prefs.cat_fit));
    }
    s.line();

    // ── прочее
    s.set("Масштаб интерфейса", "Применяется, когда отпустите ползунок", |s| {
        let mut pct = app.prefs.scale * 100.0;
        let (hit, done) = s.slider("scale", &mut pct, (80.0, 150.0), 5.0, 0, " %");
        if hit {
            app.prefs.scale = pct / 100.0;
        }
        if done {
            crate::prefs::save(&app.prefs);
        }
    });
    s.set("Анимации", "Плавные переходы между страницами", |s| changed |= s.toggle("anim", &mut app.prefs.animations));
    s.set("Скорость прокрутки", "Сколько проезжает список за один щелчок колеса: моды, сборки, обзор", |s| {
        changed |= s.slider("scroll", &mut app.prefs.scroll_speed, (1.0, 5.0), 0.5, 1, "×").0;
    });
    s.set("Новый интерфейс", "Окно на языке Blood. Выключите, чтобы вернуть прежнее окно: лаунчер перезапустится", |s| {
        if s.toggle("blood", &mut app.prefs.blood) {
            crate::prefs::save(&app.prefs);
            crate::update::restart();
        }
    });
    if changed {
        app.apply_look(&ctx);
    }
}

fn perf(app: &mut App, s: &mut Sheet) {
    s.set("Память для игры", "Общая настройка для всех сборок (как в TrollLauncher)", |s| {
        if s.slider("ram", &mut app.s.ram, (1.0, 16.0), 0.5, 1, " ГБ").1 {
            app.be.set_memory((app.s.ram * 1024.0) as u32);
        }
    });
    let Some(mut p) = app.perf.clone() else {
        s.spin("Загружаю…");
        return;
    };
    let mut changed = false;
    s.head("Игра");
    s.set("Флаги Java", "G1 — флаги Aikar, как в сборке TrollLand для Prism. ZGC — почти без пауз сборщика мусора (Java 17+). Свои аргументы сборки всё равно важнее.", |s| {
        let mut i = match p.s.jvm_preset {
            JvmPreset::Off => 0,
            JvmPreset::G1 => 1,
            JvmPreset::Zgc => 2,
        };
        if s.seg("jvm", &["Выкл", "G1", "ZGC"], &mut i) {
            p.s.jvm_preset = [JvmPreset::Off, JvmPreset::G1, JvmPreset::Zgc][i];
            changed = true;
        }
    });
    let mut flag = |s: &mut Sheet, t: &str, d: &str, on: bool, v: &mut bool| s.set(t, d, |s| s.enabled(on, |s| changed |= s.toggle(t, v)));
    flag(s, "Вся память сразу", "-Xms = -Xmx: Java не растягивает кучу во время игры (меньше фризов, но память занята целиком)", true, &mut p.s.full_heap_at_start);
    flag(s, "GameMode", if p.tools.gamemode { "Feral GameMode: режим производительности CPU и приоритет игре" } else { "gamemoderun не найден — поставьте пакет gamemode" }, p.tools.gamemode, &mut p.s.gamemode);
    flag(s, "MangoHud", if p.tools.mangohud { "Счётчик FPS, загрузка CPU/GPU поверх игры" } else { "mangohud не найден — поставьте пакет mangohud" }, p.tools.mangohud, &mut p.s.mangohud);
    flag(s, "Автообновление sfatm", "Перед запуском сборки с нашим модом sfatm лаунчер скачивает новую версию с GitHub (sfatm-releases), если она вышла", true, &mut p.s.sfatm_autoupdate);
    s.head("Лаунчер во время игры");
    flag(s, "Тихий режим", "Пока идёт игра, лаунчер не анимируется и почти не перерисовывается — не отнимает у игры CPU и видеокарту", true, &mut p.s.pause_ui_while_playing);
    flag(s, "Сворачивать при запуске игры", "Как в Prism Launcher. В niri сворачивания нет — там спасает тихий режим", true, &mut p.hide_on_start);
    flag(s, "Возвращать окно после игры", "Развернуть лаунчер, когда игра закрылась", true, &mut p.refocus_on_close);
    if changed {
        app.be.save_perf(p.clone());
        app.perf = Some(p);
    }
}

fn java(app: &mut App, s: &mut Sheet) {
    s.dim("Какой Java запускать игру. Новым версиям Minecraft нужна Java 21, 1.17–1.20.4 — Java 17, старым — Java 8. Если Java не выбрана, лаунчер скачает её сам при запуске.");
    let Some((cur, found)) = app.java.clone() else {
        s.spin("Ищу Java на компьютере…");
        return;
    };
    for major in [21u32, 17, 8] {
        let now = cur.iter().find(|x| x.0 == major);
        let desc = now.map(|(_, p, v)| format!("{v} · {p}")).unwrap_or_else(|| "Не выбрана — скачается сама при первом запуске".into());
        s.set(&format!("Java {major}"), &desc, |s| {
            if s.btn_h("Файл…", "folder", Look::Secondary, 32.0) {
                app.be.pick_java(major);
            }
            if s.btn_h("Скачать", "download", Look::Secondary, 32.0) {
                app.be.install_java(major);
            }
        });
        let list: Vec<&(u32, String, String)> = found.iter().filter(|x| x.0 == major).collect();
        if !list.is_empty() {
            let names: Vec<String> = list.iter().map(|(_, p, v)| format!("{v} — {p}")).collect();
            let mut i = list.iter().position(|x| now.is_some_and(|n| n.1 == x.1)).unwrap_or(usize::MAX);
            let shown = names.get(i).cloned().unwrap_or_else(|| "выбрать из найденных…".into());
            if s.combo(&format!("java{major}"), &shown, &names, 480.0, &mut i) {
                app.be.set_java(major, std::path::PathBuf::from(&list[i].1));
            }
        }
    }
    if s.btn("Найти Java заново", "refresh", Look::Secondary) {
        app.java = None;
        app.be.load_java();
    }
    s.faint("Для отдельной сборки Java можно выбрать в её настройках (меню «⋯» → «Настройки сборки» → «Java и память»).");
}

pub fn base_dir(app: &App) -> std::path::PathBuf {
    app.launcher_dir.clone().map(Into::into).unwrap_or_else(crate::prefs::data_dir)
}

fn folders(app: &mut App, s: &mut Sheet) {
    let base = base_dir(app);
    s.set("Папка лаунчера", &base.display().to_string(), |s| {
        if s.btn_h("Сменить…", "folder", Look::Primary, 32.0) {
            app.be.pick_launcher_dir();
        }
        if s.btn_h("Открыть", "folder", Look::Secondary, 32.0) {
            crate::sys::open(&base);
        }
    });
    if let Some(p) = app.dir_pending.clone() {
        s.card("accent", |s| {
            s.text(format!("Папка поменяется на {} при следующем запуске: лаунчер перенесёт туда сборки, миры, скины и настройки. Это может занять пару минут.", p.display()), 13.0, "r", "text");
            if s.btn_h("Перезапустить сейчас", "refresh", Look::Primary, 32.0) {
                crate::update::restart();
            }
        });
    }
    let inst = base.join("profiles");
    s.set("Сборки", &inst.display().to_string(), |s| {
        if s.btn_h("Открыть", "folder", Look::Secondary, 32.0) {
            crate::sys::open(&inst);
        }
    });
}

fn accounts(app: &mut App, s: &mut Sheet) {
    s.dim("Лицензия Microsoft — для официальных серверов и скинов Mojang. Ely.by — бесплатные аккаунты со своими скинами.");
    let def = app.default_account().map(|a| a.id);
    if app.accounts.is_empty() {
        s.card("panel", |s| {
            s.text("Аккаунтов нет", 15.0, "s", "text");
            s.dim("Без входа игра не запустится.");
        });
    }
    for a in app.accounts.clone() {
        let on = def == Some(a.id);
        let face = app.equipped_skin_of(&a).map(|k| format!("face:{k}")).unwrap_or_default();
        let (kind, color) = if a.elyby { ("Ely.by", "green") } else { ("Microsoft", "blue") };
        let (hit, out) = s.person(&a.name, &face, if on { "Используется для запуска" } else { "Нажмите, чтобы выбрать" }, kind, color, on);
        if out {
            app.be.remove_user(a.id);
        } else if hit && !on {
            app.be.set_default_user(a.id);
        }
    }
    s.gap(4.0);
    let idle = !app.login_busy;
    s.row(|s| {
        s.enabled(idle, |s| {
            if s.btn_h(if idle { "Войти через Microsoft" } else { "Вход…" }, "plus", Look::Primary, 36.0) {
                app.be.microsoft_login();
            }
            if s.btn_h("Войти через Ely.by", "plus", Look::Secondary, 36.0) {
                app.ely.open = true;
            }
        });
    });
}

fn about(app: &mut App, s: &mut Sheet) {
    let desc = match (&app.update, &app.update_checked) {
        (Some(u), _) => format!("Доступна версия {}", u.version),
        (None, Some(t)) => t.clone(),
        _ => "Лаунчер сам проверяет GitHub при запуске и раз в 6 часов".into(),
    };
    s.set("Обновления", &desc, |s| {
        if app.update.is_some() {
            if s.btn_h("Обновить", "download", Look::Primary, 32.0) {
                app.update_dialog = true;
            }
        } else if s.btn_h("Проверить", "refresh", Look::Secondary, 32.0) {
            app.be.check_update(true);
        }
    });
    s.gap(8.0);
    s.raw(serde_json::json!({"k": "stat", "c": [
        [env!("CARGO_PKG_VERSION"), "Версия"],
        [app.instances.len().to_string(), "Сборок"],
        [app.skins.len().to_string(), "Скинов"],
    ]}));
    s.gap(8.0);
    s.text("Окно — на языке Blood, движок — на Rust. Сборки, аккаунты и скины общие с прежним окном.", 13.5, "r", "dim");
}
