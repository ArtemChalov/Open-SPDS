//! Записи xd23..26 группы «Соединения». Геометрия сварки живёт в полилинии,
//! размеры рисунка шва и параметры выноски — в записи самой полилинии.
use super::*;
use draw::{arc, fill, line};
use serde_json::Value;
mod assembly;
mod joint;
pub(super) type Pick = (geometry::Support, P, P);
pub(super) const ASSEMBLIES: [&str; 10] = [
    "SPDS_WELD_RODS",
    "SPDS_WELD_ROD_PLATE",
    "SPDS_WELD_LAP",
    "SPDS_WELD_BUTT",
    "SPDS_WELD_BUTT_DOUBLE",
    "SPDS_WELD_BUTT_V",
    "SPDS_WELD_BUTT_X",
    "SPDS_WELD_TEE",
    "SPDS_WELD_CORNER",
    "SPDS_WELD_BEVEL",
];
pub(super) const JOINTS: [&str; 6] = [
    "SPDS_JOINT_WELD",
    "SPDS_JOINT_SOLDER",
    "SPDS_JOINT_GLUE",
    "SPDS_JOINT_STITCH",
    "SPDS_JOINT_STAPLE",
    "SPDS_JOINT_ANGLE",
];
pub(super) const TYPES: &[&str] = &[
    "Угловые заводские — сплошные видимые",
    "Угловые заводские — сплошные невидимые",
    "Угловые заводские — прерывистые видимые",
    "Угловые заводские — прерывистые невидимые",
    "Угловые монтажные — сплошные видимые",
    "Угловые монтажные — сплошные невидимые",
    "Угловые монтажные — прерывистые видимые",
    "Угловые монтажные — прерывистые невидимые",
    "Стыковые заводские — сплошные видимые",
    "Стыковые заводские — сплошные невидимые",
    "Стыковые заводские — прерывистые видимые",
    "Стыковые заводские — прерывистые невидимые",
    "Стыковые монтажные — сплошные видимые",
    "Стыковые монтажные — сплошные невидимые",
    "Стыковые монтажные — прерывистые видимые",
    "Стыковые монтажные — прерывистые невидимые",
];
pub(super) const AUX: &[&str] = &[
    "Нет",
    "Усиление шва снять",
    "Шов по незамкнутой линии",
    "Обработать с плавным переходом",
];
pub(super) const FINISH: &[&str] = &[
    "Нет",
    "Поверхность не регламентируется",
    "С удалением поверхностного слоя",
    "Без удаления поверхностного слоя",
];
pub(super) const TIPS: &[&str] = &[
    "Нет",
    "Полустрелка",
    "Точка",
    "Засечка",
    "Угол",
    "Стрелка",
    "Открытая стрелка",
    "Закрытая стрелка",
];
pub(super) const LABELS: &[&str] = &[
    "Сварка",
    "Пайка",
    "Склеивание",
    "Сшивание",
    "Скобы",
    "Уголки",
];
pub(super) const DIMS: &[(&str, &str, &str)] = &[
    ("sh", "hr", "Высота засечки h₄"),
    ("ss", "sr", "Шаг засечки s₂"),
    ("sl", "gl", "Длина пробела l₄"),
    ("bl", "bs", "Серия стыковых l₃"),
    ("al", "as", "Серия угловых l₂"),
    ("st", "sd", "Интервал серий a"),
    ("ch", "hc", "Высота креста h₃"),
    ("cs", "ss", "Шаг крестов s₃"),
    ("bh", "hb", "Полувысота креста h₁"),
    ("bs", "hg", "Полувысота засечки h₂"),
    ("bg", "sc", "Шаг больших крестов s₁"),
];

