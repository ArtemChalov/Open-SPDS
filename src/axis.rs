//! Прямые и дуговые оси SPDS.NET. В DWG остаётся одна полилиния.
//! Вершины задают строительную длину, выступы в неё не входят.
use crate::{
    extra::style,
    level::series::{
        net::{field, flag, number, record},
        source::{self, data_record, patch, Written},
    },
    tools::metrics::Font,
};
use ocs_plugin_api::{
    drawing::{DataValue, DrawingChange, DrawingObject, ObjectColor, RecordValue, Shape},
    host::{
        document::acadrust::{objects::ObjectType, types::Vector3, CadDocument},
        EntityType as E, Handle, HostApi, XRecordEntry, XRecordValue,
    },
};
pub(crate) mod catalog;
mod command;
pub(crate) mod editor;
pub(crate) mod grid;
pub(crate) mod layout;
mod properties;
#[cfg(test)]
mod tests;
pub(crate) use command::{dispatch, edit};
pub(crate) use properties::{edit_property, section};

type Pt = [f64; 3];
const TITLE: &str = "Отдельная ось";
const APP: &str = "SPDS.NET";
const ARC: &str = "spds.net.axisarc";
const KEY: &str = "spds.net.axisline";
const STYLE: &str = "spds.net.axisstyle";

const DEFAULT: &str = "tp1|id1|nmОтдельная ось|th3.5|tsGOST-2.304_Type-B|fb5|fe10|ib5|ie15|f010|rd5|as3|a10|a20|ln*Текущий*|lc1|cm192|ci256|an1|us1|";
const INVALID: &str = "Проверьте параметры оси СПДС.";
const STALE: &str = "Ось или стиль изменились. Повторите правку.";

