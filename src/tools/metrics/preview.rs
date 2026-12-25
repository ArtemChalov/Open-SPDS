//! В API 93 PreviewWire принимает только линии, дуги и окружности.
//! Возвращаем контуры текущего значения только на время захвата ручки.
use super::{Font, FONTS};
use ocs_plugin_api::host::PreviewWire;
use ttf_parser::{Face, OutlineBuilder};

#[derive(Default)]
struct Contours {
    paths: Vec<Vec<[f64; 2]>>,
    pen: f64,
}

impl Contours {
    fn add(&mut self, x: f64, y: f64) {
        if let Some(path) = self.paths.last_mut() {
            path.push([x + self.pen, y]);
        }
    }

    fn curve(&mut self, a: [f32; 2], b: Option<[f32; 2]>, end: [f32; 2]) {
        let Some(&[x, y]) = self.paths.last().and_then(|p| p.last()) else {
            return;
        };
        let start = [x - self.pen, y];
        // Для экранного эскиза достаточно 8 отрезков на кривую глифа.
        for i in 1..=8 {
            let t = i as f64 / 8.;
            let s = 1. - t;
            let point = |k: usize| {
                let (p, q, r) = (start[k], f64::from(a[k]), f64::from(end[k]));
                if let Some(b) = b {
                    p * s * s * s
                        + 3. * q * s * s * t
                        + 3. * f64::from(b[k]) * s * t * t
                        + r * t * t * t
                } else {
                    p * s * s + 2. * q * s * t + r * t * t
                }
            };
            self.add(point(0), point(1));
        }
    }
}
impl OutlineBuilder for Contours {
    fn move_to(&mut self, x: f32, y: f32) {
        self.paths.push(Vec::new());
        self.line_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x.into(), y.into());
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.curve([cx, cy], None, [x, y]);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.curve([x1, y1], Some([x2, y2]), [x, y]);
    }
    fn close(&mut self) {
        if let Some(path) = self.paths.last_mut() {
            if let Some(&first) = path.first() {
                if path.last() != Some(&first) {
                    path.push(first)
                }
            }
        }
    }
}

impl Font {
    pub(crate) fn preview_text(
        &self,
        value: &str,
        [x, y, z]: [f64; 3],
        height: f64,
    ) -> Vec<PreviewWire> {
        let file = self.file_name();
        // Для SHX у плагина есть метрики, но нет самих контуров.
        // Временный шрифт вписываем в габариты реальной надписи.
        let Some(id) = Self::face_id(&file)
            .or_else(|| Self::face_id("arial"))
            .or_else(|| Self::face_id("dejavu sans"))
        else {
            return vec![];
        };
        let ink = self.measure(value, height);
        FONTS
            .with_face_data(id, |bytes, index| {
                let face = Face::parse(bytes, index).ok()?;
                let cap = f64::from(face.glyph_bounding_box(face.glyph_index('A')?)?.y_max);
                if cap <= 0. {
                    return None;
                }
                let mut outline = Contours::default();
                for c in value.chars().take(96) {
                    let glyph = face.glyph_index(c).or_else(|| face.glyph_index('?'))?;
                    face.outline_glyph(glyph, &mut outline);
                    outline.pen += f64::from(face.glyph_hor_advance(glyph)?);
                }
                let mut lo = f64::INFINITY;
                let mut hi = f64::NEG_INFINITY;
                let tan = self.slant.tan();
                for p in outline.paths.iter_mut().flatten() {
                    p[0] = p[0] * self.factor + p[1] * tan;
                    lo = lo.min(p[0]);
                    hi = hi.max(p[0]);
                }
                if hi <= lo {
                    return None;
                }
                let sx = ink.width / (hi - lo);
                let left = x - ink.offset - ink.width / 2.;
                Some(
                    outline
                        .paths
                        .into_iter()
                        .filter(|p| p.len() >= 2)
                        .map(|p| {
                            PreviewWire::new(
                                p.into_iter()
                                    .map(|[a, b]| {
                                        [left + (a - lo) * sx, y + height * (b / cap - 0.5), z]
                                    })
                                    .collect(),
                            )
                        })
                        .collect(),
                )
            })
            .flatten()
            .unwrap_or_default()
    }
}