impl Sign {
    pub(super) fn connection_type(&mut self, cmd: &str) -> Result<(), String> {
        if let Some(i) = ASSEMBLIES.iter().position(|&s| s == cmd) {
            let (tp, wt) = [
                (0, 0),
                (1, 0),
                (2, 0),
                (3, 1),
                (3, 2),
                (3, 3),
                (3, 4),
                (4, 1),
                (5, 1),
                (6, 1),
            ][i];
            self.set("tp", tp)?;
            self.set("wt", wt)?;
            self.set("sl", 0)?;
        } else if let Some(i) = JOINTS.iter().position(|&s| s == cmd) {
            self.set("ot", i)?;
        }
        Ok(())
    }
    pub(super) fn connection_preview(
        &self,
        w: f64,
        h: f64,
    ) -> Vec<ocs_plugin_api::dialog::SketchItem> {
        let mut m = self.clone();
        m.paper = 1.;
        if m.path.pts.is_empty() {
            let o = P::default();
            m.path = match self.kind {
                Weld => Path::new(vec![o, X * (50. * self.factor())], false),
                Joint => Path::new(vec![o, P(18., 12.) * self.factor()], false),
                _ => Path::new(vec![o, X, Y, o], false),
            };
            if m.kind == Assembly {
                let _ = m.set("tp", 5);
            }
            m.resize();
        }
        m.sketch(w, h)
    }
    pub(super) fn draw_weld(&self, v: &mut Vec<Value>) {
        self.weld_parts(v, false)
    }
    pub(super) fn weld_parts(&self, v: &mut Vec<Value>, export: bool) {
        let tp = self.n("tp") as usize;
        let (butt, cross, intermittent, hidden) =
            (tp & 8 != 0, tp & 4 != 0, tp & 2 != 0, tp & 1 != 0);
        let scaled = |key| self.n(key) * self.factor();
        let side = if self.val("sd") == "1" { 1. } else { -1. };
        let (height, step) = match (butt, cross) {
            (false, false) => (scaled("sh"), scaled("ss")),
            (true, false) => (scaled("bs"), scaled("bj")),
            (false, true) => (scaled("ch"), scaled("cs")),
            (true, true) => (scaled("bh"), scaled("bg")),
        };
        if height <= EPS || step <= EPS {
            return;
        }
        let series = scaled(if butt { "bl" } else { "al" });
        let grouped = hidden || intermittent;
        let gap = scaled(if hidden { "sl" } else { "st" });
        let max = ocs_plugin_api::ops::MAX_GRAPHICS_PARTS;
        for (i, (a, b, g)) in self.path.edges().enumerate() {
            let curve = geometry::curvature(a, b, g);
            let len = curve.map_or_else(|| (b - a).len(), |(_, r, _, t)| r * t.abs());
            let at = |d: f64| {
                if let Some((c, r, t, sweep)) = curve {
                    let u = P::at(t + sweep * d / len);
                    (c + u * r, u.n() * sweep.signum())
                } else {
                    let u = (b - a).unit();
                    (a + u * d, u)
                }
            };
            let base = |v: &mut Vec<Value>, lo: f64, hi: f64| {
                if let Some((c, r, t, sweep)) = curve {
                    arc(v, c, r, t + sweep * lo / len, sweep * (hi - lo) / len)
                } else {
                    line(v, at(lo).0, at(hi).0)
                }
            };
            if !hidden && !export {
                base(v, 0., len)
            }
            // СПДС.NET поворачивает непрерывный ряд по касательной. В сериях
            // те же штрихи ориентированы по осям чертежа даже на наклонной грани.
            if !grouped {
                let first = match (cross, butt) {
                    (true, true) => step - height,
                    (true, false) => height * 0.5,
                    _ => step * 0.5,
                };
                let mut d = first.max(0.)
                    + if i == 0 {
                        0.
                    } else {
                        step + if cross && !butt { height * 0.5 } else { 0. }
                    };
                let margin = if cross {
                    height * if butt { 1. } else { 0.5 }
                } else {
                    step * 0.5
                };
                // Ограничиваем и число попыток, если штрихи выродились при малом масштабе.
                for _ in 0..=max {
                    if d + margin >= len - EPS || v.len() > max {
                        break;
                    }
                    let (p, u) = at(d);
                    let n = u.n() * side;
                    if cross {
                        let r = if butt { height } else { height * 0.5 };
                        let center = if butt { p } else { p + n * r };
                        for diag in [u + n, u - n] {
                            line(v, center - diag * r, center + diag * r);
                        }
                    } else {
                        line(v, if butt { p - n * height } else { p }, p + n * height);
                    }
                    d += step;
                }
            } else {
                let period = series + gap;
                // Не обходим миллионы пустых серий при шаге больше длины.
                let repeat = if step <= series || hidden {
                    1 + (len / period).ceil().min(max as f64) as usize
                } else {
                    0
                };
                for j in 0..repeat.min(max + 1) {
                    let start = period * j as f64;
                    if start >= len - EPS || v.len() > max {
                        break;
                    }
                    let end = if len - start <= period + EPS {
                        len
                    } else {
                        start + series
                    };
                    if hidden {
                        base(v, start, end)
                    }
                    if !hidden || !intermittent || j % 2 == 0 {
                        let width = series.min(end - start);
                        let count = (width / step + EPS).floor() as usize;
                        // Последний укороченный ряд угловых крестов
                        // сохраняет отступ полного ряда. Засечки центрируются.
                        let span = if cross && !butt { series } else { width };
                        let offset = (span - ((span / step + EPS).floor() - 1.) * step) * 0.5;
                        for k in 0..count.min(max + 1) {
                            let d = start + offset + k as f64 * step;
                            let p = at(d).0;
                            let n = X * side;
                            if cross && butt {
                                for diag in [X + Y, X - Y] {
                                    line(v, p - diag * height, p + diag * height)
                                }
                            } else if cross {
                                let a = p - at(d).1 * (height * 0.5);
                                let b = p + at(d).1 * (height * 0.5);
                                line(v, a, a + (n - Y) * height);
                                line(v, b, b + (n + Y) * height);
                            } else {
                                line(v, if butt { p - n * height } else { p }, p + n * height);
                            }
                            if v.len() > max {
                                return;
                            }
                        }
                    }
                }
            }
            if v.len() > max {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(kind: Kind) -> Sign {
        let doc = CadDocument::new();
        let cat = kind.catalog(&doc).unwrap();
        let mut m = Sign::fresh(&doc, kind, cat.current()).unwrap();
        m.paper = 1.;
        m.path = Path::new(vec![P(0., 0.), P(60., 0.)], false);
        m
    }
    fn weld(m: &Sign) -> Vec<Value> {
        let mut parts = vec![];
        m.draw_weld(&mut parts);
        parts
    }
    #[test]
    fn continuous_ticks_and_crosses_follow_the_edge() {
        let mut m = sample(Weld);
        let v = weld(&m);
        assert_eq!(v.len(), 30);
        assert_eq!(v[1]["a"], serde_json::json!([1., 0., 0.]));
        assert_eq!(v[29]["b"], serde_json::json!([57., 2., 0.]));
        m.set("sd", 0).unwrap();
        m.path.pts[1] = Y * 60.;
        assert_eq!(weld(&m)[1]["b"], serde_json::json!([2., 1., 0.]));
        m.set("tp", 4).unwrap();
        let v = weld(&m);
        assert_eq!(v.len(), 49);
        assert_eq!(v[1]["b"], serde_json::json!([2., 2., 0.]));
        m.set("tp", 12).unwrap();
        let v = weld(&m);
        assert_eq!(v[1]["a"][1], 0.5);
        assert_eq!(v[3]["a"][1], 5.);
    }
    #[test]
    fn hidden_series_use_drawing_axes_and_keep_gaps() {
        let mut m = sample(Weld);
        m.set("tp", 1).unwrap();
        m.path.pts[1] = P(36., 48.);
        let v = weld(&m);
        assert_eq!(v[0]["b"], serde_json::json!([3., 4., 0.]));
        assert_eq!(v[1]["a"][1], v[1]["b"][1]);
        assert!((v[1]["b"][0].as_f64().unwrap() - v[1]["a"][0].as_f64().unwrap() - 2.).abs() < EPS);
        assert_eq!(v[3]["a"], serde_json::json!([4.8, 6.4, 0.]));
    }
    #[test]
    fn shortened_installation_series_keeps_the_first_cross() {
        let mut m = sample(Weld);
        for tp in [5, 6] {
            m.set("tp", tp).unwrap();
            let parts = weld(&m);
            assert_eq!(parts[parts.len() - 2]["a"][0], 56.25);
            assert_eq!(parts.last().unwrap()["b"][0], 60.25);
        }
    }

    #[test]
    fn curved_ticks_are_radial_in_both_directions() {
        let mut m = sample(Weld);
        for b in [-1., 1.] {
            m.path.bulges = vec![b, 0.];
            let v = weld(&m);
            assert_eq!(v[0]["kind"], "arc");
            let r = |q: &Value| (q[0].as_f64().unwrap() - 30.).hypot(q[1].as_f64().unwrap());
            for part in &v[1..] {
                assert!((r(&part["a"]) - 30.).abs() < EPS);
                assert!((r(&part["b"]) - (30. - b * 2.)).abs() < EPS);
            }
        }
    }
    #[test]
    fn refuse_invalid_or_oversized_patterns_without_clipping() {
        let mut m = sample(Weld);
        m.check().unwrap();
        m.set("tp", 16).unwrap();
        assert!(m.check().is_err());
        m.set("tp", 0).unwrap();
        m.set("ss", 0).unwrap();
        assert!(m.check().is_err());
        m.set("ss", 0.01).unwrap();
        assert!(m.check().is_err());
        assert!(m.display_graphics(None).is_none());
    }
    #[test]
    fn changing_butt_profile_preserves_rotation_center_and_extra_fields() {
        let mut m = sample(Assembly);
        m.connection_type("SPDS_WELD_BUTT").unwrap();
        m.raw.push_str("|zzkeep");
        let p = P(5., 7.);
        let n = P(3., 4.);
        m.path = Path::new(vec![p - n, p + n, p + n - n.n() * 2., p - n], false);
        for wt in [4, 2, 3, 1] {
            m.change_butt(wt).unwrap();
            m.check().unwrap();
            let pts = &m.path.pts;
            let top = if wt <= 2 {
                pts[1]
            } else {
                (pts[1] + pts[2]) * 0.5
            };
            assert!((top - p - n).len() < EPS);
            assert_eq!(pts.len(), if wt % 2 == 0 { 7 } else { 4 });
            assert_eq!(m.val("zz"), "keep");
        }
    }
    #[test]
    fn rod_plate_coordinates_are_not_unique_keys() {
        let mut m = sample(Assembly);
        m.raw="xd25|si25|tp1|c1r113.16|c1x190|c1y1116|p1x288|p1y2125|zzkeep|p1x288|p1y2117|p2x20|p2y20|wt0".into();
        m.transform_record(|p| p.n() + P(130., 20.)).unwrap();
        assert_eq!(m.raw,"xd25|si25|tp1|c1r113.16|c1x114|c1y1110|p1x25|p1y2108|zzkeep|p1x213|p1y2108|p2x20|p2y20|wt0");
    }

    #[test]
    fn leader_labels_and_symbol_widths_follow_the_exported_polylines() {
        let mut m = sample(Joint);
        m.path.pts = vec![P(10., 48.), P(28., 69.)];
        for (i, start) in [
            18.316669, 19.292856, 21.245230, 21.245230, 19.292856, 19.292856,
        ]
        .into_iter()
        .enumerate()
        {
            m.set("ot", i).unwrap();
            let mut v = vec![];
            m.draw_joint(&mut v);
            let pos = v.iter().find(|p| p["value"] == "№1").unwrap()["at"][0]
                .as_f64()
                .unwrap();
            assert!((pos - start).abs() < 1e-5);
            if i == 5 {
                let pts = v
                    .iter()
                    .find(|p| p["kind"] == "fill" && p["points"].as_array().unwrap().len() == 4)
                    .unwrap()["points"]
                    .as_array()
                    .unwrap();
                let pt = |i: usize| P(pts[i][0].as_f64().unwrap(), pts[i][1].as_f64().unwrap());
                assert!(((pt(0) - pt(3)).len() - 0.25).abs() < EPS);
                assert!(((pt(0) + pt(3)) * 0.5 - P(18.44682733, 55.54974577)).len() < 1e-6);
            }
        }
    }

    #[test]
    fn shelf_reads_left_to_right_on_either_side() {
        let mut m = sample(Joint);
        for (k, v) in [
            ("gs", "ГОСТ 5264"),
            ("wm", "Р"),
            ("se", "1"),
            ("r1", "2"),
            ("r2", "3.2"),
        ] {
            m.set(k, v).unwrap();
        }
        for side in [1., -1.] {
            m.path.pts[1] = P(30. * side, 20.);
            let mut v = vec![];
            m.draw_joint(&mut v);
            let text = |t: &str| {
                v.iter().find(|p| p["value"] == t).unwrap()["at"][0]
                    .as_f64()
                    .unwrap()
            };
            assert!(text("ГОСТ 5264-Р-Р") < text("3.2"));
            assert_eq!(m.val("ds"), "");
        }
    }

    #[test]
    fn lower_weld_signs_follow_their_ink_height() {
        let mut m = sample(Joint);
        m.set("gs", "АА").unwrap();
        for (code, glyph) in [("1", "\u{e943}"), ("2", "\u{e942}"), ("3", "\u{e944}")] {
            if !m.font.has_glyph(glyph.chars().next().unwrap()) {
                continue;
            }
            m.set("sn", code).unwrap();
            for paper in [1., 100.] {
                m.paper = paper;
                let mut v = vec![];
                m.draw_joint(&mut v);
                let text = v.iter().find(|e| e["value"] == glyph).unwrap();
                let top = text["at"][1].as_f64().unwrap() + m.font.label_size(glyph, 3.5 * paper).1;
                let gap = if code == "3" { 1.8 } else { 0.9 };
                assert!((top + gap * paper).abs() < EPS);
            }
        }
    }

    #[test]
    fn paired_finish_keeps_its_size_when_text_changes() {
        let mut m = sample(Joint);
        for (key, val) in [("r1", "2"), ("r2", "3.2"), ("r3", "3"), ("r4", "1.6")] {
            m.set(key, val).unwrap();
        }
        for height in [2.5, 3.5, 5.] {
            m.set("tph1", height).unwrap();
            let mut v = vec![];
            m.draw_joint(&mut v);
            let at = |s: &str, i: usize| {
                v.iter().find(|e| e["value"] == s).unwrap()["at"][i]
                    .as_f64()
                    .unwrap()
            };
            assert!((at("3.2", 1) - 5.).abs() < EPS);
            assert!((at("1.6", 1) + 4.4 + m.font.label_size("1.6", height).1).abs() < EPS);
            let w = m.font.measure("3.2", height).advance;
            assert!((at("1.6", 0) - at("3.2", 0) - w + 2.02).abs() < EPS);
        }
    }
}
