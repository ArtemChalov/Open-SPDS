//! Native SPDS.NET type 11. The two vertices specify a local coordinate
//! system. Neither the length of the owner nor its Y is the plan elevation.
use super::*;
use crate::level::{
    series::{
        net::{field, flag, number, record},
        source::{self, data_record, patch},
    },
    style,
};
use ocs_plugin_api::{
    drawing::{DataValue, DrawingChange, DrawingObject, RecordValue, Shape},
    host::{
        document::acadrust::{objects::ObjectType, CadDocument},
        XRecordValue,
    },
};
use serde_json::{json, Value};

const APP: &str = "SPDS.NET";
const RECORD: &str = "spds.net.levelplanmark";
const STYLE:&str="tp11|id11|nmОтметка уровня на плане|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|bt2|ci256|lc1|pr3|ob0.9|mr0.75|ms0|sp0|an1|us1";
const TITLE: &str = "Отметка уровня на плане";
const INVALID: &str = "Проверьте параметры отметки на плане.";
const STALE: &str = "Отметка или стиль изменились. Откройте параметры заново.";
const MOVE: u64 = 21;
mod dialog;
pub(crate) use dialog::{dispatch, start};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::level) enum Border {
    Frame,
    Underline,
    Text,
}
impl Border {
    pub(in crate::level) const ALL: [Self; 3] = [Self::Frame, Self::Underline, Self::Text];
    pub(in crate::level) const LABELS: [&'static str; 3] =
        ["Рамка", "Подчёркивание", "Только текст"];
    fn decode(raw: &str) -> Option<Self> {
        match raw {
            "2" => Some(Self::Frame),
            "1" => Some(Self::Underline),
            "0" => Some(Self::Text),
            _ => None,
        }
    }
    fn code(self) -> &'static str {
        match self {
            Self::Frame => "2",
            Self::Underline => "1",
            Self::Text => "0",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Plan {
    pub(in crate::level) handle: Handle,
    origin: Pt,
    axis: XY,
    offset: f64,
    pub(in crate::level) style: String,
    pub(in crate::level) format: Format,
    pub(in crate::level) value: f64,
    pub(in crate::level) plus: bool,
    pub(in crate::level) border: Border,
    pub(in crate::level) mask: bool,
    pub(in crate::level) annotative: bool,
    pub(in crate::level) scale: f64,
    paper: f64,
    raw: String,
}
fn style_record(host: &dyn HostApi) -> Result<Option<String>, String> {
    let Ok(entries) = host.read_xrecord(&[], RECORD) else {
        return Ok(None);
    };
    if let [entry] = entries.as_slice() {
        if let XRecordValue::String(raw) = &entry.value {
            if entry.code == 1 && field(raw, "tp")? == "11" {
                return Ok(Some(raw.clone()));
            }
        }
    }
    Err("Неизвестный формат стиля отметки на плане.".into())
}
fn fresh(host: &dyn HostApi) -> Result<Plan, String> {
    let root = style_record(host)?;
    let s = root.as_deref().unwrap_or(STYLE);
    let fonts = Font::choices(host);
    let mut format = Format::load(host, &fonts, super::KEY);
    if host.read_xrecord(series::PATH, style::KEY).is_err() {
        let name = field(s, "ts")?;
        format.font = fonts
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
            .cloned()
            .ok_or("Стиль текста отметки не найден.")?;
        format.height = number(s, "th")?;
        format.digits = field(s, "pr")?.parse().map_err(|_| INVALID)?;
    }
    let m = Plan {
        handle: Handle::NULL,
        origin: [0.; 3],
        axis: [1., 0.],
        offset: number(s, "ob")?,
        style: field(s, "nm")?.into(),
        format,
        value: 0.,
        plus: true,
        border: Border::decode(field(s, "bt")?).ok_or(INVALID)?,
        mask: field(s, "ms")? == "1",
        annotative: field(s, "an")? == "1",
        scale: number(s, "us")?,
        paper: crate::frame::paper::active_factor(host),
        raw: s.into(),
    };
    m.validate()?;
    Ok(m)
}

pub(crate) fn read(doc: &CadDocument, e: &E) -> Option<Plan> {
    let E::LwPolyline(p) = e else { return None };
    p.common.extended_data.get_record(APP)?;
    let dict = p.common.xdictionary_handle?;
    let ObjectType::Dictionary(d) = doc.objects.get(&dict)? else {
        return None;
    };
    let ObjectType::XRecord(obj) = doc.objects.get(&d.get(RECORD)?)? else {
        return None;
    };
    let raw = record(obj)?;
    let [a, b] = p.vertices.as_slice() else {
        return None;
    };
    if obj.owner != dict
        || d.owner != p.common.handle
        || field(raw, "xd").ok()? != "11"
        || field(raw, "vr").ok()? != "2"
        || p.is_closed
        || p.normal != Vector3::UNIT_Z
        || p.elevation != 0.
        || p.constant_width != 0.
        || p.vertices
            .iter()
            .any(|v| v.bulge != 0. || v.start_width != 0. || v.end_width != 0.)
    {
        return None;
    }
    let id = field(raw, "si").ok()?;
    let s = doc
        .objects
        .values()
        .find_map(|o| {
            let ObjectType::XRecord(r) = o else {
                return None;
            };
            if r.name != RECORD {
                return None;
            }
            let s = record(r)?;
            (field(s, "tp").ok()? == "11" && field(s, "id").ok()? == id).then_some(s)
        })
        .unwrap_or(STYLE);
    let font_id = field(raw, "tps").ok()?.parse::<u64>().ok()?;
    let name = &doc
        .text_styles
        .iter()
        .find(|s| s.handle.value() == font_id)?
        .name;
    let font = Font::for_doc(doc).into_iter().find(|f| f.name == *name)?;
    let origin = [a.location.x, a.location.y, 0.];
    let m = Plan {
        handle: p.common.handle,
        origin,
        axis: [b.location.x - origin[0], b.location.y - origin[1]],
        offset: number(s, "ob").ok()?,
        style: field(s, "nm").ok()?.into(),
        format: Format {
            font,
            height: number(raw, "tph").ok()?,
            digits: field(raw, "pr").ok()?.parse().ok()?,
            link: p
                .common
                .extended_data
                .get_record(crate::extra::APP)
                .and_then(style::style_id),
        },
        value: number(raw, "vl").ok()?,
        plus: flag(raw, "sp").ok()?,
        border: Border::decode(field(raw, "bt").ok()?)?,
        mask: flag(raw, "ms").ok()?,
        annotative: flag(raw, "an").ok()?,
        scale: number(raw, "us").ok()?,
        paper: crate::frame::paper::annotation_factor(doc, p.common.owner_handle),
        raw: raw.into(),
    };
    m.validate().ok()?;
    Some(m)
}
pub(crate) fn load(host: &dyn HostApi, h: Handle) -> Option<Plan> {
    let doc = host.document();
    let e = doc.get_entity(h)?;
    if doc.layers.get(&e.common().layer)?.is_locked() {
        return None;
    }
    read(doc, e)
}
fn font_id(host: &dyn HostApi, m: &Plan) -> Result<u64, String> {
    host.document()
        .text_styles
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(&m.format.font.name))
        .map(|s| s.handle.value())
        .ok_or_else(|| "Стиль текста отсутствует в чертеже.".into())
}
impl Plan {
    fn validate(&self) -> Result<(), String> {
        if !valid(self.origin)
            || self.origin[2] != 0.
            || !(1e-8..=1e9).contains(&self.axis[0].hypot(self.axis[1]))
            || !(0.01..=1000.).contains(&self.format.height)
            || !(1..=4).contains(&self.format.digits)
            || !(0.01..=100000.).contains(&self.scale)
            || !(0.01..=100000.).contains(&self.factor())
            || !(0.0..=1000.).contains(&self.offset)
            || !(-1e9..=1e9).contains(&self.value)
        {
            return Err(INVALID.into());
        }
        Ok(())
    }
    fn factor(&self) -> f64 {
        if self.annotative {
            self.paper
        } else {
            1.
        }
    }
    fn label(&self) -> String {
        let text = self.format.value(self.value * 1000.);
        if self.plus && text.chars().any(|c| matches!(c, '1'..='9')) {
            text
        } else {
            text.trim_start_matches('+').into()
        }
    }
    fn shape(&self) -> Shape {
        let [x, y, _] = self.origin;
        Shape::Polyline {
            vertices: vec![
                [x, y, 0., 0., 0.],
                [x + self.axis[0], y + self.axis[1], 0., 0., 0.],
            ],
            closed: false,
            elevation: 0.,
            normal: [0., 0., 1.],
        }
    }
    pub(in crate::level) fn written(&self, h: &str) -> Option<(u64, Value)> {
        let owner = u64::from_str_radix(h, 16).ok().filter(|h| *h != 0)?;
        let mut item = self.graphics(None);
        item["owner"] = json!(h);
        Some((owner, item))
    }
    fn create(&self, host: &mut dyn HostApi) -> Result<(), String> {
        self.validate()?;
        let root = style_record(host)?;
        if root.as_deref().unwrap_or(STYLE) != self.raw {
            return Err(STALE.into());
        }
        let id = field(&self.raw, "id")?;
        self.format.font.ensure(host)?;
        let f = font_id(host, self)?;
        let raw = format!(
            "xd11|vr2|si{id}|vl{}|sp{}|pr{}|bt{}|ms{}|tph{}|tps{f}|tpr0|an{}|us{}",
            self.value,
            source::flag(self.plus),
            self.format.digits,
            self.border.code(),
            source::flag(self.mask),
            self.format.height,
            source::flag(self.annotative),
            self.scale
        );
        let mut changes = vec![];
        if root.is_none() {
            changes.push(DrawingChange::Record(data_record(
                RECORD,
                1,
                RecordValue::Text(self.raw.clone()),
            )));
        }
        let mut object = DrawingObject {
            shape: Some(self.shape()),
            layer: Some(host.document().header.current_layer_name.clone()),
            xdata: [(APP.into(), vec![DataValue::Text(APP.into())])].into(),
            records: vec![
                data_record("spds.net.app", 90, RecordValue::Int32(11)),
                data_record(RECORD, 1, RecordValue::Text(raw)),
            ],
            ..Default::default()
        };
        if let Some(id) = self.format.link {
            object.xdata.insert(
                crate::extra::APP.into(),
                vec![DataValue::Text(format!("LEVEL_STYLE:{id}"))],
            );
        }
        changes.push(DrawingChange::Create(object));
        source::write(host, TITLE, changes, &[source::Written::Plan(self)])
    }
}

pub(in crate::level) fn update(
    host: &mut dyn HostApi,
    edits: &[(Plan, Plan)],
) -> Result<(), String> {
    source::update_group(host, TITLE, &[], edits)
}
impl Plan {
    pub(crate) fn base(&self) -> Pt {
        self.origin
    }
    pub(crate) fn datum(&self) -> f64 {
        self.origin[1] - self.value * 1000.
    }
    pub(crate) fn aligned(&self, x: f64, zero: Option<f64>) -> Self {
        let mut next = self.clone();
        if let Some(y) = zero {
            next.value = (self.origin[1] - y) / 1000.;
        } else {
            next.origin[0] = x;
        }
        next
    }
    pub(in crate::level) fn change(
        &self,
        host: &dyn HostApi,
        next: &Plan,
    ) -> Result<Option<DrawingChange>, String> {
        let m = self;
        next.validate()?;
        if m.handle != next.handle || load(host, m.handle).as_ref() != Some(m) {
            return Err(STALE.into());
        }
        let mut fields = Vec::new();
        macro_rules! put {
            ($name:literal,$old:expr,$new:expr) => {
                if $old != $new {
                    fields.push(($name, $new.to_string()))
                }
            };
        }
        put!("vl", m.value, next.value);
        put!("pr", m.format.digits, next.format.digits);
        put!("tph", m.format.height, next.format.height);
        put!("sp", source::flag(m.plus), source::flag(next.plus));
        put!("ms", source::flag(m.mask), source::flag(next.mask));
        put!(
            "an",
            source::flag(m.annotative),
            source::flag(next.annotative)
        );
        put!("bt", m.border.code(), next.border.code());
        put!("us", m.scale, next.scale);
        if m.format.font.name != next.format.font.name {
            fields.push(("tps", font_id(host, next)?.to_string()));
        }
        let moved = m.origin != next.origin;
        if fields.is_empty() && !moved {
            return Ok(None);
        }
        let mut object = DrawingObject {
            handle: Some(format!("{:X}", m.handle.value())),
            shape: moved.then(|| next.shape()),
            ..Default::default()
        };
        if !fields.is_empty() {
            object.records.push(data_record(
                RECORD,
                1,
                RecordValue::Text(patch(&m.raw, &fields)?),
            ));
        }
        Ok(Some(DrawingChange::Update(object)))
    }
}

// The same paper-space layout feeds the overlay, the preview and the insertion grip.
struct Layout {
    frame: [XY; 4],
    edges: Vec<[XY; 2]>,
    center: XY,
    label: String,
    height: f64,
}
impl Plan {
    fn layout(&self) -> Layout {
        let label = self.label();
        let h = self.format.height * self.scale;
        let ink = self.format.font.measure(&label, h);
        let width = ink.width + 0.2 * h;
        let pad = self.offset * self.scale;
        let left = -pad;
        let right = width + pad;
        let bottom = -pad;
        let top = 1.2 * h + pad;
        let a = [left, bottom];
        let b = [right, bottom];
        let c = [right, top];
        let d = [left, top];
        let edges = match self.border {
            Border::Frame => vec![[a, b], [b, c], [c, d], [d, a]],
            Border::Underline => vec![[a, b]],
            Border::Text => vec![],
        };
        Layout {
            frame: [a, b, c, d],
            edges,
            center: [width * 0.5 + ink.offset, h * 0.5],
            height: h,
            label,
        }
    }
    fn angle(&self) -> f64 {
        self.axis[1].atan2(self.axis[0])
    }
    fn point(&self, [x, y]: XY, paper: bool) -> Pt {
        let (s, c) = self.angle().sin_cos();
        let [u, v, z] = if paper { [0.; 3] } else { self.origin };
        let k = if paper { 1. } else { self.factor() };
        [u + k * (x * c - y * s), v + k * (x * s + y * c), z]
    }
    pub(crate) fn graphics(&self, rev: Option<u64>) -> Value {
        let l = self.layout();
        let pt = |p| self.point(p, self.annotative);
        let mut parts: Vec<_> = l
            .edges
            .iter()
            .map(|[a, b]| json!({"kind":"line","a":pt(*a),"b":pt(*b)}))
            .collect();
        if self.mask {
            // Поле то же, что у рамки. В аннотативной отметке все части
            // масштабируются редактором относительно одной точки привязки.
            parts.push(json!({"kind":"wipeout","points":l.frame.map(pt)}));
        }
        parts.push(json!({"kind":"text","at":pt(l.center),"value":l.label,"height":l.height,
            "style":self.format.font.name,"rotation_deg":self.angle().to_degrees(),"anchor":"middle_center",
            "width_factor":self.format.font.factor}));
        // Единичный отрезок хранит точку вставки и направление текста.
        // На плане выводим только оформление, не меняя полилинию в DWG.
        let mut args =
            json!({"owner":format!("{:X}",self.handle.value()),"mode":"replace","parts":parts});
        if let Some(rev) = rev {
            args["expected_rev"] = json!(rev);
        }
        if self.annotative {
            args["paper_anchor"] = json!(self.origin);
        }
        args
    }
    pub(crate) fn grip_points(&self) -> Vec<PluginGripBased> {
        let grip = PluginGripBased {
            grip: PluginGrip {
                grip_id: MOVE,
                point: self.origin,
                anchor: Some(self.handle),
                axis: None,
                xy_plane: true,
                shape: PluginGripShape::Square,
            },
            drafting_base: Some(self.origin),
        };
        vec![grip]
    }
    pub(crate) fn accepts(&self, e: &CustomGripEvent) -> bool {
        e.anchor == Some(self.handle) && e.grip_id == MOVE
    }
    fn at(&self, p: Pt) -> Self {
        Self {
            origin: [p[0], p[1], 0.],
            ..self.clone()
        }
    }
    pub(crate) fn preview(&self, p: Pt) -> Vec<PreviewWire> {
        if !valid(p) {
            return vec![];
        }
        let m = self.at(p);
        let l = m.layout();
        let mut wires: Vec<_> = l
            .edges
            .iter()
            .map(|[a, b]| PreviewWire::line(m.point(*a, false), m.point(*b, false), None))
            .collect();
        let mut text = m.format.font.preview_text(&l.label, [0.; 3], l.height);
        for wire in &mut text {
            if let PreviewWire::Polyline { points, .. } = wire {
                for v in points {
                    *v = m.point([v[0], v[1]], false);
                }
            }
        }
        wires.extend(text);
        wires
    }
    pub(crate) fn commit(&self, host: &mut dyn HostApi, p: Pt) -> Result<(), String> {
        update(host, &[(self.clone(), self.at(p))])
    }
}

pub(in crate::level) fn linked_updates(
    host: &dyn HostApi,
    previous: &style::Style,
    current: &style::Style,
) -> Vec<(Plan, Plan)> {
    let format = current.format(&Font::choices(host));
    host.document()
        .model_space_entities()
        .filter_map(|e| {
            let id = e
                .common()
                .extended_data
                .get_record(crate::extra::APP)
                .and_then(style::style_id)?;
            if id != current.id {
                return None;
            }
            let m = load(host, e.common().handle)?;
            let mut next = m.clone();
            if previous.height != current.height {
                next.format.height = format.height;
            }
            if previous.digits != current.digits {
                next.format.digits = format.digits;
            }
            if previous.font != current.font {
                next.format.font = format.font.clone();
            }
            (next != m).then_some((m, next))
        })
        .collect()
}

#[test]
fn rotated_mask_tracks_frame_and_scale() {
    for border in Border::ALL {
        let m = Plan {
            handle: Handle::new(1),
            origin: [50., 80., 0.],
            axis: [0., 1.],
            offset: 0.9,
            style: String::new(),
            format: Format {
                link: None,
                height: 3.5,
                font: Font::standard(),
                digits: 3,
            },
            value: 3.6,
            plus: true,
            border,
            mask: false,
            annotative: false,
            scale: 1.25,
            paper: 100.,
            raw: String::new(),
        };
        let visible = m.layout().edges.len() + 1;
        for annotative in [true, false] {
            let mut mark = m.clone();
            mark.annotative = annotative;
            mark.mask = true;
            let enabled = mark.graphics(None);
            let items = enabled["parts"].as_array().unwrap();
            let polygon = &items[visible - 1];
            assert_eq!(items.len(), visible + 1);
            assert_eq!(polygon["kind"], "wipeout");
            assert!(polygon.get("color").is_none());
            let pts = polygon["points"].as_array().unwrap();
            assert_eq!(pts.len(), 4);
            assert!((pts[0][0].as_f64().unwrap() - pts[1][0].as_f64().unwrap()).abs() < 1e-10);
            assert!((pts[1][1].as_f64().unwrap() - pts[2][1].as_f64().unwrap()).abs() < 1e-10);
            if mark.border == Border::Frame {
                for i in 0..4 {
                    assert_eq!(items[i]["a"], pts[i]);
                    assert_eq!(items[i]["b"], pts[(i + 1) % 4]);
                }
            }
            assert_eq!(enabled.get("paper_anchor").is_some(), annotative);
            mark.mask = false;
            let disabled = mark.graphics(None);
            let plain = disabled["parts"].as_array().unwrap();
            assert_eq!(plain.len(), visible);
            assert_eq!(plain.last(), items.last());
            assert!(plain.iter().all(|p| p["kind"] != "wipeout"));
        }
    }
}
