//! Свойства выбранных отметок для штатной палитры API 88.
use super::{
    plan,
    series::{self, Format},
    *,
};
use crate::tools::metrics::Font;
use ocs_plugin_api::host::{
    EditablePropertyRow as Row, EditablePropertySection as Section, HostNotification as N,
    PropertyEditor as Editor, PropertyValue as Value,
};

const MAIN: &str = "levels";
const LABEL: &str = "Свойства отметок уровня";
const STALE: &str = "Выделение или отметки изменились. Повторите правку.";

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Values {
    pub handle: Handle,
    pub plan: bool,
    pub net: Option<series::net::Net>,
    pub scale: f64,
    pub(super) format: Format,
    pub value: String,
}

pub(crate) fn row(
    id: &str,
    label: &str,
    editor: Editor,
    values: impl Iterator<Item = Value>,
) -> Row {
    let value = values
        .reduce(|a, b| if a == b { a } else { Value::Mixed })
        .unwrap_or(Value::Mixed);
    Row {
        id: id.into(),
        label: label.into(),
        editor,
        display: String::new(),
        value,
    }
}

pub(crate) fn plan_section(marks: &[plan::net::Plan], fonts: &[Font]) -> Section {
    use plan::net::Border;
    let choice = || Editor::Choice(vec!["Да".into(), "Нет".into()]);
    let yes = |v: bool| Value::Text(if v { "Да" } else { "Нет" }.into());
    let rows = vec![
        row(
            "height",
            "Высота текста",
            Editor::Number {
                min: Some(0.01),
                max: Some(1000.),
            },
            marks.iter().map(|m| Value::Number(m.format.height)),
        ),
        row(
            "annotative",
            "Аннотативный",
            choice(),
            marks.iter().map(|m| yes(m.annotative)),
        ),
        row(
            "source_style",
            "Стиль",
            Editor::ReadOnly,
            marks.iter().map(|m| Value::Text(m.style.clone())),
        ),
        row(
            "style",
            "Стиль текста",
            Editor::Choice(fonts.iter().map(|f| f.name.clone()).collect()),
            marks
                .iter()
                .map(|m| Value::Text(m.format.font.name.clone())),
        ),
        row(
            "digits",
            "Точность",
            Editor::Choice((1..=4).map(|d| d.to_string()).collect()),
            marks
                .iter()
                .map(|m| Value::Text(m.format.digits.to_string())),
        ),
        row(
            "value",
            "Значение",
            Editor::Number {
                min: None,
                max: None,
            },
            marks.iter().map(|m| Value::Number(m.value)),
        ),
        row(
            "plus",
            "Показывать плюс",
            choice(),
            marks.iter().map(|m| yes(m.plus)),
        ),
        row(
            "mask",
            "Маскировка",
            choice(),
            marks.iter().map(|m| yes(m.mask)),
        ),
        row(
            "border",
            "Тип границы",
            Editor::Choice(Border::LABELS.map(String::from).to_vec()),
            marks
                .iter()
                .map(|m| Value::Text(Border::LABELS[m.border as usize].into())),
        ),
        row(
            "symbol_scale",
            "Масштаб",
            Editor::Number {
                min: Some(0.01),
                max: Some(100000.),
            },
            marks.iter().map(|m| Value::Number(m.scale)),
        ),
    ];
    Section {
        id: "plan_source".into(),
        title: "СПДС".into(),
        targets: marks.iter().map(|m| m.handle).collect(),
        rows,
    }
}

