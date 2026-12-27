//! xd27 хранит только первую пару точек в полилинии. Вторая кромка
//! параллельна первой, но её начало и длина могут меняться независимо.
use super::*;
use ocs_plugin_api::host::PluginGripShape as G;
mod clip;
#[cfg(test)]
mod tests;
pub(crate) use clip::Masks;

pub(super) const DIMENSIONS: [(&str, &str); 4] =
    [("ln", "zl"), ("ht", "zh"), ("of", "oh"), ("wr", "wa")];

#[derive(Clone, Copy, Debug)]
pub(super) enum Edge {
    Line(P, P),
    Arc(P, f64, f64, f64),
}
use Edge::*;

impl Edge {
    fn at(self, t: f64) -> P {
        match self {
            Line(a, b) => a + (b - a) * t,
            Arc(c, r, a, w) => c + P::at(a + w * t) * r,
        }
    }
    fn bulge(a: P, b: P, g: f64) -> Edge {
        match geometry::curvature(a, b, g) {
            Some((c, r, t, w)) => Arc(c, r, t, w),
            None => Line(a, b),
        }
    }
}
#[derive(Default)]
pub(super) struct Profile {
    pub ink: Vec<Edge>,
    border: Vec<Edge>,
    pub guide: Vec<Edge>,
}
impl Profile {
    fn guide(&mut self, a: P, b: P) {
        self.guide.push(Line(a, b));
        self.border.push(Line(a, b));
    }
}

