use super::*;
use crate::level::properties::row;
use ocs_plugin_api::host::{
    EditablePropertySection as Section, PropertyEditor as Editor, PropertyValue as Value,
};

pub(crate) fn section(doc: &CadDocument, axes: &[Axis], fonts: &[Font]) -> Section {
    let yes = |b| Value::Text(if b { "Да" } else { "Нет" }.into());
    let choice = || Editor::Choice(vec!["Да".into(), "Нет".into()]);
    let mut rows = vec![
        row(
            "mark",
            "Имя оси",
            Editor::Text,
            axes.iter().map(|m| Value::Text(m.name.clone())),
        ),
        row(
            "both",
            "Маркеры с двух сторон",
            choice(),
            axes.iter().map(|m| yes(m.both)),
        ),
        row(
            "annotative",
            "Аннотативный",
            choice(),
            axes.iter().map(|m| yes(m.annotative)),
        ),
        row(
            "source_style",
            "Стиль",
            catalog::Catalog::load(doc)
                .map(|c| Editor::Choice(c.names()))
                .unwrap_or(Editor::ReadOnly),
            axes.iter()
                .map(|m| Value::Text(field(&m.style, "nm").unwrap_or(TITLE).into())),
        ),
        row(
            "style",
            "Стиль текста",
            Editor::Choice(fonts.iter().map(|f| f.name.clone()).collect()),
            axes.iter().map(|m| Value::Text(m.font.name.clone())),
        ),
    ];
    let mut add = |id, label, min, max, get: fn(&Axis) -> f64| {
        rows.push(row(
            id,
            label,
            Editor::Number {
                min: Some(min),
                max: Some(max),
            },
            axes.iter().map(|m| Value::Number(get(m))),
        ));
    };
    if axes.iter().all(|a| a.bulge != 0.) {
        add("arc_radius", "Радиус дуги", 1e-6, 1e12, Axis::arc_radius);
        add(
            "sweep",
            "Угол дуги, °",
            -359.99999,
            359.99999,
            |m| m.sweep().to_degrees(),
        );
    }
    add("height", "Высота текста", 0.01, 1000., |m| {
        m.height
    });
    add(
        "bf",
        "Выступ в начале оси",
        0.,
        10000.,
        |m| m.ends[0].extension,
    );
    add("ef", "Выступ в конце оси", 0., 10000., |m| {
        m.ends[1].extension
    });
    add("ib", "Излом в начале оси", 0., 10000., |m| {
        m.ends[0].reach
    });
    add("ie", "Излом в конце оси", 0., 10000., |m| {
        m.ends[1].reach
    });
    add("mab", "Угол в начале, °", -45., 45., |m| {
        m.ends[0].angle.to_degrees()
    });
    add("mae", "Угол в конце, °", -45., 45., |m| {
        m.ends[1].angle.to_degrees()
    });
    add("scale", "Масштаб", 0.01, 100000., |m| m.scale);
    rows.push(row(
        "radius",
        "Радиус по стилю",
        Editor::ReadOnly,
        axes.iter().map(|m| Value::Text(m.radius.to_string())),
    ));
    Section {
        id: "axis_source".into(),
        title: "СПДС · Оси".into(),
        targets: axes.iter().map(|m| m.handle).collect(),
        rows,
    }
}
impl Axis {
    fn changed(&self, key: &str, v: &Value, fonts: &[Font]) -> Result<Self, String> {
        let mut m = self.clone();
        match (key, v) {
            ("mark", Value::Text(s)) => m.name = s.trim().into(),
            ("both", Value::Text(s)) if s == "Да" || s == "Нет" => m.both = s == "Да",
            ("annotative", Value::Text(s)) if s == "Да" || s == "Нет" => {
                m.annotative = s == "Да"
            }
            ("style", Value::Text(s)) => {
                m.font = fonts.iter().find(|f| &f.name == s).ok_or(INVALID)?.clone()
            }
            ("arc_radius", Value::Number(r)) => m.resize_arc(*r).ok_or(INVALID)?,
            ("sweep", Value::Number(a)) => m.set_sweep(a.to_radians()).ok_or(INVALID)?,
            ("height", Value::Number(n)) => m.height = *n,
            ("scale", Value::Number(n)) => m.scale = *n,
            ("bf", Value::Number(n)) => m.ends[0].extension = *n,
            ("ef", Value::Number(n)) => m.ends[1].extension = *n,
            ("ib", Value::Number(n)) => m.ends[0].reach = *n,
            ("ie", Value::Number(n)) => m.ends[1].reach = *n,
            ("mab", Value::Number(n)) => m.ends[0].angle = n.to_radians(),
            ("mae", Value::Number(n)) => m.ends[1].angle = n.to_radians(),
            _ => return Err(INVALID.into()),
        }
        m.validate()?;
        Ok(m)
    }
}
pub(crate) fn edit_property(
    host: &mut dyn HostApi,
    axes: &[Axis],
    key: &str,
    v: &Value,
    fonts: &[Font],
) -> Result<(), String> {
    let catalog = if key == "source_style" {
        Some(catalog::Catalog::load(host.document())?)
    } else {
        None
    };
    let edits = axes
        .iter()
        .map(|m| {
            let next = if let (Some(list), Value::Text(label)) = (&catalog, v) {
                let style = list
                    .styles
                    .iter()
                    .find(|s| catalog::name(s) == label)
                    .ok_or(STALE)?;
                assign(host, m, style)?
            } else {
                m.changed(key, v, fonts)?
            };
            Ok((m.clone(), next))
        })
        .collect::<Result<Vec<_>, String>>()?;
    host.begin_undo_group("Свойства осей");
    let result = update(host, &edits);
    host.end_undo_group();
    result
}
