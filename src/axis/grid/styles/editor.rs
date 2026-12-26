use super::*;
use crate::{
    axis::editor::{button, choice, colors, heading, index},
    form::Values,
};
use ocs_plugin_api::dialog::{
    ControlWidth, DialogControl as C, DialogDef, DialogValue as V, SketchItem as S,
};

pub(crate) struct Editor {
    pub before: Catalog,
    pub draft: Catalog,
    selected: usize,
    busy: HashSet<String>,
    layers: Vec<String>,
    dims: Vec<(String, String)>,
    pub prefix: &'static str,
    polar: bool,
}
impl Editor {
    pub fn new(doc: &CadDocument, polar: bool, axes: &Catalog) -> Result<Self, String> {
        let c = load(doc, polar)?;
        for s in &c.styles {
            validate(doc, s, polar, axes)?;
        }
        let mut layers = vec![CURRENT.to_owned()];
        layers.extend(
            doc.layers
                .iter()
                .filter(|l| !l.is_locked() && !l.name.contains(['|', '!']))
                .map(|l| l.name.clone()),
        );
        let dims = doc
            .dim_styles
            .iter()
            .filter(|d| !d.name.contains(['|', '!']))
            .map(|d| (d.handle.value().to_string(), d.name.clone()))
            .collect();
        Ok(Self {
            selected: c.active,
            before: c.clone(),
            draft: c,
            busy: used(doc, polar)?,
            layers,
            dims,
            polar,
            prefix: if polar { "polar_" } else { "rect_" },
        })
    }
    fn key(&self, k: &str) -> String {
        format!("{}{k}", self.prefix)
    }
    fn raw(&self) -> &str {
        &self.draft.styles[self.selected]
    }
    fn locked(&self) -> bool {
        id(self.raw()) == self.draft.slot.to_string() || get(self.raw(), "lc") != Ok("0")
    }
    fn removable(&self) -> bool {
        !self.locked() && self.draft.active != self.selected && !self.busy.contains(id(self.raw()))
    }
    pub fn controls(&self, form: &mut DialogDef, axes: &Catalog) -> C {
        let key = |k: &str| self.key(k);
        let s = self.raw();
        let val = |k| get(s, k).unwrap_or_default();
        let options = self
            .draft
            .styles
            .iter()
            .enumerate()
            .map(|(i, r)| {
                if self.draft.active == i {
                    format!("✓  {}", name(r))
                } else {
                    name(r).into()
                }
            })
            .collect();
        let left = C::sized(
            ControlWidth::Fixed(245.),
            vec![
                heading(title(self.polar)),
                C::ListBox {
                    id: key("styles"),
                    label: String::new(),
                    options,
                    default_selected: vec![self.selected],
                    multi_select: false,
                    height: Some(152.),
                },
                C::row(vec![
                    button(&key("copy"), "Создать копию"),
                    button(&key("delete"), "Удалить"),
                ]),
                button(&key("default"), "По умолчанию"),
                heading("Образец"),
                C::Sketch {
                    id: key("preview"),
                    width: 228.,
                    height: 153.,
                    items: sketch(self.polar, s),
                },
            ],
        );
        if !self.removable() {
            form.disabled.push(key("delete"))
        }
        if self.selected == self.draft.active {
            form.disabled.push(key("default"))
        }
        if self.locked() {
            form.disabled.extend(
                NUMBERS
                    .iter()
                    .map(|f| f.0)
                    .chain([
                        "nm", "as", "an", "da", "dc", "ln", "dml", "dt", "dma", "ci", "dmi",
                    ])
                    .map(key),
            );
        }
        form.searchable
            .extend(["as", "ln", "dml", "dt", "dma", "ci", "dmi"].map(key));
        let num = |n: usize| {
            let (k, label, min, max) = NUMBERS[n];
            C::Number {
                id: key(k),
                label: label.into(),
                default: number(s, k).unwrap_or_default(),
                min: Some(min),
                max: Some(max),
                step: None,
            }
        };
        let flag = |k, label: &str| C::Checkbox {
            id: key(k),
            label: label.into(),
            default: val(k) == "1",
        };
        let layer = |k, label| {
            choice(
                &key(k),
                label,
                self.layers.clone(),
                self.layers
                    .iter()
                    .position(|v| v == val(k))
                    .unwrap_or_default(),
            )
        };
        let dim = |k, label| {
            choice(
                &key(k),
                label,
                self.dims.iter().map(|v| v.1.clone()).collect(),
                self.dims
                    .iter()
                    .position(|v| v.0 == val(k))
                    .unwrap_or_default(),
            )
        };
        let fields = vec![
            heading("Глобальные параметры"),
            C::Text {
                id: key("nm"),
                label: "Имя".into(),
                default: name(s).into(),
            },
            if self.polar {
                C::row(vec![num(0), num(1)])
            } else {
                num(0)
            },
            choice(
                &key("as"),
                "Стиль отдельной оси",
                axes.names(),
                axes.styles
                    .iter()
                    .position(|a| id(a) == val("as"))
                    .unwrap_or_default(),
            ),
            heading("По умолчанию для новых объектов"),
            C::row(vec![flag("an", "Аннотативный"), num(2)]),
            C::row(vec![
                flag("da", "Общий размер"),
                flag("dc", "Размерная цепь"),
            ]),
            C::row(vec![num(3), num(4)]),
            C::row(vec![num(5), num(6)]),
            C::row(vec![
                layer("ln", "Слой"),
                choice(
                    &key("ci"),
                    "Цвет",
                    colors(),
                    color(s, "cm", "ci").unwrap_or_default(),
                ),
            ]),
            C::row(vec![
                layer("dml", "Слой размеров"),
                choice(
                    &key("dmi"),
                    "Цвет размеров",
                    colors(),
                    color(s, "dmc", "dmi").unwrap_or_default(),
                ),
            ]),
            if self.polar {
                C::row(vec![
                    dim("dt", "Стиль линейных размеров"),
                    dim("dma", "Стиль угловых размеров"),
                ])
            } else {
                dim("dt", "Стиль линейных размеров")
            },
        ];
        C::column(vec![
            C::row(vec![left, C::sized(ControlWidth::Fill(1), fields)]),
            C::Label {
                id: key("hint"),
                align_h: None,
                text: if self.locked() {
                    "Встроенный стиль защищён. Создайте копию для изменения параметров."
                } else {
                    "Галочкой отмечен стиль для новых массивов."
                }
                .into(),
            },
        ])
    }
    pub fn parse(&self, v: &Values, axes: &Catalog) -> Result<String, String> {
        let s = self.raw();
        if self.locked() {
            return Ok(s.into());
        }
        let field = |k| v.get(&self.key(k));
        let Some(V::Text(label)) = field("nm") else {
            return Err(BAD.into());
        };
        let label = label.trim();
        if label.is_empty()
            || label.chars().count() > 64
            || label.contains('|')
            || label.chars().any(char::is_control)
        {
            return Err("Введите имя стиля до 64 знаков без | и переносов строк.".into());
        }
        if self
            .draft
            .styles
            .iter()
            .any(|r| id(r) != id(s) && name(r).trim().to_lowercase() == label.to_lowercase())
        {
            return Err("Такое имя стиля уже есть в этом разделе.".into());
        }
        let idx = |k| index(v, &self.key(k));
        let mut changes = vec![
            ("nm", label.into()),
            ("as", id(axes.styles.get(idx("as")?).ok_or(BAD)?).into()),
        ];
        for k in ["ln", "dml"] {
            changes.push((k, self.layers.get(idx(k)?).ok_or(BAD)?.clone()))
        }
        for k in ["dt", "dma"] {
            if k == "dt" || self.polar {
                changes.push((k, self.dims.get(idx(k)?).ok_or(BAD)?.0.clone()))
            }
        }
        for k in ["an", "da", "dc"] {
            let Some(V::Bool(b)) = field(k) else {
                return Err(BAD.into());
            };
            changes.push((k, u8::from(*b).to_string()))
        }
        for (m, k) in [("cm", "ci"), ("dmc", "dmi")] {
            let i = idx(k)?;
            if i > 255 {
                return Err(BAD.into());
            }
            changes.push((m, if i == 0 { "192" } else { "195" }.into()));
            changes.push((k, if i == 0 { 256 } else { i }.to_string()))
        }
        for (k, label, lo, hi) in NUMBERS {
            if k == "ma" && !self.polar {
                continue;
            }
            let Some(V::Number(n)) = field(k) else {
                return Err(format!("Введите число в поле «{label}»."));
            };
            if !(lo..=hi).contains(n) {
                return Err(format!("«{label}» должно быть от {lo} до {hi}."));
            }
            if number(s, k)? != *n {
                changes.push((k, n.to_string()))
            }
        }
        changes.retain(|(k, v)| get(s, k) != Ok(v.as_str()));
        patch(s, &changes)
    }
    pub fn sync(&mut self, v: &Values, axes: &Catalog) -> Result<(), String> {
        self.draft.styles[self.selected] = self.parse(v, axes)?;
        Ok(())
    }
    pub fn action(&mut self, k: &str, v: &Values) -> Result<Option<Values>, String> {
        match k {
            "copy" => self.selected = self.draft.duplicate(self.selected)?,
            "delete" if self.removable() => {
                self.draft.styles.remove(self.selected);
                if self.draft.active > self.selected {
                    self.draft.active -= 1
                }
                self.selected = self.draft.active;
            }
            "delete" => return Err(
                "Можно удалить только свободный пользовательский стиль, не выбранный по умолчанию."
                    .into(),
            ),
            "default" => self.draft.active = self.selected,
            "styles" => {
                let i = index(v, &self.key("styles"))?;
                if i >= self.draft.styles.len() {
                    return Err(BAD.into());
                }
                self.selected = i
            }
            _ => {
                return Ok(Some(
                    [
                        (self.key("hint"), V::Text(String::new())),
                        (
                            self.key("preview"),
                            V::Sketch(sketch(self.polar, self.raw())),
                        ),
                    ]
                    .into(),
                ))
            }
        }
        Ok(None)
    }
}

