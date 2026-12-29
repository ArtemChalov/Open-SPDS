//! Метрики одной строки ATTRIB. Open CAD Studio выравнивает центр по
//! продвижению пера, а зазор до края полки считаем от видимого штриха.
use ocs_plugin_api::{
    dialog::DialogControl,
    host::{HostApi, TableOperation, TextStyleConfig},
};
use std::{collections::HashMap, sync::LazyLock};

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub name: String,
    face: String,
    pub factor: f64,
    pub slant: f64,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Measure {
    /// Длина строки с боковыми полями знаков.
    pub advance: f64,
    pub width: f64,
    pub offset: f64,
}
pub(crate) mod gost;
mod preview;

type Widths = HashMap<char, [f64; 3]>;
static STROKES: LazyLock<HashMap<String, Widths>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../assets/font_metrics.json")).unwrap());
// Именем семейства в STYLE могут пользоваться сразу несколько начертаний.
// Индекс файлов позволяет выбрать именно сохранённое в DWG начертание.
static FONT_FILES: LazyLock<HashMap<String, fontdb::ID>> = LazyLock::new(|| {
    FONTS
        .faces()
        .filter_map(|f| {
            if let fontdb::Source::File(path) = &f.source {
                if f.index == 0 {
                    return Some((path.file_name()?.to_string_lossy().to_lowercase(), f.id));
                }
            }
            None
        })
        .collect()
});
static FONTS: LazyLock<fontdb::Database> = LazyLock::new(|| {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    if let Some(dir) = crate::extra::editor_dir() {
        db.load_fonts_dir(dir.join("fonts"));
    }
    db
});

fn file_key(file: &str) -> String {
    file.rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase()
}

impl Font {
    #[cfg(test)]
    pub(crate) fn standard() -> Self {
        Self {
            name: "Standard".into(),
            face: "txt".into(),
            factor: 1.,
            slant: 0.,
        }
    }
    pub fn choices(host: &dyn HostApi) -> Vec<Self> {
        Self::for_doc(host.document())
    }
    pub(crate) fn for_doc(
        doc: &ocs_plugin_api::host::document::acadrust::CadDocument,
    ) -> Vec<Self> {
        let mut list = doc
            .text_styles
            .iter()
            .filter(|s| !s.is_shape_file && !s.xref_dependent && !s.is_vertical)
            .map(|s| {
                let file = file_key(&s.font_file);
                Self {
                    name: s.name.clone(),
                    face: if s.true_type_font.trim().is_empty()
                        || FONT_FILES.contains_key(&file)
                        || gost::legacy(&file).is_some()
                    {
                        s.font_file.clone()
                    } else {
                        s.true_type_font.clone()
                    },
                    factor: if s.width_factor > 0. {
                        s.width_factor
                    } else {
                        1.
                    },
                    slant: s.oblique_angle,
                }
            })
            .collect::<Vec<_>>();
        list.sort_by_key(|s| s.name.to_lowercase());
        for font in gost::choices() {
            if doc.text_styles.get(&font.name).is_none() {
                list.push(font.clone());
            }
        }
        for (name, face) in [("Standard", "txt"), ("Arial", "Arial")] {
            if !list.iter().any(|f| f.name.eq_ignore_ascii_case(name)) {
                list.push(Self {
                    name: name.into(),
                    face: face.into(),
                    factor: 1.,
                    slant: 0.,
                });
            }
        }
        list
    }
    pub fn control(fonts: &[Self], current: &str) -> DialogControl {
        let index = fonts
            .iter()
            .position(|f| f.name.eq_ignore_ascii_case(current))
            .or_else(|| {
                fonts
                    .iter()
                    .position(|f| f.name.eq_ignore_ascii_case("Standard"))
            })
            .unwrap_or(0);
        DialogControl::Choice {
            id: "font".into(),
            label: "Стиль текста".into(),
            options: fonts.iter().map(|f| f.name.clone()).collect(),
            default_index: index,
        }
    }
    pub fn ensure(&self, host: &mut dyn HostApi) -> Result<(), String> {
        gost::ensure(host)?;
        if host.document().text_styles.get(&self.name).is_none() {
            host.table_operation(TableOperation::TextStyleCreate {
                config: TextStyleConfig {
                    name: self.name.clone(),
                    font_file: Some(format!("{}.ttf", self.face)),
                    true_type_font: Some(self.face.clone()),
                    width_factor: Some(self.factor),
                    oblique_angle: Some(self.slant),
                    ..Default::default()
                },
            })?;
        }
        Ok(())
    }

