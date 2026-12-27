//! Три независимых словаря чертежа на общей странице «Форматы».
use super::{net, Values, C, V};
use crate::{
    axis::{
        catalog::{self, id, name, Catalog},
        editor::{button, choice, colors, index},
    },
    level::series::{
        net::{field, number},
        source::patch,
    },
};
use ocs_plugin_api::host::Document;
const LABELS: [&str; 3] = ["Формат", "Основная надпись", "Технические надписи"];
pub(super) fn size(style: &str) -> usize {
    let fv = field(style, "fv")
        .ok()
        .and_then(|a| a.parse::<usize>().ok())
        .unwrap_or(4);
    super::size_index(fv, field(style, "or").ok() == Some("1")).unwrap_or(0)
}
pub(super) fn copied(v: &Values, id: &str) -> Result<String, String> {
    match v.get(id) {
        None => Ok(String::new()),
        Some(V::Text(s)) if s.chars().count() <= 80 && !s.contains(['|', '\r', '\n']) => {
            Ok(s.trim().to_owned())
        }
        _ => Err("Укажите фамилию до 80 символов без знака |.".into()),
    }
}
const BAD: &str = "Проверьте параметры стиля оформления.";
pub(crate) struct Editor {
    sets: [Result<(Catalog, Catalog), String>; 3],
    path: String,
    message: String,
    kind: usize,
    selected: usize,
    layers: Vec<String>,
    fonts: Vec<String>,
}
fn find(options: &[String], s: &str) -> usize {
    options.iter().position(|v| v == s).unwrap_or(0)
}
fn numeric(id: &str, label: &str, n: f64, min: f64, max: f64) -> C {
    C::Number {
        id: id.into(),
        label: label.into(),
        default: n,
        min: Some(min),
        max: Some(max),
        step: None,
    }
}
impl Editor {
    pub(crate) fn new(doc: &Document, mut layers: Vec<String>, mut fonts: Vec<String>) -> Self {
        let sets = [0, 1, 2].map(|i| {
            let cat = net::load(doc, i)?;
            for s in &cat.styles {
                catalog::color(s)?;
                for (key, list) in [("ln", &mut layers), ("ts", &mut fonts)] {
                    if let Ok(value) = field(s, key) {
                        if !list.iter().any(|a| a == value) {
                            list.push(value.into())
                        }
                    }
                }
            }
            Ok((cat.clone(), cat))
        });
        let selected = sets[0].as_ref().map_or(0, |p| p.1.active);
        Self {
            sets,
            path: String::new(),
            message: String::new(),
            kind: 0,
            selected,
            layers,
            fonts,
        }
    }
    pub(crate) fn controls(&self) -> C {
        let mut controls = vec![C::row(vec![
            choice(
                "fmt_kind",
                "Объект",
                LABELS.map(str::to_string).to_vec(),
                self.kind,
            ),
            button("fmt_open", "Открыть группу"),
        ])];
        let hint = match &self.sets[self.kind] {
            Err(e) => e.clone(),
            Ok((_, cat)) => {
                let s = &cat.styles[self.selected];
                let col = field(s, "ci")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n < 256)
                    .unwrap_or(0);
                controls.extend([
                    C::row(vec![
                        choice("fmt_list", "Стиль", cat.names(), self.selected),
                        button("fmt_select", "Открыть"),
                        button("fmt_copy", "Создать копию"),
                        button("fmt_default", "Сделать текущим"),
                        button("fmt_delete", "Удалить"),
                    ]),
                    C::Text {
                        id: "fmt_name".into(),
                        label: format!("Имя · текущий стиль «{}»", name(cat.current())),
                        default: name(s).into(),
                    },
                    C::row(vec![
                        choice(
                            "fmt_layer",
                            "Слой",
                            self.layers.clone(),
                            find(&self.layers, field(s, "ln").unwrap_or("")),
                        ),
                        choice("fmt_color", "Цвет", colors(), col),
                    ]),
                ]);
                if self.kind == 0 {
                    controls.push(C::row(vec![
                        choice(
                            "fmt_size",
                            "Формат и ориентация",
                            super::SIZES
                                .iter()
                                .map(|(n, w, h)| format!("{n} · {w} × {h}"))
                                .collect(),
                            size(s),
                        ),
                        numeric(
                            "fmt_multiple",
                            "Кратность",
                            number(s, "mt").unwrap_or(1.),
                            1.,
                            9.,
                        ),
                        C::Text {
                            id: "fmt_copier".into(),
                            label: "Копировал".into(),
                            default: field(s, "cb").unwrap_or_default().into(),
                        },
                    ]));
                    controls.push(C::row(vec![
                        numeric(
                            "fmt_outer",
                            "Наружная рамка, мм",
                            number(s, "ol").unwrap_or(15.) / 100.,
                            0.01,
                            2.11,
                        ),
                        numeric(
                            "fmt_inner",
                            "Внутренняя рамка, мм",
                            number(s, "il").unwrap_or(60.) / 100.,
                            0.01,
                            2.11,
                        ),
                    ]));
                    controls.push(C::Text {
                        id: "fmt_file".into(),
                        label: "Стили рамок · полный путь к XML".into(),
                        default: self.path.clone(),
                    });
                    controls.push(C::row(vec![
                        button("fmt_import", "Импортировать форматы"),
                        button("fmt_export", "Записать в новый XML"),
                    ]));
                }
                if self.kind == 2 {
                    controls.push(C::row(vec![
                        choice(
                            "fmt_font",
                            "Текстовый стиль",
                            self.fonts.clone(),
                            find(&self.fonts, field(s, "ts").unwrap_or("")),
                        ),
                        numeric(
                            "fmt_height",
                            "Высота, мм",
                            number(s, "th").unwrap_or(3.5),
                            0.1,
                            100.,
                        ),
                    ]));
                    controls.push(C::row(vec![
                        C::Checkbox {
                            id: "fmt_anno".into(),
                            label: "Масштаб аннотаций".into(),
                            default: field(s, "an").ok() == Some("1"),
                        },
                        numeric(
                            "fmt_scale",
                            "Свой масштаб",
                            number(s, "us").unwrap_or(1.),
                            0.01,
                            100000.,
                        ),
                    ]))
                }
                "Откройте группу и стиль. Изменения попадут в чертёж по ОК.".into()
            }
        };
        controls.push(C::Label {
            id: "fmt_hint".into(),
            text: if self.message.is_empty() {
                hint
            } else {
                self.message.clone()
            },
            align_h: None,
        });
        C::column(controls)
    }
    pub(crate) fn sync(&mut self, v: &Values) -> Result<(), String> {
        let Ok((_, cat)) = &mut self.sets[self.kind] else {
            return Ok(());
        };
        let Some(V::Text(label)) = v.get("fmt_name") else {
            return Ok(());
        };
        let label = label.trim();
        if label.is_empty()
            || label.contains(['|', '\r', '\n'])
            || label.chars().count() > 80
            || cat
                .styles
                .iter()
                .enumerate()
                .any(|(i, a)| i != self.selected && name(a).to_lowercase() == label.to_lowercase())
        {
            return Err("Введите уникальное имя стиля до 80 символов.".into());
        }
        let s = &cat.styles[self.selected];
        let color = index(v, "fmt_color")?;
        let mut values = vec![
            ("nm", label.to_string()),
            (
                "ln",
                self.layers.get(index(v, "fmt_layer")?).ok_or(BAD)?.clone(),
            ),
            ("cm", if color == 0 { "192" } else { "195" }.into()),
            ("ci", if color == 0 { 256 } else { color }.to_string()),
        ];
        let num = |key: &str, min: f64, max: f64| match v.get(key) {
            Some(V::Number(n)) if (min..=max).contains(n) => Ok(*n),
            _ => Err(BAD),
        };
        if self.kind == 0 {
            let sz = index(v, "fmt_size")?;
            let mt = num("fmt_multiple", 1., 9.)?;
            if mt.fract() != 0. {
                return Err("Укажите целую кратность.".into());
            }
            super::dimensions(sz, mt as usize)?;
            let (n, w, h) = super::SIZES[sz];
            values.extend([
                ("fv", n.chars().skip(1).collect()),
                ("or", u8::from(w > h).to_string()),
                ("mt", mt.to_string()),
                ("cb", copied(v, "fmt_copier")?),
            ]);
            for (key, ctrl) in [("ol", "fmt_outer"), ("il", "fmt_inner")] {
                values.push((key, (num(ctrl, 0.01, 2.11)? * 100.).round().to_string()))
            }
        }
        if self.kind == 2 {
            values.extend([
                (
                    "ts",
                    self.fonts.get(index(v, "fmt_font")?).ok_or(BAD)?.clone(),
                ),
                ("th", num("fmt_height", 0.1, 100.)?.to_string()),
                ("us", num("fmt_scale", 0.01, 100000.)?.to_string()),
                (
                    "an",
                    u8::from(matches!(v.get("fmt_anno"), Some(V::Bool(true)))).to_string(),
                ),
            ]);
        }
        values.retain(|(k, a)| {
            field(s, k).ok() != Some(a.as_str())
                && !(matches!(*k, "th" | "us" | "il" | "ol")
                    && number(s, k).ok() == a.parse::<f64>().ok())
        });
        if !values.is_empty() {
            cat.styles[self.selected] = patch(s, &values)?
        }
        Ok(())
    }
    pub(crate) fn action(&mut self, ctrl: &str, v: &Values) -> Result<(), String> {
        self.message.clear();
        if let Some(V::Text(path)) = v.get("fmt_file") {
            self.path = path.clone()
        }
        if ctrl == "fmt_open" {
            self.kind = index(v, "fmt_kind")?.min(2);
            self.selected = self.sets[self.kind].as_ref().map_or(0, |p| p.1.active);
            return Ok(());
        }
        let (_, cat) = self.sets[self.kind].as_mut().map_err(|s| s.clone())?;
        let i = index(v, "fmt_list")?;
        let s = cat.styles.get(i).ok_or(BAD)?;
        self.selected = match ctrl {
            "fmt_import" | "fmt_export" if self.kind == 0 => {
                let save = ctrl == "fmt_export";
                let k = super::style_xml::exchange(cat, &self.layers, &self.path, save)?;
                self.message = if save {
                    "Создан XML стилей рамок.".into()
                } else {
                    "Стили загружены. Нажмите ОК для записи в чертёж.".into()
                };
                if save {
                    i
                } else {
                    k
                }
            }
            "fmt_copy" => cat.duplicate(i)?,
            "fmt_default" => {
                cat.active = i;
                i
            }
            "fmt_delete" => {
                if cat.active == i || field(s, "lc")? == "1" {
                    return Err("Нельзя удалить текущий или встроенный стиль.".into());
                }
                cat.styles.remove(i);
                if cat.active > i {
                    cat.active -= 1
                }
                cat.active
            }
            _ => i,
        };
        Ok(())
    }
    pub(crate) fn pairs(&self) -> impl Iterator<Item = (Catalog, Catalog)> + '_ {
        self.sets
            .iter()
            .filter_map(|s| s.as_ref().ok())
            .filter(|(a, b)| a != b)
            .cloned()
    }
}
pub(crate) fn validate(doc: &Document, before: &Catalog, after: &Catalog) -> Result<(), String> {
    if net::load(doc, before.slot - 20)? != *before {
        return Err("Стили оформления изменились. Откройте редактор повторно.".into());
    }
    for s in &after.styles {
        if !before.styles.contains(s) {
            catalog::layer(doc, s)?;
            catalog::color(s)?;
        }
    }
    if before.slot == 20 {
        for entity in super::paper::layouts(doc) {
            if let Some((19, raw)) = net::read(doc, entity) {
                let used = field(raw, "si")?;
                if !after.styles.iter().any(|s| id(s) == used) {
                    return Err("Стиль используется рамкой листа.".into());
                }
            }
        }
    }
    Ok(())
}
