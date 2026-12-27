//! У поля хранится диапазон байтов в проверенной записи владельца.
//! Стиль, идентификаторы, числовые параметры и чужие записи не участвуют
//! в замене, даже если строка в них совпала с запросом.
use super::*;
use crate::{
    axis, leader,
    level::{plan, properties, series::net},
    sign,
    tools::metrics::Font,
};
use ocs_plugin_api::host::{EditablePropertyRow, PropertyEditor, PropertyValue, XRecordValue};

#[derive(Clone, Debug)]
pub(super) struct Field {
    pub label: String,
    pub value: String,
    pub choices: Vec<String>,
    pub numeric: bool,
    pub span: Option<std::ops::Range<usize>>,
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    pub id: Handle,
    pub kind: &'static str,
    pub space: String,
    pub here: bool,
    pub locked: bool,
    pub record: Handle,
    pub key: &'static str,
    pub raw: String,
    pub fields: Vec<Field>,
}

pub(super) fn types() -> Vec<(i32, &'static str, &'static str)> {
    let mut list = vec![
        (1, "spds.net.axisline", "Отдельная ось"),
        (2, "spds.net.axisarc", "Дуговая ось"),
        (33, "spds.net.axislinegrid", axis::grid::title(false)),
        (34, "spds.net.axisarcgrid", axis::grid::title(true)),
        (10, "spds.net.levelmark", "Отметка уровня"),
        (11, "spds.net.levelplanmark", "Отметка уровня на плане"),
    ];
    list.extend(leader::KINDS.map(|k| (k as i32, k.key(), k.title())));
    list.extend(sign::all_kinds().map(|k| {
        (
            k.code().parse().unwrap(),
            k.key(),
            match k {
                sign::Kind::Boundary => "Граничная штриховка",
                sign::Kind::Cut => "Сечение/разрез",
                _ => k.title(),
            },
        )
    }));
    list.sort_by_key(|t| t.2);
    list
}

fn rows(doc: &Document, e: &E, code: i32, fonts: &[Font]) -> Option<Vec<EditablePropertyRow>> {
    let rows = match code {
        1 | 2 => axis::section(doc, &[axis::read(doc, e)?], fonts).rows,
        33 | 34 => axis::grid::section(doc, &[axis::grid::read(doc, e)?]).rows,
        3..=9 => leader::section(doc, &[leader::read(doc, e)?]).rows,
        10 => {
            let m = net::read(doc, e).ok()??.source_values();
            let scale = m.net.as_ref()?.symbol_scale;
            let mut rows = properties::net_section(&[m], fonts, false).rows;
            for r in &mut rows {
                if r.id == "scale" {
                    r.label = "Масштаб".into();
                    r.value = PropertyValue::Number(scale)
                }
                if r.id == "annotative" {
                    r.editor = PropertyEditor::Choice(vec!["Да".into(), "Нет".into()]);
                }
            }
            rows
        }
        11 => properties::plan_section(&[plan::net::read(doc, e)?], fonts).rows,
        _ => sign::section(doc, &[sign::read(doc, e)?]).rows,
    };
    Some(rows)
}

fn span(raw: &str, part: &str) -> std::ops::Range<usize> {
    let offset = part.as_ptr() as usize - raw.as_ptr() as usize;
    offset..offset + part.len()
}

fn field(raw: &str, code: i32, r: EditablePropertyRow) -> Option<Field> {
    let label = match (code, r.id.as_str()) {
        (3, "height") => "Высота текста",
        (3, "tp2") => "Высота малого текста",
        (3, "side") => "Положение полки",
        (3, "t1") => "Первая строка",
        (3, "t2") => "Вторая строка",
        _ => &r.label,
    };
    let numeric = matches!(r.value, PropertyValue::Number(_));
    let value = match r.value {
        PropertyValue::Text(s) => s,
        PropertyValue::Number(n) => n.to_string(),
        PropertyValue::Mixed => return None,
    };
    let mut choices = vec![];
    let mut range = None;
    match r.editor {
        PropertyEditor::Choice(mut v) => {
            if v == ["Нет", "Да"] {
                v.reverse()
            }
            choices = v;
        }
        PropertyEditor::Text => {
            let s = match (code, r.id.as_str()) {
                (1 | 2, "mark") => net::field(raw, "tn1").ok(),
                (4, k) => k.strip_prefix("row").and_then(|i| {
                    raw.split('|')
                        .filter_map(|s| s.strip_prefix("tx"))
                        .nth(i.parse().ok()?)
                }),
                (10, "replacement") => net::field(raw, "nv").ok(),
                (10, "note") => net::field(raw, "cm").ok(),
                (_, k) => net::field(raw, k).ok(),
            };
            range = s.filter(|s| *s == value).map(|s| span(raw, s));
        }
        _ => {}
    }
    Some(Field {
        label: label.into(),
        value,
        numeric,
        choices,
        span: range,
    })
}

