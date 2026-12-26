//! Диалоги, всплывающие меню и «Загрузки» — те же, что в app.rs и соседях, но строками для окна на Blood.

use super::sheet::{Look, Sheet};
use crate::app::{App, Page, fmt_played};
use crate::backend::{Backend, ContentRow, Pick};
use crate::instcfg::ExportFormat;
use crate::modinfo::{Blk, KIND_NAMES, KIND_URL, date_only, human_size, short_num, side_name};
use crate::theme::*;
use eframe::egui::{Color32, Ui};
use serde_json::{Value, json};

/// Мелочи, которые в egui хранились в памяти виджетов.
#[derive(Default)]
pub struct Extra {
    pub armed: Option<String>,
    pub cf_open: bool,
    pub ely_pass: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Menu {
    /// «⋯» на странице сборки
    Inst(String),
    /// Аватарка сборки
    Avatar(String),
    /// Правая кнопка по сборке в боковой панели
    Side(String),
    /// Правая кнопка по плитке в макете Prism
    Tile(String),
    Export(String),
    Mod(String, String),
    /// Скин; `true` — меню «⋯» у превью, где только удаление
    Skin(String, bool),
}

const CF_CONSOLE: &str = "https://console.curseforge.com/";

fn save_cf_key(app: &mut App) {
    if app.cf_key_edit.trim().is_empty() {
        return;
    }
    app.prefs.cf_key = app.cf_key_edit.trim().to_string();
    crate::prefs::save(&app.prefs);
    app.categories.retain(|k, _| !k.starts_with("cf|"));
    app.browse_sig.clear();
}

/// Верхнее открытое окно: ключ (меняется — окно новое) и ширина. `None` — ничего не открыто.
pub fn dialog(app: &mut App, s: &mut Sheet, x: &mut Extra, ui: &Ui) -> Option<(String, f32)> {
    let now = App::now(ui);
    if let Some(id) = app.confirm_delete.clone() {
        let name = app.inst(&id).map(|i| i.name.clone()).unwrap_or_default();
        s.text(format!("Удалить «{name}»?"), 19.0, "b", "text");
        s.dim("Папка сборки с мирами и модами будет удалена с диска.");
        s.gap(4.0);
        s.row(|s| {
            if s.btn_h("Удалить", "", Look::Danger, 36.0) {
                if crate::horizon::is_horizon(&id) { app.be.horizon_delete(id.clone()) } else { app.be.remove_instance(id.clone()) }
                app.confirm_delete = None;
                app.page = Page::Library;
            }
            if s.btn_h("Отмена", "", Look::Secondary, 36.0) {
                app.confirm_delete = None;
            }
        });
        return Some((format!("del/{id}"), 424.0));
    }
    if let Some((id, mut name)) = app.group_edit.clone() {
        let mut groups: Vec<String> = app.groups.iter().filter(|(i, _)| i != "group:favorites").map(|(_, n)| n.clone()).collect();
        groups.sort_by_key(|n| n.to_lowercase());
        let mut done = None;
        s.text("Изменить группу", 17.0, "b", "text");
        s.dim("Название группы (пусто — «Без группы»):");
        if s.field("group", &mut name, "Без группы", 0.0).enter {
            done = Some(true);
        }
        if !groups.is_empty() {
            s.row(|s| {
                for g in &groups {
                    if s.link(g, "text") {
                        name = g.clone();
                    }
                }
            });
        }
        s.row(|s| {
            if s.btn("OK", "", Look::Primary) {
                done = Some(true);
            }
            if s.btn("Отмена", "", Look::Secondary) {
                done = Some(false);
            }
        });
        let key = format!("group/{id}");
        app.group_edit = match done {
            Some(true) => {
                let keep: Vec<String> = app.inst(&id).map(|i| i.groups.iter().filter(|g| g.as_str() == "group:favorites").cloned().collect()).unwrap_or_default();
                app.be.set_group(id, name, keep);
                None
            }
            Some(false) => None,
            None => Some((id, name)),
        };
        return Some((key, 384.0));
    }
    if app.rename.open {
        s.title("Переименовать сборку");
        let enter = s.field("rename", &mut app.rename.name, "", 0.0).enter;
        s.row(|s| {
            if (s.btn_h("Сохранить", "", Look::Primary, 36.0) || enter) && !app.rename.name.trim().is_empty() {
                app.be.rename(app.rename.id.clone(), app.rename.name.trim().to_string());
                app.rename.open = false;
            }
            if s.btn_h("Отмена", "", Look::Secondary, 36.0) {
                app.rename.open = false;
            }
        });
        return Some((format!("rename/{}", app.rename.id), 404.0));
    }
    if app.nick.open {
        s.title("Скин по нику");
        s.seg("nick-src", &["Minecraft", "Ely.by"], &mut app.nick.source);
        let enter = s.field("nick", &mut app.nick.nick, "Ник игрока", 0.0).enter;
        s.row(|s| {
            if (s.btn_h("Добавить", "plus", Look::Primary, 36.0) || enter) && !app.nick.nick.trim().is_empty() {
                app.be.add_skin_nick(app.nick.nick.trim().to_string(), app.nick.source == 1);
                app.nick.open = false;
                app.nick.nick.clear();
            }
            if s.btn_h("Отмена", "", Look::Secondary, 36.0) {
                app.nick.open = false;
            }
        });
        return Some(("nick".into(), 404.0));
    }
    if app.ely.open {
        ely(app, s, x);
        return Some(("ely".into(), 444.0));
    }
    if app.create.open {
        create(app, s);
        return Some(("create".into(), 500.0));
    }
    if !app.dropped_mods.is_empty() {
        dropped(app, s);
        return Some(("drop".into(), 484.0));
    }
    if app.update_dialog {
        if let Some(info) = app.update.clone() {
            update(app, s, info);
            return Some(("update".into(), 504.0));
        }
        app.update_dialog = false;
    }
    if app.import_open {
        import(app, s, x);
        return Some(("import".into(), 504.0));
    }
    if app.export.is_some() {
        return export(app, s);
    }
    if app.inst_settings.is_some() {
        return inst_settings(app, s);
    }
    if app.mod_info.is_some() {
        return mod_info(app, s, x);
    }
    if app.project_view.is_some() {
        return project(app, s, now);
    }
    if app.horizon_open.is_some() {
        return horizon(app, s, ui);
    }
    None
}

/// Закрыть верхнее окно (Esc, щелчок мимо) — порядок тот же, что в `dialog`.
pub fn close(app: &mut App, x: &mut Extra) {
    x.armed = None;
    if app.confirm_delete.take().is_some() || app.group_edit.take().is_some() {
    } else if app.rename.open {
        app.rename.open = false;
    } else if app.nick.open {
        app.nick.open = false;
    } else if app.ely.open {
        if app.login_busy {
            app.be.elyby_cancel();
        }
        app.ely.open = false;
    } else if app.create.open {
        app.create.open = false;
    } else if !app.dropped_mods.is_empty() {
        app.dropped_mods.clear();
        app.drop_target = None;
    } else if app.update_dialog {
        app.update_dialog = app.update_stage == 1;
    } else if app.import_open {
        app.import_open = false;
    } else if let Some(d) = &app.export {
        if !d.busy {
            app.export = None;
        }
    } else if app.inst_settings.take().is_some() || app.mod_info.take().is_some() || app.project_view.take().is_some() {
    } else {
        app.horizon_open = None;
    }
}

fn horizon_versions(app: &App, s: &mut Sheet, name: &str, tag: &mut String) -> bool {
    let latest = crate::horizon::LATEST;
    let shown = |t: &str| if t == latest { "Последняя (обновляется сама)".to_string() } else { t.to_string() };
    let mut tags = vec![latest.to_string()];
    let mut names = vec![shown(latest)];
    for t in &app.horizon_installed {
        tags.push(t.clone());
        names.push(format!("{t}  ✓"));
    }
    if let Some(Ok(v)) = &app.horizon_remote {
        for t in v.iter().filter(|t| !app.horizon_installed.contains(t)) {
            tags.push(t.clone());
            names.push(format!("{t}  — скачается"));
        }
    }
    let mut i = tags.iter().position(|t| t == tag).unwrap_or(usize::MAX);
    let hit = s.combo(name, &shown(tag), &names, 280.0, &mut i);
    if hit && let Some(t) = tags.get(i) {
        *tag = t.clone();
    }
    match &app.horizon_remote {
        None => s.faint("Ищу версии…"),
        Some(Err(e)) => s.faint(format!("Новые версии не загрузить: {e}")),
        _ => {}
    }
    hit
}

fn create(app: &mut App, s: &mut Sheet) {
    s.title("Новая сборка");
    s.row(|s| {
        let icon = app.create.icon.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        if s.pic("new-icon", &icon, 72.0, 72.0, 14.0) {
            app.be.pick(Pick::NewInstanceIcon);
        }
        s.field("name", &mut app.create.name, "Название — например, Моя сборка", 372.0);
    });
    s.cap("Загрузчик");
    if s.seg("loader", &["Vanilla", "Fabric", "Forge", "NeoForge", "Quilt", "Horizon"], &mut app.create.loader) && app.create.loader == 5 && app.horizon_remote.is_none() {
        app.be.horizon_versions();
    }
    let hz = app.create.loader == 5;
    let bin = hz && crate::horizon::bin().is_some();
    if hz {
        s.dim("Minecraft, переписанный на Rust (Horizon). Запускается через Horizon Launcher; для игры нужен вход Microsoft в нём. Моды Java тут не работают.");
        if bin {
            s.cap("Версия Horizon");
            let mut tag = app.horizon_tag.clone();
            horizon_versions(app, s, "hz-new", &mut tag);
            app.horizon_tag = tag;
        } else {
            s.text("Horizon Launcher ещё не установлен — TrollLauncher скачает его сам.", 13.0, "r", "text");
            let idle = app.horizon_busy.is_none();
            s.enabled(idle, |s| {
                if s.btn("Скачать Horizon", "download", Look::Secondary) {
                    app.be.horizon_get_launcher();
                }
            });
        }
        if let Some(b) = &app.horizon_busy {
            s.spin(b.clone());
        }
    } else {
        s.cap("Версия игры");
        s.row(|s| {
            let cur = app.versions.get(app.create.version).cloned().unwrap_or_else(|| "загрузка…".into());
            s.combo("version", &cur, &app.versions, 200.0, &mut app.create.version);
            let a = s.check("Снапшоты", "", &mut app.create.snapshots);
            let b = s.check("Беты и альфы", "", &mut app.create.beta);
            if a || b {
                app.filter_versions();
                app.create.version = app.versions.iter().position(|v| *v == cur).unwrap_or(0);
            }
        });
        if app.create.snapshots || app.create.beta {
            s.faint("Снапшоты и старые версии нестабильны; загрузчики модов для них часто недоступны.");
        }
    }
    s.gap(4.0);
    s.row(|s| {
        let ok = !app.create.name.trim().is_empty() && if hz { bin && app.horizon_busy.is_none() } else { !app.versions.is_empty() };
        s.enabled(ok, |s| {
            if s.btn_h("Создать", "plus", Look::Primary, 36.0) {
                let name = app.create.name.trim().to_string();
                if hz {
                    app.be.horizon_create(name, app.horizon_tag.clone());
                    app.create.icon = None;
                } else {
                    let v = app.versions[app.create.version.min(app.versions.len() - 1)].clone();
                    app.be.create_instance(name, v, app.create.loader, app.create.icon.take());
                }
                app.create.open = false;
                app.create.name.clear();
            }
        });
        if s.btn_h("Отмена", "", Look::Secondary, 36.0) {
            app.create.open = false;
        }
    });
}

fn ely(app: &mut App, s: &mut Sheet, x: &mut Extra) {
    s.title("Вход через Ely.by");
    let oauth = Backend::elyby_oauth_ready();
    if oauth {
        s.dim("Откроется страница Ely.by в браузере — войдите там и нажмите «Разрешить». Пароль лаунчер не видит.");
        if app.login_busy {
            s.spin("Жду подтверждения в браузере…");
            s.row(|s| {
                if s.btn("Открыть ещё раз", "globe", Look::Secondary) {
                    app.be.elyby_cancel();
                    app.be.elyby_browser_login();
                }
                if s.btn("Отмена", "", Look::Secondary) {
                    app.be.elyby_cancel();
                }
            });
        } else if s.btn_h("Войти через сайт Ely.by", "globe", Look::Primary, 42.0) {
            app.be.elyby_browser_login();
        }
        if s.btn_h(if x.ely_pass { "Скрыть вход по паролю" } else { "Войти по паролю" }, "", Look::Ghost, 30.0) {
            x.ely_pass = !x.ely_pass;
        }
    }
    if !oauth || x.ely_pass {
        s.cap("Ник или e-mail");
        s.field("ely-user", &mut app.ely.user, "", 0.0);
        s.cap("Пароль");
        s.field_as("ely-pass", &mut app.ely.pass, "", 0.0, if app.ely.show_pass { "" } else { "secret" });
        s.check("Показать пароль", "", &mut app.ely.show_pass);
        s.cap("Код 2FA (если включён)");
        s.field("ely-totp", &mut app.ely.totp, "", 0.0);
        let ok = !app.login_busy && !app.ely.user.is_empty() && !app.ely.pass.is_empty();
        s.enabled(ok, |s| {
            if s.btn_h(if app.login_busy { "Вход…" } else { "Войти" }, "", Look::Primary, 36.0) {
                let totp = Some(app.ely.totp.trim().to_string()).filter(|t| !t.is_empty());
                app.be.elyby_login(app.ely.user.trim().to_string(), app.ely.pass.clone(), totp);
                app.ely.pass.clear();
            }
        });
        if !oauth {
            s.faint("Вход через браузер включится, когда в лаунчер будет вписан Client ID приложения Ely.by (см. README).");
        }
    }
    if !app.login_busy && s.btn("Закрыть", "", Look::Secondary) {
        app.ely.open = false;
    }
}

fn dropped(app: &mut App, s: &mut Sheet) {
    s.title("Добавить моды");
    s.dim(format!("Файлов: {}", app.dropped_mods.len()));
    s.card("input", |s| {
        for f in app.dropped_mods.iter().take(12) {
            s.dim(f.file_name().unwrap_or_default().to_string_lossy());
        }
        if app.dropped_mods.len() > 12 {
            s.faint(format!("…и ещё {}", app.dropped_mods.len() - 12));
        }
    });
    let list: Vec<(String, String)> = app.instances.iter().filter(|i| !i.installing).map(|i| (i.id.clone(), i.name.clone())).collect();
    let names: Vec<String> = list.iter().map(|x| x.1.clone()).collect();
    let mut i = list.iter().position(|(id, _)| app.drop_target.as_ref() == Some(id)).unwrap_or(usize::MAX);
    let cur = names.get(i).cloned().unwrap_or_else(|| "Выберите сборку".into());
    if s.combo("drop-target", &cur, &names, 420.0, &mut i) {
        app.drop_target = list.get(i).map(|x| x.0.clone());
    }
    if list.is_empty() {
        s.dim("Сначала создайте или импортируйте сборку.");
    }
    let ok = i < list.len();
    s.row(|s| {
        s.enabled(ok, |s| {
            if s.btn("Добавить", "plus", Look::Primary) && let Some(id) = app.drop_target.take() {
                app.be.add_dropped_mods(id, std::mem::take(&mut app.dropped_mods));
            }
        });
        if s.btn("Отмена", "", Look::Secondary) {
            app.dropped_mods.clear();
        }
    });
}

fn update(app: &mut App, s: &mut Sheet, info: crate::update::UpdateInfo) {
    s.text(format!("TrollLauncher {}", info.version), 21.0, "b", "text");
    s.dim(format!("Сейчас стоит {}. Сборки, аккаунты и настройки останутся на месте.", info.current));
    s.split();
    if !info.notes.is_empty() {
        let blocks = crate::modinfo::parse_md(&info.notes);
        s.card("input", |s| md(s, &blocks));
    }
    s.split();
    if let Some(e) = app.update_error.clone() {
        s.err(format!("Не получилось: {e}"));
        s.text(crate::update::manual_hint(), 12.0, "mono", "dim");
        if s.btn("Скопировать команду", "copy", Look::Secondary) {
            s.copy = Some("curl -fsSL https://raw.githubusercontent.com/Flenstick/TrollLauncher/main/install.sh | bash".into());
        }
    }
    match app.update_stage {
        2 => s.row(|s| {
            if s.btn_h("Перезапустить", "refresh", Look::Primary, 38.0) {
                crate::update::restart();
            }
            if s.btn_h("Позже", "", Look::Secondary, 38.0) {
                app.update_dialog = false;
            }
        }),
        1 => {
            let mb = |a: &std::sync::atomic::AtomicU64| a.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1_048_576.0;
            let (done, total) = (mb(&crate::update::DOWNLOADED), mb(&crate::update::TOTAL));
            s.spin(if total > 0.0 && done < total {
                format!("Скачиваю: {done:.0} из {total:.0} МБ")
            } else if done > 0.0 {
                "Ставлю…".into()
            } else {
                "Начинаю скачивание…".into()
            });
            if total > 0.0 {
                s.bar((done / total).clamp(0.0, 1.0));
            }
        }
        _ => s.row(|s| {
            if s.btn_h("Обновить", "download", Look::Primary, 38.0) {
                app.update_error = None;
                app.update_stage = 1;
                app.be.install_update(info.clone());
            }
            if s.btn_h("Позже", "", Look::Secondary, 38.0) {
                app.update_dialog = false;
            }
        }),
    }
}

fn import(app: &mut App, s: &mut Sheet, x: &mut Extra) {
    s.title("Импорт сборки");
    s.dim("Modrinth (.mrpack), CurseForge и Prism/MultiMC (.zip)");
    if s.btn_h("Выбрать архив", "folder", Look::Primary, 36.0) {
        app.be.import_pack(false, app.prefs.cf_key.clone());
        app.import_open = false;
    }
    s.dim("Или выберите папку конкретной сборки из Prism/MultiMC, CurseForge, ATLauncher или GDLauncher.");
    if s.btn_h("Выбрать папку сборки", "folder", Look::Secondary, 36.0) {
        app.be.import_pack(true, app.prefs.cf_key.clone());
        app.import_open = false;
    }
    s.faint("Для загрузки модов CurseForge из ZIP нужен API-ключ. Папки готовых сборок импортируются без ключа.");
    if s.btn_h(if x.cf_open { "Скрыть ключ CurseForge" } else { "API-ключ CurseForge" }, "", Look::Ghost, 30.0) {
        x.cf_open = !x.cf_open;
    }
    if x.cf_open {
        s.field_as("cf-key", &mut app.cf_key_edit, "Вставьте ключ", 0.0, "secret");
        s.row(|s| {
            if s.btn("Сохранить ключ", "", Look::Secondary) {
                save_cf_key(app);
            }
            if s.link("↗ Получить ключ", "accent") {
                crate::sys::open(CF_CONSOLE);
            }
        });
        if !app.prefs.cf_key.is_empty() {
            s.text("Ключ сохранён", 12.5, "r", "green");
        }
    }
    if s.btn("Отмена", "", Look::Secondary) {
        app.import_open = false;
    }
}

/// Панель «Нужен ключ CurseForge API» на странице обзора.
pub fn cf_key_panel(app: &mut App, s: &mut Sheet) {
    s.text("Нужен ключ CurseForge API", 17.0, "s", "text");
    s.dim("CurseForge, в отличие от Modrinth, пускает в каталог только с личным ключом. Он бесплатный: войдите на console.curseforge.com, создайте ключ в разделе «API keys» и вставьте его сюда — он хранится только на этом компьютере.");
    s.row(|s| {
        let enter = s.field_as("cf-page-key", &mut app.cf_key_edit, "$2a$10$…", 360.0, "secret").enter;
        if s.btn("Сохранить", "", Look::Primary) || enter {
            save_cf_key(app);
        }
        if s.btn("Открыть консоль", "globe", Look::Secondary) {
            crate::sys::open(CF_CONSOLE);
        }
    });
}

fn export(app: &mut App, s: &mut Sheet) -> Option<(String, f32)> {
    const F: [ExportFormat; 3] = [ExportFormat::Prism, ExportFormat::Modrinth, ExportFormat::CurseForge];
    let d = app.export.as_mut()?;
    let key = format!("export/{}", d.id);
    let mut close = false;
    s.title("Экспорт сборки");
    let mut fi = F.iter().position(|f| *f == d.format).unwrap_or(0);
    if s.seg("exp-fmt", &["Prism (zip)", "Modrinth (mrpack)", "CurseForge (zip)"], &mut fi) {
        d.format = F[fi];
    }
    s.faint(match d.format {
        ExportFormat::Prism => "Импорт в Prism/MultiMC: «Добавить сборку → Импорт». Загрузчик и версия подтянутся сами.",
        ExportFormat::Modrinth => "Моды с Modrinth попадут ссылками (архив маленький), остальное — файлами.",
        ExportFormat::CurseForge => "Моды кладутся файлами в overrides — CurseForge App и Prism такое открывают.",
    });
    s.row(|s| {
        s.cap("Версия сборки");
        s.field("exp-ver", &mut d.version, "1.0.0", 140.0);
    });
    s.cap("Что положить в архив");
    s.split();
    match d.entries.as_mut() {
        None => s.spin("Считаю файлы…"),
        Some(list) => s.card("input", |s| {
            for e in list.iter_mut() {
                let name = if e.dir { format!("{}/", e.name) } else { e.name.clone() };
                s.check(&name, &crate::instcfg::human(e.size), &mut e.include);
            }
        }),
    }
    s.split();
    if let Some(list) = &d.entries {
        s.faint(format!("Выбрано: {}", crate::instcfg::human(list.iter().filter(|e| e.include).map(|e| e.size).sum())));
    }
    s.row(|s| {
        s.enabled(d.entries.is_some() && !d.busy, |s| {
            if s.btn_h(if d.busy { "Экспортирую…" } else { "Экспортировать" }, "download", Look::Primary, 36.0) {
                let inc: Vec<String> = d.entries.iter().flatten().filter(|e| e.include).map(|e| e.name.clone()).collect();
                let v = if d.version.trim().is_empty() { "1.0.0".to_string() } else { d.version.trim().to_string() };
                d.busy = true;
                app.be.export_instance(d.id.clone(), d.format, v, inc);
            }
        });
        if s.btn_h("Отмена", "", Look::Secondary, 36.0) {
            close = !d.busy;
        }
    });
    if close {
        app.export = None;
    }
    Some((key, 564.0))
}

fn opt_text(s: &mut Sheet, name: &str, v: &mut Option<String>, hint: &str, how: &str) {
    let mut on = v.is_some();
    if s.switch(name, &mut on) {
        *v = on.then(String::new);
    }
    if let Some(t) = v.as_mut() {
        s.field_as(name, t, hint, 0.0, how);
    }
}

fn inst_settings(app: &mut App, s: &mut Sheet) -> Option<(String, f32)> {
    let d = app.inst_settings.as_mut()?;
    let key = format!("set/{}/{}", d.id, d.section);
    let (mut close, mut save) = (false, None);
    s.title("Настройки сборки");
    if let Some(c) = d.s.as_mut() {
        s.tabs("is-tabs", &["Общее".into(), "Java и память".into(), "Окно игры".into(), "Хуки".into()], &mut d.section);
        s.split();
        match d.section {
            0 => {
                s.cap("Название");
                s.field("is-name", &mut c.name, "", 0.0);
                s.dim(format!("Minecraft {} · {} {}", c.game_version, c.loader, c.loader_version));
                s.faint("Аватарку можно сменить кликом по иконке сборки.");
            }
            1 => {
                let mut on = c.memory_mb.is_some();
                if s.switch("Своя память для этой сборки", &mut on) {
                    c.memory_mb = on.then_some(c.global_memory_mb);
                }
                match c.memory_mb.as_mut() {
                    Some(mb) => {
                        let mut gb = *mb as f32 / 1024.0;
                        if s.slider("is-ram", &mut gb, (1.0, 24.0), 0.5, 1, " ГБ").0 {
                            *mb = (gb * 1024.0) as u32;
                        }
                    }
                    None => s.faint(format!("Общая настройка: {:.1} ГБ", c.global_memory_mb as f32 / 1024.0)),
                }
                let hint = if c.global_args.is_empty() { "-XX:+UseZGC …".to_string() } else { c.global_args.clone() };
                opt_text(s, "Свои аргументы Java", &mut c.java_args, &hint, "mono");
                s.faint("Флаги G1/ZGC из «Производительности» добавляются сами; свои аргументы важнее.");
                opt_text(s, "Своя Java (путь к java)", &mut c.java_path, "/usr/lib/jvm/java-21-openjdk/bin/java", "mono");
                opt_text(s, "Переменные окружения", &mut c.env_vars, "ИМЯ=значение, по одной на строку", "mono multi");
            }
            2 => {
                let mut on = c.fullscreen.is_some();
                if s.switch("Своя настройка полноэкранного режима", &mut on) {
                    c.fullscreen = on.then_some(true);
                }
                if let Some(fs) = c.fullscreen.as_mut() {
                    s.check("Запускать на весь экран", "", fs);
                }
                let mut on = c.resolution.is_some();
                if s.switch("Свой размер окна", &mut on) {
                    c.resolution = on.then_some(c.global_res);
                }
                match c.resolution.as_mut() {
                    Some((w, h)) => s.row(|s| {
                        size_field(s, "is-w", w, 7680);
                        s.text("×", 14.0, "r", "dim");
                        size_field(s, "is-h", h, 4320);
                        s.dim("пикселей");
                    }),
                    None => s.faint(format!("Общая настройка: {} × {}", c.global_res.0, c.global_res.1)),
                }
            }
            _ => {
                s.dim("Команды, которые выполняются вокруг запуска игры (как в Prism).");
                for (t, v, hint) in [
                    ("Перед запуском", &mut c.pre_launch, "notify-send 'Запускаю'"),
                    ("Обёртка", &mut c.wrapper, "prime-run / obs-gamecapture"),
                    ("После выхода", &mut c.post_exit, "~/скрипты/бэкап-миров.sh"),
                ] {
                    s.cap(t);
                    s.field_as(t, v, hint, 0.0, "mono");
                }
                s.faint("GameMode и MangoHud включаются в Настройки → Производительность.");
            }
        }
        s.split();
        s.row(|s| {
            if s.btn_h("Сохранить", "", Look::Primary, 36.0) {
                let mut c = c.clone();
                if let Some((w, h)) = c.resolution.as_mut() {
                    *w = (*w).clamp(320, 7680);
                    *h = (*h).clamp(240, 4320);
                }
                save = Some(c);
            }
            if s.btn_h("Отмена", "", Look::Secondary, 36.0) {
                close = true;
            }
        });
    } else {
        s.spin("Загружаю…");
    }
    if let Some(c) = save {
        app.be.save_inst_settings(d.id.clone(), c);
        close = true;
    }
    if close {
        app.inst_settings = None;
    }
    Some((key, 644.0))
}

fn size_field(s: &mut Sheet, name: &str, v: &mut u16, max: u16) {
    let mut t = v.to_string();
    if s.field(name, &mut t, "", 90.0).changed {
        *v = t.chars().filter(char::is_ascii_digit).collect::<String>().parse::<u32>().unwrap_or(0).min(max as u32) as u16;
    }
}

fn site_links(s: &mut Sheet, links: &[(&'static str, String)]) {
    for (name, url) in links {
        if s.link(&format!("↗ {name}"), "accent") {
            crate::sys::open(url);
        }
    }
}

fn stats(s: &mut Sheet, list: &[(&str, String)]) {
    let c: Vec<Value> = list.iter().map(|(k, v)| json!([v, k])).collect();
    s.raw(json!({"k": "stat", "c": c}));
}

pub fn row_icon(m: &ContentRow) -> String {
    m.icon_url.clone().unwrap_or_else(|| format!("pix:{}", m.name))
}

fn mod_info(app: &mut App, s: &mut Sheet, x: &mut Extra) -> Option<(String, f32)> {
    let v = app.mod_info.as_ref()?;
    let (iid, file, tab0) = (v.instance_id.clone(), v.file_path.clone(), v.tab);
    let Some(row) = app.content.get(&iid).and_then(|c| c.iter().find(|r| r.file_path == file)).cloned() else {
        app.mod_info = None;
        return None;
    };
    let details = row.project_id.as_ref().and_then(|p| app.mod_details.get(p)).cloned();
    let info = details.as_ref().and_then(|d| d.as_ref().ok());
    let kind = (row.kind as usize).min(3);
    let mut chips = vec![json!([KIND_NAMES[kind], "accent"])];
    if !row.version.is_empty() {
        chips.push(json!([row.version, "dim"]));
    }
    if let Some(l) = &row.license {
        chips.push(json!([l, "dim"]));
    }
    if !row.enabled {
        chips.push(json!(["выключен", "red"]));
    }
    let team = info.filter(|d| !d.team.is_empty()).map(|d| d.team.join(", ")).unwrap_or_else(|| row.author.clone());
    s.raw(json!({"k": "top", "p": row_icon(&row), "t": row.name, "sub": if team.is_empty() { String::new() } else { format!("от {team}") }, "c": chips}));
    if let Some(d) = info {
        if !d.description.is_empty() {
            s.text(&d.description, 14.0, "r", "dim");
        }
        stats(s, &[
            ("Скачиваний", short_num(d.downloads)),
            ("Подписчиков", short_num(d.followers)),
            ("Обновлён", date_only(&d.updated)),
            ("Клиент / сервер", format!("{} / {}", side_name(&d.client_side), side_name(&d.server_side))),
        ]);
    }
    let mut close = false;
    s.row(|s| {
        let mut en = row.enabled;
        if s.toggle("mi-on", &mut en) {
            set_enabled(app, &iid, &row.file_path, en);
        }
        s.text(if en { "Включён" } else { "Выключен" }, 13.5, "m", "dim");
        if row.has_update && s.btn("Обновить", "download", Look::Primary) {
            app.be.update_content(iid.clone(), vec![row.file_path.clone()], app.running.contains_key(&iid));
        }
        if let Some(pid) = &row.project_id
            && s.btn("Modrinth", "globe", Look::Secondary)
        {
            crate::sys::open(format!("https://modrinth.com/{}/{}", KIND_URL[kind], row.slug.as_ref().unwrap_or(pid)));
        }
        if s.btn("Показать файл", "folder", Look::Secondary) {
            app.be.reveal_content(iid.clone(), row.file_path.clone());
        }
        let armed = x.armed.as_deref() == Some(&row.file_path);
        if s.btn(if armed { "Точно удалить?" } else { "Удалить" }, "", Look::Danger) {
            if armed {
                app.be.remove_content(iid.clone(), row.file_path.clone());
                close = true;
            }
            x.armed = (!armed).then(|| row.file_path.clone());
        }
        if let Some(d) = info {
            site_links(s, &d.links);
        }
    });
    let labels: Vec<String> = if row.project_id.is_some() { vec!["Описание".into(), "Изменения".into(), "Файл".into()] } else { vec!["Файл".into()] };
    let mut tab = tab0.min(labels.len() - 1);
    s.tabs("mi-tabs", &labels, &mut tab);
    if let Some(v) = app.mod_info.as_mut() {
        v.tab = tab;
    }
    s.split();
    if row.project_id.is_none() || tab == 2 {
        s.kv("Файл", &row.file_name);
        s.kv("Размер", human_size(row.size));
        s.kv("Путь в сборке", &row.file_path);
        if let Some(p) = &row.published {
            s.kv("Версия вышла", date_only(p));
        }
        if let Some(d) = info {
            if !d.loaders.is_empty() {
                s.kv("Загрузчики", d.loaders.join(", "));
            }
            if let Some(last) = d.game_versions.last() {
                s.kv("Версии игры", format!("{} … {last}", d.game_versions.first().cloned().unwrap_or_default()));
            }
        }
        if !row.categories.is_empty() {
            s.kv("Категории", row.categories.join(", "));
        }
        if row.project_id.is_none() {
            s.faint("Этого файла нет на Modrinth — описание и обновления недоступны.");
        }
    } else {
        match &details {
            None => s.spin("Загружаю описание…"),
            Some(Err(e)) => s.err(format!("Не удалось загрузить: {e}")),
            Some(Ok(d)) => {
                let (src, none) = if tab == 0 { (&d.body, "Описания нет") } else { (&d.changelog, "Автор не написал, что изменилось в этой версии") };
                cached_md(app, s, format!("{}#{tab}", row.project_id.clone().unwrap_or_default()), src, none);
            }
        }
    }
    if close {
        app.mod_info = None;
    }
    Some((format!("mod/{file}/{tab}"), 820.0))
}

pub fn set_enabled(app: &mut App, iid: &str, file: &str, on: bool) {
    app.be.toggle_content(iid.to_string(), file.to_string(), on);
    if let Some(r) = app.content.get_mut(iid).and_then(|c| c.iter_mut().find(|r| r.file_path == file)) {
        r.enabled = on;
    }
}

fn cached_md(app: &mut App, s: &mut Sheet, key: String, src: &str, none: &str) {
    if src.trim().is_empty() {
        s.text(none, 14.0, "r", "faint");
        return;
    }
    let blocks = app.md_cache.entry(key).or_insert_with(|| crate::modinfo::parse_md(src));
    md(s, blocks);
}

fn project(app: &mut App, s: &mut Sheet, now: f64) -> Option<(String, f32)> {
    let v = app.project_view.as_ref()?;
    let (h, tab0) = (v.hit.clone(), v.tab);
    let details = app.mod_details.get(&h.project_id).cloned();
    let info = details.as_ref().and_then(|d| d.as_ref().ok());
    let cf = h.source == "cf";
    let site = if cf { "CurseForge" } else { "Modrinth" };
    let team = info.filter(|d| d.team.len() > 1).map(|d| d.team.join(", ")).unwrap_or_else(|| h.author.clone());
    let pic = h.icon_url.clone().filter(|u| !u.is_empty()).unwrap_or_else(|| format!("pix:{}", h.project_id));
    s.raw(json!({"k": "top", "p": pic, "t": h.title, "sub": format!("от {team} · {site}"), "c": []}));
    s.text(&h.description, 14.0, "r", "dim");
    let updated = h.date_modified.get(..10).unwrap_or("").split('-').rev().collect::<Vec<_>>().join(".");
    let mut st = vec![("Скачиваний", short_num(h.downloads)), (if cf { "Лайков" } else { "Подписчиков" }, short_num(h.follows)), ("Обновлён", updated)];
    if let Some(d) = info.filter(|d| !d.client_side.is_empty()) {
        st.push(("Клиент / сервер", format!("{} / {}", side_name(&d.client_side), side_name(&d.server_side))));
    }
    stats(s, &st);
    s.row(|s| {
        let pack = h.project_type == "modpack";
        if app.installing.contains(&h.project_id) {
            s.enabled(false, |s| {
                s.btn_h("Установка…", "download", Look::Secondary, 36.0);
            });
        } else if app.installed.contains(&h.project_id) && !pack {
            s.enabled(false, |s| {
                s.btn_h("Установлен", "check", Look::Secondary, 36.0);
            });
        } else if s.btn_h("Установить", "download", Look::Primary, 36.0) {
            app.install_hit(&h, now);
        }
        if s.btn_h(site, "globe", Look::Secondary, 36.0) {
            crate::sys::open(if cf { h.page_url.clone() } else { format!("https://modrinth.com/{}/{}", h.project_type, h.slug.as_ref().unwrap_or(&h.project_id)) });
        }
        if let Some(d) = info {
            site_links(s, &d.links);
        }
    });
    let mut labels = vec!["Описание".to_string()];
    if info.is_some_and(|d| !d.gallery.is_empty()) {
        labels.push("Галерея".into());
    }
    if !cf {
        labels.push("Версии".into());
    }
    let mut tab = tab0.min(labels.len() - 1);
    s.tabs("proj-tabs", &labels, &mut tab);
    if labels[tab] == "Версии" && tab != tab0 && !app.proj_versions.contains_key(&h.project_id) {
        app.be.load_versions_of(h.project_id.clone());
    }
    if let Some(v) = app.project_view.as_mut() {
        v.tab = tab;
    }
    s.split();
    match (labels[tab].as_str(), &details) {
        (_, None) => s.spin("Загружаю…"),
        (_, Some(Err(e))) => s.err(format!("Не удалось загрузить: {e}")),
        ("Галерея", Some(Ok(d))) => {
            for u in &d.gallery {
                s.raw(json!({"k": "img", "p": u}));
            }
        }
        ("Версии", _) => match app.proj_versions.get(&h.project_id) {
            None => s.spin("Загружаю версии…"),
            Some(list) => {
                for v in list.iter().take(150) {
                    let (color, name) = match v.kind.as_str() {
                        "beta" => ("yellow", "бета"),
                        "alpha" => ("red", "альфа"),
                        _ => ("green", "релиз"),
                    };
                    let gv = match (v.game_versions.first(), v.game_versions.last()) {
                        (Some(a), Some(b)) if a != b => format!("{a} … {b}"),
                        (Some(a), _) => a.clone(),
                        _ => String::new(),
                    };
                    s.card("raised", |s| {
                        s.row(|s| {
                            s.chip(name, color);
                            s.text(&v.name, 13.5, "s", "text");
                        });
                        s.faint(format!("{} · {} · {gv} · {} скач. · {}", v.number, v.loaders.join(", "), short_num(v.downloads), v.date.get(..10).unwrap_or("")));
                    });
                }
            }
        },
        (_, Some(Ok(d))) => cached_md(app, s, format!("{}#p", h.project_id), &d.body, "Описания нет"),
    }
    Some((format!("proj/{}/{tab}", h.project_id), 820.0))
}

fn horizon(app: &mut App, s: &mut Sheet, ui: &Ui) -> Option<(String, f32)> {
    let id = app.horizon_open.clone()?;
    let Some(inst) = app.inst(&id).cloned() else {
        app.horizon_open = None;
        return None;
    };
    s.title(&inst.name);
    s.dim(format!("Horizon — Minecraft на Rust · в игре {}", fmt_played(inst.played_secs)));
    s.cap("Версия Horizon");
    let mut tag = app.horizon_ver.get(&id).cloned().flatten().unwrap_or_else(|| crate::horizon::LATEST.into());
    let idle = app.horizon_busy.is_none();
    s.enabled(idle, |s| {
        if horizon_versions(app, s, "hz-ver", &mut tag) {
            app.be.horizon_set_version(id.clone(), tag.clone());
        }
    });
    if let Some(b) = &app.horizon_busy {
        s.spin(b.clone());
    }
    s.faint("Моды и паки Horizon ставятся в самом Horizon Launcher.");
    s.row(|s| {
        let on = app.is_running(&id);
        if s.btn_h(if on { "Остановить" } else { "Играть" }, if on { "stop" } else { "play" }, if on { Look::Danger } else { Look::Primary }, 36.0) {
            app.play(ui, &id);
        }
        if s.btn_h("Папка", "folder", Look::Secondary, 36.0)
            && let Some(h) = app.horizon_home.get(&id)
        {
            crate::sys::open(h);
        }
        if s.btn_h("Удалить", "", Look::Secondary, 36.0) {
            app.confirm_delete = Some(id.clone());
            app.horizon_open = None;
        }
        if s.btn_h("Закрыть", "", Look::Ghost, 36.0) {
            app.horizon_open = None;
        }
    });
    Some((format!("hz/{id}"), 464.0))
}

/// Описание из Markdown: абзацы — отрезки «текст, размер, вес, цвет, стиль».
pub fn md(s: &mut Sheet, blocks: &[Blk]) {
    for b in blocks {
        match b {
            Blk::Rule => s.line(),
            Blk::Code(t) => s.raw(json!({"k": "code", "t": t})),
            Blk::Image(u) => s.raw(json!({"k": "img", "p": u})),
            Blk::Text(job) => {
                let runs: Vec<Value> = job
                    .sections
                    .iter()
                    .map(|sec| {
                        let f = &sec.format;
                        let fam = &f.font_id.family;
                        let w = if *fam == bold(1.0).family {
                            "b"
                        } else if *fam == semibold(1.0).family {
                            "s"
                        } else if *fam == medium(1.0).family {
                            "m"
                        } else if *fam == mono(1.0).family {
                            "mono"
                        } else {
                            "r"
                        };
                        let c = if f.color == Color32::PLACEHOLDER { TEXT() } else { f.color };
                        json!([job.text.get(sec.byte_range.start.0..sec.byte_range.end.0).unwrap_or_default(), f.font_id.size, w, rgb(c)])
                    })
                    .collect();
                s.raw(json!({"k": "md", "r": runs}));
            }
        }
    }
}

// ───────────────────────── меню ─────────────────────────

/// Строки всплывающего меню. Возвращает новое меню, если пункт открывает подменю.
pub fn menu(app: &mut App, s: &mut Sheet, m: &Menu, ui: &Ui) -> Option<Menu> {
    let now = App::now(ui);
    match m {
        Menu::Inst(id) => {
            let i = app.inst(id).cloned()?;
            if s.item("Настройки сборки", false) {
                app.open_inst_settings(id);
            }
            if s.item("Экспортировать…", false) {
                return Some(Menu::Export(id.clone()));
            }
            if s.item("Открыть папку", false) {
                app.be.open_folder(id.clone());
            }
            s.line();
            if s.item("Переименовать", false) {
                app.rename = crate::app::RenameDialog { open: true, id: id.clone(), name: i.name.clone() };
            }
            if s.item("Сменить аватарку…", false) {
                app.be.pick(Pick::InstanceIcon(id.clone()));
            }
            if i.icon.is_some() && s.item("Убрать аватарку", false) {
                app.be.reset_icon(id.clone());
            }
            s.line();
            if s.item("Удалить сборку", true) {
                app.confirm_delete = Some(id.clone());
            }
        }
        Menu::Export(id) => {
            for f in [ExportFormat::Prism, ExportFormat::Modrinth, ExportFormat::CurseForge] {
                if s.item(f.title(), false) {
                    app.open_export(id, f);
                }
            }
        }
        Menu::Avatar(id) => {
            if s.item("Выбрать фото…", false) {
                app.be.pick(Pick::InstanceIcon(id.clone()));
            }
            if app.inst(id).is_some_and(|i| i.icon.is_some()) && s.item("Убрать фото", false) {
                app.be.reset_icon(id.clone());
            }
        }
        Menu::Side(id) => {
            let i = app.inst(id).cloned()?;
            s.cap(&i.name);
            s.line();
            let busy = i.installing || app.is_running(id) || app.is_launching(id, now);
            s.enabled(!busy, |s| {
                if s.item("Удалить сборку", true) {
                    app.confirm_delete = Some(id.clone());
                }
            });
        }
        Menu::Tile(id) => {
            let i = app.inst(id).cloned()?;
            let hz = crate::horizon::is_horizon(id);
            let on = app.is_running(id);
            let busy = i.installing || app.is_launching(id, now);
            s.enabled(on || !busy, |s| {
                if s.item(if on { "Остановить" } else { "Запустить" }, false) {
                    app.play(ui, id);
                }
            });
            for (t, k) in [("Изменить", 1u8), ("Папка", 3)] {
                if s.item(t, false) {
                    app.prism_action(ui, id, k);
                }
            }
            if !hz {
                if s.item("Изменить группу", false) {
                    app.prism_action(ui, id, 2);
                }
                if s.item("Экспортировать…", false) {
                    return Some(Menu::Export(id.clone()));
                }
                if s.item("Копировать", false) {
                    app.prism_action(ui, id, 5);
                }
                if s.item("Сменить иконку…", false) {
                    app.be.pick(Pick::InstanceIcon(id.clone()));
                }
            }
            s.line();
            s.enabled(!on && !busy, |s| {
                if s.item("Удалить", true) {
                    app.prism_action(ui, id, 6);
                }
            });
        }
        Menu::Mod(id, file) => {
            let row = app.content.get(id).and_then(|c| c.iter().find(|r| &r.file_path == file)).cloned()?;
            if s.item("Подробнее", false) {
                app.open_mod_info(id, &row);
            }
            if row.has_update && s.item("Обновить", false) {
                app.be.update_content(id.clone(), vec![file.clone()], app.running.contains_key(id));
            }
            if s.item("Показать файл", false) {
                app.be.reveal_content(id.clone(), file.clone());
            }
            if s.item("Удалить", true) {
                app.be.remove_content(id.clone(), file.clone());
            }
        }
        Menu::Skin(id, short) => {
            let k = app.skins.iter().find(|k| &k.id == id).cloned()?;
            if !short {
                let acc = app.default_account().cloned();
                let worn = acc.as_ref().and_then(|a| app.equipped_skin_of(a));
                if let Some(a) = acc
                    && worn.as_ref() != Some(id)
                    && s.item("Надеть", false)
                {
                    app.be.equip_skin(a, k.clone());
                }
                if s.item("Редактировать", false) {
                    app.open_skin_editor(Some(&k));
                }
                if s.item(if k.favorite { "Убрать из избранного" } else { "В избранное" }, false) {
                    app.be.update_skin(id.clone(), None, Some(!k.favorite), None);
                }
                s.line();
            }
            if s.item("Удалить скин", true) {
                app.be.remove_skin_confirmed(id.clone(), k.name.clone());
            }
        }
    }
    None
}

/// Окошко «Загрузки».
pub fn downloads(app: &mut App, s: &mut Sheet) {
    use crate::downloads::JobAction;
    use crate::sfupdate::SfState;
    use theseus::install::InstallJobStatus as St;
    let sf = crate::sfupdate::jobs();
    let jobs = app.jobs.clone();
    s.text("Загрузки", 15.0, "s", "text");
    if sf.is_empty() && jobs.is_empty() && app.installing.is_empty() {
        s.dim("Загрузок нет");
    }
    for j in &sf {
        s.line();
        s.text(format!("sfatm {} → {} · {}", j.from, j.to, j.name), 14.0, "s", "text");
        match &j.state {
            SfState::Downloading { done, total } => {
                s.dim("Обновление sfatm");
                if *total > 0 {
                    s.faint(format!("{:.1} / {:.1} МБ", *done as f64 / 1_048_576.0, *total as f64 / 1_048_576.0));
                    s.bar((*done as f32 / *total as f32).clamp(0.0, 1.0));
                } else {
                    s.spin("");
                }
            }
            SfState::Waiting => s.dim("Обновится сам после выхода из игры"),
            SfState::Done => s.dim("sfatm обновлён"),
            SfState::Failed(e) => {
                s.err("Не удалось обновить sfatm");
                s.err(e);
            }
        }
        s.row(|s| {
            if let SfState::Failed(e) = &j.state {
                if s.btn_h("Повторить", "refresh", Look::Secondary, 30.0) {
                    app.be.sfatm_sync(vec![j.inst.clone()], app.running.keys().cloned().collect(), true);
                }
                if s.btn_h("Скопировать ошибку", "copy", Look::Secondary, 30.0) {
                    s.copy = Some(e.clone());
                }
            }
            if matches!(j.state, SfState::Done | SfState::Failed(_)) && s.btn_h("Убрать", "", Look::Secondary, 30.0) {
                crate::sfupdate::dismiss(&j.inst);
            }
        });
    }
    for j in &jobs {
        let failed = matches!(j.status, St::Failed | St::Interrupted);
        s.line();
        s.text(&j.title, 14.0, "s", "text");
        s.text(j.status_label(), 13.0, "r", if failed { "red" } else { "dim" });
        if !j.status.is_finished() {
            if !j.progress_label.is_empty() {
                s.faint(&j.progress_label);
            }
            match j.progress {
                Some(p) => s.bar(p),
                None => s.spin(""),
            }
        }
        if let Some(e) = &j.error {
            s.err(e);
        }
        s.row(|s| {
            if failed && s.btn_h("Повторить", "refresh", Look::Secondary, 30.0) {
                app.be.job_action(j.id.clone(), JobAction::Retry);
            }
            if j.can_cancel && !j.canceling && s.btn_h("Отменить", "", Look::Secondary, 30.0) {
                app.be.job_action(j.id.clone(), JobAction::Cancel);
            }
            if j.status.is_finished() && s.btn_h("Убрать", "", Look::Secondary, 30.0) {
                app.be.job_action(j.id.clone(), JobAction::Dismiss);
            }
            if let Some(e) = &j.error
                && s.btn_h("Скопировать ошибку", "copy", Look::Secondary, 30.0)
            {
                s.copy = Some(e.clone());
            }
        });
    }
    let titles: Vec<String> = app.installing.iter().map(|id| app.hits.iter().find(|h| &h.project_id == id).map(|h| h.title.clone()).unwrap_or_else(|| id.clone())).collect();
    for t in titles {
        s.text(format!("Устанавливается: {t}"), 13.0, "r", "text");
    }
}