impl Sign {
    pub(super) fn area_break(&self) -> bool {
        self.val("ir") == "True"
    }
    // В xd27 СПДС.NET записывает результат правки с 15 значащими
    // цифрами. Не переформатируем нетронутые поля прочитанного объекта.
    pub(super) fn set_break_dimension(&mut self, key: &str, value: f64) -> Result<(), String> {
        if !value.is_finite() {
            return Err(BAD.into());
        }
        let text = format!("{value:.14E}");
        let (digits, exponent) = text.split_once('E').ok_or(BAD)?;
        let exp = exponent.parse::<i32>().map_err(|_| BAD)?;
        if (-4..15).contains(&exp) {
            self.set(key, text.parse::<f64>().map_err(|_| BAD)?)
        } else {
            let digits = digits.trim_end_matches('0').trim_end_matches('.');
            self.set(key, format!("{digits}E{exp:+03}"))
        }
    }
    pub(super) fn break_path(&mut self, pts: &[P], p: P) -> Result<Path, String> {
        let a = *pts.first().ok_or(BAD)?;
        let b = pts.get(1).copied().unwrap_or(p);
        if !self.area_break() {
            let u = (b - a).unit();
            let offset = if pts.len() == 1 {
                10. * self.factor()
            } else {
                (p - a).dot(u.n())
            };
            if offset.abs() <= EPS {
                return Err("Укажите ширину, отличную от нуля.".into());
            }
            self.set_break_dimension("hh", offset.abs())?;
            self.set_break_dimension("hl", (b - a).len())?;
            self.set(
                "sd",
                usize::from(if self.val("ft") == "2" {
                    offset > 0.
                } else {
                    offset < 0.
                }),
            )?;
        }
        Ok(Path::new(vec![a, b], false))
    }
    pub(super) fn valid_break(&self) -> bool {
        // СПДС.NET отображает размеры из каталога, даже если в xd27
        // остались другие значения ln, ht, of и wr.
        if !DIMENSIONS.iter().all(|(_, attr)| {
            number(&self.style, attr).is_ok_and(|v| {
                v.is_finite()
                    && match *attr {
                        "oh" => v >= 0.,
                        "wa" => v > 1.,
                        _ => v > 0.,
                    }
            })
        }) {
            return false;
        }
        let d = self.path.pts[1] - self.path.pts[0];
        if self.area_break() {
            d.0.abs() > EPS && d.1.abs() > EPS
        } else {
            self.n("hl") > EPS && self.n("hh") * self.n("ha").sin() > EPS
        }
    }
    fn far(&self) -> (P, P) {
        self.far_points(true)
    }
    fn far_points(&self, align_for_display: bool) -> (P, P) {
        let a = self.path.pts[0];
        let u = (self.path.pts[1] - a).unit();
        let side = if self.val("sd") == "0" { 1. } else { -1. };
        let (s, c) = self.n("ha").sin_cos();
        // СПДС.NET пишет π/2 с 15 значащими цифрами. Не смещаем
        // торец за линию сетки из-за округления этого значения.
        let along = if align_for_display && c.abs() < 1e-14 {
            0.
        } else {
            c
        };
        let q = a + (u * along + u.n() * (s * side)) * self.n("hh");
        (q, q + u * self.n("hl"))
    }
    fn outer(&self) -> (P, P) {
        let a = self.path.pts[0];
        let b = self.path.pts[1];
        let delta = P(
            (b.0 - a.0).signum() * self.n("dh"),
            (b.1 - a.1).signum() * self.n("dv"),
        );
        (a - delta, b + delta)
    }
    fn boundary(&self, g: &mut Profile, a: P, b: P) {
        let u = (b - a).unit();
        let n = u.n();
        let m = (a + b) * 0.5;
        let l = (b - a).len();
        let ratio = self.st("wa");
        let i = g.border.len();
        match self.val("ft") {
            "1" => {
                // Прогиб дуги равен половине полной высоты волны.
                let bulge = 2. / ratio;
                g.border
                    .extend([Edge::bulge(a, m, -bulge), Edge::bulge(m, b, bulge)]);
            }
            "2" => {
                let side = if self.val("sd") == "0" { -1. } else { 1. };
                // В СПДС.NET обе кромки имеют общую высоту по первой
                // линии. По длине стык дуг отстоит от своего торца
                // на 1/20 этой кромки даже при отношении, отличном от 10.
                let height = (self.path.pts[1] - self.path.pts[0]).len() / ratio;
                let start = a + u * (l / 20.);
                let end = b - u * (l / 20.);
                let v = n * (height * 0.5 * side);
                // Углы дуг заданы независимо от фактической хорды.
                let turn = (PI / 8.).tan() * side;
                let q = (0.5 * 1.0_f64.atan2(ratio - 1.)).tan() * side;
                g.border.extend([
                    Edge::bulge(a, start + v, -turn),
                    Edge::bulge(start + v, m, -q),
                    Edge::bulge(m, end - v, q),
                    Edge::bulge(end - v, b, turn),
                ]);
                g.ink.extend([
                    Edge::bulge(a, start - v, turn),
                    Edge::bulge(start - v, m, q),
                ]);
            }
            _ => {
                let ext = u * (self.st("oh") * self.factor());
                let x = u * (self.st("zl") * self.factor() * 0.5).min(l * 0.5);
                let y = n * (self.st("zh") * self.factor() * 0.5);
                let pts = [a, m - x, m - x * 0.5 + y, m + x * 0.5 - y, m + x, b];
                g.border.extend(pts.windows(2).map(|p| Line(p[0], p[1])));
                g.ink.extend([Line(a - ext, a), Line(b, b + ext)]);
            }
        }
        g.ink.extend_from_slice(&g.border[i..]);
    }
    /// Обрыв области в СПДС.NET экспортируется заливкой с отверстием
    /// и четырьмя полилиниями. Маски редактируемого чертежа не переносятся.
    pub(crate) fn break_export(&self) -> Option<Vec<serde_json::Value>> {
        use serde_json::json;
        if !self.area_break() || self.val("ft") != "0" {
            return None;
        }
        let profile = self.profile();
        let mut parts = vec![];
        let mut boundary = vec![];
        let edges = profile.ink.chunks_exact(7);
        if !edges.remainder().is_empty() || edges.len() != 4 {
            return None;
        }
        for side in edges {
            let mut pts = vec![side[0].at(0.), side[0].at(1.)];
            pts.extend(side[2..].iter().map(|e| e.at(1.)));
            pts.push(side[1].at(1.));
            // На правой стороне внутренняя петля включает оба выпуска
            // линии. Это две пары встречных рёбер с нулевой площадью.
            let loop_points = if parts.len() == 1 {
                &pts[..]
            } else {
                &pts[1..pts.len() - 1]
            };
            boundary.extend(loop_points.iter().map(|p| [p.0, p.1]));
            if parts.len() >= 2 {
                pts.reverse();
            }
            parts.push(json!({"kind":"polyline","points":pts.into_iter().map(|p|p.pt(0.)).collect::<Vec<_>>()}));
        }
        let outer: Vec<_> = profile
            .guide
            .iter()
            .map(|edge| {
                let a = edge.at(0.);
                [a.0, a.1]
            })
            .collect();
        boundary.reverse();
        boundary.rotate_right(6);
        parts.insert(0,json!({"kind":"hatch","pattern":"SOLID","loops":[outer,boundary],"open_inner":true,"color":[255,255,255]}));
        Some(parts)
    }
    pub(super) fn profile(&self) -> Profile {
        let a = self.path.pts[0];
        let b = self.path.pts[1];
        let mut g = Profile::default();
        if self.area_break() {
            let (c, d) = self.outer();
            for (p, q) in [(a, b), (b, a)] {
                let corner = P(q.0, p.1);
                self.boundary(&mut g, p, corner);
                self.boundary(&mut g, corner, q);
            }
            for (p, q) in [(c, d), (d, c)] {
                let corner = P(q.0, p.1);
                g.guide(p, corner);
                g.guide(corner, q);
            }
        } else {
            let (c, d) = self.far();
            if self.val("fl") != "1" {
                self.boundary(&mut g, a, b)
            } else {
                g.guide(a, b)
            }
            // Обход по контуру. Петля цилиндра на противоположной
            // кромке у СПДС.NET начинается у дальнего конца d.
            g.guide(b, d);
            if self.val("fl") != "0" {
                self.boundary(&mut g, d, c)
            } else {
                g.guide(d, c)
            }
            g.guide(c, a);
        }
        g
    }
    pub(super) fn break_grips(&self) -> Vec<(u64, P, G)> {
        let a = self.path.pts[0];
        let b = self.path.pts[1];
        let mut v = vec![(100, a, G::Square), (101, b, G::Square)];
        if self.area_break() {
            let (c, d) = self.outer();
            let m = (a + b) * 0.5;
            v.extend([
                (102, P(b.0, a.1), G::Square),
                (103, P(a.0, b.1), G::Square),
                (104, P(c.0, m.1), G::Triangle),
                (105, P(d.0, m.1), G::Triangle),
                (106, P(m.0, c.1), G::Triangle),
                (107, P(m.0, d.1), G::Triangle),
            ]);
        } else {
            let (c, d) = self.far();
            v.extend([
                (102, c, G::Square),
                (103, d, G::Square),
                (104, (a + b) * 0.5, G::Circle),
                (105, (c + d) * 0.5, G::Triangle),
            ]);
        }
        v
    }
    pub(super) fn drag_break(&mut self, id: u64, p: P) -> Result<(), String> {
        let a = self.path.pts[0];
        let b = self.path.pts[1];
        if self.area_break() {
            match id {
                100 | 101 => self.path.pts[(id - 100) as usize] = p,
                102 => self.path.pts = vec![P(a.0, p.1), P(p.0, b.1)],
                103 => self.path.pts = vec![P(p.0, a.1), P(b.0, p.1)],
                104 | 105 => {
                    self.set_break_dimension("dh", (p.0 - if id == 104 { a.0 } else { b.0 }).abs())?
                }
                106 | 107 => {
                    self.set_break_dimension("dv", (p.1 - if id == 106 { a.1 } else { b.1 }).abs())?
                }
                _ => return Err(BAD.into()),
            }
            return Ok(());
        }
        let u = (b - a).unit();
        // СПДС.NET вычисляет новую длину по углу из XRecord. Даже у
        // прямого угла разница последних цифр влияет на запись hl.
        let (c, d) = self.far_points(false);
        let across = (c - a).dot(u.n());
        match id {
            100 | 101 => {
                self.path.pts[(id - 100) as usize] = p;
                // У дальней кромки собственная длина hl, даже когда
                // при построении обе длины совпадали.
                Ok(())
            }
            102 => {
                let along = (p - a).dot(u);
                self.set_break_dimension("hl", (d - p).dot(u))?;
                self.set_break_dimension("hh", along.hypot(across))?;
                self.set_break_dimension("ha", across.abs().atan2(along))
            }
            103 => self.set_break_dimension("hl", (p - c).dot(u)),
            104 => {
                let delta = p - (a + b) * 0.5;
                self.path.pts = vec![a + delta, b + delta];
                Ok(())
            }
            // СПДС.NET меняет только расстояние между началами.
            // Смещаем середину на полдлины назад, угол и сторона
            // сохраняются и при переходе через первую кромку.
            105 => self.set_break_dimension("hh", (p - u * (self.n("hl") * 0.5) - a).len()),
            _ => Err(BAD.into()),
        }
    }
}
