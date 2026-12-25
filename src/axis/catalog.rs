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
pub(super) const CURRENT: &str = "*Текущий*";

fn root<'a>(doc: &'a CadDocument, key: &str) -> Result<Option<&'a XRecord>, String> {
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
fn text(e: &XRecordEntry) -> Option<&str> {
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
pub(super) fn id(s: &str) -> &str {
    field(s, "id").unwrap_or("")
}
pub(super) fn name(s: &str) -> &str {
    field(s, "nm").unwrap_or("")
}
pub(super) fn color(s: &str) -> Result<ObjectColor, String> {
    match (get(s, "cm")?, get(s, "ci")?.parse::<u16>()) {
        ("192", Ok(256)) => Ok(ObjectColor::Named(Inherited::ByLayer)),
        ("195", Ok(i @ 1..=255)) => Ok(ObjectColor::Index(i as u8)),
        _ => Err("Выберите цвет по слою или номер ACI от 1 до 255.".into()),
    }
}
pub(super) fn layer(doc: &CadDocument, s: &str) -> Result<Option<String>, String> {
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
pub(super) struct Catalog {
    pub styles: Vec<String>,
    pub active: usize,
    defaults: Option<String>,
    pub stored: bool,
}
impl Catalog {
    pub fn load(doc: &CadDocument) -> Result<Self, String> {
        let r = root(doc, STYLE)?;
        let styles = match r {
            None => vec![DEFAULT.to_owned()],
            Some(r) => r
                .entries
                .iter()
                .map(|e| text(e).map(str::to_owned).ok_or(BAD))
                .collect::<Result<Vec<_>, _>>()?,
        };
        let defaults = root(doc, DEFAULTS)?
            .map(|r| record(r).map(str::to_owned).ok_or(BAD))
            .transpose()?;
        Self::decode(styles, defaults, r.is_some())
    }
    fn decode(styles: Vec<String>, defaults: Option<String>, stored: bool) -> Result<Self, String> {
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for s in &styles {
            if get(s, "tp")? != "1"
                || !matches!(id(s).parse::<i64>(), Ok(1..))
                || !ids.insert(id(s))
                || name(s).trim().is_empty()
                || !names.insert(name(s).trim().to_lowercase())
            {
                return Err(BAD.into());
            }
        }
        let current = match &defaults {
            None => "1",
            Some(d) => d
                .strip_prefix("defstyles|")
                .and_then(|rest| rest.split('|').next())
                .ok_or(BAD)?,
        };
        let active = styles.iter().position(|s| id(s) == current).ok_or(BAD)?;
        Ok(Self {
            styles,
            active,
            defaults,
            stored,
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
    fn default_record(&self) -> String {
        let mut slots: Vec<_> = match &self.defaults {
            Some(raw) => raw.split('|').map(str::to_owned).collect(),
            None => std::iter::once("defstyles".into())
                .chain((1..=33).map(|i| i.to_string()))
                .collect(),
        };
        slots[1] = id(self.current()).into();
        slots.join("|")
    }
    pub fn record(&self) -> DrawingChange {
        let mut rec = ocs_plugin_api::drawing::DataRecord {
            name: STYLE.into(),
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
    fn changes(&self, before: &Self) -> Vec<DrawingChange> {
        let mut out = vec![];
        if self.styles != before.styles {
            out.push(self.record())
        }
        if id(self.current()) != id(before.current()) {
            out.push(DrawingChange::Record(data_record(
                DEFAULTS,
                1,
                RecordValue::Text(self.default_record()),
            )));
        }
        out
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
                result.extend(grid::used(record(r).ok_or(BAD)?)?);
            }
        }
    }
    Ok(result)
}
pub(super) fn save(
    host: &mut dyn HostApi,
    before: &Catalog,
    after: &Catalog,
) -> Result<(), String> {
    let doc = host.document();
    if Catalog::load(doc)? != *before {
        return Err(STALE.into());
    }
    let records = after.changes(before);
    if records.is_empty() {
        return Ok(());
    }
    let used = used(doc)?;
    if before
        .styles
        .iter()
        .any(|s| used.contains(id(s)) && !after.styles.iter().any(|n| id(n) == id(s)))
    {
        return Err("Стиль используется в чертеже.".into());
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
                    affected.push((g.handle.value(), g.graphics(None)));
                }
            }
        }
    }
    let result = source::write(host, "Стили осей", records, &[]);
    if result.is_ok() && !affected.is_empty() {
        crate::level::series::display::publish_written(host, affected.into_iter());
    }
    result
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
        assert_eq!(
            list.default_record(),
            format!("defstyles|{k}|990021345678912345|3|42|future|")
        );
        assert_ne!(k, "1");
        assert_eq!(get(list.current(), "lc").unwrap(), "0");
        assert!(list.current().ends_with("extraX|"));
        assert_eq!(list.changes(&before).len(), 2);
        let DrawingChange::Record(rec) = list.record() else {
            panic!()
        };
        assert_eq!(rec.entries.len(), 2);
        assert!(rec.entries.iter().all(|e| e.code == 1));
        assert_eq!(
            rec.entries[0].value,
            RecordValue::Text(before.styles[0].clone())
        );
        assert!(list.changes(&list).is_empty());
        let again =
            Catalog::decode(list.styles.clone(), Some(list.default_record()), true).unwrap();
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
