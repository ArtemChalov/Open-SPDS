use super::*;
use crate::level::properties::row;
use ocs_plugin_api::host::{
    EditablePropertySection as Section, PropertyEditor as Editor, PropertyValue as V,
};
const PARAMS: [(&str, &str); 6] = [
    ("bo", "Выступ в начале"),
    ("eo", "Выступ в конце"),
    ("bi", "Излом в начале"),
    ("ei", "Излом в конце"),
    ("do", "Отступ размеров"),
    ("ds", "Шаг размеров"),
];
pub(crate) fn section(doc: &CadDocument, grids: &[Grid]) -> Section {
    let yes = |v| V::Text(if v { "Да" } else { "Нет" }.into());
    let bools = || Editor::Choice(vec!["Да".into(), "Нет".into()]);
    let numeric = |l, h| Editor::Number {
        min: Some(l),
        max: Some(h),
    };
    let mut rows = vec![
        row(
            "type",
            "Тип",
            Editor::ReadOnly,
            grids.iter().map(|g| V::Text(title(g.polar).into())),
        ),
        row(
            "rotation",
            "Поворот, °",
            numeric(-360., 360.),
            grids.iter().map(|g| V::Number(g.rotation.to_degrees())),
        ),
        row(
            "height",
            "Высота текста",
            numeric(0.01, 1000.),
            grids.iter().map(|g| V::Number(g.a().height)),
        ),
        row(
            "annotative",
            "Аннотативный",
            bools(),
            grids.iter().map(|g| yes(g.a().annotative)),
        ),
        row(
            "scale",
            "Масштаб",
            numeric(0.01, 100000.),
            grids.iter().map(|g| V::Number(g.a().scale)),
        ),
        row(
            "chain",
            "Размерная цепь",
            bools(),
            grids
                .iter()
                .flat_map(|g| g.dims.iter().map(|d| yes(d.chain))),
        ),
        row(
            "total",
            "Общий размер",
            bools(),
            grids
                .iter()
                .flat_map(|g| g.dims.iter().map(|d| yes(d.total))),
        ),
    ];
    if let Some(first) = grids.first().filter(|first| {
        grids
            .iter()
            .all(|g| g.polar == first.polar && !g.style.is_empty())
    }) {
        if let Ok(list) = styles::load(doc, first.polar) {
            let labels = if let Ok(axes) = catalog::Catalog::load(doc) {
                list.styles
                    .iter()
                    .filter(|s| styles::validate(doc, s, first.polar, &axes).is_ok())
                    .map(|s| catalog::name(s).to_owned())
                    .collect::<Vec<_>>()
            } else {
                vec![]
            };
            if !labels.is_empty() {
                rows.insert(
                    1,
                    row(
                        "grid_style",
                        "Стиль",
                        Editor::Choice(labels),
                        grids
                            .iter()
                            .map(|g| V::Text(catalog::name(&g.style).into())),
                    ),
                );
            }
        }
    }
    let names = || {
        doc.dim_styles
            .iter()
            .filter(|s| !s.name.contains(['!', '|']))
            .map(|s| s.name.clone())
            .collect()
    };
    rows.push(row(
        "dst",
        "Стиль линейных размеров",
        Editor::Choice(names()),
        grids.iter().map(|g| V::Text(g.linear.name.clone())),
    ));
    if grids.iter().all(|g| g.polar) {
        rows.push(row(
            "dsr",
            "Стиль угловых размеров",
            Editor::Choice(names()),
            grids.iter().map(|g| V::Text(g.angular.name.clone())),
        ));
    }
    for (i, suffix, group) in [(0, "d", "цифровых осей"), (1, "a", "буквенных осей")]
    {
        rows.push(row(
            &format!("count{suffix}"),
            &format!("Число {group}"),
            Editor::ReadOnly,
            grids.iter().map(|g| V::Number(g.rows[i].len() as f64)),
        ));
        for (k, name) in PARAMS {
            rows.push(row(
                &format!("{k}{suffix}"),
                &format!("{name} {group}"),
                numeric(0., 10000.),
                grids.iter().flat_map(|g| {
                    g.rows[i].iter().map(move |r| {
                        V::Number(match k {
                            "bo" => r.axis.ends[0].extension,
                            "eo" => r.axis.ends[1].extension,
                            "bi" => r.axis.ends[0].reach,
                            "ei" => r.axis.ends[1].reach,
                            "do" => g.dims[i].distance,
                            _ => g.dims[i].step,
                        })
                    })
                }),
            ));
        }
    }
    Section {
        id: "axis_grid".into(),
        title: "СПДС · Массивы осей".into(),
        targets: grids.iter().map(|g| g.handle).collect(),
        rows,
    }
}
impl Grid {
    fn changed(&self, key: &str, v: &V) -> Result<Self, String> {
        let mut g = self.clone();
        match (key, v) {
            ("rotation", V::Number(n)) => g.rotation = n.to_radians(),
            ("height" | "scale", V::Number(n)) => {
                for row in g.rows.iter_mut().flatten() {
                    if key == "height" {
                        row.axis.height = *n
                    } else {
                        row.axis.scale = *n
                    }
                }
            }
            ("chain" | "total" | "annotative", V::Text(s)) if s == "Да" || s == "Нет" => {
                let on = s == "Да";
                for d in &mut g.dims {
                    if key == "chain" {
                        d.chain = on
                    } else if key == "total" {
                        d.total = on
                    }
                }
                if key == "annotative" {
                    for row in g.rows.iter_mut().flatten() {
                        row.axis.annotative = on;
                    }
                }
            }
            (_, V::Number(n)) if key.is_ascii() && key.len() == 3 => {
                let i = usize::from(key.ends_with('a'));
                for row in &mut g.rows[i] {
                    let [b, e] = &mut row.axis.ends;
                    match &key[..2] {
                        "bo" => b.extension = *n,
                        "eo" => e.extension = *n,
                        "bi" => b.reach = *n,
                        "ei" => e.reach = *n,
                        "do" => g.dims[i].distance = *n,
                        "ds" => g.dims[i].step = *n,
                        _ => return Err(INVALID_GRID.into()),
                    }
                }
            }
            _ => return Err(INVALID_GRID.into()),
        }
        g.check_budget()?;
        Ok(g)
    }
}
pub(crate) fn edit_property(
    host: &mut dyn HostApi,
    grids: &[Grid],
    key: &str,
    v: &V,
) -> Result<(), String> {
    let next = grids
        .iter()
        .map(|g| match (key, v) {
            ("grid_style", V::Text(label)) => {
                if g.style.is_empty() || grids.iter().any(|other| other.polar != g.polar) {
                    return Err(INVALID_GRID.into());
                }
                let c = styles::load(host.document(), g.polar)?;
                let target = c
                    .styles
                    .iter()
                    .find(|s| catalog::name(s) == label)
                    .ok_or(STALE)?;
                let mut next = g.clone();
                if target != &g.style {
                    next.set_style(host, target)?;
                }
                Ok(next)
            }
            ("dst" | "dsr", V::Text(label)) if key == "dst" || g.polar => {
                let doc = host.document();
                if doc.dim_styles.get(label).is_none() || label.contains(['!', '|']) {
                    return Err(INVALID_GRID.into());
                }
                let mut next = g.clone();
                next.header = patch(&g.header, &[(key, label.clone())])?;
                let style = styles::Dim::read(doc, label, key == "dsr");
                if key == "dst" {
                    next.linear = style
                } else {
                    next.angular = style
                }
                Ok(next)
            }
            _ => g.changed(key, v),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut changes = vec![];
    for (g, old) in next.iter().zip(grids) {
        changes.extend(g.prepare(host, Some(old))?);
    }
    let refs = next.iter().map(Written::Grid).collect::<Vec<_>>();
    let label = "Свойства массивов осей";
    host.begin_undo_group(label);
    let result = source::write(host, label, changes, &refs);
    host.end_undo_group();
    result
}