fn edit_plans(
    host: &mut dyn HostApi,
    marks: &[plan::net::Plan],
    field: &str,
    value: &Value,
    fonts: &[Font],
) -> Result<(), String> {
    use plan::net::Border;
    let err = "Недопустимое значение свойства отметки на плане.";
    let mut edits = vec![];
    for m in marks {
        let mut next = m.clone();
        match (field, value) {
            ("value", Value::Number(n)) => next.value = *n,
            ("height", Value::Number(n)) => next.format.height = *n,
            ("symbol_scale", Value::Number(n)) => next.scale = *n,
            ("digits", Value::Text(t)) => next.format.digits = t.parse().map_err(|_| err)?,
            ("style", Value::Text(t)) => {
                next.format.font = fonts.iter().find(|f| &f.name == t).ok_or(err)?.clone()
            }
            ("border", Value::Text(t)) => {
                next.border = Border::ALL[Border::LABELS.iter().position(|v| *v == t).ok_or(err)?]
            }
            ("plus", Value::Text(t)) if t == "Да" || t == "Нет" => next.plus = t == "Да",
            ("mask", Value::Text(t)) if t == "Да" || t == "Нет" => next.mask = t == "Да",
            ("annotative", Value::Text(t)) if t == "Да" || t == "Нет" => {
                next.annotative = t == "Да"
            }
            _ => return Err(err.into()),
        }
        edits.push((m.clone(), next));
    }
    host.begin_undo_group(LABEL);
    let result = (|| {
        if field == "style" {
            if let Some((_, m)) = edits.first() {
                m.format.font.ensure(host)?;
            }
        }
        plan::net::update(host, &edits)
    })();
    host.end_undo_group();
    result
}

pub(crate) fn net_section(marks: &[Values], fonts: &[Font], readonly: bool) -> Section {
    let net = || marks.iter().map(|m| m.net.as_ref().unwrap());
    let yes = |v: bool| Value::Text(if v { "Да" } else { "Нет" }.into());
    let num = || Editor::Number {
        min: Some(0.01),
        max: Some(1000.),
    };
    let mut value = row(
        "value",
        "Значение",
        Editor::Number {
            min: None,
            max: None,
        },
        marks
            .iter()
            .map(|m| m.value.parse().map(Value::Number).unwrap_or(Value::Mixed)),
    );
    if value.value != Value::Mixed {
        value.display = marks[0].value.clone();
    }
    let mut rows = vec![
        row(
            "height",
            "Высота текста",
            num(),
            marks.iter().map(|m| Value::Number(m.format.height)),
        ),
        row(
            "annotative",
            "Аннотативный",
            Editor::ReadOnly,
            net().map(|n| yes(n.annotative)),
        ),
        row(
            "source_style",
            "Стиль",
            Editor::ReadOnly,
            net().map(|n| Value::Text(n.style.clone())),
        ),
        row(
            "style",
            "Стиль текста",
            Editor::Choice(fonts.iter().map(|f| f.name.clone()).collect()),
            marks
                .iter()
                .map(|m| Value::Text(m.format.font.name.clone())),
        ),
        row(
            "measure",
            "Масштаб измерений",
            Editor::Number {
                min: Some(1e-9),
                max: Some(1e6),
            },
            net().map(|n| Value::Number(n.measure)),
        ),
        row(
            "arrow",
            "Размер стрелки",
            num(),
            net().map(|n| Value::Number(n.arrow)),
        ),
        row(
            "small",
            "Высота малого текста",
            num(),
            net().map(|n| Value::Number(n.small)),
        ),
        row(
            "digits",
            "Точность",
            Editor::Choice((1..=4).map(|d| d.to_string()).collect()),
            marks
                .iter()
                .map(|m| Value::Text(m.format.digits.to_string())),
        ),
        value,
        row(
            "replacement",
            "Переопределение текста",
            Editor::Text,
            net().map(|n| Value::Text(n.replacement.clone())),
        ),
        row(
            "plus",
            "Показывать плюс",
            Editor::Choice(vec!["Да".into(), "Нет".into()]),
            net().map(|n| yes(n.plus)),
        ),
        row(
            "note",
            "Примечание",
            Editor::Text,
            net().map(|n| Value::Text(n.note.clone())),
        ),
    ];
    if readonly {
        for r in &mut rows {
            r.editor = Editor::ReadOnly;
        }
    } else {
        rows.push(row(
            "scale",
            "Масштаб 1 :",
            Editor::Number {
                min: Some(0.01),
                max: Some(100000.),
            },
            marks.iter().map(|m| Value::Number(m.scale)),
        ));
    }
    Section {
        id: if readonly { "net_source" } else { MAIN }.into(),
        title: "СПДС".into(),
        targets: marks.iter().map(|m| m.handle).collect(),
        rows,
    }
}

