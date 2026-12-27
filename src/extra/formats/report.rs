//! Конструктор строит снимок свойств объектов модели и листов. Строки отчёта
//! записываются как собственные ячейки таблицы DWG.
use super::*;
use ocs_plugin_api::host::document::acadrust::objects::ObjectType;
use std::collections::{BTreeMap, BTreeSet};
type Fields = BTreeMap<String, String>;
#[derive(Default)]
pub(in crate::extra) struct Data {
    rows: Vec<(bool, String, Fields)>,
    columns: Vec<(String, String)>,
}
type Rows = Vec<Vec<String>>;
#[derive(Serialize, Deserialize)]
struct Template {
    columns: Rows,
    title: String,
    numbers: bool,
    align: usize,
}
const FILE: &str = "reports.json";
const FORMAT: &str = "Формат";
fn name(key: &str) -> &str {
    match key {
        "format" => FORMAT,
        "axisline" | "axisarc" => "Отдельная ось",
        "posleader" => "Позиционная выноска",
        "mtextleader" => "Выноска для многослойных конструкций",
        "nodalleader" => "Узловая выноска",
        "chainleader" => "Цепная выноска",
        "crestedleader" => "Гребенчатая выноска",
        "nodalsecantleader" => "Узловая секущая выноска",
        "constrline" => "Маркировка линейных конструкций",
        "levelmark" => "Отметка уровня",
        "levelplanmark" => "Отметка уровня на плане",
        "view" => "Вид",
        "viewlabel" | "viewlable" => "Обозначение вида",
        "fragment" => "Обозначение фрагмента",
        "section" => "Сечение/Разрез",
        "dipkey" => "Обозначение уклона",
        "nodemark" => "Обозначение узла",
        "break" => "Обрывы",
        "allocationrange" => "Диапазон распределений",
        "holefilling" => "Заливка отверстий",
        "endmarker" => "Конечный маркер",
        "areamerker" | "areamarker" => "Маркер помещения",
        "revisionmark" => "Маркер изменения",
        "posmark" => "Позиционный маркер",
        "boundingform" => "Граничные формы",
        "deadjoint" => "Неразъемное соединение",
        "weldassembly" => "Сварное соединение",
        "weldjoint" => "Сварной шов",
        "weldleg" => "Сварной катет",
        _ => key,
    }
}
fn properties(key: &str, raw: &str) -> Fields {
    let mut fields = Fields::new();
    for token in raw.split('|') {
        let Some((id, v)) = token.split_at_checked(2) else {
            continue;
        };
        if key == "format" {
            let (field, val) = match id {
                "fv" => (FORMAT, format!("A{v}")),
                "cb" => ("Копировал", v.to_string()),
                "nm" => ("Шаблон", v.to_string()),
                "mt" => ("Кратность", v.to_string()),
                "or" => (
                    "Ориентация",
                    if v == "1" {
                        "Альбомная"
                    } else {
                        "Книжная"
                    }
                    .to_owned(),
                ),
                _ => continue,
            };
            fields.insert(field.into(), val);
        } else if !matches!(id, "si" | "vr" | "xd") && !v.is_empty() {
            let label = match id {
                "nm" => "Наименование",
                "tv" => "Текст",
                "nn" => "Номер",
                _ => id,
            };
            fields.insert(label.into(), v.into());
        }
    }
    fields
}
pub(in crate::extra) fn read(host: &dyn HostApi, sel: &[Handle]) -> Data {
    let doc = host.document();
    let mut out = Data::default();
    let mut columns = BTreeSet::new();
    let sheets: BTreeMap<_, _> = doc
        .objects
        .values()
        .filter_map(|obj| match obj {
            ObjectType::Layout(l) => Some((l.block_record, l.name.as_str())),
            _ => None,
        })
        .collect();
    for e in crate::frame::paper::layouts(doc) {
        let c = e.common();
        let Some(ObjectType::Dictionary(d)) =
            c.xdictionary_handle.and_then(|h| doc.objects.get(&h))
        else {
            continue;
        };
        if d.owner != c.handle || d.get("spds.net.app").is_none() {
            continue;
        }
        for (k, h) in &d.entries {
            let k = k.to_lowercase();
            let Some(key) = k.strip_prefix("spds.net.") else {
                continue;
            };
            let Some(ObjectType::XRecord(rec)) = doc.objects.get(h) else {
                continue;
            };
            let Some(raw) = crate::level::series::net::record(rec) else {
                continue;
            };
            if !raw.starts_with("xd") || rec.owner != d.handle {
                continue;
            }
            let kind = name(key);
            let mut row = properties(key, raw);
            if key == "format" {
                if let Some(sheet) = sheets.get(&c.owner_handle) {
                    row.insert("Лист чертежа".into(), sheet.to_string());
                }
            }
            if row.is_empty() {
                continue;
            }
            columns.extend(row.keys().map(|f| (kind.to_string(), f.clone())));
            out.rows.push((sel.contains(&c.handle), kind.into(), row));
        }
    }
    out.columns = columns.into_iter().collect();
    out.columns.sort_by_key(|(k, f)| (k != FORMAT, f != FORMAT));
    out
}
fn column(kind: &str, key: &str) -> Vec<String> {
    [kind, key, key, "20", "", ""].map(str::to_owned).to_vec()
}
pub(super) fn form_fields(d: Form, data: &Data) -> Result<Form> {
    let mut sources = data
        .columns
        .iter()
        .map(|(k, f)| format!("{k} · {f}"))
        .collect::<Vec<_>>();
    if sources.is_empty() {
        sources.push("Нет объектов СПДС в чертеже".into())
    }
    let mut names = vec!["Выберите шаблон".to_string()];
    names.extend(load::<BTreeMap<String, Template>>(FILE)?.into_keys());
    let columns = data
        .columns
        .first()
        .map(|(k, f)| column(k, f))
        .into_iter()
        .collect();
    Ok(d.width(800.)
        .with_row(row(vec![
            choice(
                "mode",
                "Создать",
                &["Вручную", "По объектам СПДС"],
                usize::from(!data.rows.is_empty()),
            ),
            toggle("selection", "Только выбранные", false),
        ]))
        .with_row(row(vec![
            choice("source", "Объект и свойство", &sources, 0),
            button("add_property", "Добавить столбец"),
        ]))
        .searchable("source")
        .with_control(C::Table {
            id: "columns".into(),
            label: Some("Столбцы отчёта · сортировка + или −, точность от 0 до 8 знаков".into()),
            headers: [
                "Объект",
                "Свойство",
                "Заголовок",
                "Ширина",
                "Точность",
                "Сорт.",
            ]
            .map(str::to_owned)
            .to_vec(),
            rows: columns,
            allow_add: true,
            allow_delete: true,
        })
        .with_row(row(vec![
            txt("caption", "Название таблицы", ""),
            choice("align", "Название", &["По центру", "Слева", "Справа"], 0),
            toggle("numbers", "Нумерация", false),
        ]))
        .with_row(row(vec![
            choice("recipe", "Мои шаблоны", &names, 0),
            button("load_report", "Загрузить"),
            txt("recipe_name", "Новое имя", ""),
            button("save_report", "Сохранить"),
        ]))
        .with_control(info("Следующие поля используются при ручном заполнении.")))
}
fn columns(v: &Values) -> Result<&Rows> {
    match v.get("columns") {
        Some(V::Table(rows))
            if !rows.is_empty() && rows.len() <= 32 && rows.iter().all(|r| r.len() == 6) =>
        {
            Ok(rows)
        }
        _ => Err("Добавьте от 1 до 32 столбцов.".into()),
    }
}
pub(in crate::extra) fn action(o: &Op, e: DialogEvent) -> Result<Reply> {
    let v = &e.current_values;
    match e.control_id.as_str() {
        "add_property" => {
            let (kind, key) = o
                .data
                .report
                .columns
                .get(idx(v, "source"))
                .ok_or("Нет свойств для добавления.")?;
            let mut rows = match v.get("columns") {
                Some(V::Table(rows)) => rows.clone(),
                _ => vec![],
            };
            rows.push(column(kind, key));
            Ok(update(vec![
                ("columns", V::Table(rows)),
                (
                    "mode",
                    V::Choice {
                        index: 1,
                        text: "По объектам СПДС".into(),
                    },
                ),
            ]))
        }
        "save_report" => {
            let mut items: BTreeMap<String, Template> = load(FILE)?;
            let name = text(v, "recipe_name");
            if name.is_empty() || name.chars().count() > 80 || items.contains_key(name) {
                return Err("Укажите новое имя шаблона до 80 символов.".into());
            }
            grid(&o.data.report, v)?;
            items.insert(
                name.into(),
                Template {
                    columns: columns(v)?.clone(),
                    title: text(v, "caption").into(),
                    numbers: yes(v, "numbers"),
                    align: idx(v, "align"),
                },
            );
            store(FILE, &items)?;
            Ok(hint(
                "Шаблон сохранён. Он появится при следующем запуске конструктора.",
            ))
        }
        "load_report" => {
            let Some(V::Choice {
                index: 1..,
                text: name,
            }) = v.get("recipe")
            else {
                return Err("Выберите шаблон.".into());
            };
            let t = load::<BTreeMap<String, Template>>(FILE)?
                .remove(name)
                .ok_or("Откройте конструктор заново.")?;
            Ok(update(vec![
                ("columns", V::Table(t.columns)),
                ("caption", V::Text(t.title)),
                ("numbers", V::Bool(t.numbers)),
                (
                    "align",
                    V::Choice {
                        index: t.align.min(2),
                        text: String::new(),
                    },
                ),
                (
                    "mode",
                    V::Choice {
                        index: 1,
                        text: "По объектам СПДС".into(),
                    },
                ),
            ]))
        }
        _ => Ok(Reply::None),
    }
}
fn numeric(v: &str) -> Option<f64> {
    v.replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}
