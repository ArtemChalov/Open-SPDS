//! Native SPDS.NET level marks are polylines. No INSERT, auxiliary line or
//! copy of the object is added to the drawing by an edit.
use super::{
    net::{self, field, number, record, Net},
    *,
};
use ocs_plugin_api::{
    drawing::{
        DataRecord, DataValue, DrawingChange, DrawingObject, RecordEntry, RecordValue, Shape,
        OP_DRAWING_WRITE,
    },
    host::document::acadrust::objects::ObjectType,
    ops::{OpItem, OpItemOutcome, OpRequest, OpUndo, OpUndoMode, OP_CATALOG},
};
use serde_json::Value;

const APP: &str = "SPDS.NET";
const CLASS: &str = "spds.net.app";
const STYLE: &str = "tp10|id12|nmОтметка уровня|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|ov0.9|oh0.9|be1.5|le1.5|at0|as3|sh2.5|sp1|pr3|an1|us1|ht7|ms0.001|";
const STALE: &str = "Отметка изменилась или недоступна. Выберите её заново.";

fn invoke(host: &mut dyn HostApi, req: &OpRequest) -> Result<Value, String> {
    let response = host.op_invoke(req)?;
    let mut first = None;
    for r in response.results {
        match r.outcome {
            OpItemOutcome::Applied { summary_json } => {
                if first.is_none() {
                    first = Some(serde_json::from_str(&summary_json).map_err(|e| e.to_string())?);
                }
            }
            OpItemOutcome::Rejected { code, message, .. } => {
                return Err(format!("{code} {message}"))
            }
        }
    }
    first.ok_or_else(|| STALE.into())
}

pub(crate) fn enabled(host: &mut dyn HostApi) -> bool {
    invoke(host, &OpRequest::new(1, OP_CATALOG, 1, "{}".into())).is_ok_and(|v| {
        v["ops"]
            .as_array()
            .is_some_and(|ops| ops.iter().any(|o| o["op_id"] == OP_DRAWING_WRITE))
    })
}

use crate::level::plan::net::Plan;