fn sections(marks: &[Values], fonts: &[Font], catalog: Option<&style::Catalog>) -> Vec<Section> {
    if marks.is_empty() {
        return vec![];
    }
    if marks.iter().all(|m| m.net.is_some()) {
        return vec![net_section(marks, fonts, false)];
    }
    let number = |max| Editor::Number {
        min: Some(0.01),
        max: Some(max),
    };
    let has_plan = marks.iter().any(|m| m.plan);
    let mut rows = vec![
        if has_plan {
            row(
                "value",
                "Отметка, м",
                Editor::Text,
                marks.iter().map(|m| Value::Text(m.value.clone())),
            )
        } else {
            let mut r = row(
                "value",
                "Отметка, м",
                Editor::Number {
                    min: None,
                    max: None,
                },
                marks
                    .iter()
                    .map(|m| m.value.parse().map(Value::Number).unwrap_or(Value::Mixed)),
            );
            if r.value != Value::Mixed {
                r.display = marks[0].value.clone();
            }
            r
        },
        row(
            "scale",
            "Масштаб 1 :",
            number(100000.),
            marks.iter().map(|m| Value::Number(m.scale)),
        ),
        row(
            "height",
            "Высота текста, мм",
            number(1000.),
            marks.iter().map(|m| Value::Number(m.format.height)),
        ),
        row(
            "style",
            "Стиль текста",
            Editor::Choice(fonts.iter().map(|f| f.name.clone()).collect()),
            marks
                .iter()
                .map(|m| Value::Text(m.format.font.name.clone())),
        ),
    ];
    rows.push(row(
        "digits",
        "Знаков после запятой",
        Editor::Choice((1..=4).map(|d| d.to_string()).collect()),
        marks
            .iter()
            .map(|m| Value::Text(m.format.digits.to_string())),
    ));
    if let Some(catalog) = catalog {
        let options = std::iter::once(style::UNLINKED.to_owned())
            .chain(catalog.styles.iter().map(|s| s.name.clone()))
            .collect();
        rows.push(row(
            "level_style",
            "Стиль отметок",
            Editor::Choice(options),
            marks.iter().map(|m| {
                let style = catalog.styles.iter().find(|s| Some(s.id) == m.format.link);
                Value::Text(
                    style
                        .map(|s| s.name.as_str())
                        .unwrap_or(style::UNLINKED)
                        .to_owned(),
                )
            }),
        ));
    }
    vec![Section {
        id: MAIN.into(),
        title: "Отметки уровня".into(),
        targets: marks.iter().map(|m| m.handle).collect(),
        rows,
    }]
}

impl Values {
    fn changed(
        &self,
        field: &str,
        value: &Value,
        fonts: &[Font],
        catalog: Option<&style::Catalog>,
    ) -> Result<Self, String> {
        let mut next = self.clone();
        let err = "Недопустимое значение свойства отметки.";
        if let Some(n) = &mut next.net {
            match (field, value) {
                ("base_x", Value::Number(v)) => n.base[0] = *v,
                ("base_y", Value::Number(v)) => n.base[1] = *v,
                ("symbol_scale", Value::Number(v)) => n.symbol_scale = *v,
                ("rise", Value::Number(v)) => n.rise = *v,
                ("annotative", Value::Text(s)) if s == "Да" || s == "Нет" => {
                    n.annotative = s == "Да"
                }
                ("measure", Value::Number(v)) => n.measure = *v,
                ("arrow", Value::Number(v)) => n.arrow = *v,
                ("small", Value::Number(v)) => n.small = *v,
                ("replacement", Value::Text(s)) => n.replacement = s.clone(),
                ("note", Value::Text(s)) => n.note = s.clone(),
                ("plus", Value::Text(s)) if s == "Да" || s == "Нет" => n.plus = s == "Да",
                _ => return self.common_change(field, value, fonts, catalog),
            }
            if !n.valid() {
                return Err(err.into());
            }
            return Ok(next);
        }
        self.common_change(field, value, fonts, catalog)
    }
    fn common_change(
        &self,
        field: &str,
        value: &Value,
        fonts: &[Font],
        catalog: Option<&style::Catalog>,
    ) -> Result<Self, String> {
        let mut next = self.clone();
        let err = "Недопустимое значение свойства отметки.";
        match (field, value) {
            ("value", Value::Number(n)) if n.is_finite() => next.value = n.to_string(),
            ("value", Value::Text(s)) => next.value = s.trim().to_owned(),
            ("scale", Value::Number(n)) if (0.01..=100000.).contains(n) => next.scale = *n,
            ("height", Value::Number(n)) if (0.01..=1000.).contains(n) => next.format.height = *n,
            ("style", Value::Text(name)) => {
                next.format.font = fonts
                    .iter()
                    .find(|f| f.name == *name)
                    .ok_or("Стиль текста недоступен.")?
                    .clone()
            }
            ("level_style", Value::Text(name)) => {
                if name == style::UNLINKED {
                    next.format.link = None;
                } else {
                    next.format = catalog
                        .and_then(|c| c.styles.iter().find(|s| s.name == *name))
                        .ok_or("Стиль отметок недоступен.")?
                        .format(fonts);
                }
            }
            ("digits", Value::Text(n)) => {
                next.format.digits = n
                    .parse::<usize>()
                    .ok()
                    .filter(|v| (1..=4).contains(v))
                    .ok_or(err)?
            }
            _ => return Err(err.into()),
        }
        Ok(next)
    }
}

