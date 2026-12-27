//! Личные шаблоны задают только устройство листа, без реквизитов проекта.
use super::*;
use crate::{
    axis::editor::button,
    extra::{load, store},
};
use ocs_plugin_api::dialog::{DialogActionResponse as Reply, DialogEvent};
const FILE: &str = "sheets.json";
const CHOICES: [&str; 6] = ["type", "size", "multiple", "main", "side", "top"];
#[derive(serde::Serialize, serde::Deserialize)]
struct Template {
    category: String,
    name: String,
    choices: [usize; 6],
    right: bool,
}
type Bank = Vec<Template>;
fn label(t: &Template) -> String {
    format!("{} · {}", t.category, t.name)
}
fn options(bank: &Bank) -> Vec<String> {
    std::iter::once("Новый шаблон".into())
        .chain(bank.iter().map(label))
        .collect()
}
pub(super) fn controls(d: DialogDef) -> DialogDef {
    let bank = load::<Bank>(FILE).unwrap_or_default();
    d.with_row(DialogRow::new(vec![
        C::Choice {
            id: "preset".into(),
            label: "Мои шаблоны".into(),
            options: options(&bank),
            default_index: 0,
        },
        button("sheet_open", "Открыть"),
        button("sheet_delete", "Удалить"),
    ]))
    .with_row(DialogRow::new(vec![
        field("category", "Категория"),
        field("preset_name", "Имя"),
        button("sheet_save", "Сохранить шаблон"),
    ]))
}
fn get<'a>(v: &'a Values, key: &str) -> &'a str {
    if let Some(V::Text(s)) = v.get(key) {
        s.trim()
    } else {
        ""
    }
}
pub(super) fn names(v: &Values) -> Result<Option<(&str, &str)>, String> {
    let cat = get(v, "category");
    let name = get(v, "preset_name");
    if cat.is_empty() && name.is_empty() {
        return Ok(None);
    }
    if [cat, name]
        .iter()
        .any(|s| s.is_empty() || s.contains(['|', '\n', '\r']) || s.chars().count() > 80)
    {
        return Err("Введите категорию и имя до 80 символов без знака |.".into());
    }
    Ok(Some((cat, name)))
}
fn handle(e: DialogEvent) -> Result<Values, String> {
    let mut bank = load::<Bank>(FILE)?;
    let v = e.current_values;
    let i = index(&v, "preset");
    let chosen = i.checked_sub(1).and_then(|i| bank.get(i));
    if i > 0
        && !matches!(v.get("preset"),Some(V::Choice{text,..}) if chosen.is_some_and(|t|label(t)==*text))
    {
        return Err("Список шаблонов изменился. Откройте окно повторно.".into());
    }
    let mut out = Values::new();
    let mut selected = i;
    let msg = match e.control_id.as_str() {
        "sheet_open" => {
            let t = chosen.ok_or("Выберите сохранённый шаблон.")?;
            for ((key, idx), limit) in CHOICES
                .into_iter()
                .zip(t.choices)
                .zip([5, 10, 9, 10, 11, 3])
            {
                if idx >= limit {
                    return Err("Шаблон повреждён.".into());
                }
                out.insert(
                    key.into(),
                    V::Choice {
                        index: idx,
                        text: String::new(),
                    },
                );
            }
            out.insert("right".into(), V::Bool(t.right));
            out.insert("category".into(), V::Text(t.category.clone()));
            out.insert("preset_name".into(), V::Text(t.name.clone()));
            "Параметры листа загружены."
        }
        "sheet_delete" => {
            let t = chosen.ok_or("Выберите сохранённый шаблон.")?;
            if names(&v)? != Some((t.category.as_str(), t.name.as_str())) {
                return Err("Сначала откройте удаляемый шаблон.".into());
            }
            bank.remove(i - 1);
            store(FILE, &bank)?;
            selected = 0;
            out.insert("category".into(), V::Text(String::new()));
            out.insert("preset_name".into(), V::Text(String::new()));
            "Шаблон удалён из личной библиотеки."
        }
        _ => {
            let (category, name) = names(&v)?.ok_or("Укажите категорию и имя.")?;
            let s = Sheet::parse(v.clone())?;
            if bank
                .iter()
                .enumerate()
                .any(|(j, t)| i != j + 1 && t.category == category && t.name == name)
            {
                return Err("В этой категории уже есть такой шаблон.".into());
            }
            let t = Template {
                category: category.into(),
                name: name.into(),
                choices: CHOICES.map(|k| index(&s.values, k)),
                right: matches!(s.values.get("right"), Some(V::Bool(true))),
            };
            if i == 0 {
                bank.push(t);
                selected = bank.len()
            } else {
                bank[i - 1] = t
            }
            store(FILE, &bank)?;
            "Параметры сохранены в личной библиотеке."
        }
    };
    out.insert(
        "preset".into(),
        V::ChoiceOptions {
            options: options(&bank),
            selected_index: selected,
        },
    );
    out.insert(crate::form::HINT.into(), V::Text(msg.into()));
    Ok(out)
}
pub(super) fn action(e: DialogEvent) -> Reply {
    Reply::UpdateValues(
        handle(e).unwrap_or_else(|msg| Values::from([(crate::form::HINT.into(), V::Text(msg))])),
    )
}