pub(super) fn grid(data: &Data, v: &Values) -> Result<Grid> {
    let cols = columns(v)?;
    let mut widths = vec![];
    let mut heads = vec![];
    let mut decimals = vec![];
    let mut order = vec![];
    for (i, c) in cols.iter().enumerate() {
        if !data
            .columns
            .iter()
            .any(|(k, f)| k == c[0].trim() && f == c[1].trim())
        {
            return Err(format!("Столбец {}. Нет такого свойства в модели.", i + 1));
        }
        widths.push(
            numeric(&c[3])
                .filter(|n| *n > 0.)
                .ok_or("Укажите ширину в мм.")?,
        );
        heads.push(c[2].clone());
        decimals.push(if c[4].is_empty() {
            None
        } else {
            Some(
                c[4].parse::<usize>()
                    .ok()
                    .filter(|n| *n <= 8)
                    .ok_or("Точность от 0 до 8.")?,
            )
        });
        match c[5].trim() {
            "" => (),
            "+" => order.push((i, false)),
            "-" | "−" => order.push((i, true)),
            _ => return Err("Для сортировки укажите + или −.".into()),
        }
    }
    let mut rows = vec![];
    for (selected, kind, fields) in &data.rows {
        if yes(v, "selection") && !*selected || !cols.iter().any(|c| c[0].trim() == kind) {
            continue;
        }
        let mut row = vec![];
        for (c, digits) in cols.iter().zip(&decimals) {
            let mut val = if c[0].trim() == kind {
                fields.get(c[1].trim()).cloned().unwrap_or_default()
            } else {
                String::new()
            };
            if let (Some(n), Some(d)) = (numeric(&val), digits) {
                val = format!("{n:.d$}").replace('.', ",")
            }
            row.push(val)
        }
        rows.push(row);
        if rows.len() > 998 {
            return Err("Сократите выбор для отчёта.".into());
        }
    }
    if rows.is_empty() {
        return Err("Нет подходящих объектов. Проверьте выбор.".into());
    }
    rows.sort_by(|a, b| {
        order
            .iter()
            .map(|&(i, rev)| {
                let cmp = match (numeric(&a[i]), numeric(&b[i])) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    _ => a[i].cmp(&b[i]),
                };
                if rev {
                    cmp.reverse()
                } else {
                    cmp
                }
            })
            .find(|c| !c.is_eq())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if yes(v, "numbers") {
        heads.insert(0, "№".into());
        widths.insert(0, 12.);
        for (i, r) in rows.iter_mut().enumerate() {
            r.insert(0, (i + 1).to_string())
        }
    }
    let count = widths.len();
    let mut title = vec![String::new(); count];
    title[0] = text(v, "caption").into();
    rows.insert(0, heads);
    rows.insert(0, title);
    let g = Grid {
        widths,
        layout: vec![],
        heights: vec![(n(v, "height") * 19. / 7.5).max(19. / 3.); rows.len()],
        values: rows,
        merged: if count > 1 {
            vec![[0, 0, 0, count - 1]]
        } else {
            vec![]
        },
    };
    g.check()?;
    Ok(g)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn format_report() {
        let mut d = Data::default();
        for f in [3, 1, 2] {
            d.rows.push((
                f != 2,
                FORMAT.into(),
                properties("format", &format!("xd19|fv{f}|or1|mt1")),
            ))
        }
        d.columns.push((FORMAT.into(), FORMAT.into()));
        let mut c = column(FORMAT, FORMAT);
        c[5] = "+".into();
        let v = Values::from([
            ("columns".into(), V::Table(vec![c])),
            ("numbers".into(), V::Bool(true)),
            ("selection".into(), V::Bool(true)),
        ]);
        let g = grid(&d, &v).unwrap();
        assert_eq!(g.values.len(), 4);
        assert_eq!(g.values[2], ["1", "A1"]);
        assert_eq!(g.values[3], ["2", "A3"]);
    }
}
