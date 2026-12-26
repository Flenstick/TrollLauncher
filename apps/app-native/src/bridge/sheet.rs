//! Описание окошек и настроек для окна на Blood в том же стиле, что egui: одна функция и рисует,
//! и обрабатывает нажатия. Проход с событием меняет состояние, проход без события даёт строки.

use serde_json::{Value, json};
use std::collections::HashMap;

/// Что показать в поле ввода: последнее принятое значение и номер, растущий, когда текст поменял движок.
#[derive(Default)]
pub struct Fields(HashMap<String, (String, u64)>);

pub struct Sheet<'a> {
    ev: Option<(String, Value)>,
    out: Vec<Value>,
    seq: HashMap<String, u32>,
    fields: &'a mut Fields,
    live: bool,
    /// Куда сложены строки: шапка, прокручиваемая середина, низ
    parts: Vec<Vec<Value>>,
    /// Ссылки и тексты для буфера обмена, накопленные за проход
    pub copy: Option<String>,
    pub hit: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Primary,
    Secondary,
    Danger,
    Ghost,
}
impl Look {
    fn id(self) -> &'static str {
        match self {
            Look::Primary => "p",
            Look::Secondary => "s",
            Look::Danger => "d",
            Look::Ghost => "g",
        }
    }
}

impl<'a> Sheet<'a> {
    pub fn new(fields: &'a mut Fields, ev: Option<(String, Value)>) -> Self {
        Self { ev, out: vec![], seq: HashMap::new(), fields, live: true, parts: vec![], copy: None, hit: false }
    }

    /// Всё, что ниже, — прокручиваемая середина; второй вызов — нижняя часть.
    pub fn split(&mut self) {
        let part = std::mem::take(&mut self.out);
        self.parts.push(part);
    }

    pub fn rows(self) -> Vec<Value> {
        self.out
    }

    /// Шапка, середина, низ.
    pub fn parts(mut self) -> [Vec<Value>; 3] {
        self.split();
        let mut it = self.parts.into_iter();
        [it.next().unwrap_or_default(), it.next().unwrap_or_default(), it.next().unwrap_or_default()]
    }

    fn id(&mut self, kind: &str, name: &str) -> String {
        let base = format!("{kind}:{name}");
        let n = self.seq.entry(base.clone()).or_insert(0);
        *n += 1;
        if *n == 1 { base } else { format!("{base}#{n}") }
    }

    fn take(&mut self, id: &str) -> Option<Value> {
        if !self.live || self.ev.as_ref().is_none_or(|(i, _)| i != id) {
            return None;
        }
        self.hit = true;
        self.ev.take().map(|(_, v)| v)
    }

    // ── подписи

    pub fn text(&mut self, t: impl Into<String>, size: f32, weight: &str, color: &str) {
        self.out.push(json!({"k": "p", "t": t.into(), "s": size, "w": weight, "c": color}));
    }
    pub fn title(&mut self, t: impl Into<String>) {
        self.text(t, 20.0, "b", "text");
    }
    pub fn head(&mut self, t: impl Into<String>) {
        self.text(t, 16.0, "s", "text");
    }
    pub fn cap(&mut self, t: impl Into<String>) {
        self.text(t, 13.0, "s", "dim");
    }
    pub fn dim(&mut self, t: impl Into<String>) {
        self.text(t, 13.0, "r", "dim");
    }
    pub fn faint(&mut self, t: impl Into<String>) {
        self.text(t, 12.5, "r", "faint");
    }
    pub fn err(&mut self, t: impl Into<String>) {
        self.text(t, 13.0, "r", "red");
    }
    pub fn gap(&mut self, h: f32) {
        self.out.push(json!({"k": "gap", "h": h}));
    }
    pub fn line(&mut self) {
        self.out.push(json!({"k": "line"}));
    }
    pub fn raw(&mut self, v: Value) {
        self.out.push(v);
    }
    pub fn spin(&mut self, t: impl Into<String>) {
        self.out.push(json!({"k": "spin", "t": t.into()}));
    }
    pub fn bar(&mut self, v: f32) {
        self.out.push(json!({"k": "bar", "v": (v * 1000.0).round() / 1000.0}));
    }
    pub fn kv(&mut self, k: &str, v: impl Into<String>) {
        self.out.push(json!({"k": "kv", "t": k, "v": v.into()}));
    }
    pub fn chip(&mut self, t: impl Into<String>, color: &str) {
        self.out.push(json!({"k": "chip", "t": t.into(), "c": color}));
    }

    // ── группы