    pub fn measure(&self, value: &str, h: f64) -> Measure {
        if value.is_empty() {
            return Measure::default();
        }
        let text = value
            .replace("%%d", "°")
            .replace("%%D", "°")
            .replace("%%p", "±")
            .replace("%%P", "±")
            .replace("%%c", "Ø")
            .replace("%%C", "Ø");
        let file = self.file_name();
        let stem = file
            .rsplit_once('.')
            .map_or(file.as_str(), |(stem, _)| stem);
        let name = match stem {
            "isocp2" | "isocp3" | "isocpeur" => "iso",
            "isoct" | "isoct2" | "isoct3" | "isocteur" => "iso3098",
            "simplex2" => "simplex",
            _ => stem,
        };
        if !STROKES.contains_key(name) && !file.ends_with(".shx") {
            if let Some(m) = self.truetype(&file, &text, h) {
                return m;
            }
        }
        let table = STROKES.get(name).unwrap_or(&STROKES["standard"]);
        let wf = self.factor;
        let slant = self.slant.tan() * 9.;
        bounds(&text, h / 9., |c| {
            let [l, r, a] = *table.get(&c).unwrap_or(&[0., 6., 9.]);
            Some([l * wf + slant.min(0.), r * wf + slant.max(0.), a * wf])
        })
        .unwrap_or_default()
    }

    /// Габарит марки для вставки основной строки и правого края под номер листа.
    pub(crate) fn label_size(&self, text: &str, h: f64) -> (f64, f64) {
        let m = self.measure(text, h);
        let height = Self::face_id(&self.file_name())
            .and_then(|id| {
                FONTS
                    .with_face_data(id, |data, idx| {
                        let t = ttf_parser::Face::parse(data, idx).ok()?;
                        let cap = t.glyph_bounding_box(t.glyph_index('A')?)?.y_max;
                        if cap <= 0 {
                            return None;
                        }
                        let boxes = text.chars().filter_map(|ch| {
                            t.glyph_index(ch).and_then(|id| t.glyph_bounding_box(id))
                        });
                        Some(label_height(boxes) * h / f64::from(cap))
                    })
                    .flatten()
            })
            .filter(|v| *v > 0.)
            .unwrap_or(h);
        (m.label_width(), height)
    }

    pub(crate) fn has_glyph(&self, ch: char) -> bool {
        // Редактор рисует текст шрифтом STYLE. Если он отсутствует, коды
        // специальных знаков из запасного шрифта в TEXT записывать нельзя.
        Self::installed_face_id(&self.file_name())
            .and_then(|id| {
                FONTS.with_face_data(id, |data, idx| {
                    ttf_parser::Face::parse(data, idx)
                        .is_ok_and(|face| face.glyph_index(ch).is_some())
                })
            })
            .unwrap_or(false)
    }

    fn file_name(&self) -> String {
        file_key(&self.face)
    }

    fn face_id(file: &str) -> Option<fontdb::ID> {
        Self::installed_face_id(file).or_else(|| gost::metrics(&FONTS, file))
    }

    fn installed_face_id(file: &str) -> Option<fontdb::ID> {
        if let Some(id) = FONT_FILES.get(file) {
            return Some(*id);
        }
        if let Some((family, italic)) = gost::legacy(file) {
            return gost::installed(&FONTS, family, italic);
        }
        FONTS
            .faces()
            .filter(|f| {
                f.families.iter().any(|(s, _)| s.to_lowercase() == file)
                    || f.post_script_name.to_lowercase() == file
            })
            .min_by_key(|f| (f.style != fontdb::Style::Normal, f.weight.0.abs_diff(400)))
            .map(|face| face.id)
    }

    fn truetype(&self, file: &str, text: &str, h: f64) -> Option<Measure> {
        let id = Self::face_id(file)?;
        FONTS.with_face_data(id, |data, idx| {
            let t = ttf_parser::Face::parse(data, idx).ok()?;
            let cap = t
                .glyph_index('A')
                .and_then(|id| t.glyph_bounding_box(id))
                .map(|r| r.y_max)
                .or(t.capital_height())?;
            if cap <= 0 {
                return None;
            }
            let tan = self.slant.tan();
            bounds(text, h / f64::from(cap), |c| {
                let id = t.glyph_index(c).or_else(|| t.glyph_index('?'))?;
                let adv = t.glyph_hor_advance(id)? as f64 * self.factor;
                let Some(b) = t.glyph_bounding_box(id) else {
                    return Some([0., 0., adv]);
                };
                let (l, r) = if tan.abs() < 1e-10 {
                    (
                        f64::from(b.x_min) * self.factor,
                        f64::from(b.x_max) * self.factor,
                    )
                } else {
                    // Наклон применяем к контуру. Сдвиг прямоугольника
                    // вокруг глифа завысил бы ширину, например у «А».
                    let mut edge = Edge {
                        wf: self.factor,
                        tan,
                        x: 0.,
                        l: f64::INFINITY,
                        r: f64::NEG_INFINITY,
                    };
                    t.outline_glyph(id, &mut edge)?;
                    (edge.l, edge.r)
                };
                Some([l, r, adv])
            })
        })?
    }
}

