//! Импорт полилиний SPDS.NET. Читаем XRecord из словаря конкретной
//! полилинии, не из одноимённого стиля в словаре всего чертежа.
use super::*;
use ocs_plugin_api::host::{
    document::acadrust::{objects::ObjectType, CadDocument},
    XRecordValue,
};

pub(super) const KEY: &str = "spds.net.levelmark";
const INVALID: &str = "Неизвестный формат отметки SPDS.NET. Копия не создана.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Net {
    // px, py — общая точка отсчёта серии, не первая вершина полилинии.
    #[serde(skip)]
    pub base: [f64; 2],
    #[serde(default = "unit_scale")]
    pub symbol_scale: f64,
    pub arrow: f64,
    #[serde(default = "default_extension")]
    pub extension: f64,
    pub small: f64,
    pub rise: f64,
    pub measure: f64,
    pub plus: bool,
    pub annotative: bool,
    pub style: String,
    pub replacement: String,
    #[serde(skip)]
    pub note: String,
}

fn unit_scale() -> f64 {
    1.
}

// Бумажная длина выступа для блоков и стилей без le.
fn default_extension() -> f64 {
    1.5
}

impl Net {
    pub(crate) fn valid(&self) -> bool {
        valid([self.base[0], self.base[1], 0.])
            && (0.01..=100000.).contains(&self.symbol_scale)
            && (0.01..=1000.).contains(&self.arrow)
            && (0.0..=1000.).contains(&self.extension)
            && (0.01..=1000.).contains(&self.small)
            && (0.01..=1000.).contains(&self.rise)
            && (1e-9..=1e6).contains(&self.measure)
            && [&self.note, &self.replacement, &self.style]
                .iter()
                .all(|s| s.chars().count() <= 96 && !s.chars().any(char::is_control))
    }
}

pub(in crate::level) fn field<'a>(s: &'a str, key: &str) -> Result<&'a str, String> {
    let mut parts = s.split('|').filter_map(|v| v.strip_prefix(key));
    let value = parts.next().ok_or(INVALID)?;
    if parts.next().is_some() {
        return Err(INVALID.into());
    }
    Ok(value)
}
pub(in crate::level) fn number(s: &str, key: &str) -> Result<f64, String> {
    field(s, key)?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| INVALID.into())
}
pub(in crate::level) fn flag(s: &str, key: &str) -> Result<bool, String> {
    match field(s, key)? {
        "True" => Ok(true),
        "False" => Ok(false),
        _ => Err(INVALID.into()),
    }
}
pub(in crate::level) fn record(
    r: &ocs_plugin_api::host::document::acadrust::objects::XRecord,
) -> Option<&str> {
    if !r.entries_complete || r.entries.len() != 1 || r.entries[0].code != 1 {
        return None;
    }
    match &r.entries[0].value {
        XRecordValue::String(s) => Some(s),
        _ => None,
    }
}

