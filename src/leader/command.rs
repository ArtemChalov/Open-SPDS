use super::draw::dir;
use super::*;
use crate::{
    axis::editor::{button, choice, index},
    form::{self, Values},
};
use ocs_plugin_api::{
    dialog::{
        DialogActionResponse as Reply, DialogControl as C, DialogDef, DialogEvent, DialogResponse,
        DialogValue as V,
    },
    host::{CommandStep as Step, InteractiveCommand, PreviewWire},
};
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{LazyLock, Mutex},
};
const APPLY: &str = "SPDS_LEADER_APPLY";
type Pending = (Option<Leader>, Leader);
static PENDING: LazyLock<Mutex<HashMap<u64, Pending>>> = LazyLock::new(Default::default);
struct Draw {
    tab: u64,
    old: Option<Leader>,
    m: Leader,
    show: Cell<bool>,
    styles: Catalog,
    fonts: Vec<Font>,
    points: Vec<Pt>,
    finish_chain: bool,
    move_id: Option<u64>,
}
fn start(host: &mut dyn HostApi, k: Kind, old: Option<Leader>, mode: &str) -> Result<(), String> {
    let doc = host.document();
    let styles = k.catalog(doc)?;
    let m = match &old {
        Some(m) => m.clone(),
        None => {
            let mut item = Leader::fresh(doc, k, styles.current())?;
            item.paper = crate::frame::paper::active_factor(host);
            item
        }
    };
    if mode == "SPDS_POSITION_FLIP" {
        let mut next = m.clone();
        next.flip()?;
        return update(host, &[(m, next)]);
    }
    let move_id = (mode == "SPDS_POSITION_MOVE").then_some(101);
    let cmd = Draw {
        tab: host.tab_id(),
        old,
        m,
        show: Cell::new(move_id.is_none()),
        styles,
        fonts: Font::for_doc(doc),
        points: vec![],
        finish_chain: false,
        move_id,
    };
    host.start_interactive(Box::new(cmd));
    Ok(())
}
pub(crate) fn edit(host: &mut dyn HostApi, h: Handle) -> bool {
    let Some(m) = load(host, h) else { return false };
    if let Err(e) = start(host, m.kind, Some(m), "") {
        host.push_error(&e)
    }
    true
}
pub(crate) fn dispatch(host: &mut dyn HostApi, cmd: &str) -> bool {
    let cmd = cmd.to_ascii_uppercase();
    let cmd = cmd.as_str();
    let result = if cmd == APPLY {
        let Some((old, mut m)) = PENDING.lock().unwrap().remove(&host.tab_id()) else {
            return true;
        };
        host.begin_undo_group(m.kind.title());
        let result = if let Some(old) = old {
            update(host, &[(old, m)])
        } else {
            m.create(host)
        };
        host.end_undo_group();
        result
    } else if let Some(k) = KINDS.into_iter().find(|k| k.cmd() == cmd) {
        start(host, k, None, cmd)
    } else if matches!(
        cmd,
        "SPDS_LEADER_EDIT"
            | "SPDS_POSITION_EDIT"
            | "SPDS_POSITION_TOOLS"
            | "SPDS_POSITION_FLIP"
            | "SPDS_POSITION_ANGLE"
            | "SPDS_POSITION_MOVE"
    ) {
        let selected = host.selection();
        match selected.as_slice() {
            [h] if load(host, *h)
                .is_some_and(|m| cmd == "SPDS_LEADER_EDIT" || m.kind == Position) =>
            {
                let item = load(host, *h).unwrap();
                start(host, item.kind, Some(item), cmd)
            }
            _ => Err("Выберите одну подходящую выноску на разблокированном слое.".into()),
        }
    } else {
        return false;
    };
    if let Err(e) = result {
        host.push_error(&e)
    }
    true
}
impl Leader {
    pub(super) fn flip(&mut self) -> Result<(), String> {
        let a = self.pts[0];
        let b = *self.pts.last().ok_or(BAD)?;
        self.shift(101, [2. * a[0] - b[0], b[1], 0.])?;
        self.set(self.kind.side(), usize::from(!self.left()))?;
        if self.val("ta") != "2" {
            self.set("ta", usize::from(self.val("ta") == "0"))?
        }
        Ok(())
    }
}
fn num(key: &str, label: &str, n: f64) -> C {
    C::Number {
        id: key.into(),
        label: label.into(),
        default: n,
        min: None,
        max: None,
        step: None,
    }
}
pub(super) fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}
impl Draw {
    fn dialog(&self) -> DialogDef {
        let m = &self.m;
        let k = m.kind;
        let mut d = DialogDef::new(k.title())
            .width(if k == Multi { 580. } else { 462. })
            .submit_label("ОК")
            .cancel_label("Отмена");
        let mut add = |c| d.rows.push(ocs_plugin_api::dialog::DialogRow::single(c));
        let text = |key: &str, label: &str| C::Text {
            id: key.into(),
            label: label.into(),
            default: m.val(key).into(),
        };
        let style_index = self
            .styles
            .styles
            .iter()
            .position(|s| s == &m.style)
            .unwrap_or_default();
        add(choice(
            "source_style",
            "Стиль",
            self.styles.names(),
            style_index,
        ));
        if k == Multi {
            add(C::Table {
                id: "layers".into(),
                label: None,
                headers: vec!["Текст".into()],
                rows: m.rows().iter().map(|s| vec![s.to_string()]).collect(),
                allow_add: true,
                allow_delete: true,
            });
            add(C::Text {
                id: "line_text".into(),
                label: "Текст для вставки или замены".into(),
                default: String::new(),
            });
            add(C::row(vec![
                num("row", "Строка", 1.),
                button("replace_row", "Заменить"),
                button("insert", "Вставить"),
                button("up", "Выше"),
                button("down", "Ниже"),
            ]));
        } else if k.node() {
            add(C::row(vec![
                text("nn", "Номер узла"),
                text("sn", "Номер листа"),
            ]));
            add(text("na", "Адрес узла"))
        } else {
            add(text("t1", "Строка 1"));
            add(text("t2", "Строка 2"))
        }
        if k.arrow() {
            add(C::row(vec![
                choice("at", "Тип символа", strings(&ARROWS), m.n("at") as usize),
                num("as", "Размер стрелки, мм", m.n("as")),
            ]))
        }
        if k == Comb {
            add(choice(
                "ls",
                "Шаг угла наклона",
                strings(&STEPS),
                m.n("ls") as usize,
            ))
        }
        if k == Position {
            add(num("tr", "Поворот текста, °", m.n("tr")))
        }
        if k == Cut {
            add(choice(
                "ht",
                "Тип штриха",
                strings(&["Прерывистый", "Непрерывный"]),
                m.n("ht") as usize,
            ))
        }
        add(C::row(vec![
            choice(
                "ta",
                "Выравнивание текста",
                strings(&ALIGN),
                m.n("ta") as usize,
            ),
            Font::control(&self.fonts, &m.font.name),
        ]));
        if self.old.is_some() && k != Linear {
            add(choice(
                "side",
                "Положение полки",
                strings(&["Вправо", "Влево"]),
                usize::from(m.left()),
            ));
            if matches!(k, Position | Chain | Comb) {
                let mut list = strings(&["Оставить", "Добавить стрелку", "Переместить полку"]);
                let count = repeated(&m.raw, if k == Chain { "ap" } else { "av" }).count();
                list.extend((0..count).map(|i| format!("Удалить стрелку {}", i + 2)));
                add(choice("tools", "Изменить", list, 0))
            }
        }
        form::checked(d, "")
    }
    fn parse(&self, v: &Values) -> Result<Leader, String> {
        let mut m = self.m.clone();
        let k = m.kind;
        let style = self
            .styles
            .styles
            .get(index(v, "source_style")?)
            .ok_or(STALE)?;
        m.assign(style, &self.fonts)?;
        for key in k.text_keys() {
            let Some(V::Text(s)) = v.get(key) else {
                return Err(BAD.into());
            };
            m.set(key, s)?
        }
        if k == Multi {
            let Some(V::Table(rows)) = v.get("layers") else {
                return Err(BAD.into());
            };
            m.many(
                "tx",
                rows.iter()
                    .map(|r| r.first().cloned().unwrap_or_default())
                    .collect(),
            )?;
        }
        if m.rows().iter().all(|s| s.trim().is_empty()) || k.node() && m.val("nn").trim().is_empty()
        {
            return Err("Введите текст или номер узла.".into());
        }
        for key in ["at", "ta", "ls", "ht"] {
            if v.contains_key(key) {
                m.set(key, index(v, key)?)?
            }
        }
        if let Some(V::Number(n)) = v.get("as") {
            if !(0.01..=1000.).contains(n) {
                return Err("Размер стрелки от 0,01 до 1000 мм.".into());
            }
            m.set("as", n)?
        }
        if let Some(V::Number(n)) = v.get("tr") {
            m.set("tr", *n)?
        }
        let f = self.fonts.get(index(v, "font")?).ok_or(BAD)?.clone();
        if m.font != f {
            m.font = f.clone();
            m.small = f
        }
        if v.contains_key("side") {
            m.set(k.side(), index(v, "side")?)?
        }
        if self.old.is_some() {
            if let Ok(i @ 3..) = index(v, "tools") {
                let key = if k == Chain { "ap" } else { "av" };
                let mut list = repeated(&m.raw, key)
                    .map(str::to_string)
                    .collect::<Vec<_>>();
                if i - 3 >= list.len() {
                    return Err(BAD.into());
                }
                list.remove(i - 3);
                m.many(key, list)?;
            }
            if k == Comb
                && (m.val("ls") != self.m.val("ls")
                    || m.left() != self.m.left()
                    || m.vectors()? != self.m.vectors()?)
            {
                m.comb_at(m.pts[0], m.pts[1])?
            }
            m.check()?
        }
        Ok(m)
    }
    fn finish(&self, m: Leader) -> Step {
        PENDING
            .lock()
            .unwrap()
            .insert(self.tab, (self.old.clone(), m));
        Step::Dispatch(APPLY.into())
    }
    fn at(&self, p: Pt) -> Result<Leader, String> {
        let mut m = self.m.clone();
        let k = m.kind;
        if let Some(id) = self.move_id {
            m.shift(id, p)?;
            return Ok(m);
        }
        if !valid(p) {
            return Err(BAD.into());
        }
        let a = *self.points.first().ok_or(BAD)?;
        let b = self.points.get(1).copied().unwrap_or(p);
        let u = dir(a, b);
        let dist = norm(delta(a, b));
        if dist < 1e-8 {
            return Err(BAD.into());
        }
        m.pts = vec![a, b];
        if k != Linear {
            m.set(k.side(), usize::from(b[0] < a[0]))?
        }
        match k {
            Position | Multi => (),
            Linear => m.set("so", dot(delta(a, p), u) * 100. / dist)?,
            Node => {
                let v = delta(a, b);
                let mut rx = v[0].abs();
                let mut ry = v[1].abs();
                if rx.min(ry) < 1e-7 {
                    rx = dist;
                    ry = dist
                }
                m.set("rh", rx)?;
                m.set("rv", ry)?;
                m.set("to", usize::from(p[0] < a[0]))?;
                m.node_at(a, p)?
            }
            Cut => {
                let x = dot(delta(a, p), u);
                m.pts[1] = offset(a, u, 1.);
                m.set("hf", dist)?;
                m.set("ll", (x - dist) / m.factor())?;
                m.set("to", usize::from((x > dist / 2.) == (u[0] >= 0.)))?
            }
            Comb => {
                let mut vs = self
                    .points
                    .iter()
                    .skip(2)
                    .map(|q| delta(a, *q))
                    .collect::<Vec<_>>();
                if self.points.len() >= 2 && p != *self.points.last().unwrap() {
                    vs.push(delta(a, p))
                }
                m.save_vectors(vs)?
            }
            Chain => {
                let d = dot(delta(a, p), u);
                let mut aps: Vec<f64> = self
                    .points
                    .iter()
                    .skip(1)
                    .map(|q| dot(delta(a, *q), u))
                    .collect();
                if !self.finish_chain {
                    aps.push(d)
                }
                let reach = if self.finish_chain {
                    d
                } else {
                    aps.iter().copied().fold(0., f64::max) + 5. * m.factor()
                };
                m.pts[1] = offset(a, u, reach);
                m.many("ap", aps.iter().map(|v| v.to_string()).collect())?
            }
        }
        m.check()?;
        Ok(m)
    }
}
impl InteractiveCommand for Draw {
    fn modal_dialog(&self) -> Option<DialogDef> {
        self.show.replace(false).then(|| self.dialog())
    }
    fn on_dialog_action(&mut self, e: DialogEvent) -> Reply {
        let v = &e.current_values;
        let key = e.control_id.as_str();
        if matches!(key, "insert" | "up" | "down" | "replace_row") {
            let (Some(V::Table(r)), Some(V::Number(n))) = (v.get("layers"), v.get("row")) else {
                return Reply::None;
            };
            let mut r = r.clone();
            let i = (*n as usize)
                .saturating_sub(1)
                .min(r.len().saturating_sub(1));
            let Some(V::Text(text)) = v.get("line_text") else {
                return Reply::None;
            };
            let j = match key {
                "replace_row" if !r.is_empty() => {
                    r[i] = vec![text.clone()];
                    i
                }
                "insert" => {
                    r.insert(i, vec![text.clone()]);
                    i
                }
                "up" if i > 0 => {
                    r.swap(i - 1, i);
                    i - 1
                }
                "down" if i + 1 < r.len() => {
                    r.swap(i, i + 1);
                    i + 1
                }
                _ => i,
            };
            return Reply::UpdateValues(
                [
                    ("layers".into(), V::Table(r)),
                    ("row".into(), V::Number((j + 1) as f64)),
                ]
                .into(),
            );
        }
        if key == "source_style" {
            if let Ok(i) = index(v, key) {
                if let Some(s) = self.styles.styles.get(i) {
                    let mut m = self.m.clone();
                    if m.assign(s, &self.fonts).is_ok() {
                        let mut out = Values::new();
                        for (key, list) in [
                            ("ta", &ALIGN[..]),
                            ("at", &ARROWS[..]),
                            ("ls", &STEPS[..]),
                            ("ht", &["Прерывистый", "Непрерывный"][..]),
                        ] {
                            let i = m.n(key) as usize;
                            if v.contains_key(key) && i < list.len() {
                                out.insert(
                                    key.into(),
                                    V::Choice {
                                        index: i,
                                        text: list[i].into(),
                                    },
                                );
                            }
                        }
                        if m.kind.arrow() {
                            out.insert("as".into(), V::Number(m.n("as")));
                        }
                        if let Some(index) = self.fonts.iter().position(|f| *f == m.font) {
                            out.insert(
                                "font".into(),
                                V::Choice {
                                    index,
                                    text: m.font.name,
                                },
                            );
                        }
                        return Reply::UpdateValues(out);
                    }
                }
            }
        }
        form::validate(e, |v| self.parse(&v))
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> Step {
        let DialogResponse::Submitted(v) = r else {
            return Step::Cancel;
        };
        let Ok(m) = self.parse(&v) else {
            return Step::Cancel;
        };
        if self.old.is_some() {
            self.move_id = match index(&v, "tools") {
                Ok(1) => Some(104),
                Ok(2) => Some(101),
                _ => return self.finish(m),
            }
        }
        self.m = m;
        Step::NeedPoint
    }
    fn prompt(&self) -> String {
        match (self.move_id, self.m.kind, self.points.len()) {
            (Some(104), _, _) => "Укажите местоположение дополнительной стрелки",
            (Some(_), _, _) => "Укажите положение текста",
            (_, Linear, 0) => "Укажите первую точку",
            (_, Linear, 1) => "Укажите вторую точку",
            (_, Node, 0) => "Укажите центр узла",
            (_, Node, 1) => "Укажите размер и форму выноски",
            (_, Cut, 0) => "Укажите положение первого штриха",
            (_, Cut, 1) => "Укажите положение второго штриха",
            (_, Comb, 0) => "Укажите местоположение первой стрелки выноски",
            (_, Comb, 1) => "Укажите угол наклона и местоположение полки текста",
            (_, Comb, _) => {
                "Укажите местоположение дополнительной стрелки или Enter для завершения"
            }
            (_, _, 0) => "Укажите точку вставки",
            (_, Chain, _) if !self.finish_chain => {
                "Укажите следующую точку вставки или Enter для перехода к полке"
            }
            _ => "Укажите положение текста",
        }
        .into()
    }
    fn drafting_base(&self) -> Option<Pt> {
        self.points
            .last()
            .copied()
            .or_else(|| self.m.pts.first().copied())
    }
    fn on_cursor_move(&mut self, p: Pt) -> Vec<PreviewWire> {
        if self.points.len() == 1 && matches!(self.m.kind, Linear | Node | Cut) {
            return vec![PreviewWire::line(self.points[0], p, None)];
        }
        self.at(p).map(|m| m.wires()).unwrap_or_default()
    }
    fn on_point(&mut self, p: Pt) -> Step {
        if !valid(p) {
            return Step::NeedPoint;
        }
        let k = self.m.kind;
        let n = self.points.len();
        if self.move_id.is_none()
            && (n == 0
                || n == 1 && matches!(k, Node | Cut | Linear)
                || k == Chain && !self.finish_chain
                || k == Comb)
        {
            if n > 0 && (self.points.contains(&p) || n >= 125) {
                return Step::NeedPoint;
            }
            if (k == Comb || k == Chain) && n > 0 && self.at(p).is_err() {
                return Step::NeedPoint;
            }
            self.points.push(p);
            return Step::NeedPoint;
        }
        self.at(p)
            .map(|m| self.finish(m))
            .unwrap_or(Step::NeedPoint)
    }
    fn on_enter(&mut self) -> Step {
        match self.m.kind {
            Chain if !self.points.is_empty() && !self.finish_chain => {
                self.finish_chain = true;
                Step::NeedPoint
            }
            Comb if self.points.len() >= 2 => self
                .at(*self.points.last().unwrap())
                .map(|m| self.finish(m))
                .unwrap_or(Step::NeedPoint),
            _ => Step::Cancel,
        }
    }
    fn on_undo_step(&mut self) -> Option<Step> {
        if self.finish_chain {
            self.finish_chain = false
        } else {
            self.points.pop()?;
        }
        Some(Step::NeedPoint)
    }
}