    fn nest(&mut self, f: impl FnOnce(&mut Self)) -> Vec<Value> {
        let keep = std::mem::take(&mut self.out);
        f(self);
        std::mem::replace(&mut self.out, keep)
    }
    /// Ряд с переносом.
    pub fn row(&mut self, f: impl FnOnce(&mut Self)) {
        let c = self.nest(f);
        self.out.push(json!({"k": "row", "c": c}));
    }
    /// Строка настройки: подпись слева, управление справа.
    pub fn set(&mut self, t: &str, d: &str, f: impl FnOnce(&mut Self)) {
        let c = self.nest(f);
        self.out.push(json!({"k": "set", "t": t, "d": d, "c": c}));
    }
    /// Карточка вокруг строк; `tint` — подложка: input, raised, panel, accent.
    pub fn card(&mut self, tint: &str, f: impl FnOnce(&mut Self)) {
        let c = self.nest(f);
        self.out.push(json!({"k": "box", "c": c, "bg": tint}));
    }
    pub fn enabled(&mut self, on: bool, f: impl FnOnce(&mut Self)) {
        let keep = self.live;
        self.live = keep && on;
        f(self);
        self.live = keep;
    }

    // ── управление

    pub fn btn(&mut self, t: &str, icon: &str, look: Look) -> bool {
        self.btn_h(t, icon, look, 34.0)
    }
    pub fn btn_h(&mut self, t: &str, icon: &str, look: Look, h: f32) -> bool {
        let id = self.id("btn", if t.is_empty() { icon } else { t });
        self.out.push(json!({"k": "btn", "id": id, "t": t, "i": icon, "s": look.id(), "h": h, "on": self.live}));
        self.take(&id).is_some()
    }
    /// Строка всплывающего меню.
    pub fn item(&mut self, t: &str, red: bool) -> bool {
        let id = self.id("mi", t);
        self.out.push(json!({"k": "mi", "id": id, "t": t, "red": red, "on": self.live}));
        self.take(&id).is_some()
    }
    pub fn link(&mut self, t: &str, color: &str) -> bool {
        let id = self.id("chip", t);
        self.out.push(json!({"k": "chip", "id": id, "t": t, "c": color}));
        self.take(&id).is_some()
    }
    pub fn toggle(&mut self, name: &str, v: &mut bool) -> bool {
        let id = self.id("tog", name);
        let hit = self.take(&id).is_some();
        if hit {
            *v = !*v;
        }
        self.out.push(json!({"k": "tog", "id": id, "v": *v, "on": self.live}));
        hit
    }
    /// Переключатель с подписью справа от него.
    pub fn switch(&mut self, t: &str, v: &mut bool) -> bool {
        let mut hit = false;
        self.row(|s| {
            hit = s.toggle(t, v);
            s.text(t, 13.5, "m", "text");
        });
        hit
    }
    pub fn check(&mut self, t: &str, right: &str, v: &mut bool) -> bool {
        let id = self.id("chk", t);
        let hit = self.take(&id).is_some();
        if hit {
            *v = !*v;
        }
        self.out.push(json!({"k": "chk", "id": id, "t": t, "r": right, "v": *v, "on": self.live}));
        hit
    }
    fn choice(&mut self, kind: &str, name: &str, n: &[String], v: &mut usize) -> (String, bool) {
        let id = self.id(kind, name);
        let mut hit = false;
        if let Some(i) = self.take(&id).and_then(|x| x.as_u64()) {
            let i = (i as usize).min(n.len().saturating_sub(1));
            hit = *v != i;
            *v = i;
        }
        (id, hit)
    }
    pub fn seg(&mut self, name: &str, n: &[&str], v: &mut usize) -> bool {
        let names: Vec<String> = n.iter().map(|x| x.to_string()).collect();
        let (id, hit) = self.choice("seg", name, &names, v);
        self.out.push(json!({"k": "seg", "id": id, "n": names, "v": *v}));
        hit
    }
    pub fn tabs(&mut self, name: &str, n: &[String], v: &mut usize) -> bool {
        let (id, hit) = self.choice("tabs", name, n, v);
        self.out.push(json!({"k": "tabs", "id": id, "n": n, "v": *v}));
        hit
    }
    /// Выпадающий список; `cur` — что показать, `v` — отмеченная строка (или больше длины, если ничего).
    pub fn combo(&mut self, name: &str, cur: &str, n: &[String], w: f32, v: &mut usize) -> bool {
        let (id, hit) = self.choice("combo", name, n, v);
        let shown = if hit { n.get(*v).map(String::as_str).unwrap_or(cur) } else { cur };
        self.out.push(json!({"k": "combo", "id": id, "t": shown, "n": n, "v": *v, "w": w, "on": self.live}));
        hit
    }
    /// Возвращает (изменилось, палец отпущен).
    pub fn slider(&mut self, name: &str, v: &mut f32, range: (f32, f32), step: f32, dec: usize, suffix: &str) -> (bool, bool) {
        let id = self.id("sl", name);
        let (mut hit, mut done) = (false, false);
        if let Some(x) = self.take(&id) {
            // во время движения приходит число, при отпускании — [число]
            let n = x.as_f64().or_else(|| x.get(0).and_then(Value::as_f64));
            done = x.is_array();
            if let Some(n) = n {
                let n = ((n as f32 / step).round() * step).clamp(range.0, range.1);
                hit = (n - *v).abs() > 1e-4;
                *v = n;
            }
        }
        self.out.push(json!({"k": "sl", "id": id, "v": *v, "a": range.0, "b": range.1, "st": step, "dec": dec, "suf": suffix}));
        (hit, done)
    }
    pub fn field(&mut self, name: &str, v: &mut String, hint: &str, w: f32) -> Field {
        self.field_as(name, v, hint, w, "")
    }
    /// `how`: "secret", "mono", "multi" через пробел. Ввод приходит строкой, Enter — `[строка]`.
    pub fn field_as(&mut self, name: &str, v: &mut String, hint: &str, w: f32, how: &str) -> Field {
        let id = self.id("fld", name);
        let mut f = Field::default();
        if let Some(x) = self.take(&id) {
            f.enter = x.is_array();
            let t = x.as_str().or_else(|| x.get(0).and_then(Value::as_str)).unwrap_or_default().to_string();
            f.changed = t != *v;
            *v = t;
            self.fields.0.entry(id.clone()).or_default().0 = v.clone();
        }
        let e = self.fields.0.entry(id.clone()).or_default();
        if e.0 != *v {
            e.0 = v.clone();
            e.1 += 1;
        }
        self.out.push(json!({"k": "fld", "id": id, "v": *v, "r": e.1, "hint": hint, "w": w, "how": how, "on": self.live}));
        f
    }
    /// Цветной квадратик-кнопка.
    pub fn swatch(&mut self, name: &str, color: u32, sel: bool) -> bool {
        let id = self.id("sw", name);
        self.out.push(json!({"k": "sw", "id": id, "v": color, "sel": sel}));
        self.take(&id).is_some()
    }
    /// Плитка-картинка, на которую можно нажать.
    pub fn pic(&mut self, name: &str, src: &str, w: f32, h: f32, r: f32) -> bool {
        let id = self.id("pic", name);
        self.out.push(json!({"k": "pic", "id": id, "p": src, "w": w, "h": h, "rad": r}));
        self.take(&id).is_some()
    }
    /// Карточка со своим нажатием и необязательным крестиком. Возвращает (нажата, крестик).
    #[allow(clippy::too_many_arguments)]
    pub fn person(&mut self, name: &str, pic: &str, sub: &str, tag: &str, tag_color: &str, sel: bool) -> (bool, bool) {
        let id = self.id("per", name);
        let x = self.id("perx", name);
        self.out.push(json!({"k": "per", "id": id, "x": x, "t": name, "p": pic, "sub": sub, "tag": tag, "tc": tag_color, "sel": sel}));
        (self.take(&id).is_some(), self.take(&x).is_some())
    }
}

