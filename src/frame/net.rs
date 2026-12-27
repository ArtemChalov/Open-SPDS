//! На диске остаётся один открытый контур с повтором начальной точки.
//! Ссылки на четыре вставки в xd19 записаны десятичными числами.
use super::*;
use crate::{
    axis::catalog::{self, Catalog},
    level::series::{
        net::{field, number, record},
        source::{self, data_record},
    },
};
use ocs_plugin_api::{
    drawing::{DrawingChange, RecordValue},
    host::{
        document::acadrust::{
            objects::ObjectType,
            xdata::{ExtendedDataRecord, XDataValue},
        },
        Document, Handle, XRecordValue,
    },
};
use serde_json::{json, Value};

pub(crate) const KEYS: [&str; 3] = [
    "spds.net.format",
    "spds.net.basicinscription",
    "spds.net.technotes",
];
pub(crate) const BASE:[&str;3]=[
 "tp19|id20|nmФормат|ln*Текущий*|lc1|cm192|ci256|ol15|il60|cb|mt1|fv4|or1|",
 "tp20|id21|nmОсновная надпись|ln*Текущий*|lc1|cm192|ci256|",
 "tp22|id22|nmТехнические надписи|ln*Текущий*|cm192|ci256|lc1|th3.5|tsGOST-2.304_Type-B|an1|us1|",
];
const APP: &str = "SPDS.NET";
const KIND: &str = "spds.net.app";
const NOTES: &str = "spds.net.basicnotes";
pub(crate) fn load(doc: &Document, i: usize) -> Result<Catalog, String> {
    Catalog::load_slot(doc, 20 + i, BASE[i])
}
pub(crate) fn defaults(doc: &Document) -> Result<Vec<DrawingChange>, String> {
    let mut changes = vec![];
    for i in 0..3 {
        let c = load(doc, i)?;
        if !c.stored {
            changes.push(c.record());
        }
        if i == 0 {
            changes.extend(c.missing_defaults());
        }
    }
    Ok(changes)
}
pub(crate) fn appearance(
    doc: &Document,
    i: usize,
) -> Result<(String, ocs_plugin_api::host::document::types::Color), String> {
    let cat = load(doc, i)?;
    let layer = catalog::layer(doc, cat.current())?
        .unwrap_or_else(|| doc.header.current_layer_name.clone());
    if doc.layers.get(&layer).is_some_and(|l| l.is_locked()) {
        return Err(format!("Слой «{layer}» заблокирован."));
    }
    let color = match catalog::color(cat.current())? {
        ocs_plugin_api::drawing::ObjectColor::Index(n) => {
            ocs_plugin_api::host::document::types::Color::from_index(n as i16)
        }
        _ => ocs_plugin_api::host::document::types::Color::from_index(256),
    };
    Ok((layer, color))
}
pub(super) fn mark(e: &mut E) {
    let mut r = ExtendedDataRecord::new(APP);
    r.add_value(XDataValue::String(APP.into()));
    e.common_mut().extended_data.upsert_record(r);
}
pub(crate) fn read<'a>(
    doc: &'a ocs_plugin_api::host::document::acadrust::CadDocument,
    e: &E,
) -> Option<(i32, &'a str)> {
    let c = e.common();
    c.extended_data.get_record(APP)?;
    let dict = c.xdictionary_handle?;
    let ObjectType::Dictionary(d) = doc.objects.get(&dict)? else {
        return None;
    };
    if d.owner != c.handle {
        return None;
    }
    let entry = |key: &str| {
        let ObjectType::XRecord(r) = doc.objects.get(&d.get(key)?)? else {
            return None;
        };
        (r.owner == dict && r.entries_complete).then_some(r)
    };
    let k = entry(KIND)?;
    let [v] = k.entries.as_slice() else {
        return None;
    };
    let XRecordValue::Int32(code) = v.value else {
        return None;
    };
    if v.code != 90 {
        return None;
    }
    let raw = record(entry(if code == 20 { NOTES } else { KEYS[0] })?)?;
    match (code, e) {
        (19, E::LwPolyline(_))
            if field(raw, "xd").ok()? == "19" && field(raw, "vr").ok()? == "22" =>
        {
            Some((code, raw))
        }
        (20, E::Insert(_)) if raw.starts_with("iid") => Some((code, raw)),
        _ => None,
    }
}
pub(super) fn pair(h: Handle, code: i32, raw: String) -> [DrawingChange; 2] {
    [
        data_record(KIND, 90, RecordValue::Int32(code)),
        data_record(
            if code == 19 { KEYS[0] } else { NOTES },
            1,
            RecordValue::Text(raw),
        ),
    ]
    .map(|mut r| {
        r.owner = Some(format!("{:X}", h.value()));
        DrawingChange::Record(r)
    })
}
pub(super) fn note(id: u8) -> Result<String, String> {
    let file = crate::extra::template("Stamps/stamps.xml")
        .ok_or("Не найден каталог штампов stamps.xml.")?;
    let data = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let xml = roxmltree::Document::parse(&data).map_err(|e| e.to_string())?;
    let node = xml
        .descendants()
        .find(|n| {
            n.has_tag_name("Stamp") && n.attribute("Id").and_then(|v| v.parse().ok()) == Some(id)
        })
        .ok_or("Нет описания штампа.")?;
    let get = |key: &str| {
        node.children()
            .find(|n| n.has_tag_name(key))
            .and_then(|n| n.text())
            .ok_or("Нет поля штампа.")
    };
    let cat = get("Category")?;
    let name = get("Name")?;
    let side = node.attribute("Sidetype").ok_or("Нет стороны штампа.")?;
    let pt = node.attribute("Sidepoint").ok_or("Нет точки штампа.")?;
    let path = file.with_file_name(format!("ACAD_SPDS_TB_{id:02}.dwg"));
    Ok(format!(
        "iid{id}|cat{cat}|nam{name}|stiSPDS_ТВ_{id:02}|sid{side}|pnt{pt}|fln{}",
        path.display()
    ))
}
pub(super) fn slot(id: u8) -> usize {
    match id {
        0..=7 => 0,
        8 | 9 => 1,
        10..=18 => 2,
        _ => 3,
    }
}
pub(super) fn attach(
    host: &mut dyn HostApi,
    s: &Sheet,
    ids: &[Handle],
    notes: Vec<String>,
) -> Result<(), String> {
    let mut changes = defaults(host.document())?;
    let mut kinds = [-1i32; 4];
    let mut links = [-1i64; 4];
    let offset = usize::from(!s.name.is_empty());
    for ((&(id, _, _), &h), raw) in s.stamps.iter().zip(&ids[offset..]).zip(notes) {
        kinds[slot(id)] = id.into();
        links[slot(id)] = h.value() as i64;
        changes.extend(pair(h, 20, raw));
    }
    if offset == 1 {
        let cat = load(host.document(), 0)?;
        let si = catalog::id(cat.current());
        let category = TYPES[index(&s.values, "type")].0;
        let orientation = if s.w > s.h { 1 } else { 0 };
        let prefix = if orientation == 1 {
            "Альбомный"
        } else {
            "Книжный"
        };
        let fv = &s.name['А'.len_utf8()..];
        let mt = index(&s.values, "multiple") + 1;
        let [b, t, l, r] = kinds;
        let [hb, ht, hl, hr] = links;
        let defaults = (
            format!("Шаблон листа. {category}"),
            format!("{prefix} {}", s.name),
        );
        let (category, title) =
            super::templates::names(&s.values)?.unwrap_or((&defaults.0, &defaults.1));
        let copier = super::styles::copied(&s.values, "copier")?;
        let raw=format!("xd19|si{si}|vr22|ct{category}|nm{title}|fv{fv}|or{orientation}|mt{mt}|cb{copier}|sb{b}|st{t}|sl{l}|sr{r}|hb{hb}|ht{ht}|hl{hl}|hr{hr}");
        changes.extend(pair(ids[0], 19, raw));
    }
    source::write(host, "Форматы", changes, &[])
}
pub(crate) fn graphics(doc: &Document, e: &E, rev: Option<u64>) -> Option<Value> {
    let E::LwPolyline(poly) = e else { return None };
    let (19, raw) = read(doc, e)? else {
        return None;
    };
    let style = load(doc, 0).ok()?;
    let style = style
        .styles
        .iter()
        .find(|s| Some(catalog::id(s)) == field(raw, "si").ok())?;
    let fv = field(raw, "fv").ok()?.parse::<usize>().ok()?;
    let mt = field(raw, "mt").ok()?.parse::<usize>().ok()?;
    let [a, b, c, d, end] = poly.vertices.as_slice() else {
        return None;
    };
    let p = a.location;
    let u = d.location - p;
    let v = b.location - p;
    let w = u.x.hypot(u.y);
    let h = v.x.hypot(v.y);
    if w < 1e-8
        || h < 1e-8
        || (u.x * v.x + u.y * v.y).abs() > 1e-6 * w * h
        || (c.location - p - u - v).length() > 1e-6 * w
        || (end.location - p).length() > 1e-6 * w
    {
        return None;
    }
    let landscape = field(raw, "or").ok()? == "1";
    let size = size_index(fv, landscape)?;
    let (width, height) = dimensions(size, mt).ok()?;
    let k = w / width;
    if (k * height - h).abs() > 1e-5 * h {
        return None;
    }
    let pt = |x: f64, y: f64| {
        [
            p.x + u.x * x / width + v.x * y / height,
            p.y + u.y * x / width + v.y * y / height,
            poly.elevation,
        ]
    };
    let mut parts = vec![];
    // У частей одного владельца общее перо. Полосы задают толщины
    // наружной и внутренней рамок независимо, в миллиметрах листа.
    let mut border = |x: f64, y: f64, r: f64, t: f64, weight: f64| {
        // Open CAD Studio API 106 обводит SOLID при выводе векторной
        // графики пером 0,1 pt. Учитываем его в полной ширине полосы.
        let a = (weight / 100. - 25.4 / 720.).max(0.01) * 0.5;
        for (x0, y0, x1, y1) in [
            (x - a, y - a, r + a, y + a),
            (x - a, t - a, r + a, t + a),
            (x - a, y + a, x + a, t - a),
            (r - a, y + a, r + a, t - a),
        ] {
            parts.push(json!({"kind":"fill","points":[pt(x0,y0),pt(x1,y0),pt(x1,y1),pt(x0,y1)]}));
        }
    };
    let (left, top) = if size == 9 && mt == 1 {
        (5., 20.)
    } else {
        (20., 5.)
    };
    border(
        0.,
        0.,
        width,
        height,
        number(style, "ol").unwrap_or(15.).clamp(1., 211.),
    );
    border(
        left,
        5.,
        width - 5.,
        height - top,
        number(style, "il").unwrap_or(60.).clamp(1., 211.),
    );
    let label = if mt > 1 {
        format!("Формат  А{fv}х{mt}")
    } else {
        format!("Формат  А{fv}")
    };
    let mut labels = vec![(width - 115., "Копировал".to_owned()), (width - 45., label)];
    if let Ok(name) = field(raw, "cb") {
        if !name.is_empty() {
            labels.push((width - 94., name.to_string()))
        }
    }
    for (x, label) in labels {
        parts.push(json!({"kind":"text","at":pt(x,2.5),"value":label,"style":"GOST-2.304_Type-B","height":3.*k,"rotation_deg":u.y.atan2(u.x).to_degrees(),"anchor":"middle_left"}));
    }
    let mut g =
        json!({"owner":format!("{:X}",poly.common.handle.value()),"mode":"replace","parts":parts});
    if let Some(rev) = rev {
        g["expected_rev"] = json!(rev)
    }
    Some(g)
}
