//! Записи корневого словаря DWG. Один элемент с кодом 1 на стиль.
//! Идентификаторы храним строками, у пользовательских стилей до 19 цифр.
use super::*;
use ocs_plugin_api::{
    drawing::{Inherited, RecordEntry},
    host::XRecord,
};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULTS: &str = "spds.net.defstyles";
const BAD: &str = "Не удалось прочитать стили осей СПДС. Словарь оставлен без изменений.";
pub(crate) const CURRENT: &str = "*Текущий*";

pub(super) fn root<'a>(doc: &'a CadDocument, key: &str) -> Result<Option<&'a XRecord>, String> {
    let Some(dict) = doc.named_objects_dictionary() else {
        return Ok(None);
    };
    let Some(h) = dict.get(key) else {
        return Ok(None);
    };
    match doc.objects.get(&h) {
        Some(ObjectType::XRecord(r)) if r.entries_complete && r.owner == dict.handle => Ok(Some(r)),
        _ => Err(BAD.into()),
    }
}
pub(super) fn text(e: &XRecordEntry) -> Option<&str> {
    match e {
        XRecordEntry {
            code: 1,
            value: XRecordValue::String(s),
        } => Some(s),
        _ => None,
    }
}
pub(super) fn find<'a>(doc: &'a CadDocument, id: &str) -> Option<&'a str> {
    let Some(r) = root(doc, STYLE).ok()? else {
        return (id == "1").then_some(DEFAULT);
    };
    let mut matching = r
        .entries
        .iter()
        .filter_map(text)
        .filter(|s| field(s, "tp").ok() == Some("1") && field(s, "id").ok() == Some(id));
    let s = matching.next()?;
    matching.next().is_none().then_some(s)
}
pub(super) fn get<'a>(s: &'a str, key: &str) -> Result<&'a str, String> {
    field(s, key).map_err(|_| BAD.into())
}
pub(crate) fn id(s: &str) -> &str {
    field(s, "id").unwrap_or("")
}
pub(crate) fn name(s: &str) -> &str {
    field(s, "nm").unwrap_or("")
}
pub(crate) fn color(s: &str) -> Result<ObjectColor, String> {
    match (get(s, "cm")?, get(s, "ci")?.parse::<u16>()) {
        ("192", Ok(256)) => Ok(ObjectColor::Named(Inherited::ByLayer)),
        ("195", Ok(i @ 1..=255)) => Ok(ObjectColor::Index(i as u8)),
        _ => Err("Выберите цвет по слою или номер ACI от 1 до 255.".into()),
    }
}
pub(crate) fn layer(doc: &CadDocument, s: &str) -> Result<Option<String>, String> {
    let name = get(s, "ln")?;
    if name == CURRENT {
        return Ok(None);
    }
    if doc.layers.get(name).is_none_or(|l| l.is_locked()) {
        return Err(format!("Слой «{name}» отсутствует или заблокирован."));
    }
    Ok(Some(name.into()))
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Catalog {
    pub styles: Vec<String>,
    pub active: usize,
    defaults: Option<String>,
    pub stored: bool,
    pub slot: usize,
}
impl Catalog {
    pub fn load(doc: &CadDocument) -> Result<Self, String> {
        Self::load_slot(doc, 1, DEFAULT)
    }
    pub fn load_slot(doc: &CadDocument, slot: usize, base: &str) -> Result<Self, String> {
        let r = root(doc, key(slot))?;
        let styles = match r {
            None => vec![base.to_owned()],
            Some(r) => r
                .entries
                .iter()
                .map(|e| text(e).map(str::to_owned).ok_or(BAD))
                .collect::<Result<Vec<_>, _>>()?,
        };
        let defaults = root(doc, DEFAULTS)?
            .map(|r| record(r).map(str::to_owned).ok_or(BAD))
            .transpose()?;
        Self::decode_slot(styles, defaults, r.is_some(), slot)
    }
    #[cfg(test)]
    fn decode(styles: Vec<String>, defaults: Option<String>, stored: bool) -> Result<Self, String> {
        Self::decode_slot(styles, defaults, stored, 1)
    }
    fn decode_slot(
        styles: Vec<String>,
        defaults: Option<String>,
        stored: bool,
        slot: usize,
    ) -> Result<Self, String> {
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for s in &styles {
            if get(s, "tp")?
                != match slot {
                    1..=10 => ["", "1", "36", "37", "3", "4", "5", "6", "7", "8", "9"][slot],
                    20..=22 => ["19", "20", "22"][slot - 20],
                    _ => crate::sign::by_slot(slot).ok_or(BAD)?.code(),
                }
                || !id(s).bytes().all(|c| c.is_ascii_digit())
                || id(s).trim_start_matches('0').is_empty()
                || !ids.insert(id(s))
                || name(s).trim().is_empty()
                || !names.insert(name(s).trim().to_lowercase())
            {
                return Err(BAD.into());
            }
        }
        let current = match &defaults {
            None => &slot.to_string(),
            Some(d) => d
                .strip_prefix("defstyles|")
                .and_then(|rest| rest.split('|').nth(slot - 1))
                .ok_or(BAD)?,
        };
        let active = styles.iter().position(|s| id(s) == current).ok_or(BAD)?;
        Ok(Self {
            styles,
            active,
            defaults,
            stored,
            slot,
        })
    }
    pub fn current(&self) -> &str {
        &self.styles[self.active]
    }
    pub fn names(&self) -> Vec<String> {
        self.styles.iter().map(|s| name(s).into()).collect()
    }
    pub fn duplicate(&mut self, index: usize) -> Result<usize, String> {
        // Сопоставимый с наблюдаемыми значениями 64-битный FILETIME.
        let mut stamp = 116444736000000000u64
            + (SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
                / 100) as u64;
        while self.styles.iter().any(|s| id(s) == stamp.to_string()) {
            stamp += 1
        }
        let mut label = "Новый стиль".to_string();
        let mut i = 2;
        while self
            .styles
            .iter()
            .any(|s| name(s).to_lowercase() == label.to_lowercase())
        {
            label = format!("Новый стиль {i}");
            i += 1;
        }
        let raw = patch(
            &self.styles[index],
            &[("id", stamp.to_string()), ("nm", label), ("lc", "0".into())],
        )?;
        self.styles.push(raw);
        Ok(self.styles.len() - 1)
    }
    fn slots(&self) -> Vec<String> {
        match &self.defaults {
            Some(raw) => raw.split('|').map(str::to_owned).collect(),
            None => std::iter::once("defstyles".into())
                .chain((1..=33).map(|i| i.to_string()))
                .collect(),
        }
    }
    pub(crate) fn missing_defaults(&self) -> Option<DrawingChange> {
        self.defaults.is_none().then(|| {
            DrawingChange::Record(data_record(
                DEFAULTS,
                1,
                RecordValue::Text(self.slots().join("|")),
            ))
        })
    }
    pub fn record(&self) -> DrawingChange {
        let mut rec = ocs_plugin_api::drawing::DataRecord {
            name: key(self.slot).into(),
            ..Default::default()
        };
        rec.entries = self
            .styles
            .iter()
            .map(|s| RecordEntry {
                code: 1,
                value: RecordValue::Text(s.clone()),
            })
            .collect();
        DrawingChange::Record(rec)
    }
}

// Идентификаторы соседних разделов, включая неизвестные, переносим без преобразований.
fn records(pairs: &[(Catalog, Catalog)]) -> Result<Vec<DrawingChange>, String> {
    let mut out = Vec::new();
    let mut slots = pairs[0].0.slots();
    for (old, new) in pairs {
        // При создании первого каталога массивов материализуем также
        // встроенную ось, на которую ссылается as1.
        let need_axis = new.slot == 1
            && !old.stored
            && pairs
                .iter()
                .skip(1)
                .any(|(a, b)| a.slot <= 3 && a.styles != b.styles);
        if need_axis || new.styles != old.styles {
            out.push(new.record())
        }
        if id(new.current()) != id(old.current()) {
            *slots.get_mut(new.slot).ok_or(BAD)? = id(new.current()).into();
        }
    }
    if slots != pairs[0].0.slots() {
        out.push(DrawingChange::Record(data_record(
            DEFAULTS,
            1,
            RecordValue::Text(slots.join("|")),
        )));
    }
    Ok(out)
}

fn key(slot: usize) -> &'static str {
    match slot {
        1 => STYLE,
        2 => grid::style_key(false),
        3 => grid::style_key(true),
        4..=10 => crate::leader::KINDS[slot - 4].style_key(),
        20..=22 => crate::frame::net::KEYS[slot - 20],
        _ => crate::sign::by_slot(slot)
            .expect("registered style slot")
            .style_key(),
    }
}