fn grid_fields(raw: &str) -> Vec<Field> {
    let mut fields = Vec::new();
    for (n, row) in raw.split_terminator('|').skip(1).enumerate() {
        let Some(axis) = row.split('!').find_map(|s| s.strip_prefix("bsl")) else {
            continue;
        };
        for (key, name) in [("tp1", "Префикс"), ("tn1", "Имя оси"), ("ts1", "Индекс")]
        {
            if let Some(v) = axis.split('~').find_map(|s| s.strip_prefix(key)) {
                fields.push(Field {
                    label: format!("{name} · {}", n + 1),
                    value: v.into(),
                    numeric: false,
                    choices: vec![],
                    span: Some(span(raw, v)),
                });
            }
        }
    }
    fields
}

pub(super) fn class(doc: &Document, e: &E) -> Option<i32> {
    let c = e.common();
    c.extended_data.get_record("SPDS.NET")?;
    let ObjectType::Dictionary(d) = doc.objects.get(&c.xdictionary_handle?)? else {
        return None;
    };
    let ObjectType::XRecord(rec) = doc.objects.get(&d.get("spds.net.app")?)? else {
        return None;
    };
    let [entry] = rec.entries.as_slice() else {
        return None;
    };
    let XRecordValue::Int32(code) = entry.value else {
        return None;
    };
    (entry.code == 90 && rec.entries_complete && rec.owner == d.handle && d.owner == c.handle)
        .then_some(code)
}

pub(super) fn inventory(host: &dyn HostApi) -> Vec<Item> {
    read(host.document(), paper::active(host).map(|l| l.block_record))
}
pub(super) fn read(doc: &Document, current: Option<Handle>) -> Vec<Item> {
    let kinds = types();
    let fonts = Font::for_doc(doc);
    let sheets: HashMap<_, _> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Layout(l) => Some((l.block_record, l.name.as_str())),
            _ => None,
        })
        .collect();
    let mut items: Vec<_> = paper::layouts(doc)
        .filter_map(|e| {
            let code = class(doc, e)?;
            let &(_, key, kind) = kinds.iter().find(|t| t.0 == code)?;
            let c = e.common();
            let ObjectType::Dictionary(d) = doc.objects.get(&c.xdictionary_handle?)? else {
                return None;
            };
            let record = d.get(key)?;
            let ObjectType::XRecord(rec) = doc.objects.get(&record)? else {
                return None;
            };
            if rec.owner != d.handle {
                return None;
            }
            let raw = net::record(rec)?;
            let mut fields: Vec<_> = rows(doc, e, code, &fonts)?
                .into_iter()
                .filter_map(|r| field(raw, code, r))
                .collect();
            if matches!(code, 33 | 34) {
                fields.extend(grid_fields(raw));
            }
            fields.sort_by(|a, b| a.label.cmp(&b.label));
            let space = sheets.get(&c.owner_handle).copied().unwrap_or("Model");
            let here = current.map_or_else(
                || space.eq_ignore_ascii_case("Model"),
                |id| id == c.owner_handle,
            );
            Some(Item {
                id: c.handle,
                space: space.into(),
                here,
                kind,
                locked: doc.layers.get(&c.layer).is_none_or(|l| l.is_locked()),
                record,
                key,
                raw: raw.into(),
                fields,
            })
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.id));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_has_unique_keys_and_codes() {
        let all = types();
        assert_eq!(all.len(), 31);
        assert_eq!(all.iter().map(|t| t.0).collect::<BTreeSet<_>>().len(), 31);
        assert_eq!(all.iter().map(|t| t.1).collect::<BTreeSet<_>>().len(), 31);
    }
    #[test]
    fn grid_targets_only_user_text() {
        let raw = "spdsnetalgcm!sti71|spdsnetalgvg!ofs71!bslxd1~tp1Э~tn171~ts1а~tps71!tail71|";
        let f = grid_fields(raw);
        assert_eq!(f.len(), 3);
        let mut result = raw.to_owned();
        result.replace_range(f[1].span.clone().unwrap(), "А");
        assert_eq!(result, raw.replace("tn171", "tn1А"));
    }
}