#[derive(Clone, PartialEq)]
enum Mark {
    Plan(plan::Mark),
    Series(series::Mark),
}
impl Mark {
    fn read(host: &dyn HostApi, i: &Insert) -> Option<Self> {
        if i.block_name.starts_with(series::PREFIX) {
            series::Mark::read(host, i).map(Self::Series)
        } else if i.block_name.starts_with(plan::PREFIX) {
            plan::Mark::read(host, i).map(Self::Plan)
        } else {
            None
        }
    }
    fn values(&self) -> Values {
        match self {
            Self::Plan(m) => m.values(),
            Self::Series(m) => m.values(),
        }
    }
    fn change(&self, host: &dyn HostApi, next: &Values) -> Result<Update, String> {
        match self {
            Self::Plan(m) => m.change(host, next),
            Self::Series(m) => m.change(host, next),
        }
    }
}

#[derive(PartialEq)]
pub(crate) struct Selection {
    revision: u64,
    handles: Vec<Handle>,
    marks: Vec<Mark>,
    sources: Vec<series::Mark>,
    axes: Vec<crate::axis::Axis>,
    grids: Vec<crate::axis::grid::Grid>,
    leaders: Vec<crate::leader::Leader>,
    signs: Vec<crate::sign::Sign>,
    plans: Vec<plan::net::Plan>,
    pub(crate) rows: Vec<Section>,
}

impl Selection {
    fn read(host: &mut dyn HostApi, revision: u64) -> Result<Self, String> {
        let handles = host.selection();
        let enabled = series::source::enabled(host);
        Ok(Self::from_document(
            host.document(),
            revision,
            handles,
            enabled,
            |path, key| host.read_xrecord(path, key),
            || host.document_path(host.tab_id()),
        ))
    }

