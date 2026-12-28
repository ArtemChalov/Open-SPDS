use super::*;
use crate::{
    frame::net,
    level::series::net::{field, number},
};
const FILE: &str = "notes.json";
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Note {
    group: String,
    title: String,
    body: String,
}
impl Note {
    fn label(&self) -> String {
        format!(
            "{} · {}",
            self.title.chars().take(78).collect::<String>(),
            self.group
        )
    }
}

// Встроенный каталог и явные дополнения из Templates доступны в обоих диалогах.
// Личные заметки из notes.json загружаются отдельно и никогда не меняют каталог.
fn dictionary() -> Result<Vec<Note>> {
    let path = user_template("DictionaryNET.xml").or_else(|| user_template("dictionaryNET.xml"));
    let xml = path.and_then(|p| fs::read_to_string(p).ok());
    catalog(xml.as_deref())
}

fn catalog(xml: Option<&str>) -> Result<Vec<Note>> {
    let entries: Vec<(u32, String, String, String)> =
        serde_json::from_str(include_str!("notes.json")).map_err(|e| e.to_string())?;
    let extra = xml.map_or_else(Vec::new, parse_xml);
    let mut notes: Vec<_> = extra.iter().map(|(_, note)| note.clone()).collect();
    for (id, group, title, body) in entries {
        // У двух ГОСТов в совместимых словарях одинаковый ID 1006.
        // Коды и обозначения сопоставляем по названию, а не только по номеру.
        if extra.iter().any(|(key, n)| {
            n.group == group && (n.title == title || (id < 1000 && *key == Some(id)))
        }) {
            continue;
        }
        notes.push(Note { group, title, body });
    }
    Ok(notes)
}

