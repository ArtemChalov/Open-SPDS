use super::*;
use std::collections::HashMap;
use std::ops::{Add, Mul, Sub};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct P(pub f64, pub f64);
pub const X: P = P(1., 0.);
pub const Y: P = P(0., 1.);
impl Add for P {
    type Output = P;
    fn add(self, p: P) -> P {
        P(self.0 + p.0, self.1 + p.1)
    }
}
impl Sub for P {
    type Output = P;
    fn sub(self, p: P) -> P {
        P(self.0 - p.0, self.1 - p.1)
    }
}
impl Mul<f64> for P {
    type Output = P;
    fn mul(self, v: f64) -> P {
        P(self.0 * v, self.1 * v)
    }
}
impl From<Vector3> for P {
    fn from(p: Vector3) -> P {
        P(p.x, p.y)
    }
}
impl P {
    pub fn len(self) -> f64 {
        self.0.hypot(self.1)
    }
    pub fn dot(self, v: P) -> f64 {
        self.0 * v.0 + self.1 * v.1
    }
    pub fn unit(self) -> P {
        self * (1. / self.len().max(EPS))
    }
    pub fn n(self) -> P {
        P(-self.1, self.0)
    }
    pub fn ang(self) -> f64 {
        self.1.atan2(self.0)
    }
    pub fn at(a: f64) -> P {
        P(a.cos(), a.sin())
    }
    pub fn pt(self, z: f64) -> [f64; 3] {
        [self.0, self.1, z]
    }
    pub fn project(self, a: P, b: P) -> P {
        let v = (b - a).unit();
        a + v * (self - a).dot(v).clamp(0., (b - a).len())
    }
}

pub fn signed_area(path: &[P]) -> f64 {
    if path.len() < 3 {
        return 0.;
    }
    let o = path[0];
    path[1..]
        .windows(2)
        .map(|p| (p[0] - o).n().dot(p[1] - o))
        .sum::<f64>()
        * 0.5
}
// Новое ребро не должно пересекать ранее заданные несмежные стороны.
pub fn crosses(path: &[P], q: P, closing: bool) -> bool {
    if path.len() < 3 {
        return false;
    }
    let a = path[path.len() - 1];
    let u = q - a;
    path[..path.len() - 1]
        .windows(2)
        .skip(usize::from(closing))
        .any(|w| {
            let v = w[1] - w[0];
            let r = w[0] - a;
            let det = u.n().dot(v);
            if det.abs() < EPS {
                return u.n().dot(r).abs() < EPS
                    && ((a - a.project(w[0], w[1])).len() < EPS
                        || (q - q.project(w[0], w[1])).len() < EPS
                        || (w[0] - w[0].project(a, q)).len() < EPS);
            }
            let range = -EPS..=1. + EPS;
            range.contains(&(r.n().dot(v) / det)) && range.contains(&(r.n().dot(u) / det))
        })
}
mod trace;