struct Edge {
    wf: f64,
    tan: f64,
    x: f64,
    l: f64,
    r: f64,
}
impl Edge {
    fn project(&self, x: f32, y: f32) -> f64 {
        self.wf * f64::from(x) + self.tan * f64::from(y)
    }
    fn push(&mut self, x: f64) {
        self.l = self.l.min(x);
        self.r = self.r.max(x);
        self.x = x;
    }
}
impl ttf_parser::OutlineBuilder for Edge {
    fn move_to(&mut self, x: f32, y: f32) {
        self.push(self.project(x, y))
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.move_to(x, y)
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (a, b, c) = (self.x, self.project(cx, cy), self.project(x, y));
        let t = (a - b) / (a - 2. * b + c);
        if (0.0..1.0).contains(&t) {
            self.push(a * (1. - t).powi(2) + 2. * b * (1. - t) * t + c * t * t);
        }
        self.push(c)
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (
            self.x,
            self.project(x1, y1),
            self.project(x2, y2),
            self.project(x, y),
        );
        for n in 1..=32 {
            let t = n as f64 / 32.;
            let s = 1. - t;
            self.push(a * s * s * s + 3. * b * s * s * t + 3. * c * s * t * t + d * t * t * t);
        }
    }
    fn close(&mut self) {}
}

fn bounds(text: &str, k: f64, mut glyph: impl FnMut(char) -> Option<[f64; 3]>) -> Option<Measure> {
    let (mut lo, mut hi, mut pen) = (f64::INFINITY, f64::NEG_INFINITY, 0.);
    for c in text.chars() {
        let [l, r, advance] = glyph(c)?;
        if !c.is_whitespace() {
            lo = lo.min(pen + l);
            hi = hi.max(pen + r);
        }
        pen += advance;
    }
    (hi >= lo).then_some(Measure {
        advance: pen * k,
        width: (hi - lo) * k,
        offset: (pen - lo - hi) * k * 0.5,
    })
}

impl Measure {
    // Поля первого и последнего знаков входят в размер. Выступы контура
    // за пределы продвижения пера (например у курсива) увеличивают его.
    fn label_width(self) -> f64 {
        let left = (self.advance - self.width) * 0.5 - self.offset;
        self.advance.max(left + self.width) - left.min(0.)
    }
}

fn label_height(boxes: impl Iterator<Item = ttf_parser::Rect>) -> f64 {
    let (mut top, mut descent) = (0_f64, 0_f64);
    for b in boxes {
        // Просвет под знаком целиком над базовой линией не добавляется
        // к высоте строки, даже когда рядом стоит буква с нижним выносом.
        top = top.max(f64::from(b.y_max) - f64::from(b.y_min.max(0)));
        descent = descent.max(-f64::from(b.y_min));
    }
    top + descent
}

#[cfg(test)]
mod label_tests {
    use super::*;

    #[test]
    fn label_includes_side_bearings_and_both_overhangs() {
        let line = |a, b| {
            bounds("АБ", 1., |c| {
                Some(if c == 'А' {
                    [a, 9., 10.]
                } else {
                    [1., b, 10.]
                })
            })
            .unwrap()
        };
        assert_eq!(line(2., 9.).label_width(), 20.);
        assert_eq!(line(-1., 9.).label_width(), 21.);
        assert_eq!(line(2., 12.).label_width(), 22.);
        assert_eq!(line(-1., 12.).label_width(), 23.);
    }

    #[test]
    fn raised_digit_does_not_increase_height_next_to_descender() {
        let rect = |y_min, y_max| ttf_parser::Rect {
            x_min: 0,
            x_max: 100,
            y_min,
            y_max,
        };
        let digit = rect(3, 1323);
        assert_eq!(label_height([digit].into_iter()), 1320.);
        assert_eq!(label_height([rect(0, 1320), digit].into_iter()), 1320.);
        assert_eq!(label_height([rect(-396, 924), digit].into_iter()), 1716.);
    }
}
