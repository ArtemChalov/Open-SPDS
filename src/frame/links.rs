//! COPY копирует десятичные номера буквально. Только для общей ссылки
//! ищем взаимно однозначное соответствие на основе геометрии и записи.
use super::{
    anchor, dimensions,
    edit::{original_size, stamp_id, turn, LINKS},
    net, paper, Vector3, E,
};
use crate::level::series::{net::field, source::patch};
use ocs_plugin_api::host::{
    document::acadrust::{objects::ObjectType, CadDocument},
    Handle, XRecordValue,
};
use std::collections::{HashMap, HashSet};

const BAD:&str = "У рамок общая ссылка на надпись. Для каждой рамки нужен один подходящий штамп на её листе. Проверьте комплектность и положение копий.";

#[derive(PartialEq)]
pub(super) struct Fix {
    pub frame: Handle,
    pub after: String,
}
struct Use<'a> {
    frame: &'a E,
    slot: usize,
    raw: &'a str,
}
impl Use<'_> {
    fn locate(&self, doc: &CadDocument, stamps: &[&E]) -> Result<Handle, String> {
        let E::LwPolyline(poly) = self.frame else {
            return Err(BAD.into());
        };
        let [a, b, c, d, end] = poly.vertices.as_slice() else {
            return Err(BAD.into());
        };
        let (size, mt) = original_size(self.raw)?;
        let (w, h) = dimensions(size, mt)?;
        let u = d.location - a.location;
        let k = u.length() / w;
        let angle = u.y.atan2(u.x);
        let eps = 1e-6 * k.max(1.);
        if !(0.01 - 1e-9..=100000.000001).contains(&k)
            || poly.normal != Vector3::UNIT_Z
            || [b, c, end]
                .into_iter()
                .zip([(0., h), (w, h), (0., 0.)])
                .any(|(v, (x, y))| {
                    let (dx, dy) = turn(x * k, y * k, angle);
                    (v.location.x - a.location.x - dx).hypot(v.location.y - a.location.y - dy) > eps
                })
        {
            return Err(BAD.into());
        }
        let kind = field(self.raw, LINKS[self.slot].1)?;
        let id = kind.parse::<u8>().map_err(|_| BAD)?;
        if id > 19 || net::slot(id) != self.slot {
            return Err(BAD.into());
        }
        let ([x, y, _], rotation) = anchor(id, w, h);
        let (dx, dy) = turn(x * k, y * k, angle);
        let target = Vector3::new(a.location.x + dx, a.location.y + dy, poly.elevation);
        let mut choices = stamps.iter().filter_map(|&e| {
            let E::Insert(s) = e else { return None };
            if s.common.owner_handle != poly.common.owner_handle
                || s.normal != Vector3::UNIT_Z
                || s.column_count != 1
                || s.row_count != 1
                || (s.insert_point - target).length() > eps
                || (s.x_scale() - k).abs() > 1e-8 * k
                || (s.y_scale() - k).abs() > 1e-8 * k
                || (s.rotation - angle - rotation).cos() < 1. - 1e-12
                || stamp_id(e) != Ok(id)
            {
                return None;
            }
            let (20, note) = net::read(doc, e)? else {
                return None;
            };
            (field(note, "iid").ok()? == kind).then_some(s.common.handle)
        });
        let hit = choices.next().ok_or(BAD)?;
        if choices.next().is_some() {
            return Err(BAD.into());
        }
        Ok(hit)
    }
}