// Отслеживаем и неподдержанные варианты осей, чтобы не удалить используемый стиль.
pub(super) fn used(doc: &CadDocument) -> Result<HashSet<String>, String> {
    let mut result = HashSet::new();
    for obj in doc.objects.values() {
        if let ObjectType::XRecord(r) = obj {
            if r.name.eq_ignore_ascii_case(KEY) || r.name.eq_ignore_ascii_case(ARC) {
                result.insert(get(record(r).ok_or(BAD)?, "si")?.to_owned());
            } else if grid::is_grid(&r.name) {
                let raw = record(r).ok_or(BAD)?;
                result.extend(grid::used(raw)?);
                let header = raw.split('|').next().ok_or(BAD)?.replace('!', "|");
                result.insert(get(&header, "asi")?.into());
            }
        }
    }
    Ok(result)
}
// Собираем изменённые каталоги и ровно одну запись defstyles до первой записи в документ.
pub(super) fn save(host: &mut dyn HostApi, pairs: &[(Catalog, Catalog)]) -> Result<(), String> {
    let doc = host.document();
    let (before, after) = &pairs[0];
    let records = records(pairs)?;
    let mut used = used(doc)?;
    for (old, new) in pairs {
        if (20..=22).contains(&old.slot) {
            crate::frame::styles::validate(doc, old, new)?;
            continue;
        }
        if old.slot > 10 {
            crate::sign::styles::validate(doc, old, new)?;
            continue;
        }
        if old.slot > 3 {
            crate::leader::styles::validate(doc, old, new)?;
            continue;
        }
        let fresh = if old.slot == 1 {
            Catalog::load(doc)?
        } else {
            grid::styles::load(doc, old.slot == 3)?
        };
        if fresh != *old {
            return Err(STALE.into());
        }
        if new.slot != 1 {
            let busy = grid::styles::used(doc, new.slot == 3)?;
            for s in &new.styles {
                used.insert(get(s, "as")?.into());
                grid::styles::validate(doc, s, new.slot == 3, after)?;
            }
            if removed_used(old, new, &busy) {
                return Err("Стиль массива используется в чертеже.".into());
            }
        }
    }
    if removed_used(before, after, &used) {
        return Err("Стиль оси используется в чертеже.".into());
    }
    if records.is_empty() {
        return Ok(());
    }
    // СПДС.NET меняет только глобальный rd в словаре. В оси остаётся r0
    // на момент назначения. Запись словаря не меняет самих полилиний,
    // поэтому их контуры передаём редактору явно, как после правки оси.
    let mut radii = std::collections::HashMap::new();
    for new in &after.styles {
        if let Some(old) = before.styles.iter().find(|s| id(s) == id(new)) {
            if get(old, "rd")? != get(new, "rd")? {
                radii.insert(id(new), number(new, "rd")?);
            }
        }
    }
    let mut affected = Vec::new();
    if !radii.is_empty() {
        for e in doc.model_space_entities() {
            if let Some(mut axis) = read(doc, e) {
                if let Some(&radius) = radii.get(id(&axis.style)) {
                    axis.radius = radius;
                    affected.push((axis.handle.value(), axis.graphics(None)));
                }
            } else if let Some(mut g) = grid::read(doc, e) {
                if g.restyle(&radii) {
                    g.check_budget()?;
                    affected.push((g.handle.value(), g.graphics(None)));
                }
            }
        }
    }
    affected.extend(crate::leader::styles::refresh(doc, pairs)?);
    affected.extend(crate::sign::styles::refresh(doc, pairs)?);
    crate::tools::metrics::gost::ensure(host)?;
    let result = source::write(host, "Стили чертежа", records, &[]);
    if result.is_ok() && pairs.iter().any(|(a, b)| a.slot == 20 && a != b) {
        crate::level::series::display::regenerate(host)?;
    }
    if result.is_ok() && !affected.is_empty() {
        crate::level::series::display::publish_written(host, affected.into_iter());
    }
    result
}
fn removed_used(old: &Catalog, new: &Catalog, busy: &HashSet<String>) -> bool {
    old.styles
        .iter()
        .any(|s| busy.contains(id(s)) && !new.styles.iter().any(|n| id(n) == id(s)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn initial() -> Catalog {
        Catalog::decode(vec![DEFAULT.into()], None, false).unwrap()
    }
    #[test]
    fn multi_entry_order_and_defaults_are_lossless() {
        let mut list = initial();
        list.defaults = Some("defstyles|1|990021345678912345|3|42|future|".into());
        list.styles[0].push_str("extraX|");
        let before = list.clone();
        list.active = list.duplicate(0).unwrap();
        let k = id(list.current());
        let changes = records(&[(before.clone(), list.clone())]).unwrap();
        let DrawingChange::Record(defaults) = &changes[1] else {
            panic!()
        };
        let RecordValue::Text(default_record) = &defaults.entries[0].value else {
            panic!()
        };
        assert_eq!(
            *default_record,
            format!("defstyles|{k}|990021345678912345|3|42|future|")
        );
        assert_ne!(k, "1");
        assert_eq!(get(list.current(), "lc").unwrap(), "0");
        assert!(list.current().ends_with("extraX|"));
        assert_eq!(changes.len(), 2);
        let DrawingChange::Record(rec) = list.record() else {
            panic!()
        };
        assert_eq!(rec.entries.len(), 2);
        assert!(rec.entries.iter().all(|e| e.code == 1));
        assert_eq!(
            rec.entries[0].value,
            RecordValue::Text(before.styles[0].clone())
        );
        assert!(records(&[(list.clone(), list.clone())]).unwrap().is_empty());
        let again =
            Catalog::decode(list.styles.clone(), Some(default_record.clone()), true).unwrap();
        assert_eq!(again.current(), list.current());
    }
    #[test]
    fn ambiguous_styles_are_not_overwritten() {
        let mut list = initial();
        list.duplicate(0).unwrap();
        for other in [
            DEFAULT.to_owned(),
            list.styles[1].replace("Новый стиль", "ОТДЕЛЬНАЯ ОСЬ"),
            DEFAULT.replace("id1", "id0"),
            DEFAULT.replace("tp1", "tp2"),
        ] {
            assert!(Catalog::decode(vec![DEFAULT.into(), other], None, true).is_err());
        }
        assert!(Catalog::decode(vec![], None, true).is_err());
        assert!(Catalog::decode(list.styles, Some("defstyles|888|2".into()), true).is_err());
    }
    #[test]
    fn all_three_defaults_share_one_record_and_preserve_other_slots() {
        let mut pairs = Vec::new();
        let mut defaults = "defstyles".to_string();
        for (slot, tp) in [(1, 1), (2, 36), (3, 37)] {
            let s = format!("tp{tp}|id{slot}|nmСтиль|lc1|extra42|");
            let before = Catalog::decode_slot(
                vec![s.clone()],
                Some("defstyles|1|2|3|991234567891234567|future|".into()),
                true,
                slot,
            )
            .unwrap();
            let mut draft = before.clone();
            draft.active = draft.duplicate(0).unwrap();
            defaults += &format!("|{}", id(draft.current()));
            assert_eq!(draft.styles[0], s);
            assert!(draft.current().ends_with("extra42|"));
            pairs.push((before, draft));
        }
        let changes = records(&pairs).unwrap();
        assert_eq!(changes.len(), 4);
        let DrawingChange::Record(r) = &changes[3] else {
            panic!()
        };
        assert_eq!(r.name, DEFAULTS);
        assert_eq!(
            r.entries[0].value,
            RecordValue::Text(defaults + "|991234567891234567|future|")
        );
    }
    fn sample(key: &str) -> CadDocument {
        use ocs_plugin_api::host::document::acadrust::DwgReader;
        DwgReader::from_file(std::env::var(key).unwrap())
            .unwrap()
            .read()
            .unwrap()
    }
    #[test]
    #[ignore = "Нужен снимок СПДС.NET в SPDS_AXIS_STYLES"]
    fn native_styles_match_edited_and_new_axis() {
        let doc = sample("SPDS_AXIS_STYLES");
        let c = Catalog::load(&doc).unwrap();
        assert_eq!(c.names(), ["Отдельная ось", "Новый стиль"]);
        assert_eq!(name(c.current()), "Новый стиль");
        assert_eq!(get(c.current(), "a2").unwrap(), "30");
        assert_eq!(used(&doc).unwrap().len(), 2);
        let axes: Vec<_> = doc
            .model_space_entities()
            .filter_map(|e| read(&doc, e))
            .collect();
        assert_eq!(axes.len(), 5);
        for (mark, angle) in [("2", 0.), ("4", 30.)] {
            let m = axes.iter().find(|m| m.name == mark).unwrap();
            assert_eq!(m.style, c.current());
            assert_eq!((m.radius, m.height), (8., 6.));
            assert!((m.ends[1].angle.to_degrees() - angle).abs() < 1e-8);
        }
    }
    #[test]
    #[ignore = "Нужен DWG с изменённым стилем осей в SPDS_AXIS_RETURNED"]
    fn global_radius_takes_precedence_after_style_edit() {
        let doc = sample("SPDS_AXIS_RETURNED");
        let c = Catalog::load(&doc).unwrap();
        assert_eq!(name(c.current()), "Фасад");
        let axes: Vec<_> = doc
            .model_space_entities()
            .filter_map(|e| read(&doc, e))
            .collect();
        assert_eq!(axes.len(), 6);
        for (mark, stored, height, ext) in
            [("1", "7", 5., 10.), ("3", "9", 3., 6.), ("5", "7", 5., 10.)]
        {
            let m = axes.iter().find(|m| m.name == mark).unwrap();
            assert_eq!(m.style, c.current());
            assert_eq!(get(&m.raw, "r0").unwrap(), stored);
            assert_eq!((m.radius, m.height, m.ends[1].extension), (9., height, ext));
            let parts = m.graphics(None);
            assert_eq!(
                parts["parts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|p| p["kind"] == "arc")
                    .unwrap()["radius"],
                675.
            );
        }
    }
}