fn parse_xml(raw: &str) -> Vec<(Option<u32>, Note)> {
    let Ok(xml) = roxmltree::Document::parse(raw) else {
        return vec![];
    };
    let nodes = xml.descendants().filter(|n| n.has_tag_name("Node"));
    fn field<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> &'a str {
        node.descendants()
            .find(|f| f.has_tag_name(name))
            .and_then(|a| a.text())
            .unwrap_or("")
            .trim()
    }
    let ids = nodes
        .clone()
        .map(|n| (field(n, "ID"), n))
        .collect::<HashMap<_, _>>();
    let mut out = vec![];
    for node in nodes.filter(|n| field(*n, "Type") == "TextNode") {
        let body = field(node, "MTextContent");
        if body.is_empty() {
            continue;
        }
        let mut group = vec![];
        let mut current = field(node, "ParentID");
        for _ in 0..15 {
            let Some(&parent) = ids.get(current) else {
                break;
            };
            if matches!(
                field(parent, "Type"),
                "TechnicalNotesRoot" | "DeadJointGOSTRoot" | "AreaMarkDefinitions"
            ) {
                group.push(match field(parent, "Type") {
                    "TechnicalNotesRoot" => "Технические надписи",
                    "DeadJointGOSTRoot" => "Соединения. ГОСТ",
                    _ => "Определения маркера помещения",
                });
                group.reverse();
                out.push((
                    field(node, "ID").parse().ok(),
                    Note {
                        group: group.join(" / "),
                        title: field(node, "DisplayText").to_owned(),
                        body: body.replace(r"\P", "\n"),
                    },
                ));
                break;
            }
            group.push(field(parent, "Name"));
            current = field(parent, "ParentID")
        }
    }
    out
}
pub(super) fn setup(
    o: &mut Op,
    s: f64,
    doc: &ocs_plugin_api::host::Document,
) -> Result<(Form, &'static str)> {
    let edit = o.cmd == Library;
    let cat = net::load(doc, 2)?;
    let style = cat.current();
    let s = if field(style, "an")? == "1" {
        s
    } else {
        number(style, "us")?
    };
    o.data.notes = load(FILE)?;
    let personal = o.data.notes.len();
    if edit {
        o.data.imports = dictionary()?;
    } else {
        o.data.notes.extend(dictionary()?);
    }
    let mut labels = vec![if edit {
        "Новая запись".to_string()
    } else {
        "Свой текст".to_string()
    }];
    labels.extend(o.data.notes.iter().enumerate().map(|(i, n)| {
        if !edit && i < personal {
            format!("Мои · {}", n.label())
        } else {
            n.label()
        }
    }));
    let d = form(
        o.cmd,
        if edit {
            "Сохранить"
        } else {
            "Указать точку"
        },
    )
    .with_control(choice(
        "preset",
        if edit {
            "Моя библиотека"
        } else {
            "Библиотека надписей"
        },
        &labels,
        0,
    ))
    .searchable("preset");
    if edit {
        let labels = o.data.imports.iter().map(Note::label).collect::<Vec<_>>();
        let d = d
            .with_control(choice("source", "Каталог СПДС", &labels, 0))
            .searchable("source")
            .with_control(button("import", "Скопировать в новую запись"));
        Ok((
            d.with_control(button("load", "Открыть выбранную запись"))
                .with_row(row(vec![
                    txt("category", "Раздел / подраздел", "Общие указания"),
                    txt("title", "Название", ""),
                ]))
                .with_control(area(
                    "body",
                    "Текст надписи · если пусто, используется название",
                    "",
                    5,
                ))
                .with_control(toggle(
                    "delete",
                    "Удалить выбранную запись при сохранении",
                    false,
                )),
            "Скопируйте образец в личную библиотеку и проверьте нормы для своего проекта.",
        ))
    } else {
        Ok((
            d.with_control(button("append", "Добавить выбранный текст в поле ниже"))
                .with_control(area(
                    "body",
                    "Текст надписи · Enter добавляет строку",
                    "",
                    5,
                ))
                .with_row(row(vec![
                    num("height", "Высота, мм", number(style, "th")?, 0.1, 100.),
                    num("width", "Ширина, мм", 100., 1., 2000.),
                    scale(s),
                ])),
            "Для вставки образца выберите его и нажмите «Указать точку». Проверьте нормы для своего проекта.",
        ))
    }
}
fn selected<'a>(o: &'a Op, v: &Values) -> Option<&'a Note> {
    o.data.notes.get(idx(v, "preset").checked_sub(1)?)
}
pub(super) fn action(o: &Op, e: DialogEvent) -> Reply {
    let v = &e.current_values;
    if e.control_id == "import" {
        if let Some(note) = o.data.imports.get(idx(v, "source")) {
            return update(vec![
                (
                    "preset",
                    V::Choice {
                        index: 0,
                        text: "Новая запись".into(),
                    },
                ),
                ("delete", V::Bool(false)),
                ("category", V::Text(note.group.clone())),
                ("title", V::Text(note.title.clone())),
                ("body", V::Text(note.body.clone())),
            ]);
        }
    }
    let Some(note) = selected(o, v) else {
        return Reply::None;
    };
    match e.control_id.as_str() {
        "load" => update(vec![
            ("category", V::Text(note.group.clone())),
            ("title", V::Text(note.title.clone())),
            ("body", V::Text(note.body.clone())),
        ]),
        "append" => {
            let body = text(v, "body");
            let body = if body.is_empty() {
                note.body.clone()
            } else {
                format!("{body}\n{}", note.body)
            };
            update(vec![("body", V::Text(body))])
        }
        _ => Reply::None,
    }
}
fn content<'a>(o: &'a Op, v: &'a Values) -> &'a str {
    let custom = text(v, "body");
    if o.cmd == Library && custom.is_empty() {
        return text(v, "title");
    }
    if o.cmd == Cmd::Note && custom.is_empty() {
        selected(o, v).map_or("", |t| &t.body)
    } else {
        custom
    }
}
pub(super) fn validate(o: &Op, v: &Values) -> Result<()> {
    if o.cmd == Library {
        if yes(v, "delete") {
            return selected(o, v)
                .map(|_| ())
                .ok_or("Выберите удаляемую запись.".into());
        }
        if text(v, "title").is_empty() || text(v, "category").is_empty() {
            return Err("Укажите раздел и название записи.".into());
        }
        if o.data.notes.iter().enumerate().any(|(i, t)| {
            i + 1 != idx(v, "preset")
                && t.group == text(v, "category")
                && t.title == text(v, "title")
        }) {
            return Err("Запись с таким названием уже есть в разделе.".into());
        }
    }
    let body = content(o, v);
    if body.is_empty() || body.chars().count() > 8000 {
        return Err("Введите текст до 8000 знаков или выберите готовую надпись.".into());
    }
    Ok(())
}
pub(super) fn apply(mut o: Op, host: &mut dyn HostApi) -> Result<()> {
    let v = &o.v;
    if o.cmd == Library {
        let i = idx(v, "preset");
        let list = &mut o.data.notes;
        if yes(v, "delete") {
            list.remove(i - 1);
        } else {
            let note = Note {
                group: text(v, "category").into(),
                title: text(v, "title").into(),
                body: if text(v, "body").is_empty() {
                    text(v, "title")
                } else {
                    text(v, "body")
                }
                .to_string(),
            };
            if i == 0 {
                list.push(note)
            } else {
                list[i - 1] = note
            }
        }
        store(FILE, list)?;
        host.push_info("Библиотека Open SPDS обновлена.");
        return Ok(());
    }
    let s = n(v, "scale");
    let body = content(&o, v)
        .replace("\r\n", "\n")
        .replace(['\n', '\r'], r"\P");
    let mut t = MText::with_value(body, o.pts[0].v(o.z))
        .with_width(n(v, "width") * s)
        .with_height(n(v, "height") * s);
    let doc = host.document();
    let cat = net::load(doc, 2)?;
    let style = cat.current();
    let (layer, color) = net::appearance(doc, 2)?;
    t.common.layer = layer;
    t.common.color = color;
    let font = field(style, "ts")?.to_owned();
    t.drawing_direction =
        ocs_plugin_api::host::document::entities::mtext::DrawingDirection::ByStyle;
    t.rectangle_height = Some(50. * s);
    let annotate = field(style, "an")? == "1";
    t.is_annotative = annotate;
    if doc.text_styles.get(&font).is_none() {
        if font != "GOST-2.304_Type-B" {
            return Err("Нет текстового стиля технической надписи.".into());
        }
        host.table_operation(ocs_plugin_api::host::TableOperation::TextStyleCreate {
            config: ocs_plugin_api::host::TextStyleConfig {
                name: font.clone(),
                font_file: Some("GOST Common.ttf".into()),
                true_type_font: Some("GOST Common".into()),
                ..Default::default()
            },
        })?;
    }
    t.style = font;
    host.begin_undo_group("Техническая надпись");
    let result = insert(host, t, annotate);
    host.end_undo_group();
    result
}

