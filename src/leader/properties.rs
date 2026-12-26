use super::command::strings;
use super::*;
use crate::level::properties::row;
use ocs_plugin_api::host::{
    EditablePropertySection as Section, PropertyEditor as Editor, PropertyValue as V,
};
const SIDE: [&str; 2] = ["Вправо", "Влево"];
const DASH: [&str; 2] = ["Прерывистый", "Непрерывный"];
const YES: [&str; 2] = ["Нет", "Да"];
pub(crate) fn section(doc: &CadDocument, items: &[Leader]) -> Section {
    let k = items[0].kind;
    let same = items.iter().all(|m| m.kind == k);
    let mut rows = vec![];
    let mut add = |id: &str, label: &str, editor, get: &dyn Fn(&Leader) -> V| {
        rows.push(row(id, label, editor, items.iter().map(get)))
    };
    let choice = |s: &[&str]| Editor::Choice(strings(s));
    let num = |min, max| Editor::Number {
        min: Some(min),
        max: Some(max),
    };
    if same {
        add(
            "source_style",
            "Стиль",
            k.catalog(doc)
                .map(|s| Editor::Choice(s.names()))
                .unwrap_or(Editor::ReadOnly),
            &|m| V::Text(catalog::name(&m.style).into()),
        );
    }
    add("an", "Аннотативный", choice(&YES), &|m| {
        V::Text(YES[usize::from(m.val("an") == "True")].into())
    });
    add(
        "font",
        "Стиль текста",
        Editor::Choice(Font::for_doc(doc).into_iter().map(|f| f.name).collect()),
        &|m| V::Text(m.font.name.clone()),
    );
    add(
        "height",
        if same && k == Position {
            "Высота текста верхней строки"
        } else {
            "Высота текста"
        },
        num(0.01, 1000.),
        &|m| V::Number(m.n(m.kind.height())),
    );
    add("us", "Масштаб", num(0.01, 100000.), &|m| {
        V::Number(m.n("us"))
    });
    add(
        "ta",
        "Выравнивание текста",
        choice(&ALIGN),
        &|m| V::Text(ALIGN[m.n("ta") as usize].into()),
    );
    if items.iter().all(|m| m.kind != Linear) {
        add(
            "side",
            if same && k == Position {
                "Сторона"
            } else {
                "Положение полки"
            },
            choice(&SIDE),
            &|m| V::Text(SIDE[usize::from(m.left())].into()),
        )
    }
    if items.iter().all(|m| m.kind.arrow()) {
        add("at", "Тип символа", choice(&ARROWS), &|m| {
            V::Text(ARROWS[m.n("at") as usize].into())
        });
        add(
            "as",
            "Размер стрелки",
            num(0.01, 1000.),
            &|m| V::Number(m.n("as")),
        );
    }
    if same {
        if k == Multi {
            let count = items.iter().map(|m| m.rows().len()).min().unwrap_or(0);
            for i in 0..count {
                add(
                    &format!("row{i}"),
                    &format!("Строка {}", i + 1),
                    Editor::Text,
                    &|m| V::Text(m.rows()[i].into()),
                )
            }
        } else {
            for key in k.text_keys() {
                add(
                    key,
                    match key {
                        "nn" => "Номер узла",
                        "sn" => "Номер листа",
                        "na" => "Адрес узла",
                        "t1" if k == Position => "Текст верхней строки",
                        "t2" if k == Position => "Текст нижней строки",
                        "t1" => "Первая строка",
                        _ => "Вторая строка",
                    },
                    Editor::Text,
                    &|m| V::Text(m.val(key).into()),
                )
            }
        }
        if k.node() {
            add(
                "tph2",
                "Высота малого текста",
                num(0.01, 1000.),
                &|m| V::Number(m.n("tph2")),
            )
        }
        match k {
            Position => {
                add(
                    "tp2",
                    "Высота текста нижней строки",
                    num(0.01, 1000.),
                    &|m| V::Number(m.n("tp2")),
                );
                add(
                    "tr",
                    "Поворот текста, °",
                    num(-360., 360.),
                    &|m| V::Number(m.n("tr")),
                )
            }
            Node => {
                add(
                    "rh",
                    "Радиус горизонтальный",
                    num(1e-6, 1e12),
                    &|m| V::Number(m.n("rh")),
                );
                add(
                    "rv",
                    "Радиус вертикальный",
                    num(1e-6, 1e12),
                    &|m| V::Number(m.n("rv")),
                )
            }
            Comb => {
                add(
                    "ls",
                    "Шаг угла наклона",
                    choice(&STEPS),
                    &|m| V::Text(STEPS[m.n("ls") as usize].into()),
                );
                add(
                    "la",
                    "Угол линии выноски, °",
                    num(-360., 360.),
                    &|m| V::Number(m.n("la").to_degrees()),
                )
            }
            Cut => add("ht", "Тип штриха", choice(&DASH), &|m| {
                V::Text(DASH[m.n("ht") as usize].into())
            }),
            _ => (),
        }
    }
    Section {
        id: "leaders".into(),
        title: "СПДС · Выноски".into(),
        targets: items.iter().map(|m| m.handle).collect(),
        rows,
    }
}
pub(crate) fn edit_property(
    host: &mut dyn HostApi,
    items: &[Leader],
    key: &str,
    v: &V,
) -> Result<(), String> {
    let fonts = Font::choices(host);
    let mut edits = vec![];
    for old in items {
        let mut m = old.clone();
        let k = m.kind;
        match (key, v) {
            ("source_style", V::Text(name)) => {
                let cat = k.catalog(host.document())?;
                let s = cat
                    .styles
                    .iter()
                    .find(|s| catalog::name(s) == name)
                    .ok_or(STALE)?;
                m.assign(s, &fonts)?
            }
            ("font", V::Text(name)) => {
                m.font = fonts.iter().find(|f| &f.name == name).ok_or(STALE)?.clone();
                m.small = m.font.clone()
            }
            ("an", V::Text(s)) if YES.contains(&s.as_str()) => {
                m.set("an", source::flag(s == "Да"))?
            }
            ("side" | "ta" | "at" | "ls" | "ht", V::Text(s)) => {
                let list: &[&str] = match key {
                    "side" => &SIDE,
                    "ta" => &ALIGN,
                    "at" => &ARROWS,
                    "ls" => &STEPS,
                    _ => &DASH,
                };
                m.set(
                    if key == "side" { k.side() } else { key },
                    list.iter().position(|v| *v == s).ok_or(BAD)?,
                )?
            }
            (_, V::Text(s)) if k.text_keys().contains(&key) => m.set(key, s)?,
            (_, V::Text(s)) if key.starts_with("row") && k == Multi => {
                let i = key[3..].parse::<usize>().map_err(|_| BAD)?;
                let mut r = strings(&m.rows());
                *r.get_mut(i).ok_or(BAD)? = s.clone();
                m.many("tx", r)?
            }
            ("la", V::Number(a)) => m.comb_angle(m.pts[0], m.pts[1][1], a.to_radians())?,
            ("tr", V::Number(a)) => m.set(key, *a)?,
            ("rh" | "rv", V::Number(n)) => {
                let c = m.node_center();
                m.set(key, *n)?;
                m.node_at(c, m.pts[1])?
            }
            ("height" | "as" | "us" | "tp2" | "tph2", V::Number(n)) if n.is_finite() && *n > 0. => {
                m.set(if key == "height" { k.height() } else { key }, *n)?
            }
            _ => return Err(BAD.into()),
        }
        if k == Comb && matches!(key, "ls" | "side" | "source_style") {
            m.comb_at(m.pts[0], m.pts[1])?
        }
        edits.push((old.clone(), m))
    }
    host.begin_undo_group("Свойства выносок");
    let result = update(host, &edits);
    host.end_undo_group();
    result
}