pub(crate) fn read(doc: &CadDocument, e: &E) -> Result<Option<Mark>, String> {
    let E::LwPolyline(p) = e else { return Ok(None) };
    let Some(dict) = p.common.xdictionary_handle else {
        return Ok(None);
    };
    let Some(ObjectType::Dictionary(d)) = doc.objects.get(&dict) else {
        return Ok(None);
    };
    let Some(id) = d.get(KEY) else {
        return Ok(None);
    };
    let Some(ObjectType::XRecord(r)) = doc.objects.get(&id) else {
        return Err(INVALID.into());
    };
    let text = record(r).ok_or(INVALID)?;
    if r.owner != dict
        || d.owner != p.common.handle
        || field(text, "xd")? != "10"
        || field(text, "vr")? != "2"
    {
        return Err(INVALID.into());
    }
    let [a, b] = p.vertices.as_slice() else {
        return Err(INVALID.into());
    };
    let (x, y) = (a.location.x, a.location.y);
    let dx = b.location.x - x;
    if p.is_closed
        || p.normal != Vector3::UNIT_Z
        || p.elevation != 0.
        || p.constant_width != 0.
        || p.vertices
            .iter()
            .any(|v| v.bulge != 0. || v.start_width != 0. || v.end_width != 0.)
        || (b.location.y - y).abs() > 1e-6
        // SPDS.NET stores an arrow at the origin as two coincident vertices.
        // Keep both points unmodified. This is independent of the displayed value.
        || (a.location != b.location && dx.abs() < 1e-6)
        || !valid([x, y, b.location.x])
    {
        return Err(INVALID.into());
    }
    let style_id = field(text, "si")?;
    let (style, extension) = doc
        .objects
        .values()
        .find_map(|obj| {
            let ObjectType::XRecord(rec) = obj else {
                return None;
            };
            if rec.name != KEY {
                return None;
            }
            let s = record(rec)?;
            if field(s, "tp").ok()? != "10" || field(s, "id").ok()? != style_id {
                return None;
            }
            let extension = number(s, "le")
                .ok()
                .filter(|v| (0.0..=1000.).contains(v))
                .unwrap_or_else(default_extension);
            Some((field(s, "nm").ok()?, extension))
        })
        .ok_or(INVALID)?;
    let font_id = field(text, "tps1")?.parse::<u64>().map_err(|_| INVALID)?;
    let name = &doc
        .text_styles
        .iter()
        .find(|f| f.handle.value() == font_id)
        .ok_or(INVALID)?
        .name;
    let font = Font::for_doc(doc)
        .into_iter()
        .find(|f| f.name == *name)
        .ok_or(INVALID)?;
    let digits = field(text, "pr")?.parse::<usize>().map_err(|_| INVALID)?;
    let height = number(text, "tph1")?;
    let up = match field(text, "dr")? {
        "3" => true,
        "4" => false,
        _ => return Err(INVALID.into()),
    };
    let measure = number(text, "ms")?;
    let net = Net {
        base: [number(text, "px")?, number(text, "py")?],
        symbol_scale: number(text, "us")?,
        arrow: number(text, "ah")?,
        extension,
        small: number(text, "tph2")?,
        rise: number(text, "ht")?,
        measure: if (measure - 0.001).abs() < 1e-10 {
            0.001
        } else {
            measure
        },
        plus: flag(text, "sp")?,
        annotative: flag(text, "an")?,
        style: style.into(),
        replacement: field(text, "nv")?.into(),
        note: field(text, "cm")?.into(),
    };
    let scale = if net.annotative {
        1. / doc.header.annotation_scale_value
    } else {
        1.
    };
    // Сохранённое значение vl может отличаться от Y - py. Сохраняем
    // показание и положение, калибруя локальный ноль импортированного блока.
    let zero = y - number(text, "vl")?;
    if !net.valid()
        || !(1..=4).contains(&digits)
        || !(0.01..=100000.).contains(&scale)
        || !(0.01..=1000.).contains(&height)
        || !valid([zero, x, y])
    {
        return Err(INVALID.into());
    }
    Ok(Some(Mark {
        handle: p.common.handle,
        origin: [x, y, p.elevation],
        data: Data {
            block_rise: None,
            zero,
            dx,
            up,
            scale,
            digits,
            net: Some(net),
        },
        format: Format {
            height,
            font,
            digits,
            link: p
                .common
                .extended_data
                .get_record(crate::extra::APP)
                .and_then(crate::level::style::style_id),
        },
    }))
}

impl Mark {
    pub(crate) fn imported_geometry(&self) -> Level {
        let mut g = self.geometry();
        g.handle = self.handle;
        g
    }
}

#[cfg(test)]
pub(crate) fn fixture(name: &str, y: f64) -> (Vec<E>, Insert) {
    fixture_mark(y).block(name)
}

#[cfg(test)]
pub(super) fn fixture_mark(y: f64) -> Mark {
    let n = Net {
        base: [0., 0.],
        symbol_scale: 1.,
        arrow: 3.,
        extension: default_extension(),
        small: 2.5,
        rise: 7.,
        measure: 0.001,
        plus: true,
        annotative: true,
        style: "Отметка уровня".into(),
        replacement: String::new(),
        note: String::new(),
    };
    Mark {
        handle: Handle::NULL,
        origin: [0., y, 0.],
        format: Format {
            font: Font::standard(),
            height: 3.5,
            digits: 3,
            link: None,
        },
        data: Data {
            block_rise: None,
            zero: 0.,
            dx: 750.,
            up: y == 0.,
            scale: 75.,
            digits: 3,
            net: Some(n),
        },
    }
}
