//! Граничные формы СПДС.NET. Владелец хранит весь контур и параметры пяти рисунков.
use super::*;
use ocs_plugin_api::dialog::SketchItem;

pub(super) const TYPES: &[&str] = &[
    "Граничная штриховка",
    "Гидроизоляция",
    "Граница грунта",
    "Термоизоляция",
    "Штриховая полоса",
];
// Владелец, каталог, название, границы значения. ts здесь — шаг, не шрифт.
pub(super) const PARAMS: &[(&str, &str, &str, f64, f64)] = &[
    ("bh", "bh", "Штриховка · высота", 0.01, 10000.),
    ("bs", "bs", "Штриховка · шаг", 0.01, 10000.),
    ("bf", "ba", "Штриховка · наклон, рад", -360., 360.),
    ("wl", "wl", "Гидроизоляция · штрих", 0.01, 10000.),
    ("ws", "wg", "Гидроизоляция · пробел", 0.01, 10000.),
    ("ww", "wt", "Гидроизоляция · толщина", 0.01, 10000.),
    ("gh", "gh", "Грунт · высота", 0.01, 10000.),
    ("gs", "gs", "Грунт · шаг", 0.01, 10000.),
    ("ga", "ga", "Грунт · наклон, рад", -360., 360.),
    ("th", "th", "Термоизоляция · высота", 0.01, 10000.),
    ("ts", "ts", "Коэффициент шага", 0.01, 10000.),
    ("tr", "tr", "Коэффициент скругления", 0.01, 0.5),
    ("hh", "dh", "Полоса · высота", 0.01, 10000.),
    ("hs", "ds", "Полоса · шаг", 0.01, 10000.),
];
pub(super) fn side(path: &Path, p: P) -> Result<usize, String> {
    let (_, d) = path
        .edges()
        .map(|(a, b, g)| {
            let q = p.project(a, b);
            let (q, u) = if let Some((c, r, t, span)) = geometry::curvature(a, b, g) {
                let v = (p - c).unit();
                let u = if ((v.ang() - t) * span.signum()).rem_euclid(TAU) <= span.abs() {
                    v
                } else if (p - a).len() < (p - b).len() {
                    (a - c).unit()
                } else {
                    (b - c).unit()
                };
                (c + u * r, u.n() * span.signum())
            } else {
                (q, (b - a).unit())
            };
            ((p - q).len(), u.n().dot(p - q))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .ok_or(BAD)?;
    if d.abs() < EPS {
        return Err("Укажите точку в стороне от контура.".into());
    }
    Ok(usize::from(d < 0.))
}
impl Sign {
    pub(super) fn boundary_preview(&self) -> Vec<SketchItem> {
        let mut m = self.clone();
        if m.path.pts.is_empty() {
            m.path = Path::new(vec![P(0., 0.), X * (60. * m.factor())], false);
        }
        m.sketch(460., 110.)
    }
    pub(super) fn boundary_samples(&self) -> Vec<SketchItem> {
        let mut m = self.clone();
        m.path = Path::new(vec![P(0., 0.), X * (65. * m.factor())], false);
        let mut out = vec![];
        for i in 0..TYPES.len() {
            let _ = m.set("ft", i);
            for mut item in m.sketch(228., 45.) {
                if let SketchItem::Polyline { points, .. } = &mut item {
                    for p in points {
                        p[1] += i as f32 * 27. - 6.;
                    }
                }
                out.push(item);
            }
        }
        out.truncate(ocs_plugin_api::dialog::MAX_SKETCH_ITEMS);
        out
    }
    /// В DWG штрихи ANSI31 описываются именем рисунка и двумя кромками.
    /// На выпуклых поворотах используем те же пересечения, что и при печати.
    pub(super) fn boundary_hatch(&self) -> Option<serde_json::Value> {
        if self.val("ft") != "0" || self.path.closed {
            return None;
        }
        let k = self.factor();
        let w = self.n("bh") * k * if self.val("sd") == "0" { 1. } else { -1. };
        let mut edges: Vec<_> = self.path.edges().map(|edge| Edge::new(edge, w)).collect();
        if edges.is_empty() || edges.iter().any(|e| e.ratio() <= EPS) {
            return None;
        }
        for i in 1..edges.len() {
            let (l, r) = join(edges[i - 1], edges[i]);
            edges[i - 1].hi = l;
            edges[i].lo = r;
        }
        let mut ring: Vec<_> = self
            .path
            .pts
            .iter()
            .enumerate()
            .map(|(i, p)| [p.0, p.1, self.path.bulge(i)])
            .collect();
        for e in edges.iter().rev() {
            let end = e.offset(e.hi);
            let start = e.offset(e.lo);
            let bulge = ((e.lo - e.hi) * e.turn / 4.).tan();
            if let Some(last) = ring
                .last_mut()
                .filter(|v| (v[0] - end.0).hypot(v[1] - end.1) < EPS)
            {
                last[2] = bulge;
            } else {
                ring.push([end.0, end.1, bulge]);
            }
            ring.push([start.0, start.1, 0.]);
        }
        Some(
            serde_json::json!({"kind":"hatch","loops":[ring],"pattern":"ANSI31","scale":self.n("bs")*k/4.5,"angle_deg":self.n("bf").to_degrees()}),
        )
    }
    pub(super) fn draw_boundary(&self, v: &mut Parts) {
        let ft = self.n("ft") as usize;
        let s = self.factor();
        let w = self.n(["bh", "ww", "gh", "th", "hh"][ft]) * s;
        let sign = if self.val("sd") == "0" { 1. } else { -1. };
        if !(s > 0. && w > 0.) || self.path.pts.len() < 2 || self.path.pts.len() > LIMIT + 1 {
            return;
        }
        let mut edges: Vec<_> = self
            .path
            .edges()
            .map(|edge| Edge::new(edge, sign * w))
            .collect();
        if edges.iter().any(|e| e.ratio() <= EPS) {
            return;
        }
        for i in usize::from(!self.path.closed)..edges.len() {
            let prev = if i == 0 { edges.len() - 1 } else { i - 1 };
            let (l, r) = join(edges[prev], edges[i]);
            edges[prev].hi = l;
            edges[i].lo = r;
        }
        for (a, b, g) in self.path.edges() {
            if let Some((c, r, t, span)) = geometry::curvature(a, b, g) {
                arc(v, c, r, t, span)
            } else {
                line(v, a, b)
            }
        }
        if ft == 0 || ft == 2 {
            // Начало паттерна — начало координат чертежа. Высота ограничивает
            // область, наклон дополнительно поворачивает рисунок на 45°.
            let (angle, step, phases) = if ft == 0 {
                (self.n("bf"), self.n("bs") * s * 3.175 / 4.5, 1)
            } else {
                (self.n("ga"), self.n("gs") * s * 10. / 8., 3)
            };
            let u = P::at(PI / 4. + angle);
            hatch(v, &edges, self.path.closed, u, step, phases);
            return;
        }
        for (i, e) in edges.iter().enumerate() {
            e.border(v);
            if i + 1 < edges.len() || self.path.closed {
                let next = &edges[(i + 1) % edges.len()];
                line(v, e.offset(e.hi), next.offset(next.lo));
            }
        }
        let total = edges.iter().map(|e| e.len).sum::<f64>();
        match ft {
            1 => water(v, &edges, total, self.n("wl") * s, self.n("ws") * s),
            3 => {
                for e in &edges {
                    heat(v, e, w, sign, self.n("ts") * w, self.n("tr") * w);
                }
            }
            4 => band(v, &edges, total, self.n("hs") * s),
            _ => unreachable!(),
        }
    }
}

use super::draw::{arc, fill, line};
use ocs_plugin_api::ops::MAX_GRAPHICS_PARTS as LIMIT;
type Parts = Vec<serde_json::Value>;

// Станция t — длина по исходной полилинии, в том числе для смещённой
// кромки. На стыке внешняя кромка может выходить за диапазон 0..len.
#[derive(Clone, Copy)]
struct Edge {
    a: P,
    u: P,
    len: f64,
    turn: f64, // знаковая кривизна
    w: f64,    // знаковое смещение
    lo: f64,
    hi: f64,
}
impl Edge {
    fn new((a, b, g): (P, P, f64), w: f64) -> Self {
        let (u, len, turn) = if let Some((_, r, t, span)) = geometry::curvature(a, b, g) {
            (
                P::at(t).n() * span.signum(),
                r * span.abs(),
                span.signum() / r,
            )
        } else {
            ((b - a).unit(), (b - a).len(), 0.)
        };
        Self {
            a,
            u,
            len,
            turn,
            w,
            lo: 0.,
            hi: len,
        }
    }
    fn tangent(&self, t: f64) -> P {
        let (s, c) = (self.turn * t).sin_cos();
        self.u * c + self.u.n() * s
    }
    fn at(&self, t: f64) -> P {
        if self.turn == 0. {
            return self.a + self.u * t;
        }
        let h = self.turn * t * 0.5;
        self.a + self.tangent(t * 0.5) * (2. * h.sin() / self.turn)
    }
    fn offset(&self, t: f64) -> P {
        self.at(t) + self.tangent(t).n() * self.w
    }
    fn opposite(&self, t: f64) -> P {
        self.offset(t.clamp(self.lo.min(self.hi), self.lo.max(self.hi)))
    }
    fn ratio(&self) -> f64 {
        1. - self.w * self.turn
    }
    fn border(&self, v: &mut Parts) {
        if self.turn == 0. {
            line(v, self.offset(self.lo), self.offset(self.hi));
        } else {
            let c = self.a + self.u.n() * (1. / self.turn);
            arc(
                v,
                c,
                self.ratio() / self.turn.abs(),
                (self.offset(self.lo) - c).ang(),
                self.turn * (self.hi - self.lo),
            );
        }
    }
    // Для отсечения штрихов делим дугу по экстремумам в направлении
    // нормали рисунка. Внутри интервала проекция строго монотонна.
    fn cuts(&self, n: P, spans: &mut Vec<Cut>) {
        let mut a = self.lo;
        if self.turn != 0. {
            let base = n.ang() - self.u.ang() + PI / 2.;
            for i in -5..=5 {
                let t = (base + PI * (i as f64) * self.turn.signum()) / self.turn;
                if t > a && t < self.hi {
                    spans.push(Cut::new(self, a, t, n));
                    a = t;
                }
            }
        }
        spans.push(Cut::new(self, a, self.hi, n));
    }
}

// Ищем ближайший стык смещённых прямых и окружностей пересечением
// касательных. Для двух прямых достаточно одного шага.
fn join(a: Edge, b: Edge) -> (f64, f64) {
    let (mut l, mut r) = (a.len, 0.);
    for _ in 0..10 {
        let gap = b.offset(r) - a.offset(l);
        if gap.len() < EPS {
            return (l, r);
        }
        let (u, v) = (a.tangent(l), b.tangent(r));
        let den = u.n().dot(v);
        if den.abs() < 1e-6 {
            break;
        }
        l -= v.n().dot(gap) / (den * a.ratio());
        r -= u.n().dot(gap) / (den * b.ratio());
        if ((l - a.len) * a.turn).abs() > PI || (r * b.turn).abs() > PI {
            break;
        }
    }
    // Нет локального пересечения. Оставляем торцы и соединяем их отрезком.
    (a.len, 0.)
}

struct Cut {
    e: Edge,
    a: f64,
    b: f64,
    ya: f64,
    yb: f64,
}
impl Cut {
    fn new(e: &Edge, a: f64, b: f64, n: P) -> Self {
        Self {
            e: *e,
            a,
            b,
            ya: e.offset(a).dot(n),
            yb: e.offset(b).dot(n),
        }
    }
    fn intersection(&self, n: P, y: f64) -> Option<P> {
        if (self.ya > y) == (self.yb > y) {
            return None;
        }
        if self.e.turn == 0. {
            return Some(
                self.e
                    .offset(self.a + (self.b - self.a) * (y - self.ya) / (self.yb - self.ya)),
            );
        }
        let (mut l, mut r) = (self.a, self.b);
        for _ in 0..44 {
            let mid = (l + r) * 0.5;
            if (self.e.offset(mid).dot(n) > y) == (self.ya > y) {
                l = mid;
            } else {
                r = mid;
            }
        }
        Some(self.e.offset((l + r) * 0.5))
    }
}
fn hatch(v: &mut Parts, edges: &[Edge], closed: bool, u: P, step: f64, phases: usize) {
    let n = u.n();
    let mut spans = Vec::new();
    for (i, e) in edges.iter().enumerate() {
        Edge {
            w: 0.,
            lo: 0.,
            hi: e.len,
            ..*e
        }
        .cuts(n, &mut spans);
        e.cuts(n, &mut spans);
        if i + 1 < edges.len() || closed {
            let next = &edges[(i + 1) % edges.len()];
            Edge::new((e.offset(e.hi), next.offset(next.lo), 0.), 0.).cuts(n, &mut spans);
        } else {
            Edge::new((e.at(e.len), e.offset(e.hi), 0.), 0.).cuts(n, &mut spans);
            // В исходном HATCH СПДС.NET последняя вершина перед
            // замыканием сохраняет bulge первого звена владельца.
            let first = edges[0];
            let cap = (first.turn * first.len / 4.).tan();
            Edge::new((first.offset(first.lo), first.a, cap), 0.).cuts(n, &mut spans);
        }
    }
    let lo = spans
        .iter()
        .map(|s| s.ya.min(s.yb))
        .fold(f64::INFINITY, f64::min);
    let hi = spans
        .iter()
        .map(|s| s.ya.max(s.yb))
        .fold(f64::NEG_INFINITY, f64::max);
    if (hi - lo) / step > (LIMIT * 2) as f64 {
        v.clear();
        return;
    }
    let mut cuts = Vec::new();
    for j in 0..phases {
        let phase = -(j as f64) * step * 0.3 / 2f64.sqrt();
        let first = lo + (phase - lo).rem_euclid(step);
        for i in 0..=LIMIT * 2 {
            let y = first + step * i as f64;
            if y > hi || v.len() > LIMIT {
                break;
            }
            cuts.clear();
            cuts.extend(
                spans
                    .iter()
                    .filter_map(|s| s.intersection(n, y))
                    .map(|p| p.dot(u)),
            );
            cuts.sort_by(f64::total_cmp);
            for pair in cuts.chunks_exact(2) {
                line(v, u * pair[0] + n * y, u * pair[1] + n * y);
            }
        }
    }
}

fn band(v: &mut Parts, edges: &[Edge], total: f64, step: f64) {
    let mut origin = 0.;
    let mut next = step;
    for e in edges {
        while next <= origin + e.len + EPS && next < total - EPS && v.len() <= LIMIT {
            let t = next - origin;
            line(v, e.at(t), e.opposite(t));
            if next + step <= next {
                return;
            }
            next += step;
        }
        origin += e.len;
    }
}

// Рисунок начинается с половины пробела. Через угол продолжаем тот же
// штрих двумя четырёхугольниками с общей границей по биссектрисе.
fn water(v: &mut Parts, edges: &[Edge], total: f64, dash: f64, gap: f64) {
    let mut origin = 0.;
    let mut next = gap / 2.;
    for e in edges {
        for _ in 0..=LIMIT {
            if next + dash > total + EPS || v.len() > LIMIT {
                return;
            }
            let start = next - origin;
            if start >= e.len - EPS {
                break;
            }
            let end = start + dash;
            let l = start.max(0.);
            let r = end.min(e.len);
            // В API 106 заливка ограничена четырьмя точками. На дуге
            // разбиваем сплошной штрих на смежные секторы.
            let count = (((r - l) * e.turn).abs() / (PI / 180.))
                .ceil()
                .clamp(1., (LIMIT + 1) as f64) as usize;
            let mut c = if start < 0. {
                e.offset(e.lo)
            } else {
                e.opposite(l)
            };
            for i in 0..count {
                let x = l + (r - l) * i as f64 / count as f64;
                let y = l + (r - l) * (i + 1) as f64 / count as f64;
                let d = if i + 1 == count && end > e.len {
                    e.offset(e.hi)
                } else {
                    e.opposite(y)
                };
                if (d - c).len() < EPS {
                    fill(v, &[e.at(x), e.at(y), c]);
                } else {
                    fill(v, &[e.at(x), e.at(y), d, c]);
                }
                if v.len() > LIMIT {
                    return;
                }
                c = d;
            }
            if end > e.len + EPS {
                break;
            }
            next += dash + gap;
        }
        origin += e.len;
    }
}

// Три дуги одного радиуса, касательные к кромкам и обеим наклонным.
// Угол касательной вычисляется по расстоянию между центрами окружностей.
fn heat(v: &mut Parts, e: &Edge, w: f64, sign: f64, pitch: f64, r: f64) {
    let dx = pitch * 0.5;
    let end = e.hi.min(e.len).min(e.lo + (e.hi - e.lo) * e.ratio());
    let start = e.lo.max(0.) + w * 0.375;
    for i in 0..=LIMIT / 5 {
        let t = start + pitch * i as f64;
        if t + pitch > end + EPS || v.len() > LIMIT {
            break;
        }
        let u = e.tangent(t);
        let n = u.n() * sign;
        let z = e.tangent(t + pitch);
        let m = z.n() * sign;
        let a = e.at(t) + n * r;
        let b = e.at(t + pitch) + m * r;
        let c = e.at(t + dx) + e.tangent(t + dx).n() * (sign * (w - r));
        let v1 = c - a;
        let angle = v1.dot(n).atan2(v1.dot(u)) + (2. * r / v1.len().max(EPS)).clamp(0., 1.).asin();
        let right = (u * angle.sin() - n * angle.cos()) * r;
        let left = (z * (-angle.sin()) - m * angle.cos()) * r;
        arc(v, a, r, (n * (-1.)).ang(), sign * angle);
        arc(v, b, r, (m * (-1.)).ang(), -sign * angle);
        arc(
            v,
            c,
            r,
            (right * (-1.)).ang(),
            e.turn * pitch - 2. * sign * angle,
        );
        line(v, a + right, c - right);
        line(v, c - left, b + left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn form(ft: usize) -> Sign {
        let doc = CadDocument::new();
        let cat = Boundary.catalog(&doc).unwrap();
        let mut m = Sign::fresh(&doc, Boundary, cat.current()).unwrap();
        m.paper = 1.;
        m.path = Path::new(vec![P(0., 0.), P(50., 0.)], false);
        m.set("ft", ft).unwrap();
        m
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }
    #[test]
    fn original_owner_and_default_slot() {
        let mut m = form(0);
        assert_eq!(by_slot(19), Some(Boundary));
        assert_eq!(m.raw,"xd18|si19|vr1|ft0|sd0|bp0|bh4|bs4.5|bf0|wl8|ws6|ww2|gh4|gs4.5|ga0|th10|ts1.5|tr0.2|hh10|hs5|anTrue|us1");
        m.raw.push_str("|zzБудущее");
        for i in 0..TYPES.len() {
            m.set("ft", i).unwrap();
            m.check().unwrap();
            assert!(m.raw.ends_with("|zzБудущее"));
            for &(key, attr, _, _, _) in PARAMS {
                near(m.n(key), m.st(attr));
            }
        }
    }
    #[test]
    fn nearest_segment_and_side_follow_direction() {
        let path = Path::new(vec![P(0., 10.), P(40., 10.), P(40., 0.)], false);
        assert_eq!(side(&path, P(20., 15.)), Ok(0));
        assert_eq!(side(&path, P(41., 2.)), Ok(0));
        assert_eq!(side(&path, P(38., 2.)), Ok(1));
        assert!(side(&path, P(20., 10.)).is_err());
    }
    #[test]
    fn inside_and_outside_corner() {
        for w in [-4., 4.] {
            let a = Edge::new((P(0., 0.), P(40., 0.), 0.), w);
            let b = Edge::new((P(40., 0.), P(40., -10.), 0.), w);
            let (l, r) = join(a, b);
            near(l, 40. + w);
            near(r, -w);
            near((a.offset(l) - b.offset(r)).len(), 0.);
        }
    }
    #[test]
    fn hatch_phase_is_fixed_at_drawing_origin() {
        let mut m = form(0);
        m.path = Path::new(vec![P(11., 9.), P(48., 9.)], false);
        for ft in [0, 2] {
            m.set("ft", ft).unwrap();
            let g = m.graphics(None);
            let strokes = &g["parts"].as_array().unwrap()[1..];
            assert!(strokes.len() > 6);
            for stroke in strokes {
                let x = stroke["a"][0].as_f64().unwrap();
                let y = stroke["a"][1].as_f64().unwrap();
                let p = (y - x) / 2f64.sqrt();
                let step = if ft == 0 { 3.175 } else { 5.625 };
                assert!((0..if ft == 0 { 1 } else { 3 }).any(|j| {
                    let station = p / step + j as f64 * 0.3 / 2f64.sqrt();
                    (station - station.round()).abs() < EPS
                }));
            }
        }
    }
    #[test]
    fn waterproofing_dashes_join_and_stop_before_short_remainder() {
        let mut m = form(1);
        m.path = Path::new(vec![P(0., 0.), P(20., 0.), P(20., -12.)], false);
        let g = m.graphics(None);
        let fills: Vec<_> = g["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["kind"] == "fill")
            .collect();
        assert_eq!(fills.len(), 3);
        assert_eq!(fills[0]["points"][0][0], 3.);
        assert_eq!(fills[0]["points"][1][0], 11.);
        assert_eq!(fills[1]["points"][2], fills[2]["points"][3]);
        assert_eq!(fills[2]["points"][1][1], -5.);
    }
    #[test]
    fn original_thermal_arcs_on_both_sides() {
        let mut m = form(3);
        m.path = Path {
            pts: vec![P(0., 32.), P(80., 32.)],
            bulges: vec![0.5, 0.],
            closed: false,
        };
        // СПДС.NET, радиус контура 50, смещённая кромка 40 либо 60.
        for (sd, count, bulge) in [(0, 4, 0.325967), (1, 5, 0.243792)] {
            m.set("sd", sd).unwrap();
            let g = m.graphics(None);
            let parts = g["parts"].as_array().unwrap();
            assert_eq!(parts.len(), 2 + 5 * count);
            let first = &parts[2];
            let angle = first["end_deg"].as_f64().unwrap() - first["start_deg"].as_f64().unwrap();
            near((angle.to_radians() / 4.).tan(), bulge);
            assert_eq!(first["radius"], 2.);
        }
    }
    #[test]
    fn transverse_step_is_measured_on_source_arc() {
        let e = Edge::new((P(0., 32.), P(80., 32.), 0.5), 10.);
        let mut v = vec![];
        band(&mut v, &[e], e.len, 5.);
        assert_eq!(v.len(), 18);
        for (i, p) in v.iter().enumerate() {
            let q = e.at((i + 1) as f64 * 5.);
            near(p["a"][0].as_f64().unwrap(), q.0);
            let end = P(p["b"][0].as_f64().unwrap(), p["b"][1].as_f64().unwrap());
            near((end - P(40., 62.)).len(), 40.);
            near((end - q).len(), 10.);
        }
    }
    #[test]
    fn oversized_pattern_never_publishes_partial_geometry() {
        for ft in 0..5 {
            let mut m = form(ft);
            m.path.pts[1] = P(100000., 0.);
            m.validate_geometry().unwrap();
            assert!(m.check().is_err());
            assert!(m.display_graphics(None).is_none());
            m.paper = 1000.;
            m.check().unwrap();
            assert!(m.display_graphics(None).is_some());
        }
    }
}
