//! Именованные стили отметок. Каталог в XRecord, связь в XDATA каждой вставки.
use super::{
    series::{self, Format, PATH},
    *,
};
use crate::{form::Values, tools::metrics::Font};
use ocs_plugin_api::host::document::acadrust::xdata::{ExtendedDataRecord, XDataValue};
use ocs_plugin_api::{
    dialog::{DialogActionResponse as Reply, DialogEvent},
    host::{XRecordEntry as Entry, XRecordValue as X},
};
use uuid::Uuid;

pub(crate) const COMMAND: &str = "SPDS_LEVEL_STYLE";
pub(super) const KEY: &str = "LEVEL_STYLES";
const NEW: &str = "Создать стиль…";
const HINT: &str = "Изменения стиля применятся ко всем связанным отметкам.";
pub(super) const UNLINKED: &str = "Без связи";
pub(super) const DEFAULT: Uuid = Uuid::from_u128(1);

pub(super) fn digits_control(digits: usize) -> C {
    C::Choice {
        id: "digits".into(),
        label: "Знаков после запятой".into(),
        options: (1..=4).map(|d| d.to_string()).collect(),
        default_index: digits - 1,
    }
}

pub(super) fn digits(v: &Values) -> Result<usize, &'static str> {
    match v.get("digits") {
        Some(V::Choice {
            index: n @ 0..=3, ..
        }) => Ok(n + 1),
        _ => Err("Выберите точность от 1 до 4."),
    }
}

pub(super) fn stamp(record: &mut ExtendedDataRecord, format: &Format) {
    if let Some(id) = format.link {
        record.add_value(XDataValue::String(format!("LEVEL_STYLE:{id}")));
    }
}

pub(super) fn link(i: &Insert) -> Option<Uuid> {
    let record = i.common.extended_data.get_record(crate::extra::APP)?;
    style_id(record)
}