pub(super) fn plan(doc: &CadDocument, selected: Option<Handle>) -> Result<Vec<Fix>, String> {
    let mut groups = HashMap::<Handle, Vec<Use>>::new();
    let mut stamps = vec![];
    for frame in paper::layouts(doc) {
        if let E::Insert(_) = frame {
            if matches!(net::read(doc, frame), Some((20, _))) {
                stamps.push(frame);
            }
            continue;
        }
        let Some((19, raw)) = net::read(doc, frame) else {
            continue;
        };
        for (slot, (key, _)) in LINKS.iter().enumerate() {
            let Some(value) = field(raw, key).ok().and_then(|v| v.parse::<u64>().ok()) else {
                continue;
            };
            groups
                .entry(Handle::new(value))
                .or_default()
                .push(Use { frame, slot, raw });
        }
    }
    let mut used = HashSet::new();
    let mut result = HashMap::<Handle, String>::new();
    for (&source, group) in &groups {
        if group.len() < 2
            || selected.is_some_and(|s| !group.iter().any(|u| u.frame.common().handle == s))
        {
            continue;
        }
        let mut kept = false;
        for u in group {
            let found = u.locate(doc, &stamps)?;
            if !used.insert(found) {
                return Err(BAD.into());
            }
            if found == source {
                kept = true;
                continue;
            }
            if groups.contains_key(&found) {
                return Err(BAD.into());
            }
            let raw = result
                .entry(u.frame.common().handle)
                .or_insert_with(|| u.raw.to_owned());
            *raw = patch(raw, &[(LINKS[u.slot].0, found.value().to_string())])?;
        }
        if !kept {
            return Err(BAD.into());
        }
    }
    let mut fixes: Vec<_> = result
        .into_iter()
        .map(|(frame, after)| Fix { frame, after })
        .collect();
    fixes.sort_by_key(|r| r.frame.value());
    Ok(fixes)
}

// Запись только в снимок для передачи. Открытый чертёж меняет редактор
// рамки при подтверждении, вместе с остальными действиями группы отмены.
pub(super) fn repair(doc: &mut CadDocument) -> Result<usize, String> {
    let fixes = plan(doc, None)?;
    for fix in &fixes {
        let dict = doc
            .get_entity(fix.frame)
            .and_then(|e| e.common().xdictionary_handle)
            .ok_or(BAD)?;
        let Some(ObjectType::Dictionary(d)) = doc.objects.get(&dict) else {
            return Err(BAD.into());
        };
        let key = d.get(net::KEYS[0]).ok_or(BAD)?;
        let Some(ObjectType::XRecord(r)) = doc.objects.get_mut(&key) else {
            return Err(BAD.into());
        };
        r.entries[0].value = XRecordValue::String(fix.after.clone());
    }
    Ok(fixes.len())
}

// Для новой COPY известны точные пары «источник → вставка». У каждого
// размещения свой набор, в том числе при совпадающих координатах.
pub(crate) fn copied(
    doc: &CadDocument,
    placements: &[crate::sign::native::Copies],
) -> Vec<ocs_plugin_api::drawing::DrawingChange> {
    use ocs_plugin_api::drawing::{DrawingChange, RecordValue};
    let mut writes = vec![];
    let mut seen = HashSet::new();
    for copies in placements {
        for (&old, &new) in copies {
            let frame = Handle::new(new);
            let Some(copy) = doc.get_entity(frame) else {
                continue;
            };
            let Some((19, raw)) = net::read(doc, copy) else {
                continue;
            };
            let Some(before) = doc.get_entity(Handle::new(old)) else {
                continue;
            };
            if net::read(doc, before) != Some((19, raw))
                || !seen.insert(new)
                || copy.common().owner_handle != before.common().owner_handle
                || doc
                    .layers
                    .get(&copy.common().layer)
                    .is_none_or(|l| l.is_locked())
            {
                continue;
            }
            let mut fields = Vec::new();
            for (slot, (key, kind)) in LINKS.iter().enumerate() {
                let Some(source) = field(raw, key).ok().and_then(|s| s.parse::<u64>().ok()) else {
                    continue;
                };
                let Some(&target) = copies.get(&source) else {
                    continue;
                };
                let Some(child) = doc.get_entity(Handle::new(target)) else {
                    continue;
                };
                let Some((20, note)) = net::read(doc, child) else {
                    continue;
                };
                let Ok(id) = stamp_id(child) else { continue };
                if child.common().owner_handle == copy.common().owner_handle
                    && net::slot(id) == slot
                    && field(raw, kind) == Ok(id.to_string().as_str())
                    && field(note, "iid") == field(raw, kind)
                {
                    fields.push((*key, target.to_string()));
                }
            }
            if fields.is_empty() {
                continue;
            }
            if let Ok(after) = patch(raw, &fields) {
                let mut record = crate::level::series::source::data_record(
                    net::KEYS[0],
                    1,
                    RecordValue::Text(after),
                );
                record.owner = Some(format!("{new:X}"));
                writes.push(DrawingChange::Record(record));
            }
        }
    }
    writes
}