#[derive(Default, Debug, Clone, PartialEq)]
pub(super) struct Path {
    pub pts: Vec<P>,
    pub bulges: Vec<f64>,
    pub closed: bool,
}
impl Path {
    pub fn new(pts: Vec<P>, closed: bool) -> Self {
        Self {
            pts,
            closed,
            bulges: vec![],
        }
    }
    pub fn from_entity(e: &E) -> Option<Self> {
        let path = match e {
            E::Line(l) if l.start.z == 0. && l.end.z == 0. && l.thickness == 0. => {
                Self::new(vec![l.start.into(), l.end.into()], false)
            }
            E::Circle(c)
                if c.center.z == 0. && c.normal == Vector3::UNIT_Z && c.thickness == 0. =>
            {
                let a = P::from(c.center);
                Self::new(vec![a, a + X * c.radius], false)
            }
            E::Arc(c) if c.center.z == 0. && c.normal == Vector3::UNIT_Z && c.thickness == 0. => {
                let a = P::from(c.center);
                Self {
                    pts: vec![
                        a + P::at(c.start_angle) * c.radius,
                        a + P::at(c.end_angle) * c.radius,
                    ],
                    bulges: vec![(c.sweep_angle() / 4.).tan(), 0.],
                    closed: false,
                }
            }
            E::LwPolyline(l)
                if l.normal == Vector3::UNIT_Z
                    && l.elevation == 0.
                    && l.thickness == 0.
                    && l.constant_width == 0.
                    && l.vertices
                        .iter()
                        .all(|v| v.start_width == 0. && v.end_width == 0.) =>
            {
                Self {
                    pts: l
                        .vertices
                        .iter()
                        .map(|v| P(v.location.x, v.location.y))
                        .collect(),
                    bulges: l.vertices.iter().map(|v| v.bulge).collect(),
                    closed: l.is_closed,
                }
            }
            _ => return None,
        };
        path.valid().then_some(path)
    }
    pub fn valid(&self) -> bool {
        self.pts.len() >= 2
            && self
                .pts
                .iter()
                .all(|p| p.0.abs() < 1e14 && p.1.abs() < 1e14)
            && self.bulges.iter().all(|b| b.is_finite() && b.abs() < 1e8)
            && self.edges().all(|(a, b, _)| (a - b).len() > EPS)
    }
    pub fn bulge(&self, i: usize) -> f64 {
        self.bulges.get(i).copied().unwrap_or_default()
    }
    pub fn edges(&self) -> impl Iterator<Item = (P, P, f64)> + '_ {
        self.pts
            .iter()
            .copied()
            .zip(self.pts.iter().cycle().copied().skip(1))
            .take(self.pts.len().saturating_sub(usize::from(!self.closed)))
            .enumerate()
            .map(|(i, (a, b))| (a, b, self.bulge(i)))
    }
    pub fn area(&self) -> f64 {
        self.oriented_area().abs()
    }
    fn oriented_area(&self) -> f64 {
        signed_area(&self.pts)
            + self
                .edges()
                .filter_map(|(a, b, g)| curvature(a, b, g))
                .map(|(_, r, _, t)| 0.5 * r * r * (t - t.sin()))
                .sum::<f64>()
    }
    fn contains(&self, p: P) -> bool {
        // Горизонтальный луч. Для дуг разбиваем диапазон параметра
        // в экстремумах по Y, чтобы каждый полуинтервал дал не более одного корня.
        let mut odd = false;
        for (a, b, g) in self.edges() {
            if let Some((c, r, start, span)) = curvature(a, b, g) {
                let dy = p.1 - c.1;
                if dy.abs() > r {
                    continue;
                }
                let dx = ((r - dy) * (r + dy)).sqrt();
                let mut cuts = vec![(0., a.1), (span.abs(), b.1)];
                for sign in [-1., 1.] {
                    let t = ((sign * PI / 2. - start) * span.signum()).rem_euclid(TAU);
                    if t > EPS && t < span.abs() - EPS {
                        cuts.push((t, c.1 + sign * r))
                    }
                }
                cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
                for w in cuts.windows(2) {
                    let mid = start + 0.5 * (w[0].0 + w[1].0) * span.signum();
                    if (w[0].1 > p.1) != (w[1].1 > p.1) && p.0 < c.0 + dx * mid.cos().signum() {
                        odd = !odd
                    }
                }
            } else if (a.1 > p.1) != (b.1 > p.1)
                && p.0 < a.0 + (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1)
            {
                odd = !odd
            }
        }
        odd
    }
}
pub(super) fn curvature(a: P, b: P, g: f64) -> Option<(P, f64, f64, f64)> {
    if g.abs() < EPS {
        return None;
    }
    let c = (a + b) * 0.5 + (b - a).n() * ((1. / g - g) * 0.25);
    Some((c, (a - c).len(), (a - c).ang(), 4. * g.atan()))
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Support {
    pub handle: Handle,
    pub path: Path,
    pub circle: bool,
}
impl Support {
    pub fn new(e: &E) -> Option<Self> {
        if e.common().invisible || e.common().extended_data.get_record(APP).is_some() {
            return None;
        }
        Some(Self {
            handle: e.common().handle,
            path: Path::from_entity(e)?,
            circle: matches!(e, E::Circle(_)),
        })
    }
}
#[derive(Default)]
pub(super) struct Scene {
    objects: Vec<Support>,
    rooms: Vec<Path>,
}
impl Scene {
    pub(super) fn boundaries(edges: &[(P, P, f64)]) -> Self {
        Self {
            objects: vec![],
            rooms: trace::faces(edges),
        }
    }
    pub fn new(doc: &CadDocument, k: Kind, inside_point: bool) -> Self {
        let mut s = Self::default();
        let mut lines = vec![];
        for e in doc.model_space_entities() {
            if doc
                .layers
                .get(&e.common().layer)
                .is_none_or(|l| !l.is_visible() || l.is_locked() && matches!(k, End | Hole))
            {
                continue;
            }
            let Some(obj) = Support::new(e) else { continue };
            if inside_point {
                let mut path = obj.path;
                if obj.circle {
                    let a = path.pts[0];
                    let r = (path.pts[1] - a).len();
                    path = Path {
                        pts: vec![a + X * r, a - X * r],
                        bulges: vec![1., 1.],
                        closed: true,
                    };
                }
                lines.extend(path.edges())
            } else if (obj.circle == (k == Hole) || k == Range) && !(k == End && obj.path.closed) {
                s.objects.push(obj)
            }
        }
        if inside_point {
            return Self::boundaries(&lines);
        }
        s
    }
    pub fn parts(host: &dyn HostApi, k: Kind) -> Self {
        let doc = host.document();
        let objects = crate::frame::paper::current(host)
            .filter(|e| {
                e.common().extended_data.get_record(APP).is_none()
                    && doc
                        .layers
                        .get(&e.common().layer)
                        .is_some_and(|l| l.is_visible())
            })
            .filter_map(Support::new)
            .filter(|s| {
                if k == Leg {
                    !s.circle
                } else {
                    s.circle
                        || s.path.closed
                            && s.path.pts.len() == 4
                            && s.path.bulges.iter().all(|b| *b == 0.)
                }
            })
            .collect();
        Self {
            objects,
            ..Default::default()
        }
    }
    pub fn polylines(host: &dyn HostApi) -> Self {
        let doc = host.document();
        let objects = crate::frame::paper::current(host)
            .filter(|e| {
                matches!(e, E::LwPolyline(_))
                    && doc
                        .layers
                        .get(&e.common().layer)
                        .is_some_and(|l| l.is_visible() && !l.is_locked())
            })
            .filter_map(Support::new)
            .collect();
        Self {
            objects,
            ..Default::default()
        }
    }
    pub fn by_handle(&self, h: Handle) -> Option<Support> {
        self.objects.iter().find(|s| s.handle == h).cloned()
    }
    pub fn room(&self, q: P) -> Option<Path> {
        self.rooms
            .iter()
            .filter(|p| p.valid() && p.area() > EPS && p.contains(q))
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .cloned()
    }
    pub fn pick(&self, q: P, k: Kind, tol: f64) -> Option<(Support, P, P)> {
        let mut best = None;
        let mut distance = tol;
        for obj in &self.objects {
            for (a, b, g) in obj.path.edges() {
                let (p, u, d) = if obj.circle && k == Range {
                    if (q - a).len() < EPS {
                        continue;
                    }
                    let dir = (q - a).unit();
                    let p = a + dir * (b - a).len();
                    (p, dir.n(), (p - q).len())
                } else if obj.circle {
                    (a, b - a, ((q - a).len() - (b - a).len()).abs())
                } else if let Some((c, r, t, span)) = curvature(a, b, g) {
                    if matches!(k, Slope | Leg) {
                        continue;
                    }
                    let dir = (q - c).unit();
                    if ((dir.ang() - t) * span.signum()).rem_euclid(TAU) > span.abs() + EPS {
                        continue;
                    }
                    let p = c + dir * r;
                    (p, dir.n() * span.signum(), (q - p).len())
                } else {
                    let p = q.project(a, b);
                    (p, b - a, (q - p).len())
                };
                if d < distance {
                    distance = d;
                    best = Some((obj.clone(), if k == Slope { a } else { p }, u))
                }
            }
        }
        best
    }
}
impl Sign {
    pub fn revision_point(&self, a: P, p: P) -> P {
        let d = p - a;
        let step = match self.n("at") as usize {
            1 => 15f64,
            2 => 30.,
            3 => 45.,
            4 => 90.,
            _ => return p,
        }
        .to_radians();
        let angle = d.1.abs().atan2(d.0.abs());
        let index = if d.1.abs() < EPS {
            0.
        } else {
            (angle / step).round().max(1.)
        };
        let u = P::at(index * step);
        a + P(u.0.copysign(d.0), u.1.copysign(d.1)) * d.len()
    }
    pub fn marker(&self) -> Result<P, String> {
        let a = self.path.pts[0];
        let b = self.path.pts[1];
        Ok(match self.kind {
            Slope => P(number(&self.raw, "tpx")?, number(&self.raw, "tpy")?),
            Fragment => (a + b) * 0.5 + P(number(&self.raw, "4x")?, number(&self.raw, "4y")?),
            Room => {
                let mut v = self
                    .val("mv")
                    .split(';')
                    .map(|s| s.parse::<f64>().ok().filter(|n| n.is_finite()));
                a + P(
                    v.next().flatten().ok_or(BAD)?,
                    v.next().flatten().ok_or(BAD)?,
                )
            }
            _ => a,
        })
    }
    pub fn place(&mut self, p: P) -> Result<(), String> {
        let a = self.path.pts[0];
        let b = self.path.pts[1];
        match self.kind {
            Slope => {
                self.set("tpx", p.0)?;
                self.set("tpy", p.1)?;
                self.set("dx", b.0 - a.0)?;
                self.set("dy", b.1 - a.1)?
            }
            Fragment => {
                let v = p - (a + b) * 0.5;
                self.set("4x", v.0)?;
                self.set("4y", v.1)?
            }
            Room => {
                let v = p - a;
                self.set("mv", format!("{};{};{}", v.0, v.1, v.1))?
            }
            Range => {
                let c = self.path.pts[2];
                self.set("fe", format!("{:.2}", (a - b).len()))?;
                self.set("se", format!("{:.2}", (b - c).len()))?
            }
            _ => (),
        }
        Ok(())
    }
}