pub(crate) enum Written<'a> {
    Sign(&'a crate::sign::Sign),
    Leader(&'a crate::leader::Leader),
    Axis(&'a crate::axis::Axis),
    Grid(&'a crate::axis::grid::Grid),
    Section(&'a Mark),
    Plan(&'a Plan),
}

// Keep the entire selection in one official drawing.write request. The
// multi-batch helper can commit an earlier batch if a later one is rejected.
pub(crate) fn write(
    host: &mut dyn HostApi,
    label: &str,
    changes: Vec<DrawingChange>,
    marks: &[Written<'_>],
) -> Result<(), String> {
    if changes.is_empty() {
        return Ok(());
    }
    // В API 107 у drawing.write свой предел для одной атомарной операции.
    if changes.len() > ocs_plugin_api::ops::MAX_WRITE_ITEMS {
        return Err("Слишком много объектов для одной операции. Уменьшите выбор.".into());
    }
    let mut req = OpRequest::new(1, OP_DRAWING_WRITE, 0, String::new());
    req.undo = Some(OpUndo {
        label: label.to_owned(),
        mode: OpUndoMode::Auto,
    });
    req.items = changes
        .iter()
        .enumerate()
        .map(|(i, change)| {
            Ok(OpItem {
                item_id: i as u32,
                args_json: serde_json::to_string(change).map_err(|e| e.to_string())?,
            })
        })
        .collect::<Result<_, String>>()?;
    let response = host.op_invoke(&req)?;
    display::check(&response)?;
    // В выдаче есть также номера словарных записей и удалённых вставок.
    // С отметками сопоставляем только операции создания и правки полилиний.
    let scales = if marks.iter().any(|m| matches!(m, Written::Sign(_)))
        && crate::frame::paper::active(host).is_none()
    {
        crate::sign::ViewScales::new(host.document())
    } else {
        Default::default()
    };
    let drawn = changes
        .iter()
        .zip(&response.results)
        .filter(|(change, _)| matches!(change, DrawingChange::Create(_) | DrawingChange::Update(_)))
        .zip(marks)
        .filter_map(|((_, result), mark)| {
            let OpItemOutcome::Applied { summary_json } = &result.outcome else {
                return None;
            };
            let info: Value = serde_json::from_str(summary_json).ok()?;
            let handle = info["handle"].as_str()?;
            match mark {
                Written::Sign(m) => m.written(handle, scales.model_scales()),
                Written::Leader(m) => m.written(handle),
                Written::Axis(m) => m.written(handle),
                Written::Grid(m) => m.written(handle),
                Written::Section(m) => display::written(m, handle),
                Written::Plan(m) => m.written(handle),
            }
        });
    display::publish_written(host, drawn);
    Ok(())
}

fn style(host: &dyn HostApi) -> Result<Option<String>, String> {
    parse_style(host.read_xrecord(&[], net::KEY))
}
fn parse_style(value: Result<Vec<XRecordEntry>, String>) -> Result<Option<String>, String> {
    match value {
        Ok(v) => match v.as_slice() {
            [XRecordEntry {
                code: 1,
                value: XRecordValue::String(s),
            }] if field(s, "tp")? == "10" => Ok(Some(s.clone())),
            _ => Err("Этот формат стиля SPDS.NET не поддерживается.".into()),
        },
        Err(_) => Ok(None),
    }
}
pub(in crate::level) fn defaults(host: &dyn HostApi) -> Result<(Net, f64, usize, String), String> {
    from_defaults(host.read_xrecord(&[], net::KEY))
}
pub(in crate::level) fn from_defaults(
    value: Result<Vec<XRecordEntry>, String>,
) -> Result<(Net, f64, usize, String), String> {
    let s = parse_style(value)?.unwrap_or_else(|| STYLE.into());
    let n = Net {
        base: [0., 0.],
        symbol_scale: 1.,
        arrow: number(&s, "as")?,
        extension: number(&s, "le").unwrap_or(1.5),
        small: number(&s, "sh")?,
        rise: number(&s, "ht")?,
        measure: number(&s, "ms")?,
        plus: field(&s, "sp")? == "1",
        annotative: field(&s, "an")? == "1",
        style: field(&s, "nm")?.into(),
        replacement: String::new(),
        note: String::new(),
    };
    let height = number(&s, "th")?;
    let digits = field(&s, "pr")?.parse().unwrap_or(0);
    if !n.valid() || !(0.01..=1000.).contains(&height) || !(1..=4).contains(&digits) {
        return Err("Проверьте стиль отметки SPDS.NET.".into());
    }
    Ok((
        n,
        height,
        digits,
        field(&s, "ts").unwrap_or("Standard").to_owned(),
    ))
}

pub(crate) fn load(host: &dyn HostApi, h: Handle) -> Option<Mark> {
    from_document(host.document(), h)
}
pub(super) fn from_document(doc: &ocs_plugin_api::host::Document, h: Handle) -> Option<Mark> {
    let e = doc.get_entity(h)?;
    if doc.layers.get(&e.common().layer)?.is_locked()
        || e.common().extended_data.get_record(APP).is_none()
    {
        return None;
    }
    net::read(doc, e).ok().flatten()
}

fn original<'a>(host: &'a dyn HostApi, m: &Mark) -> Result<&'a str, String> {
    let doc = host.document();
    let e = doc.get_entity(m.handle).ok_or(STALE)?;
    if doc
        .layers
        .get(&e.common().layer)
        .is_none_or(|l| l.is_locked())
        || net::read(doc, e)?.as_ref() != Some(m)
    {
        return Err(STALE.into());
    }
    let Some(ObjectType::Dictionary(d)) = doc
        .objects
        .get(&e.common().xdictionary_handle.ok_or(STALE)?)
    else {
        return Err(STALE.into());
    };
    let Some(ObjectType::XRecord(r)) = doc.objects.get(&d.get(net::KEY).ok_or(STALE)?) else {
        return Err(STALE.into());
    };
    record(r).ok_or_else(|| STALE.into())
}

fn points(m: &Mark) -> [[f64; 2]; 2] {
    let [x, y, _] = m.origin;
    [[x, y], [x + m.data.dx, y]]
}

pub(crate) fn data_record(name: &str, code: i32, value: RecordValue) -> DataRecord {
    DataRecord {
        name: name.into(),
        entries: vec![RecordEntry { code, value }],
        ..Default::default()
    }
}

fn shape(m: &Mark) -> Shape {
    Shape::Polyline {
        vertices: points(m).map(|[x, y]| [x, y, 0., 0., 0.]).to_vec(),
        closed: false,
        elevation: 0.,
        normal: [0., 0., 1.],
    }
}

fn level_record(text: String) -> DataRecord {
    data_record(net::KEY, 1, RecordValue::Text(text))
}

fn new_object(shape: Shape, layer: String, text: String) -> DrawingChange {
    DrawingChange::Create(DrawingObject {
        shape: Some(shape),
        layer: Some(layer),
        xdata: [(APP.to_owned(), vec![DataValue::Text(APP.to_owned())])].into(),
        records: vec![
            data_record(CLASS, 90, RecordValue::Int32(10)),
            level_record(text),
        ],
        ..Default::default()
    })
}

pub(crate) fn flag(b: bool) -> &'static str {
    if b {
        "True"
    } else {
        "False"
    }
}
fn font_id(host: &dyn HostApi, m: &Mark) -> Result<u64, String> {
    host.document()
        .text_styles
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(&m.format.font.name))
        .map(|s| s.handle.value())
        .ok_or_else(|| "Стиль текста отсутствует в чертеже.".into())
}

fn creation(host: &mut dyn HostApi, m: &Mark, x: f64, id: &str) -> Result<DrawingChange, String> {
    let n = m.data.net.as_ref().ok_or(STALE)?;
    if !n.valid() || m.origin[2] != 0. {
        return Err("Отметки SPDS.NET поддерживают плоскость XY.".into());
    }
    m.format.font.ensure(host)?;
    let font = font_id(host, m)?;
    let dir = if m.data.up { 3 } else { 4 };
    let zero = m.data.zero;
    let vl = m.origin[1] - zero;
    let us = n.symbol_scale;
    let text=format!("xd10|si{id}|vr2|nv|cm|sp{}|ah{}|dr{dir}|pr{}|ht{}|tph1{}|tps1{font}|tpr10|tph2{}|tps2{font}|tpr20|an{}|ms{}|vl{vl}|us{us}|px{x}|py{zero}|pz0",flag(n.plus),n.arrow,m.data.digits,n.rise,m.format.height,n.small,flag(n.annotative),n.measure);
    let mut change = new_object(
        shape(m),
        host.document().header.current_layer_name.clone(),
        text,
    );
    // Собственную связь храним отдельно от данных SPDS.NET.
    if let (DrawingChange::Create(obj), Some(id)) = (&mut change, m.format.link) {
        obj.xdata.insert(
            crate::extra::APP.into(),
            vec![DataValue::Text(format!("LEVEL_STYLE:{id}"))],
        );
    }
    Ok(change)
}

// The root style and the first mark belong to the same transaction.
pub(super) fn create(host: &mut dyn HostApi, m: &Mark, x: f64) -> Result<(), String> {
    let style = style(host)?;
    let id = field(style.as_deref().unwrap_or(STYLE), "id")?;
    let mut changes = Vec::new();
    if style.is_none() {
        changes.push(DrawingChange::Record(level_record(STYLE.into())));
    }
    changes.push(creation(host, m, x, id)?);
    write(host, TITLE, changes, &[Written::Section(m)])
}

// Patch only the changed fields. Keep unknown fields, source precision,
// the reference point and the identity of the extension dictionary.
pub(crate) fn patch(raw: &str, fields: &[(&str, String)]) -> Result<String, String> {
    for (key, value) in fields {
        field(raw, key)?;
        if value.contains('|') || value.chars().any(char::is_control) {
            return Err("Символ | и переносы строк в SPDS.NET недопустимы.".into());
        }
    }
    Ok(raw
        .split('|')
        .map(|s| {
            fields
                .iter()
                .find(|(k, _)| s.starts_with(k))
                .map_or_else(|| s.to_owned(), |(k, v)| format!("{k}{v}"))
        })
        .collect::<Vec<_>>()
        .join("|"))
}

pub(crate) fn update(host: &mut dyn HostApi, changes: &[(Mark, Mark)]) -> Result<(), String> {
    update_group(host, TITLE, changes, &[])
}

pub(crate) fn update_group(
    host: &mut dyn HostApi,
    label: &str,
    changes: &[(Mark, Mark)],
    plans: &[(Plan, Plan)],
) -> Result<(), String> {
    let mut items = vec![];
    let mut marks = vec![];
    for (m, next) in changes {
        if m == next {
            continue;
        }
        let raw = original(host, m)?;
        let a = m.data.net.as_ref().ok_or(STALE)?;
        let b = next.data.net.as_ref().ok_or(STALE)?;
        if !b.valid()
            || !valid(next.origin)
            || !valid(next.tip())
            || (!next.data.at_origin() && next.data.dx.abs() < 1e-6)
        {
            return Err(STALE.into());
        }
        let mut edits = vec![];
        macro_rules! put {
            ($key:literal,$old:expr,$new:expr) => {
                if $old != $new {
                    edits.push(($key, ($new).to_string()));
                }
            };
        }
        put!(
            "vl",
            m.origin[1] - m.data.zero,
            next.origin[1] - next.data.zero
        );
        put!("px", a.base[0], b.base[0]);
        put!("py", a.base[1], b.base[1]);
        put!("us", a.symbol_scale, b.symbol_scale);
        put!("ht", a.rise, b.rise);
        put!("ah", a.arrow, b.arrow);
        put!("ms", a.measure, b.measure);
        put!("sp", flag(a.plus), flag(b.plus));
        put!("an", flag(a.annotative), flag(b.annotative));
        put!("nv", a.replacement, b.replacement);
        put!("cm", a.note, b.note);
        put!("tph1", m.format.height, next.format.height);
        put!("tph2", a.small, b.small);
        put!("pr", m.data.digits, next.data.digits);
        if m.data.up != next.data.up {
            edits.push(("dr", if next.data.up { "3".into() } else { "4".into() }));
        }
        if m.format.font.name != next.format.font.name {
            let id = font_id(host, next)?.to_string();
            edits.push(("tps1", id.clone()));
            edits.push(("tps2", id));
        }
        let moved = points(m) != points(next);
        if edits.is_empty() && !moved {
            continue;
        }
        let mut object = DrawingObject {
            handle: Some(format!("{:X}", m.handle.value())),
            shape: moved.then(|| shape(next)),
            ..Default::default()
        };
        if !edits.is_empty() {
            object.records.push(level_record(patch(raw, &edits)?));
        }
        items.push(DrawingChange::Update(object));
        marks.push(Written::Section(next));
    }
    for (m, next) in plans {
        if let Some(item) = m.change(host, next)? {
            items.push(item);
            marks.push(Written::Plan(next));
        }
    }
    write(host, label, items, &marks)
}

impl Mark {
    pub(crate) fn source_aligned(&self, x: f64, arrow: bool, zero: Option<f64>) -> Self {
        let mut next = self.clone();
        if let Some(y) = zero {
            next.data.zero = y;
            if let Some(n) = &mut next.data.net {
                n.base = [x, y];
            }
        } else if arrow {
            next.data.dx = x - self.origin[0];
        } else {
            next.data.dx = self.tip()[0] - x;
            next.origin[0] = x;
        }
        next
    }
    pub(crate) fn source_values(&self) -> crate::level::properties::Values {
        // Палитра SPDS.NET показывает vl в единицах модели. Подпись и
        // диалог используют ms и точность, поэтому не берём число из текста.
        let mut values = self.values();
        let delta = self.origin[1] - self.data.zero;
        values.value = if delta.abs() < 1e-9 {
            "0".into()
        } else {
            delta.to_string()
        };
        values
    }

    pub(crate) fn source_change(
        &self,
        v: &crate::level::properties::Values,
    ) -> Result<Self, String> {
        let mut next = self.clone();
        let old = self.data.net.as_ref().ok_or(STALE)?;
        let new = v.net.as_ref().ok_or(STALE)?;
        if new.base[1] != old.base[1] {
            // Перенос нулевой плоскости меняет отсчёт, а не положение знака.
            next.data.zero = new.base[1];
        }
        if v.value != self.source_values().value {
            let mm = v
                .value
                .trim()
                .replace('−', "-")
                .parse::<f64>()
                .map_err(|_| "Введите значение в миллиметрах через точку.")?;
            next.data.zero = new.base[1];
            next.origin[1] = next.data.zero + mm;
            if !valid(next.origin) {
                return Err("Отметка за пределами допустимых координат.".into());
            }
        }
        next.data.net = v.net.clone();
        next.data.digits = v.format.digits;
        next.format = v.format.clone();
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_create_carries_two_vertices_xdata_and_both_typed_records() {
        let shape = Shape::Polyline {
            vertices: vec![[25., 40., 0., 0., 0.]; 2],
            closed: false,
            normal: [0., 0., 1.],
            elevation: 0.,
        };
        let change = new_object(shape, "Levels".into(), "xd10|vl0".into());
        let serialized = serde_json::to_value(&change).unwrap();
        let data = &serialized["create"];
        assert_eq!(data["shape"]["vertices"].as_array().unwrap().len(), 2);
        assert_eq!(data["shape"]["vertices"][0], data["shape"]["vertices"][1]);
        assert_eq!(data["layer"], "Levels");
        assert_eq!(data["xdata"][APP][0]["value"], APP);
        let records = &data["records"];
        assert_eq!(records[0]["name"], CLASS);
        assert_eq!(
            records[0]["entries"][0],
            serde_json::json!({"code":90,"type":"int32","value":10})
        );
        assert_eq!(records[1]["name"], net::KEY);
        assert_eq!(
            records[1]["entries"][0],
            serde_json::json!({"code":1,"type":"text","value":"xd10|vl0"})
        );
        assert!(records[1].get("owner").is_none());
        assert_eq!(
            serde_json::from_value::<DrawingChange>(serialized).unwrap(),
            change
        );
    }

    #[test]
    fn patch_preserves_unedited_fields() {
        let s = "xd10|tph13.5|tph22.5|vl123.45678901|nv|cm|otherA|";
        assert_eq!(
            patch(s, &[("tph1", "4".into()), ("cm", "Текст".into())]).unwrap(),
            "xd10|tph14|tph22.5|vl123.45678901|nv|cmТекст|otherA|"
        );
        assert!(patch(s, &[("cm", "a|vl123".into())]).is_err());
        assert!(patch(s, &[("vl", "5".into()), ("ms", "0".into())]).is_err());
    }
}
