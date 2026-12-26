//! Редактор скина: правая колонка и шапка строками, точки кисти приходят из окна.

use super::settings::Picker;
use super::sheet::{Look, Sheet};
use crate::app::App;
use crate::backend::Pick;
use crate::skin3d::{self, Pose};
use crate::skinedit::{PALETTE, PARTS, Px, SkinEditor, Tool, to_64};
use crate::theme::*;
use eframe::egui::{Rect, pos2, vec2};
use serde_json::{Value, json};

const TOOLS: [Tool; 4] = [Tool::Pencil, Tool::Eraser, Tool::Picker, Tool::Fill];

/// Шапка (первая часть) и правая колонка (вторая). Возвращает `true`, если редактор закрыли.
pub fn sheet(app: &mut App, s: &mut Sheet, ed: &mut SkinEditor, pick: &mut Picker) -> bool {
    let mut close = false;
    let mut save = None;
    s.row(|s| {
        s.text("Редактор скина", 20.0, "b", "text");
        s.field("ed-name", &mut ed.name, "Название", 220.0);
        if ed.src.is_some() {
            if s.btn("Сохранить копией", "plus", Look::Secondary) {
                save = Some(false);
            }
            if s.btn("Сохранить", "check", Look::Primary) {
                save = Some(true);
            }
        } else if s.btn("Сохранить", "plus", Look::Primary) {
            save = Some(false);
        }
        if s.btn("", "close", Look::Ghost) {
            close = true;
        }
    });
    s.split();

    s.cap("Инструмент");
    let mut t = TOOLS.iter().position(|x| *x == ed.tool).unwrap_or(0);
    if s.seg("ed-tool", &["Кисть", "Ластик", "Пипетка", "Заливка"], &mut t) {
        ed.tool = TOOLS[t];
    }
    s.cap("Слой");
    s.seg("ed-layer", &["Основной", "Второй (одежда)"], &mut ed.layer);
    if ed.layer == 0 {
        s.check("Показывать второй слой", "", &mut ed.show_overlay);
    }
    s.cap("Цвет");
    let c = rgb(ed.color);
    s.row(|s| {
        pick.show(s, "ed-color", c);
        s.text(format!("#{c:06x}"), 12.5, "mono", "dim");
    });
    if let Some(n) = pick.body(s, "ed-color", c) {
        ed.color = hex(n);
    }
    s.row(|s| {
        for v in PALETTE {
            if s.swatch(&format!("p{v}"), v, v == rgb(ed.color)) {
                ed.color = hex(v);
                if matches!(ed.tool, Tool::Eraser | Tool::Picker) {
                    ed.tool = Tool::Pencil;
                }
            }
        }
    });
    if !ed.recent.is_empty() {
        s.faint("Недавние");
        s.row(|s| {
            for (i, c) in ed.recent.clone().into_iter().enumerate() {
                if s.swatch(&format!("r{i}"), rgb(c), c == ed.color) {
                    ed.color = c;
                }
            }
        });
    }
    s.row(|s| {
        let (u, r) = (!ed.undo.is_empty(), !ed.redo.is_empty());
        s.enabled(u, |s| {
            if s.btn_h("Отменить", "", Look::Secondary, 30.0) {
                ed.swap_history(true);
            }
        });
        s.enabled(r, |s| {
            if s.btn_h("Повторить", "", Look::Secondary, 30.0) {
                ed.swap_history(false);
            }
        });
    });
    s.row(|s| {
        s.dim("Модель");
        let mut v = usize::from(ed.slim);
        if s.seg("ed-model", &["Classic", "Slim"], &mut v) {
            ed.slim = v == 1;
            ed.changed = true;
        }
    });
    s.line();
    outfit(app, s, ed);

    if let Some(replace) = save {
        let png = ed.png();
        let name = if ed.name.trim().is_empty() { "Скин".to_string() } else { ed.name.trim().to_string() };
        app.be.save_edited_skin(if replace { ed.src.clone() } else { None }, png, name, ed.slim, ed.favorite);
        close = true;
    }
    close
}