#[derive(Clone, Debug, PartialEq)]
struct End {
    extension: f64,
    reach: f64,
    angle: f64, // радианы
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Axis {
    handle: Handle,
    points: [Pt; 2],
    bulge: f64,
    name: String,
    both: bool,
    ends: [End; 2],
    radius: f64,
    height: f64,
    font: Font,
    annotative: bool,
    scale: f64,
    paper: f64,
    style: String,
    raw: String,
}
fn valid(p: Pt) -> bool {
    p[2] == 0. && p.iter().all(|v| v.abs() <= 1e12)
}
fn fresh(host: &dyn HostApi) -> Result<Axis, String> {
    let list = catalog::Catalog::load(host.document())?;
    from_style(host, list.current(), true)
}
fn from_style(host: &dyn HostApi, raw: &str, local: bool) -> Result<Axis, String> {
    let style = raw.to_string();
    let pref = if local && catalog::id(raw) == "1" {
        style::current(crate::AXIS)
    } else {
        Default::default()
    };
    let doc = host.document();
    let font = pref
        .font(doc)
        .unwrap_or(field(&style, "ts").map_err(|_| INVALID)?.into());
    let n = |key| number(&style, key).map_err(|_| INVALID);
    let m = Axis {
        handle: Handle::NULL,
        points: [[0.; 3], [0., -1., 0.]],
        bulge: 0.,
        name: "1".into(),
        both: false,
        ends: [
            End {
                extension: n("fb")?,
                reach: n("ib")?,
                angle: n("a1")?.to_radians(),
            },
            End {
                extension: n("fe")?,
                reach: n("ie")?,
                angle: n("a2")?.to_radians(),
            },
        ],
        radius: n("rd")?,
        height: n("th")?,
        font: Font::choices(host)
            .into_iter()
            .find(|f| f.name.eq_ignore_ascii_case(&font))
            .ok_or("Стиль текста оси отсутствует в чертеже.")?,
        // Явный масштаб активного локального стиля фиксирует оформление в модели.
        annotative: pref.fixed_scale().is_none()
            && field(&style, "an").map_err(|_| INVALID)? == "1",
        scale: pref.fixed_scale().unwrap_or(n("us")?),
        paper: crate::frame::paper::active_factor(host),
        style,
        raw: String::new(),
    };
    m.validate()?;
    Ok(m)
}

// Один владелец, одна запись данных и проверенный идентификатор класса.
fn owner<'a>(
    doc: &'a CadDocument,
    e: &E,
    key: &str,
    class_id: i32,
) -> Option<([Pt; 2], f64, &'a str)> {
    let E::LwPolyline(p) = e else { return None };
    p.common.extended_data.get_record(APP)?;
    let dict = p.common.xdictionary_handle?;
    let ObjectType::Dictionary(d) = doc.objects.get(&dict)? else {
        return None;
    };
    let ObjectType::XRecord(obj) = doc.objects.get(&d.get(key)?)? else {
        return None;
    };
    let ObjectType::XRecord(class) = doc.objects.get(&d.get("spds.net.app")?)? else {
        return None;
    };
    let raw = record(obj)?;
    let [a, b] = p.vertices.as_slice() else {
        return None;
    };
    if !class.entries_complete
        || obj.owner != dict
        || class.owner != dict
        || d.owner != p.common.handle
        || !matches!(
            class.entries.as_slice(),
            [XRecordEntry {
                code: 90,
                value: XRecordValue::Int32(n)
            }] if *n == class_id
        )
        || b.bulge != 0.
        || !a.bulge.is_finite()
        || (a.bulge != 0.) != (class_id == 2)
        || p.is_closed
        || p.normal != Vector3::UNIT_Z
        || p.elevation != 0.
        || p.constant_width != 0.
        || p.vertices
            .iter()
            .any(|v| v.start_width != 0. || v.end_width != 0.)
    {
        return None;
    }
    let pts = [a, b].map(|v| [v.location.x, v.location.y, 0.]);
    if !pts.iter().copied().all(valid) {
        return None;
    }
    Some((pts, a.bulge, raw))
}
pub(crate) fn read(doc: &CadDocument, e: &E) -> Option<Axis> {
    let (points, bulge, raw) = owner(doc, e, KEY, 1).or_else(|| owner(doc, e, ARC, 2))?;
    decode(doc, e.common().handle, points, bulge, raw)
}
fn decode(
    doc: &CadDocument,
    handle: Handle,
    points: [Pt; 2],
    bulge: f64,
    raw: &str,
) -> Option<Axis> {
    let arc = bulge != 0.;
    if field(raw, "ver").ok()? != "2" || field(raw, "xd").ok()? != if arc { "2" } else { "1" } {
        return None;
    }
    // До проверки других видов маркеров не выдаём их за одиночные.
    for key in ["m0", "m2", "m3"] {
        if flag(raw, key).ok()? {
            return None;
        }
    }
    if arc && flag(raw, "m1").ok()? {
        return None;
    }
    for key in ["tp1", "ts1"] {
        if !field(raw, key).ok()?.is_empty() {
            return None;
        }
    }
    if field(raw, "ms0").ok()? != "0"
        || field(raw, "t1").ok()? != "0"
        || number(raw, "tpr").ok()? != 0.
    {
        return None;
    }
    let id = field(raw, "si").ok()?;
    let style = catalog::find(doc, id)?;
    let font_id = field(raw, "tps").ok()?.parse::<u64>().ok()?;
    let name = &doc
        .text_styles
        .iter()
        .find(|f| f.handle.value() == font_id)?
        .name;
    let n = |key| number(raw, key).ok();
    let m = Axis {
        handle,
        points,
        bulge,
        name: field(raw, "tn1").ok()?.into(),
        both: flag(raw, "mb").ok()?,
        ends: [
            End {
                extension: n(if arc { "so" } else { "bf" })?,
                reach: n("ib")?,
                angle: n("mab")?,
            },
            End {
                extension: n(if arc { "eo" } else { "ef" })?,
                reach: n("ie")?,
                angle: n("mae")?,
            },
        ],
        radius: number(style, "rd").ok()?,
        height: n("tph")?,
        font: Font::for_doc(doc).into_iter().find(|f| f.name == *name)?,
        annotative: flag(raw, "an").ok()?,
        scale: n("us")?,
        paper: doc.get_entity(handle).map_or_else(
            || 1. / doc.header.annotation_scale_value,
            |e| crate::frame::paper::annotation_factor(doc, e.common().owner_handle),
        ),
        style: style.into(),
        raw: raw.into(),
    };
    m.validate().ok()?;
    Some(m)
}
pub(crate) fn load(host: &dyn HostApi, h: Handle) -> Option<Axis> {
    let doc = host.document();
    let e = doc.get_entity(h)?;
    if doc.layers.get(&e.common().layer)?.is_locked() {
        return None;
    }
    read(doc, e)
}
impl Axis {
    fn key(&self) -> &'static str {
        if self.bulge == 0. {
            KEY
        } else {
            ARC
        }
    }
    fn axis_record(&self, text: String) -> ocs_plugin_api::drawing::DataRecord {
        data_record(self.key(), 1, RecordValue::Text(text))
    }
    fn factor(&self) -> f64 {
        self.scale * if self.annotative { self.paper } else { 1. }
    }
    fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 64
            || self.name.contains('|')
            || self.name.chars().any(char::is_control)
        {
            return Err("Введите марку оси до 64 знаков без | и переносов строк.".into());
        }
        let [a, b] = self.points;
        if !self.bulge.is_finite()
            || (self.bulge != 0. && !(1e-10..=1e10).contains(&self.bulge.abs()))
            || !valid(a)
            || !valid(b)
            || !(1e-8..=1e12).contains(&(b[0] - a[0]).hypot(b[1] - a[1]))
            || !(0.01..=1000.).contains(&self.radius)
            || !(0.01..=1000.).contains(&self.height)
            || !(0.0..=1e10).contains(&self.paper)
            || self.paper == 0.
            || !(0.01..=100000.).contains(&self.scale)
            || !(1e-8..=1e10).contains(&self.factor())
            || self.ends.iter().any(|e| {
                !(0.0..=10000.).contains(&e.extension)
                    || !(0.0..=10000.).contains(&e.reach)
                    || !(0.0..=45.000001).contains(&e.angle.to_degrees().abs())
            })
        {
            return Err(INVALID.into());
        }
        Ok(())
    }
    fn font_id(&self, host: &dyn HostApi) -> Result<u64, String> {
        host.document()
            .text_styles
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(&self.font.name))
            .map(|s| s.handle.value())
            .ok_or_else(|| "Стиль текста оси не найден.".into())
    }
    fn encode(&self, font: u64) -> Result<String, String> {
        let id = field(&self.style, "id").map_err(|_| INVALID)?;
        let arrow = number(&self.style, "as").map_err(|_| INVALID)?;
        let offset = number(&self.style, "f0").map_err(|_| INVALID)?;
        let [a, b] = &self.ends;
        let (xd, extra, start, end, off) = if self.bulge == 0. {
            ("1", "", "bf", "ef", "f0")
        } else {
            ("2", "m1False|", "so", "eo", "o0")
        };
        Ok(format!("ver2|xd{xd}|si{id}|r0{}|as{arrow}|tp0|tp1|tp2|tp3|tn0|tn1{}|tn2|tn3|ts0|ts1|ts2|ts3|tph{}|tps{font}|tpr0|m0False|{extra}m2False|m3False|mb{}|ms00|t00|t10|t20|t30|{start}{}|{end}{}|{off}{offset}|ib{}|ie{}|mab{}|mae{}|an{}|us{}",
            self.radius,self.name,self.height,source::flag(self.both),a.extension,b.extension,a.reach,b.reach,a.angle,b.angle,source::flag(self.annotative),self.scale))
    }
    fn object(
        &self,
        host: &mut dyn HostApi,
    ) -> Result<(Vec<DrawingChange>, DrawingObject), String> {
        self.validate()?;
        let list = catalog::Catalog::load(host.document())?;
        if !list.styles.contains(&self.style) {
            return Err(STALE.into());
        }
        let pref = if catalog::id(&self.style) == "1" {
            style::current(crate::AXIS)
        } else {
            Default::default()
        };
        let layer = catalog::layer(host.document(), &self.style)?
            .unwrap_or_else(|| pref.layer(host.document()));
        let color = pref
            .color_index()
            .map(ObjectColor::Index)
            .unwrap_or(catalog::color(&self.style)?);
        if host
            .document()
            .layers
            .get(&layer)
            .is_none_or(|l| l.is_locked())
        {
            return Err("Выберите разблокированный слой для оси.".into());
        }
        self.font.ensure(host)?;
        let font = self.font_id(host)?;
        let raw = self.encode(font)?;
        let linetype = style::axis_type(host)?;
        let mut changes = vec![];
        if !list.stored {
            changes.push(list.record());
        }
        let object = DrawingObject {
            layer: Some(layer),
            color: Some(color),
            linetype: Some(linetype),
            linetype_scale: Some(1.),
            shape: Some(Shape::Polyline {
                vertices: vertices(self.points, self.bulge),
                closed: false,
                elevation: 0.,
                normal: [0., 0., 1.],
            }),
            xdata: [(APP.into(), vec![DataValue::Text(APP.into())])].into(),
            records: vec![
                data_record(
                    "spds.net.app",
                    90,
                    RecordValue::Int32(if self.bulge == 0. { 1 } else { 2 }),
                ),
                self.axis_record(raw),
            ],
            ..Default::default()
        };
        Ok((changes, object))
    }
    fn create(&self, host: &mut dyn HostApi) -> Result<(), String> {
        if catalog::Catalog::load(host.document())?.current() != self.style {
            return Err(STALE.into());
        }
        let (mut changes, object) = self.object(host)?;
        changes.push(DrawingChange::Create(object));
        source::write(
            host,
            if self.bulge == 0. {
                TITLE
            } else {
                "Дуговая ось"
            },
            changes,
            &[Written::Axis(self)],
        )
    }
    fn changed_record(&self, next: &Self, font: Option<u64>) -> Result<String, String> {
        let mut changes = vec![];
        macro_rules! put {
            ($key:literal,$a:expr,$b:expr) => {
                if $a != $b {
                    changes.push(($key, ($b).to_string()))
                }
            };
        }
        if catalog::id(&self.style) != catalog::id(&next.style) {
            changes.push(("si", catalog::id(&next.style).to_owned()));
            changes.push(("r0", next.radius.to_string()));
            for key in ["as", "f0"] {
                changes.push((
                    if key == "f0" && self.bulge != 0. {
                        "o0"
                    } else {
                        key
                    },
                    catalog::get(&next.style, key)?.to_owned(),
                ));
            }
        }
        put!("tn1", self.name, next.name);
        put!("mb", source::flag(self.both), source::flag(next.both));
        put!("tph", self.height, next.height);
        put!(
            "an",
            source::flag(self.annotative),
            source::flag(next.annotative)
        );
        put!("us", self.scale, next.scale);
        for (i, (ext, reach, angle)) in [
            (if self.bulge == 0. { "bf" } else { "so" }, "ib", "mab"),
            (if self.bulge == 0. { "ef" } else { "eo" }, "ie", "mae"),
        ]
        .into_iter()
        .enumerate()
        {
            let (a, b) = (&self.ends[i], &next.ends[i]);
            for (key, old, new) in [
                (ext, a.extension, b.extension),
                (reach, a.reach, b.reach),
                (angle, a.angle, b.angle),
            ] {
                if old != new {
                    changes.push((key, new.to_string()))
                }
            }
        }
        if let Some(id) = font {
            changes.push(("tps", id.to_string()))
        }
        patch(&self.raw, &changes).map_err(|_| INVALID.into())
    }
}
fn vertices(points: [Pt; 2], bulge: f64) -> Vec<[f64; 5]> {
    let [a, b] = points;
    vec![[a[0], a[1], bulge, 0., 0.], [b[0], b[1], 0., 0., 0.]]
}
fn update(host: &mut dyn HostApi, edits: &[(Axis, Axis)]) -> Result<(), String> {
    let mut changes = vec![];
    let mut owners = vec![];
    for (old, new) in edits {
        new.validate()?;
        if load(host, old.handle).as_ref() != Some(old) {
            return Err(STALE.into());
        }
    }
    for (old, new) in edits {
        if old == new {
            continue;
        }
        let reassigned = catalog::id(&old.style) != catalog::id(&new.style);
        let (layer, color) = if reassigned {
            if catalog::find(host.document(), catalog::id(&new.style)) != Some(new.style.as_str()) {
                return Err(STALE.into());
            }
            (
                catalog::layer(host.document(), &new.style)?,
                Some(catalog::color(&new.style)?),
            )
        } else {
            (None, None)
        };
        let font = if old.font != new.font {
            new.font.ensure(host)?;
            Some(new.font_id(host)?)
        } else {
            None
        };
        let raw = old.changed_record(new, font)?;
        changes.push(DrawingChange::Update(DrawingObject {
            layer,
            color,
            handle: Some(format!("{:X}", old.handle.value())),
            shape: (old.points != new.points || old.bulge != new.bulge).then(|| Shape::Polyline {
                vertices: vertices(new.points, new.bulge),
                closed: false,
                elevation: 0.,
                normal: [0., 0., 1.],
            }),
            records: vec![new.axis_record(raw)],
            ..Default::default()
        }));
        owners.push(Written::Axis(new));
    }
    source::write(host, TITLE, changes, &owners)
}

// При назначении стиля оставляем марку, вторую сторону и индивидуальные углы.
fn assign(host: &dyn HostApi, axis: &Axis, target: &str) -> Result<Axis, String> {
    if axis.style == target {
        return Ok(axis.clone());
    }
    let template = from_style(host, target, false)?;
    let mut next = axis.clone();
    for (end, source) in next.ends.iter_mut().zip(template.ends) {
        end.extension = source.extension;
        end.reach = source.reach;
    }
    next.style = template.style;
    next.radius = template.radius;
    next.height = template.height;
    next.font = template.font;
    next.annotative = template.annotative;
    next.scale = template.scale;
    Ok(next)
}