    pub(crate) fn from_document(
        doc: &ocs_plugin_api::host::Document,
        revision: u64,
        handles: Vec<Handle>,
        enabled: bool,
        read: impl Fn(&[&str], &str) -> Result<Vec<ocs_plugin_api::host::XRecordEntry>, String>,
        path: impl FnOnce() -> Option<std::path::PathBuf>,
    ) -> Self {
        let mut marks = vec![];
        let mut originals = vec![];
        for h in &handles {
            match doc.get_entity(*h) {
                Some(p @ (E::LwPolyline(_) | E::Circle(_)))
                    if p.common().extended_data.get_record("SPDS.NET").is_some() =>
                {
                    originals.push(*h)
                }
                Some(E::Insert(i)) if i.block_name.starts_with(series::PREFIX) => {
                    if let Some(m) = series::Mark::read_block(doc, i) {
                        marks.push(Mark::Series(m))
                    }
                }
                Some(E::Insert(i)) if i.block_name.starts_with(plan::PREFIX) => {
                    if let Some(m) = plan::Mark::read_block(doc, i) {
                        marks.push(Mark::Plan(m))
                    }
                }
                _ => {}
            }
        }
        let editable = |h| {
            let e = doc.get_entity(h)?;
            (!doc.layers.get(&e.common().layer)?.is_locked()).then_some(e)
        };
        let mut rows = if marks.is_empty() {
            vec![]
        } else {
            let fonts = Font::for_doc(doc);
            sections(
                &marks.iter().map(Mark::values).collect::<Vec<_>>(),
                &fonts,
                style::Catalog::from_reader(&fonts, read).as_ref(),
            )
        };
        let mut sources = vec![];
        let mut axes = vec![];
        let mut grids = vec![];
        let mut leaders = vec![];
        let mut signs = vec![];
        let mut plans = vec![];
        if !originals.is_empty() {
            if enabled {
                leaders = originals
                    .iter()
                    .filter_map(|&h| crate::leader::read(doc, editable(h)?))
                    .collect();
                if !leaders.is_empty() {
                    rows.push(crate::leader::section(doc, &leaders));
                }
                signs = originals
                    .iter()
                    .filter_map(|&h| crate::sign::read(doc, editable(h)?))
                    .collect();
                if !signs.is_empty() {
                    rows.push(crate::sign::section(doc, &signs));
                }
                grids = originals
                    .iter()
                    .filter_map(|&h| crate::axis::grid::read(doc, editable(h)?))
                    .collect();
                if !grids.is_empty() {
                    rows.push(crate::axis::grid::section(doc, &grids));
                }
                axes = originals
                    .iter()
                    .filter_map(|&h| crate::axis::read(doc, editable(h)?))
                    .collect();
                if !axes.is_empty() {
                    rows.push(crate::axis::section(doc, &axes, &Font::for_doc(doc)));
                }
                plans = originals
                    .iter()
                    .filter_map(|&h| plan::net::read(doc, editable(h)?))
                    .collect();
                if !plans.is_empty() {
                    rows.push(plan_section(&plans, &Font::for_doc(doc)));
                }
                sources = originals
                    .iter()
                    .filter_map(|&h| series::net::read(doc, editable(h)?).ok().flatten())
                    .collect();
            }
            if !sources.is_empty() {
                let list = sources
                    .iter()
                    .map(series::Mark::source_values)
                    .collect::<Vec<_>>();
                let mut section = net_section(&list, &Font::for_doc(doc), false);
                section.id = "net_source".into();
                section.rows.retain(|r| r.id != "scale");
                for row in &mut section.rows {
                    if row.id == "annotative" {
                        row.editor = Editor::Choice(vec!["Да".into(), "Нет".into()]);
                    }
                }
                let net = || list.iter().filter_map(|m| m.net.as_ref());
                for (id, label, axis) in [
                    ("base_x", "Координата X базовой точки", 0),
                    ("base_y", "Координата Y базовой точки", 1),
                ] {
                    section.rows.push(row(
                        id,
                        label,
                        Editor::Number {
                            min: None,
                            max: None,
                        },
                        net().map(|n| Value::Number(n.base[axis])),
                    ));
                }
                section.rows.push(row(
                    "symbol_scale",
                    "Масштаб",
                    Editor::Number {
                        min: Some(0.01),
                        max: Some(100000.),
                    },
                    net().map(|n| Value::Number(n.symbol_scale)),
                ));
                section.rows.push(row(
                    "rise",
                    "Высота полки",
                    Editor::Number {
                        min: Some(0.01),
                        max: Some(1000.),
                    },
                    list.iter()
                        .map(|m| Value::Number(m.net.as_ref().unwrap().rise)),
                ));
                // Как у штатных координат, в палитре до четырёх знаков.
                // Сравниваем и записываем исходные числа без округления.
                for field in &mut section.rows {
                    if matches!(field.id.as_str(), "base_x" | "base_y" | "value") {
                        if let Value::Number(raw) = field.value {
                            let shown = (raw * 10000.).round() / 10000.;
                            field.value = Value::Number(if shown == 0. { 0. } else { shown });
                            field.display.clear();
                        }
                    }
                }
                rows.push(section);
            } else if plans.is_empty()
                && axes.is_empty()
                && grids.is_empty()
                && leaders.is_empty()
                && signs.is_empty()
            {
                let list = crate::graphics::net_properties(doc, path, &originals);
                if !list.is_empty() {
                    rows.push(net_section(&list, &[], true));
                }
            }
        }
        Self {
            revision,
            handles,
            sources,
            plans,
            axes,
            grids,
            leaders,
            signs,
            marks,
            rows,
        }
    }