fn outfit(app: &mut App, s: &mut Sheet, ed: &mut SkinEditor) {
    s.text("Одежда с другого скина", 14.0, "s", "text");
    s.faint("Возьмите части у другого скина: например тело, руки и ноги (одежду), а голову оставьте свою.");
    if let Some(name) = ed.donor.as_ref().map(|d| d.name.clone()) {
        let mut off = false;
        s.row(|s| {
            s.text(format!("Донор: {name}"), 13.0, "m", "text");
            off = s.btn_h("Убрать", "", Look::Ghost, 27.0);
        });
        if off {
            ed.donor = None;
            ed.recompose();
        }
        let mut changed = false;
        s.row(|s| {
            for (k, (name, _, _)) in PARTS.iter().enumerate() {
                changed |= s.check(name, "", &mut ed.take[k]);
            }
        });
        changed |= s.check("Только второй слой (поверх своего)", "", &mut ed.outer_only);
        if changed {
            ed.changed = true;
            ed.recompose();
        }
    } else {
        s.dim("Донор не выбран");
    }
    s.faint("Из библиотеки");
    let mut donor = None;
    s.row(|s| {
        for k in app.skins.iter().filter(|k| Some(&k.id) != ed.src.as_ref()) {
            if s.pic(&k.id, &format!("face:{}", k.id), 36.0, 36.0, 6.0) {
                donor = k.rgba.as_ref().and_then(|(w, h, d)| to_64(*w, *h, d)).map(|px| (k.name.clone(), px));
            }
        }
    });
    if let Some((name, px)) = donor {
        ed.set_donor(name, px);
    }
    if s.btn_h("Файл…", "folder", Look::Secondary, 30.0) {
        app.be.pick(Pick::DonorSkin);
    }
    s.seg("ed-nick-src", &["Minecraft", "Ely.by"], &mut ed.nick_src);
    s.row(|s| {
        let enter = s.field("ed-nick", &mut ed.nick, "Ник игрока", 150.0).enter;
        if (s.btn(if ed.busy { "…" } else { "Взять" }, "", Look::Secondary) || enter) && !ed.nick.trim().is_empty() && !ed.busy {
            ed.busy = true;
            app.be.fetch_donor(ed.nick.trim().to_string(), ed.nick_src == 1);
        }
    });
}

/// Мазок или горячая клавиша из окна.
pub fn stroke(ed: &mut SkinEditor, v: &Value) {
    let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let hit = match v.get("m").and_then(Value::as_str).unwrap_or_default() {
        "undo" => return ed.swap_history(true),
        "redo" => return ed.swap_history(false),
        "up" => return ed.end_stroke(),
        "2d" => {
            let (x, y) = (n("x"), n("y"));
            (x >= 0.0 && y >= 0.0 && x < 64.0 && y < 64.0).then_some((x as usize, y as usize))
        }
        "3d" => {
            // рамка модели та же, что рисует окно: по центру поля, с отступом 20 и приближением
            let field = Rect::from_min_size(pos2(0.0, 0.0), vec2(n("w"), n("h")));
            let fig = Rect::from_center_size(field.center(), field.shrink(20.0).size() * n("zoom"));
            let pose = Pose { yaw: n("yaw"), pitch: n("pitch"), walk: 0.0, idle: 0.0 };
            let outer = ed.layer == 1;
            let quads = skin3d::quads(fig, 64.0, ed.slim, pose, true, outer || ed.show_overlay);
            skin3d::pick(&quads, pos2(n("x"), n("y")), 64.0, |q, _, _| q.overlay == outer)
        }
        _ => None,
    };
    if let Some((x, y)) = hit {
        ed.begin_stroke();
        ed.apply_tool(x, y);
    }
}

pub fn state(ed: &SkinEditor) -> Value {
    json!({"slim": ed.slim, "layer": ed.layer, "over": ed.layer == 1 || ed.show_overlay, "color": rgb(ed.color), "dirty": ed.changed})
}

/// Изменившиеся пиксели `[номер, 0xRRGGBBAA, …]`; `None` — проще отдать всю картинку.
pub fn diff(old: &[Px], new: &[Px]) -> Option<Vec<u32>> {
    let mut out = vec![];
    for (i, (a, b)) in old.iter().zip(new).enumerate() {
        if a != b {
            if out.len() > 1200 {
                return None;
            }
            out.push(i as u32);
            out.push(u32::from_be_bytes(*b));
        }
    }
    (old.len() == new.len()).then_some(out)
}