// Собственная схема в координатах диалога. Синие линии показывают активные размеры.
fn sketch(polar: bool, s: &str) -> Vec<S> {
    let mut items = vec![];
    let origin = [185f32, 107f32];
    let point = |r: f32, a: f32| [origin[0] - r * a.cos(), origin[1] - r * a.sin()];
    let blue = Some([45, 139, 220]);
    let line = |from, to, color| S::Line { from, to, color };
    for j in 0..3 {
        let t = j as f32;
        let x = 82. + t * 48.;
        let y = 89. - t * 33.;
        let r = 25. + t * 22.;
        let a = t * std::f32::consts::FRAC_PI_4;
        let centers = if polar {
            items.push(S::Polyline {
                points: (0..=32)
                    .map(|k| point(r, k as f32 * std::f32::consts::FRAC_PI_2 / 32.))
                    .collect(),
                closed: false,
                color: None,
            });
            items.push(line(origin, point(98., a), None));
            [point(98., a), [origin[0] - r, 144.]]
        } else {
            items.push(line([x, 15.], [x, 134.], None));
            items.push(line([26., y], [192., y], None));
            [[x, 134.], [26., y]]
        };
        for (i, center) in centers.into_iter().enumerate() {
            if polar && i == 1 {
                items.push(line([center[0], origin[1]], center, None))
            }
            items.push(S::Arc {
                center,
                radius: 8.,
                start: 0.,
                end: 360.,
                color: None,
            });
            items.push(S::Text {
                at: [center[0] - 3., center[1] - 5.],
                size: 9.,
                text: ["1", "2", "3", "А", "Б", "В"][i * 3 + j].into(),
                color: None,
            });
        }
    }
    for (n, key) in ["dc", "da"].into_iter().enumerate() {
        if get(s, key) != Ok("1") {
            continue;
        }
        let d = |k| number(s, k).unwrap_or(0.) as f32;
        let offset = |k, p| (d(k) * 0.55 + n as f32 * d(p)).min(28.);
        let letter = offset("dfa", "dpa");
        let digit = offset("dfd", "dpd");
        let y = if polar {
            origin[1] + letter
        } else {
            89. + digit
        };
        items.push(line(
            [if polar { 116. } else { 82. }, y],
            [if polar { 185. } else { 178. }, y],
            blue,
        ));
        if polar {
            items.push(S::Polyline {
                points: (0..=32)
                    .map(|k| point(69. + digit, k as f32 * std::f32::consts::FRAC_PI_2 / 32.))
                    .collect(),
                closed: false,
                color: blue,
            });
        } else {
            let x = 82. - letter;
            items.push(line([x, 23.], [x, 89.], blue));
        }
    }
    items
}