    pub(crate) fn single(&self) -> Option<crate::grips::Selected> {
        use crate::grips::Selected as S;
        if self.handles.len() != 1 {
            return None;
        }
        if let Some(m) = self.marks.first() {
            return Some(match m {
                Mark::Series(m) => S::Level(m.clone()),
                Mark::Plan(m) => S::Plan(m.clone()),
            });
        }
        self.sources
            .first()
            .cloned()
            .map(S::Level)
            .or_else(|| self.plans.first().cloned().map(S::PlanNet))
            .or_else(|| self.axes.first().cloned().map(S::Axis))
            .or_else(|| self.grids.first().cloned().map(S::Grid))
            .or_else(|| self.leaders.first().cloned().map(S::Leader))
            .or_else(|| self.signs.first().cloned().map(S::Sign))
    }

    pub(crate) fn grip_points(&self) -> Vec<ocs_plugin_api::host::PluginGripBased> {
        self.single()
            .map(|m| m.grip_points(!self.sources.is_empty()))
            .unwrap_or_default()
    }

    fn edit(
        &self,
        host: &mut dyn HostApi,
        section: &str,
        field: &str,
        targets: &[Handle],
        value: &Value,
    ) -> Result<(), String> {
        let group = self
            .rows
            .iter()
            .find(|s| s.id == section && s.targets == targets)
            .ok_or(STALE)?;
        if !group
            .rows
            .iter()
            .any(|r| r.id == field && r.editor != Editor::ReadOnly)
            || Self::read(host, self.revision)? != *self
        {
            return Err(STALE.into());
        }
        let fonts = Font::choices(host);
        if section == "signs" {
            return crate::sign::edit_property(host, &self.signs, field, value);
        }
        if section == "leaders" {
            return crate::leader::edit_property(host, &self.leaders, field, value);
        }
        if section == "axis_grid" {
            return crate::axis::grid::edit_property(host, &self.grids, field, value);
        }
        if section == "axis_source" {
            return crate::axis::edit_property(host, &self.axes, field, value, &fonts);
        }
        if section == "plan_source" {
            return edit_plans(host, &self.plans, field, value, &fonts);
        }
        if section == "net_source" {
            let mut edits = vec![];
            for m in &self.sources {
                let v = m.source_values().changed(field, value, &fonts, None)?;
                let next = m.source_change(&v)?;
                edits.push((m.clone(), next));
            }
            host.begin_undo_group(LABEL);
            let result = (|| {
                if field == "style" {
                    if let Some((_, m)) = edits.first() {
                        m.values().format.font.ensure(host)?;
                    }
                }
                series::source::update(host, &edits)
            })();
            host.end_undo_group();
            return result;
        }
        let catalog = if field == "level_style" {
            style::Catalog::load(host, &fonts)
        } else {
            None
        };
        let mut changes = vec![];
        let mut font = None;
        // Проверяем всю группу до первой записи, в том числе смешанный выбор.
        for m in &self.marks {
            let old = m.values();
            let next = old.changed(field, value, &fonts, catalog.as_ref())?;
            if old == next {
                continue;
            }
            if matches!(field, "style" | "level_style") {
                font = Some(next.format.font.clone())
            }
            changes.push(m.change(host, &next)?);
        }
        if changes.is_empty() {
            return Ok(());
        }
        host.begin_undo_group(LABEL);
        let result = (|| {
            if let Some(f) = font {
                f.ensure(host)?
            }
            apply(host, changes)
        })();
        host.end_undo_group();
        result
    }
}