fn insert(host: &mut dyn HostApi, mut t: MText, annotate: bool) -> Result<()> {
    let h = host.add_entity(E::MText(Box::new(t.clone())));
    if h.is_null() {
        return Err("Не удалось вставить многострочный текст.".into());
    }
    if annotate {
        if let Err(e) = context(host, h) {
            if !host.remove_entity(h) {
                return Err(e);
            }
            t.is_annotative = false;
            host.push_info(&format!("Фиксированная высота надписи. {e}"));
            return insert(host, t, false);
        }
    }
    host.set_dirty();
    Ok(())
}

// Штатная команда редактора создаёт словари и объект контекста вместе с
// XData. Одного AcadAnnotative недостаточно для видимости в AutoCAD.
fn context(host: &mut dyn HostApi, h: Handle) -> Result<()> {
    use ocs_plugin_api::host::CommandRequest as R;
    let selection = host.selection();
    // Передаём дескриптор в одной командной строке, чтобы скрыть
    // промежуточный запрос выбора и не перехватить пользовательский ввод.
    let result = host
        .run_command(R::RunQuiet {
            line: format!("AIOBJECTSCALEADD 0x{:X} ENTER", h.value()),
        })
        .and_then(|step| {
            if step.status != "completed"
                || host
                    .document()
                    .get_entity(h)
                    .is_none_or(|e| e.common().xdictionary_handle.is_none())
            {
                Err("Редактор не создал контекст масштаба.".into())
            } else {
                Ok(())
            }
        });
    let _ = host.set_selection(&selection);
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn offline_catalog() {
        let all = catalog(None).unwrap();
        assert_eq!(all.len(), 108);
        let mut labels = HashSet::new();
        for n in &all {
            assert!(labels.insert(n.label()));
            assert!(!n.title.is_empty() && !n.body.trim().is_empty());
            assert!(n.body.chars().count() <= 8000);
            assert!(!n.body.contains(r"\P"));
        }
        for (root, count) in [
            ("Технические надписи / ", 82),
            ("Соединения. ГОСТ / ", 14),
            ("Определения маркера помещения / ", 12),
        ] {
            assert_eq!(
                all.iter().filter(|n| n.group.starts_with(root)).count(),
                count
            );
        }
        assert!(all[81].body.contains('\n'));
        assert_eq!(all[107].body, "ОСТ 92-1190-78");
    }

    #[test]
    fn optional_xml_extends_catalog_and_preserves_both_standards() {
        for raw in ["", "<broken>", "<Root/>"] {
            assert_eq!(catalog(Some(raw)).unwrap().len(), 108);
        }
        let xml = r#"<Root>
          <Node><ID>1</ID><Type>DeadJointGOSTRoot</Type></Node>
          <Node><ID>2</ID><ParentID>1</ParentID><Name>Соединения сварные</Name></Node>
          <Node><ID>1006</ID><ParentID>2</ParentID><Type>TextNode</Type>
          <DisplayText>ГОСТ 15164-78</DisplayText><MTextContent>Первый\PВторой</MTextContent></Node>
          <Node><ID>11</ID><ParentID>2</ParentID><Type>TextNode</Type>
          <DisplayText>Свой</DisplayText><MTextContent>Образец</MTextContent></Node>
        </Root>"#;
        let notes = catalog(Some(xml)).unwrap();
        assert_eq!(notes.len(), 109);
        assert_eq!(notes[0].body, "Первый\nВторой");
        assert_eq!(notes[1].title, "Свой");
        assert!(notes.iter().any(|n| n.body == "ГОСТ 14806-80"));
        assert!(notes.iter().any(|n| n.body.contains("С255")));
    }
}