#[derive(Default, Clone, Copy)]
pub struct Field {
    pub changed: bool,
    pub enter: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(f: &mut Fields, name: &mut String, on: &mut bool, ev: Option<(&str, Value)>) -> (bool, Vec<Value>) {
        let mut s = Sheet::new(f, ev.map(|(i, v)| (i.to_string(), v)));
        s.field("name", name, "", 100.0);
        s.toggle("on", on);
        let hit = s.btn("OK", "", Look::Primary);
        (hit, s.rows())
    }

    #[test]
    fn events_reach_their_control_only() {
        let (mut f, mut name, mut on) = (Fields::default(), String::new(), false);
        assert!(!draw(&mut f, &mut name, &mut on, Some(("tog:on", Value::Null))).0);
        assert!(on);
        assert!(draw(&mut f, &mut name, &mut on, Some(("btn:OK", Value::Null))).0);
        assert!(on);
    }

    #[test]
    fn typing_does_not_reset_the_field_but_engine_changes_do() {
        let (mut f, mut name, mut on) = (Fields::default(), String::new(), false);
        let r0 = draw(&mut f, &mut name, &mut on, None).1[0]["r"].clone();
        draw(&mut f, &mut name, &mut on, Some(("fld:name", json!("абв"))));
        assert_eq!(name, "абв");
        assert_eq!(draw(&mut f, &mut name, &mut on, None).1[0]["r"], r0);
        name.clear();
        assert_ne!(draw(&mut f, &mut name, &mut on, None).1[0]["r"], r0);
    }

    #[test]
    fn disabled_controls_ignore_events() {
        let mut f = Fields::default();
        let mut s = Sheet::new(&mut f, Some(("btn:X".into(), Value::Null)));
        let mut hit = false;
        s.enabled(false, |s| hit = s.btn("X", "", Look::Primary));
        assert!(!hit);
    }
}