// Идентификатор берём из XDATA вставки. Совпадение высоты и шрифта
// не означает, что старая отметка была создана с этим стилем.
pub(super) fn linked_updates(
    host: &dyn HostApi,
    style: &style::Style,
) -> Result<Vec<Update>, String> {
    let format = style.format(&Font::choices(host));
    let mut updates = vec![];
    for e in host.document().entities() {
        let E::Insert(i) = e else { continue };
        if !i.block_name.starts_with("SPDS_LEVEL_") || style::link(i) != Some(style.id) {
            continue;
        }
        let mark = Mark::read(host, i).ok_or_else(|| {
            format!(
                "Проверьте отметку {:X} и блокировку слоя «{}». Стиль не изменён.",
                i.common.handle.value(),
                i.common.layer
            )
        })?;
        if let Mark::Series(m) = &mark {
            if let Some(change) = m.restyle(host, &format, style.rise)? {
                updates.push(change)
            }
            continue;
        }
        let mut values = mark.values();
        if values.format != format {
            values.format = format.clone();
            updates.push(mark.change(host, &values)?);
        }
    }
    Ok(updates)
}

#[derive(Default)]
pub(crate) struct Palette {
    tabs: HashMap<u64, Selection>,
}
impl Palette {
    pub(crate) fn replace(&mut self, tab: u64, next: Option<Selection>) {
        if let Some(next) = next.filter(|s| !s.rows.is_empty()) {
            self.tabs.insert(tab, next);
        } else {
            self.tabs.remove(&tab);
        }
    }

    fn refresh(&mut self, host: &mut dyn HostApi, tab: u64, rev: u64, force: bool) {
        if host.tab_id() != tab {
            return;
        }
        let Ok(next) = Selection::read(host, rev) else {
            return;
        };
        if !force && self.tabs.get(&tab) == Some(&next) {
            return;
        }
        if next.rows.is_empty() && !self.tabs.contains_key(&tab) {
            return;
        }
        if host.set_editable_selection_properties(tab, rev, next.rows.clone()) {
            if next.rows.is_empty() {
                self.tabs.remove(&tab);
            } else {
                self.tabs.insert(tab, next);
            }
        }
    }

    pub(crate) fn notify(&mut self, host: &mut dyn HostApi, event: &N) {
        match event {
            N::SelectionChangedDigest {
                tab_id,
                revision,
                count,
            } => {
                if *count == 0 {
                    self.tabs.remove(tab_id);
                } else {
                    self.refresh(host, *tab_id, *revision, true)
                }
            }
            N::SelectionPropertyEdited {
                tab_id,
                revision,
                section_id,
                row_id,
                targets,
                value,
            } => {
                if host.tab_id() != *tab_id {
                    return;
                }
                let Some(selected) = self.tabs.get(tab_id).filter(|s| s.revision == *revision)
                else {
                    return;
                };
                if let Err(e) = selected.edit(host, section_id, row_id, targets, value) {
                    host.push_error(&e)
                }
                if host.plugin_request_sender().is_none() {
                    self.refresh(host, *tab_id, *revision, true);
                }
            }
            N::DrawingChanged { tab_id, .. } => {
                if let Some(s) = self.tabs.get(tab_id) {
                    self.refresh(host, *tab_id, s.revision, false)
                }
            }
            N::DocumentTabClosed { tab_id } | N::DocumentOpened { tab_id } => {
                self.tabs.remove(tab_id);
            }
            _ => {}
        }
    }
}

// Подготавливаем изменения на снимке до открытия транзакции. Для COPY
// определение может принадлежать и невыбранным вставкам.
pub(crate) struct Update {
    pub before: Insert,
    pub after: Insert,
    pub parts: Vec<E>,
    pub prefix: &'static str,
}

// Вызывается внутри одной группы отмены, в том числе из диалога и ручек.
pub(super) fn apply(host: &mut dyn HostApi, updates: Vec<Update>) -> Result<(), String> {
    apply_group(host, updates, vec![], vec![])
}