pub(super) fn style_id(record: &ExtendedDataRecord) -> Option<Uuid> {
    record.values.iter().find_map(|v| {
        let XDataValue::String(s) = v else {
            return None;
        };
        s.strip_prefix("LEVEL_STYLE:")?.parse().ok()
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Style {
    pub(super) id: Uuid,
    pub(super) name: String,
    pub(super) digits: usize,
    pub(super) height: f64,
    pub(super) rise: f64,
    pub(super) font: String,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Catalog {
    pub(super) styles: Vec<Style>,
    active: usize,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 64
        && !name.chars().any(char::is_control)
        && name.to_lowercase() != NEW.to_lowercase()
        && name.to_lowercase() != UNLINKED.to_lowercase()
}

impl Style {
    pub(super) fn format(&self, fonts: &[Font]) -> Format {
        Format {
            link: Some(self.id),
            height: self.height,
            digits: self.digits,
            font: fonts[resolve_font(fonts, &self.font).0].clone(),
        }
    }
}

impl Catalog {
    fn initial(format: Format) -> Self {
        Self {
            active: 0,
            styles: vec![Style {
                id: DEFAULT,
                name: "Основной".into(),
                digits: format.digits,
                height: format.height,
                rise: 7.,
                font: format.font.name,
            }],
        }
    }

    pub(super) fn load(host: &dyn HostApi, fonts: &[Font]) -> Option<Self> {
        Self::from_reader(fonts, |path, key| host.read_xrecord(path, key))
    }
    pub(super) fn from_reader(
        fonts: &[Font],
        read: impl Fn(&[&str], &str) -> Result<Vec<Entry>, String>,
    ) -> Option<Self> {
        match read(PATH, KEY) {
            Ok(entries) => Self::decode(&entries),
            Err(_) => {
                let mut catalog = Self::initial(Format::from_defaults(
                    read(PATH, series::KEY).unwrap_or_default(),
                    fonts,
                ));
                if let Ok((n, _, _, _)) = series::source::from_defaults(read(&[], series::net::KEY))
                {
                    catalog.styles[0].rise = n.rise;
                }
                Some(catalog)
            }
        }
    }
    fn entries(&self) -> Vec<Entry> {
        let mut entries = vec![
            Entry::int16(70, 3),
            Entry::string(1, &self.styles[self.active].name),
        ];
        for style in &self.styles {
            entries.extend([
                Entry::string(1, &style.name),
                Entry::double(40, style.height),
                Entry::string(1, &style.font),
                Entry::int16(70, style.digits as i16),
                Entry::string(1, style.id.to_string()),
                Entry::double(40, style.rise),
            ]);
        }
        entries
    }

    fn decode(entries: &[Entry]) -> Option<Self> {
        let [version, current, rest @ ..] = entries else {
            return None;
        };
        let (X::Int16(version @ 1..=3), X::String(current)) = (&version.value, &current.value)
        else {
            return None;
        };
        let mut styles = Vec::new();
        let mut names = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        let width = match version {
            1 => 3,
            2 => 5,
            _ => 6,
        };
        if rest.len() % width != 0 {
            return None;
        }
        for row in rest.chunks_exact(width) {
            let [name, height, font, tail @ ..] = row else {
                return None;
            };
            let (tail, rise) = if *version == 3 {
                let [fields @ .., entry] = tail else {
                    return None;
                };
                let X::Double(rise) = entry.value else {
                    return None;
                };
                if !(0.01..=1000.).contains(&rise) {
                    return None;
                }
                (fields, rise)
            } else {
                (tail, 7.)
            };
            let (id, digits) = match tail {
                // В 0.9.1 у записей не было идентификаторов. До первой записи
                // v2 порядок в исходном каталоге даёт воспроизводимую связь.
                [] if *version == 1 => (Uuid::from_u128(styles.len() as u128 + 1), 3),
                [digits, id] => match (&digits.value, &id.value) {
                    (X::Int16(n @ 1..=4), X::String(id)) => (id.parse().ok()?, *n as usize),
                    _ => return None,
                },
                _ => return None,
            };
            let (X::String(name), X::Double(height), X::String(font)) =
                (&name.value, &height.value, &font.value)
            else {
                return None;
            };
            if !valid_name(name)
                || !ids.insert(id)
                || !names.insert(name.to_lowercase())
                || font.is_empty()
                || !(0.01..=1000.).contains(height)
            {
                return None;
            }
            styles.push(Style {
                id,
                rise,
                digits,
                name: name.clone(),
                height: *height,
                font: font.clone(),
            });
        }
        let active = styles.iter().position(|s| s.name == *current)?;
        Some(Self { styles, active })
    }

    fn set(&mut self, index: usize, mut style: Style) -> Result<(), &'static str> {
        if index > self.styles.len() {
            return Err("Выберите стиль отметок.");
        }
        if !valid_name(&style.name) {
            return Err("Введите имя стиля от 1 до 64 символов.");
        }
        if !(0.01..=1000.).contains(&style.height) {
            return Err("Высота текста должна быть от 0,01 до 1000 мм.");
        }
        if !(0.01..=1000.).contains(&style.rise) {
            return Err("Высота полки должна быть от 0,01 до 1000 мм.");
        }
        let name = style.name.to_lowercase();
        if self
            .styles
            .iter()
            .enumerate()
            .any(|(i, s)| i != index && s.name.to_lowercase() == name)
        {
            return Err("Такое имя уже есть. Введите другое имя.");
        }
        if index == self.styles.len() {
            self.styles.push(style);
        } else {
            style.id = self.styles[index].id;
            self.styles[index] = style;
        }
        self.active = index;
        Ok(())
    }

    fn save(&self, host: &mut dyn HostApi, font: &Font) -> Result<(), String> {
        let entries = self.entries();
        let old = host.read_xrecord(PATH, KEY).ok();
        if old.as_ref() == Some(&entries) {
            return Ok(());
        }
        let current = &self.styles[self.active];
        let previous = match &old {
            Some(entries) => Self::decode(entries).ok_or("Не удалось прочитать стили отметок.")?,
            None => Self::load(host, &Font::choices(host))
                .ok_or("Не удалось прочитать стиль отметок.")?,
        };
        let changed = previous.styles.iter().find(|s| {
            s.id == current.id
                && (s.height != current.height
                    || s.font != current.font
                    || s.digits != current.digits
                    || s.rise != current.rise)
        });
        let (updates, native, plans) = if let Some(prev) = changed {
            (
                super::properties::linked_updates(host, current)?,
                series::native_updates(host, prev, current)?,
                super::plan::net::linked_updates(host, prev, current),
            )
        } else {
            (vec![], vec![], vec![])
        };
        font.ensure(host)?;
        if old.is_some() {
            host.update_xrecord(PATH, KEY, entries)?;
        } else {
            host.create_xrecord(PATH, KEY, entries)?;
        }
        let count = updates.len() + native.len() + plans.len();
        if count > 0 {
            let result = (|| {
                series::source::update_group(host, "Стиль отметок", &native, &plans)?;
                if !updates.is_empty() {
                    super::properties::apply(host, updates)?;
                }
                Ok::<_, String>(())
            })();
            if let Err(e) = result {
                if let Some(before) = old {
                    host.update_xrecord(PATH, KEY, before)?;
                } else {
                    host.delete_xrecord(PATH, KEY)?;
                }
                return Err(e);
            }
            host.push_info(&format!("Обновлено отметок уровня — {count}."));
        }
        host.set_dirty();
        Ok(())
    }
}

pub(super) fn current_rise(host: &dyn HostApi) -> Option<f64> {
    let catalog = Catalog::decode(&host.read_xrecord(PATH, KEY).ok()?)?;
    Some(catalog.styles[catalog.active].rise)
}

pub(super) fn apply_current(host: &dyn HostApi, fonts: &[Font], format: &mut Format) {
    let Ok(entries) = host.read_xrecord(PATH, KEY) else {
        format.link = Some(DEFAULT);
        return;
    };
    let Some(catalog) = Catalog::decode(&entries) else {
        return;
    };
    *format = catalog.styles[catalog.active].format(fonts);
}

// Текстовый стиль DWG могли удалить или переименовать после сохранения набора.
fn resolve_font(fonts: &[Font], name: &str) -> (usize, &'static str) {
    let find = |name: &str| fonts.iter().position(|f| f.name.eq_ignore_ascii_case(name));
    match find(name) {
        Some(index) => (index, HINT),
        None => (
            find("Standard").unwrap_or(0),
            "Стиль текста отсутствует в чертеже. Выберите замену или оставьте Standard.",
        ),
    }
}

pub(crate) struct Editor {
    catalog: Catalog,
    fonts: Vec<Font>,
}
pub(crate) struct Changes(Catalog, Font, Catalog);
impl Changes {
    pub(crate) fn check(&self, host: &dyn HostApi) -> Result<(), String> {
        if Catalog::load(host, &Font::choices(host)).as_ref() != Some(&self.2) {
            return Err("Стили отметок изменились. Откройте редактор повторно.".into());
        }
        Ok(())
    }
    pub(crate) fn save(self, host: &mut dyn HostApi) -> Result<(), String> {
        self.0.save(host, &self.1)
    }
}
impl Editor {
    pub(crate) fn new(host: &dyn HostApi) -> Result<Self, String> {
        let fonts = Font::choices(host);
        let catalog = Catalog::load(host, &fonts).ok_or(
            "Не удалось прочитать стили отметок. Данные в чертеже сохранены без изменений.",
        )?;
        Ok(Self { catalog, fonts })
    }
    pub(crate) fn changes(&self, v: &Values) -> Result<Option<Changes>, &'static str> {
        let (next, font) = self.parse(v)?;
        let mut original = self.catalog.clone();
        let style = &mut original.styles[original.active];
        // Не записываем подстановку отсутствующего шрифта при правке только осей.
        style.font = self.fonts[resolve_font(&self.fonts, &style.font).0]
            .name
            .clone();
        Ok((next != original).then_some(Changes(next, font, self.catalog.clone())))
    }
    fn parse(&self, v: &Values) -> Result<(Catalog, Font), &'static str> {
        let (
            Some(V::Choice { index, .. }),
            Some(V::Text(name)),
            Some(V::Number(height)),
            Some(V::Number(rise)),
            Some(V::Choice { index: font, .. }),
        ) = (
            v.get("style"),
            v.get("name"),
            v.get("height"),
            v.get("rise"),
            v.get("font"),
        )
        else {
            return Err("Проверьте имя, высоту и стиль текста.");
        };
        let font = self.fonts.get(*font).ok_or("Выберите стиль текста.")?;
        let mut next = self.catalog.clone();
        next.set(
            *index,
            Style {
                id: Uuid::new_v4(),
                digits: digits(v)?,
                name: name.trim().into(),
                height: *height,
                rise: *rise,
                font: font.name.clone(),
            },
        )?;
        Ok((next, font.clone()))
    }
}

impl Editor {
    pub(crate) fn controls(&self, previous: &Values, hint: &str) -> Vec<C> {
        let style = &self.catalog.styles[self.catalog.active];
        let mut options = self
            .catalog
            .styles
            .iter()
            .map(|s| s.name.clone())
            .collect::<Vec<_>>();
        options.push(NEW.into());
        let mut fields = vec![
            C::Choice {
                id: "style".into(),
                label: "Стиль отметок".into(),
                options,
                default_index: self.catalog.active,
            },
            C::Text {
                id: "name".into(),
                label: "Имя стиля".into(),
                default: style.name.clone(),
            },
            C::Number {
                id: "height".into(),
                label: "Высота текста, мм".into(),
                default: style.height,
                min: Some(0.01),
                max: Some(1000.),
                step: None,
            },
            Font::control(&self.fonts, &style.font),
            digits_control(style.digits),
            C::Number {
                id: "rise".into(),
                label: "Высота полки, мм".into(),
                default: style.rise,
                min: Some(0.01),
                max: Some(1000.),
                step: None,
            },
            C::Label {
                id: hint.into(),
                text: resolve_font(&self.fonts, &style.font).1.into(),
                align_h: None,
            },
        ];
        for field in &mut fields {
            match field {
                C::Number { id, default, .. } => {
                    if let Some(V::Number(n)) = previous.get(id) {
                        *default = *n
                    }
                }
                C::Text { id, default, .. } => {
                    if let Some(V::Text(s)) = previous.get(id) {
                        *default = s.clone()
                    }
                }
                C::Choice {
                    id, default_index, ..
                } => {
                    if let Some(V::Choice { index, .. }) = previous.get(id) {
                        *default_index = *index
                    }
                }
                C::Label { id, text, .. } => {
                    if let Some(V::Text(s)) = previous.get(id) {
                        *text = s.clone()
                    }
                }
                _ => {}
            }
        }
        fields
    }
    pub(crate) fn action(&self, e: DialogEvent, hint_id: &str) -> Reply {
        if e.control_id == "style" && e.action == "change" {
            let Some(V::Choice { index, .. }) = e.value else {
                return Reply::None;
            };
            let mut values = Values::new();
            let mut hint = HINT;
            if let Some(style) = self.catalog.styles.get(index) {
                values.insert("name".into(), V::Text(style.name.clone()));
                values.insert("height".into(), V::Number(style.height));
                values.insert("rise".into(), V::Number(style.rise));
                values.insert(
                    "digits".into(),
                    V::Choice {
                        index: style.digits - 1,
                        text: style.digits.to_string(),
                    },
                );
                let (index, message) = resolve_font(&self.fonts, &style.font);
                hint = message;
                values.insert(
                    "font".into(),
                    V::Choice {
                        index,
                        text: self.fonts[index].name.clone(),
                    },
                );
            } else {
                values.insert("name".into(), V::Text(String::new()));
            }
            values.insert(hint_id.into(), V::Text(hint.into()));
            return Reply::UpdateValues(values);
        }
        Reply::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(name: &str, height: f64) -> Style {
        Style {
            id: if name == "Основной" {
                DEFAULT
            } else {
                Uuid::from_u128(2)
            },
            digits: 3,
            name: name.into(),
            height,
            rise: 7.,
            font: "Standard".into(),
        }
    }

    #[test]
    fn create_rename_and_read_back() {
        let mut catalog = Catalog {
            active: 0,
            styles: vec![style("Основной", 5.)],
        };
        catalog.set(1, style("Крупный", 7.)).unwrap();
        let mut renamed = style("Мелкий", 3.5);
        renamed.id = Uuid::new_v4();
        catalog.set(1, renamed).unwrap();
        assert_eq!(catalog.active, 1);
        assert_eq!(
            catalog.styles,
            [style("Основной", 5.), style("Мелкий", 3.5)]
        );
        assert_eq!(Catalog::decode(&catalog.entries()), Some(catalog));
    }

    #[test]
    fn style_ids_survive_roundtrip_with_omitted_fields() {
        let entries = vec![
            Entry::int16(70, 1),
            Entry::string(1, "План"),
            Entry::string(1, "Основной"),
            Entry::double(40, 5.),
            Entry::string(1, "Standard"),
            Entry::string(1, "План"),
            Entry::double(40, 4.),
            Entry::string(1, "Arial"),
        ];
        let mut catalog = Catalog::decode(&entries).unwrap();
        let id = catalog.styles[1].id;
        assert_eq!(catalog.active, 1);
        assert_ne!(id, DEFAULT);
        assert_eq!(catalog.styles[1].digits, 3);
        catalog.styles[1].digits = 1;
        let upgraded = Catalog::decode(&catalog.entries()).unwrap();
        assert_eq!(upgraded.styles[1].id, id);
        assert_eq!(upgraded.styles[1].digits, 1);
    }

    #[test]
    fn refuse_duplicates_invalid_values_and_broken_records() {
        let mut catalog = Catalog {
            active: 0,
            styles: vec![style("Основной", 5.)],
        };
        let original = catalog.entries();
        let mut version_two = original.clone();
        version_two.pop();
        version_two[0] = Entry::int16(70, 2);
        assert_eq!(Catalog::decode(&version_two), Some(catalog.clone()));
        let mut bad = style("Новый", 5.);
        bad.rise = 0.;
        assert!(catalog.set(1, bad).is_err());
        for bad in [
            style("ОСНОВНОЙ", 5.),
            style("", 5.),
            style(NEW, 5.),
            style("А", f64::NAN),
            style("Б", 0.),
        ] {
            assert!(catalog.set(1, bad).is_err());
        }
        assert_eq!(catalog.entries(), original);
        for i in 0..original.len() {
            assert!(Catalog::decode(&original[..i]).is_none());
        }
        let mut unknown = original;
        unknown[0] = Entry::int16(70, 4);
        assert!(Catalog::decode(&unknown).is_none());
    }
}
