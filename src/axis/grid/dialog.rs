use super::*;
use crate::form::{self, Values};
use ocs_plugin_api::{
    dialog::{
        DialogActionResponse as Reply, DialogControl as C, DialogDef, DialogEvent, DialogResponse,
        DialogValue as V, SketchItem as S, TableColumnKind,
    },
    host::{CommandStep, InteractiveCommand},
};
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{LazyLock, Mutex},
};
const APPLY: &str = "SPDS_GRID_APPLY";
const OPTIONS: [[&str; 3]; 2] = [
    ["index", "chain", "total"],
    ["letter_index", "letter_chain", "letter_total"],
];
const REMOVE: [&str; 2] = ["remove_number", "remove_letter"];
const TABLES: [&str; 2] = ["numbers", "letters"];
static PENDING: LazyLock<Mutex<HashMap<u64, (Option<Grid>, Grid)>>> =
    LazyLock::new(Default::default);
struct Editor {
    tab: u64,
    shown: Cell<bool>,
    before: Option<Grid>,
    draft: Grid,
}
fn start(host: &mut dyn HostApi, g: Grid) {
    host.start_interactive(Box::new(Editor {
        tab: host.tab_id(),
        shown: Cell::new(false),
        before: (g.handle != Handle::NULL).then(|| g.clone()),
        draft: g,
    }));
}
pub(crate) fn edit(host: &mut dyn HostApi, h: Handle) -> bool {
    if let Some(g) = load(host, h) {
        start(host, g);
        true
    } else {
        false
    }
}
pub(crate) fn dispatch(host: &mut dyn HostApi, cmd: &str) -> bool {
    let polar = cmd.eq_ignore_ascii_case("SPDS_POLAR_GRID");
    if polar || cmd.eq_ignore_ascii_case("SPDS_GRID") {
        match initial(host, polar) {
            Ok(g) => start(host, g),
            Err(e) => host.push_error(&e),
        }
        return true;
    }
    if !cmd.eq_ignore_ascii_case(APPLY) {
        return false;
    }
    let item = PENDING.lock().unwrap().remove(&host.tab_id());
    if let Some((old, g)) = item {
        host.begin_undo_group(title(g.polar));
        let result = g.write(host, old.as_ref());
        host.end_undo_group();
        if let Err(e) = result {
            host.push_error(&e);
        }
    }
    true
}
fn number_control(id: &str, label: &str, default: f64) -> C {
    C::Number {
        id: id.into(),
        label: label.into(),
        default,
        min: None,
        max: None,
        step: None,
    }
}
fn toggle(id: &str, label: &str, default: bool) -> C {
    C::Checkbox {
        id: id.into(),
        label: label.into(),
        default,
    }
}
fn button(id: &str, label: &str) -> C {
    C::Button {
        id: id.into(),
        label: label.into(),
        action: None,
        align_h: None,
        width: None,
    }
}
fn checked(v: &Values, k: &str) -> bool {
    matches!(v.get(k), Some(V::Bool(true)))
}
fn numeric(v: &Values, k: &str) -> Result<f64, String> {
    if let Some(V::Number(n)) = v.get(k) {
        Ok(*n)
    } else {
        Err(INVALID_GRID.into())
    }
}
fn parse(s: &str) -> Result<f64, String> {
    s.trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "Введите числовые отступы и шаги.".into())
}
impl Grid {
    fn table(&self, i: usize) -> Vec<Vec<String>> {
        self.rows[i]
            .iter()
            .enumerate()
            .map(|(j, r)| {
                vec![
                    r.name(),
                    r.prefix.clone(),
                    r.axis.name.clone(),
                    r.suffix.clone(),
                    r.offset.to_string(),
                    self.step(i, j).to_string(),
                ]
            })
            .collect()
    }
    fn options(&self, i: usize) -> Vec<String> {
        self.rows[i].iter().map(Row::name).collect()
    }
    fn page(&self, i: usize) -> C {
        let angular = self.polar && i == 0;
        let labels = [
            "Полное имя",
            "Префикс",
            "Имя",
            "Индекс",
            if angular {
                "Угол, °"
            } else {
                "Отступ"
            },
            if angular {
                "Шаг угла, °"
            } else {
                "Шаг"
            },
        ];
        let table = C::TypedTable {
            id: TABLES[i].into(),
            label: None,
            headers: labels.into_iter().map(String::from).collect(),
            rows: self.table(i),
            allow_add: false,
            allow_delete: false,
            columns: vec![TableColumnKind::ReadOnly],
        };
        let [index, chain, total] = OPTIONS[i];
        C::column(vec![
            table,
            C::Choice {
                id: REMOVE[i].into(),
                label: "Ось для удаления".into(),
                options: self.options(i),
                default_index: self.rows[i].len() - 1,
            },
            C::row(vec![
                toggle(
                    index,
                    "Добавить индекс «c»",
                    self.rows[i].iter().all(|r| r.suffix == "c"),
                ),
                toggle(chain, "Размерная цепь", self.dims[i].chain),
                toggle(total, "Общий размер", self.dims[i].total),
            ]),
        ])
    }
    fn sketch(&self) -> Vec<S> {
        let mut list = vec![];
        let span = if self.polar {
            2. * self.last(1)
        } else {
            self.last(0).max(self.last(1))
        };
        let k = 88. / span;
        let project = |p: Pt| {
            let v = rotate(delta(self.origin, p), -self.rotation);
            let x = if self.polar { 105. } else { 44. };
            let y = if self.polar { 58. } else { 102. };
            [(x + v[0] * k) as f32, (y - v[1] * k) as f32]
        };
        for i in 0..2 {
            for (j, r) in self.rows[i].iter().enumerate() {
                let m = self.member(i, j);
                let mut points = vec![project(m.points[0]), project(m.points[1])];
                if m.bulge != 0. {
                    points = (0..=48)
                        .map(|t| {
                            project(offset(
                                self.origin,
                                self.ray(self.last(0) * t as f64 / 48.),
                                r.offset,
                            ))
                        })
                        .collect();
                }
                let (_, dir) = self.base(i, j);
                let center = project(offset(m.points[1], dir, 13. / k));
                points.push(center);
                list.push(S::Polyline {
                    points,
                    closed: false,
                    color: None,
                });
                list.push(S::Arc {
                    center,
                    radius: 6.,
                    start: 0.,
                    end: 360.,
                    color: Some([45, 139, 220]),
                });
                list.push(S::Text {
                    at: [center[0] - 3., center[1] - 5.],
                    size: 9.,
                    text: r.name(),
                    color: None,
                });
            }
        }
        list
    }
    fn parse_form(&self, v: &Values) -> Result<Self, String> {
        let mut g = self.clone();
        if !checked(v, "screen") {
            g.origin = [numeric(v, "x")?, numeric(v, "y")?, 0.];
        }
        g.rotation = numeric(v, "rotation")?.to_radians();
        for (i, key) in TABLES.iter().enumerate() {
            let Some(V::Table(rows)) = v.get(*key) else {
                return Err(INVALID_GRID.into());
            };
            if rows.len() != self.rows[i].len() {
                return Err(INVALID_GRID.into());
            }
            let mut last = 0.;
            for (j, cells) in rows.iter().enumerate() {
                let [_, prefix, name, suffix, ofs, step] = cells.as_slice() else {
                    return Err(INVALID_GRID.into());
                };
                let row = &mut g.rows[i][j];
                row.axis.name = name.trim().into();
                row.prefix = prefix.trim().into();
                row.suffix = suffix.trim().into();
                let ofs = parse(ofs)?;
                let step = parse(step)?;
                if j == 0 {
                    if step != 0. {
                        return Err("У первой оси шаг равен нулю.".into());
                    }
                    row.offset = ofs;
                } else if ofs != row.offset {
                    if step != self.step(i, j) && (ofs - last - step).abs() > 1e-7 {
                        return Err("Отступ и шаг одной оси противоречат друг другу.".into());
                    }
                    row.offset = ofs;
                } else {
                    row.offset = last + step;
                }
                last = row.offset;
            }
            let d = &mut g.dims[i];
            d.chain = checked(v, OPTIONS[i][1]);
            d.total = checked(v, OPTIONS[i][2]);
        }
        g.check_budget()?;
        g.spacing((self.handle != Handle::NULL).then_some(self))?;
        Ok(g)
    }
    fn add(&mut self, i: usize) {
        let n = self.rows[i].len();
        let mut r = self.rows[i].last().unwrap().clone();
        r.offset += self.step(i, n - 1);
        let first = &self.rows[i][0].axis.name;
        let next = crate::tools::axes::serial(first, n);
        r.axis.name = if self.rows[i].iter().all(|r| r.axis.name != next) {
            next
        } else {
            crate::tools::axes::serial(&r.axis.name, 1)
        };
        r.raw.clear();
        self.rows[i].push(r);
    }
}
impl Editor {
    fn finish(&self) -> CommandStep {
        PENDING
            .lock()
            .unwrap()
            .insert(self.tab, (self.before.clone(), self.draft.clone()));
        CommandStep::Dispatch(APPLY.into())
    }
    fn action(&mut self, e: &DialogEvent) -> Result<Values, String> {
        let v = &e.current_values;
        let i = usize::from(matches!(v.get("group"), Some(V::Choice { index: 1, .. })));
        let mut g = self.draft.parse_form(v)?;
        match e.control_id.as_str() {
            "add" => g.add(i),
            "delete" => {
                let Some(V::Choice { index, .. }) = v.get(REMOVE[i]) else {
                    return Err(INVALID_GRID.into());
                };
                if *index >= g.rows[i].len() {
                    return Err(INVALID_GRID.into());
                }
                g.rows[i].remove(*index);
                if *index == 0 && (!g.polar || i == 0) {
                    let shift = g.rows[i][0].offset;
                    for row in &mut g.rows[i] {
                        row.offset -= shift;
                    }
                }
            }
            "index" | "letter_index" => {
                let idx = usize::from(e.control_id == "letter_index");
                for row in &mut g.rows[idx] {
                    if checked(v, &e.control_id) {
                        if row.suffix.is_empty() {
                            row.suffix = "c".into();
                        }
                    } else if row.suffix == "c" {
                        row.suffix.clear();
                    }
                }
            }
            _ => {}
        }
        g.check_budget()?;
        g.spacing(self.before.as_ref())?;
        let mut out = Values::new();
        for (i, key) in TABLES.iter().enumerate() {
            let table = V::Table(g.table(i));
            if v.get(*key) != Some(&table) {
                out.insert((*key).into(), table);
                out.insert(
                    REMOVE[i].into(),
                    V::ChoiceOptions {
                        options: g.options(i),
                        selected_index: g.rows[i].len() - 1,
                    },
                );
            }
        }
        out.insert("preview".into(), V::Sketch(g.sketch()));
        out.insert(form::HINT.into(), V::Text(String::new()));
        self.draft = g;
        Ok(out)
    }
}
impl InteractiveCommand for Editor {
    fn prompt(&self) -> String {
        if self.draft.polar {
            "Укажите центр массива"
        } else {
            "Укажите пересечение первых осей"
        }
        .into()
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.shown.replace(true) {
            return None;
        }
        let g = &self.draft;
        let screen = self.before.is_none();
        let mut form = DialogDef::new(title(g.polar))
            .width(720.)
            .submit_label("ОК")
            .cancel_label("Отмена")
            .with_control(C::Tabs {
                id: "group".into(),
                labels: vec!["Цифровые оси".into(), "Буквенные оси".into()],
                pages: vec![g.page(0), g.page(1)],
                default_index: 0,
            })
            .with_control(C::row(vec![
                button("add", "Добавить"),
                button("delete", "Удалить"),
                button("recalc", "Пересчитать"),
            ]))
            .with_control(C::row(vec![
                C::Sketch {
                    id: "preview".into(),
                    width: 182.,
                    height: 126.,
                    items: g.sketch(),
                },
                C::column(vec![
                    toggle("screen", "Указать на экране", screen),
                    number_control("x", "X", g.origin[0]),
                    number_control("y", "Y", g.origin[1]),
                    number_control("rotation", "Поворот, °", g.rotation.to_degrees()),
                ]),
            ]));
        if screen {
            form = form.disabled("x").disabled("y");
        }
        Some(form::checked(form, ""))
    }
    fn on_dialog_action(&mut self, e: DialogEvent) -> Reply {
        if e.action == "submit" {
            return form::validate(e, |v| self.draft.parse_form(&v));
        }
        if e.control_id == "screen" {
            let on = V::Enabled(!checked(&e.current_values, "screen"));
            return Reply::UpdateValues(Values::from([("x".into(), on.clone()), ("y".into(), on)]));
        }
        if !matches!(
            e.control_id.as_str(),
            "add" | "delete" | "recalc" | "index" | "letter_index" | "numbers" | "letters"
        ) {
            return Reply::None;
        }
        Reply::UpdateValues(
            self.action(&e)
                .unwrap_or_else(|msg| Values::from([(form::HINT.into(), V::Text(msg))])),
        )
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> CommandStep {
        let DialogResponse::Submitted(v) = r else {
            return CommandStep::Cancel;
        };
        let Ok(g) = self.draft.parse_form(&v) else {
            return CommandStep::Cancel;
        };
        self.draft = g;
        if checked(&v, "screen") {
            CommandStep::NeedPoint
        } else {
            self.finish()
        }
    }
    fn on_cursor_move(&mut self, p: Pt) -> Vec<PreviewWire> {
        if !valid(p) {
            return vec![];
        }
        self.draft.origin = p;
        self.draft.wires()
    }
    fn on_point(&mut self, p: Pt) -> CommandStep {
        if !valid(p) {
            return CommandStep::NeedPoint;
        }
        self.draft.origin = p;
        self.finish()
    }
}