pub(crate) fn apply_group(
    host: &mut dyn HostApi,
    updates: Vec<Update>,
    mut writes: Vec<E>,
    originals: Vec<(Insert, Insert)>,
) -> Result<(), String> {
    let doc = host.document();
    let mut counts = HashMap::<String, usize>::new();
    for e in doc.entities() {
        if let E::Insert(i) = e {
            if i.block_name.starts_with("SPDS_LEVEL_") {
                *counts.entry(i.block_name.to_ascii_uppercase()).or_default() += 1;
            }
        }
    }
    // У одинаковых копий, обновляемых целиком, сохраняем общую геометрию
    // и исходные дескрипторы INSERT. Определение пишем только один раз.
    let mut shared = HashMap::<String, (usize, usize, bool)>::new();
    for (index, update) in updates.iter().enumerate() {
        let name = update.before.block_name.to_ascii_uppercase();
        if counts.get(&name).copied().unwrap_or_default() > 1 {
            let (first, count, same) = shared.entry(name).or_insert((index, 0, true));
            *count += 1;
            *same &= updates[*first].parts == update.parts;
        }
    }
    let mut moves = vec![];
    let mut restore = vec![];
    for (before, after) in originals {
        restore.push(E::Insert(before));
        moves.push(E::Insert(after));
    }
    let mut copies = vec![];
    for (
        index,
        Update {
            before,
            mut after,
            mut parts,
            prefix,
        },
    ) in updates.into_iter().enumerate()
    {
        let name = before.block_name.to_ascii_uppercase();
        if let Some(&(first, count, same)) = shared.get(&name) {
            if same && count == counts[&name] {
                if index != first {
                    parts.clear();
                }
            } else {
                crate::grips::detach_copy(&mut parts, &mut after)?;
                let id = before.common.handle;
                after.block_name = (0..10000)
                    .map(|k| format!("{prefix}_{:X}_{:X}_{k}", doc.header.handle_seed, id.value()))
                    .find(|name| doc.block_records.get(name).is_none())
                    .ok_or("Не удалось выбрать имя блока.")?;
                copies.push((id, parts, after));
                continue;
            }
        }
        writes.extend(parts);
        if after.attributes.is_empty() {
            if after.common.extended_data != before.common.extended_data {
                writes.push(E::Insert(after));
            }
        } else {
            // API 88 проверяет неизменность вложенных ATTRIB у INSERT.
            // Обновление INSERT в той же транзакции затёрло бы новые атрибуты.
            if before.insert_point != after.insert_point
                || before.common.extended_data != after.common.extended_data
            {
                let mut moved = before.clone();
                moved.insert_point = after.insert_point;
                moved.common.extended_data = after.common.extended_data;
                moves.push(E::Insert(moved));
                restore.push(E::Insert(before));
            }
            writes.extend(after.attributes.into_iter().map(E::AttributeEntity));
        }
    }
    let selection = if copies.is_empty() {
        vec![]
    } else {
        host.selection()
    };
    let mut created = Vec::new();
    let result = (|| {
        for (old, parts, copy) in copies {
            let name = copy.block_name.clone();
            let id = super::insert_block(host, parts, copy)?;
            created.push((old, id, name));
        }
        if !moves.is_empty() {
            host.update_entities_transaction(LABEL, moves)?;
        }
        if !writes.is_empty() {
            if let Err(e) = host.update_entities_transaction(LABEL, writes) {
                if !restore.is_empty() {
                    host.update_entities_transaction(LABEL, restore)?;
                }
                return Err(e);
            }
        }
        Ok::<(), String>(())
    })();
    if let Err(e) = result {
        for (_, id, name) in created.into_iter().rev() {
            host.remove_entity(id);
            let _ = host.table_operation(TableOperation::BlockDelete { name });
        }
        return Err(e);
    }
    if !created.is_empty() {
        let mut ids = selection;
        for (old, new, name) in created {
            if !host.remove_entity(old) {
                host.remove_entity(new);
                let _ = host.table_operation(TableOperation::BlockDelete { name });
                return Err("Не удалось заменить копию. Отмените правку через Ctrl+Z.".into());
            }
            if let Some(h) = ids.iter_mut().find(|h| **h == old) {
                *h = new;
            }
        }
        if !ids.is_empty() {
            host.set_selection(&ids)?;
        }
    }
    host.set_dirty();
    Ok(())
}
