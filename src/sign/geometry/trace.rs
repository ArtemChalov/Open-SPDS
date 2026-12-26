//! Плоские грани из отрезков и круговых дуг. В DWG записываем исходные
//! кривые, разделённые в узлах, а не многоугольник по точкам отрисовки.
use super::*;

const TOL: f64 = 1e-6;
type Arc = (P, f64, f64, f64);
#[derive(Clone, Copy)]
struct Segment {
    a: P,
    b: P,
    g: f64,
    arc: Option<Arc>,
    lo: P,
    hi: P,
}
impl Segment {
    fn new((a, b, g): (P, P, f64)) -> Self {
        let arc = curvature(a, b, g);
        let (lo, hi) = if let Some((c, r, _, _)) = arc {
            let d = P(r, r);
            (c - d, c + d)
        } else {
            (P(a.0.min(b.0), a.1.min(b.1)), P(a.0.max(b.0), a.1.max(b.1)))
        };
        Self {
            a,
            b,
            g,
            arc,
            lo,
            hi,
        }
    }
    fn param(self, p: P) -> Option<f64> {
        if (p - self.a).len() < TOL {
            return Some(0.);
        }
        if (p - self.b).len() < TOL {
            return Some(1.);
        }
        let t = if let Some((c, r, start, span)) = self.arc {
            if ((p - c).len() - r).abs() > TOL {
                return None;
            }
            (((p - c).ang() - start) * span.signum()).rem_euclid(TAU) / span.abs()
        } else {
            let v = self.b - self.a;
            if (p - self.a).dot(v.unit().n()).abs() > TOL {
                return None;
            }
            (p - self.a).dot(v) / v.dot(v)
        };
        (0.0..=1.).contains(&t).then_some(t)
    }
    fn intersect(self, other: Self, mut add: impl FnMut(P)) {
        let a = self.a;
        let b = other.a;
        let u = self.b - a;
        let v = other.b - b;
        let mut both = |mid: P, dir: P, d2: f64| {
            if d2 >= -EPS {
                let d = dir * d2.max(0.).sqrt();
                add(mid - d);
                add(mid + d)
            }
        };
        match (self.arc, other.arc) {
            (None, None) => {
                let det = u.n().dot(v);
                if det.abs() > 1e-13 * u.len() * v.len() {
                    add(a + u * ((b - a).n().dot(v) / det))
                } else {
                    for p in [a, b, self.b, other.b] {
                        add(p)
                    }
                }
            }
            (Some((c, r, _, _)), Some((d, s, _, _))) => {
                let len = (d - c).len();
                if len < TOL {
                    if (s - r).abs() < TOL {
                        for p in [a, b, self.b, other.b] {
                            add(p)
                        }
                    }
                } else if len <= r + s + TOL && len + TOL >= (r - s).abs() {
                    let x = (len + (r - s) * (r + s) / len) * 0.5;
                    let dir = (d - c).unit();
                    both(c + dir * x, dir.n(), (r - x) * (r + x))
                }
            }
            (None, Some((c, r, _, _))) => {
                let dir = u.unit();
                let mid = a + dir * (c - a).dot(dir);
                let d = (mid - c).len();
                both(mid, dir, (r - d) * (r + d))
            }
            (Some(_), None) => other.intersect(self, add),
        }
    }
}

fn split(lines: &[(P, P, f64)]) -> Vec<(P, P, f64)> {
    let mut segs = lines.iter().copied().map(Segment::new).collect::<Vec<_>>();
    segs.sort_by(|a, b| a.lo.0.total_cmp(&b.lo.0));
    let mut cuts: Vec<_> = segs.iter().map(|s| vec![(0., s.a), (1., s.b)]).collect();
    for (i, &s) in segs.iter().enumerate() {
        for (j, &t) in segs.iter().enumerate().skip(i + 1) {
            if t.lo.0 > s.hi.0 + TOL {
                break;
            }
            if t.hi.1 < s.lo.1 - TOL || s.hi.1 < t.lo.1 - TOL {
                continue;
            }
            s.intersect(t, |p| {
                if let (Some(x), Some(y)) = (s.param(p), t.param(p)) {
                    if x > 0. && x < 1. {
                        cuts[i].push((x, p))
                    }
                    if y > 0. && y < 1. {
                        cuts[j].push((y, p))
                    }
                }
            })
        }
    }
    let mut out = vec![];
    for (s, mut c) in segs.into_iter().zip(cuts) {
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        c.dedup_by(|a, b| (a.1 - b.1).len() < TOL);
        for w in c.windows(2) {
            let [(x, a), (y, b)] = [w[0], w[1]];
            let g = if c.len() == 2 {
                s.g
            } else {
                ((y - x) * s.g.atan()).tan()
            };
            out.push((a, b, g))
        }
    }
    out
}

#[derive(Default)]
struct Nodes {
    cells: HashMap<(i64, i64), Vec<usize>>,
    pts: Vec<P>,
}
impl Nodes {
    fn id(&mut self, p: P) -> usize {
        let x = (p.0 / TOL).floor() as i64;
        let y = (p.1 / TOL).floor() as i64;
        for i in x.saturating_sub(1)..=x.saturating_add(1) {
            for j in y.saturating_sub(1)..=y.saturating_add(1) {
                if let Some(ids) = self.cells.get(&(i, j)) {
                    if let Some(&id) = ids.iter().find(|&&id| (self.pts[id] - p).len() < TOL) {
                        return id;
                    }
                }
            }
        }
        let id = self.pts.len();
        self.pts.push(p);
        self.cells.entry((x, y)).or_default().push(id);
        id
    }
}
pub(super) fn faces(lines: &[(P, P, f64)]) -> Vec<Path> {
    let mut nodes = Nodes::default();
    let mut seen = std::collections::HashSet::new();
    let mut edges = vec![];
    for (a, b, g) in split(lines) {
        let (i, j) = (nodes.id(a), nodes.id(b));
        let key = if i < j { (i, j, g) } else { (j, i, -g) };
        if i == j || !seen.insert((key.0, key.1, (key.2 * 1e10).round() as i64)) {
            continue;
        }
        edges.push((i, g));
        edges.push((j, -g));
    }
    // Парные полурёбра идут подряд. Порядок обхода в вершине задаёт
    // касательная, при касании двух дуг учитываем ещё и кривизну.
    let mut outgoing = vec![vec![]; nodes.pts.len()];
    for (e, &(i, g)) in edges.iter().enumerate() {
        let v = nodes.pts[edges[e ^ 1].0] - nodes.pts[i];
        let angle = (v.ang() - 2. * g.atan()).rem_euclid(TAU);
        outgoing[i].push((
            e,
            (angle * 1e10).round() as i64,
            4. * g / ((1. + g * g) * v.len()),
        ))
    }
    let mut next = vec![0; edges.len()];
    for mut list in outgoing {
        list.sort_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)));
        for (j, &(e, _, _)) in list.iter().enumerate() {
            next[e ^ 1] = list[(j + list.len() - 1) % list.len()].0;
        }
    }
    let mut used = vec![false; edges.len()];
    let mut rooms = vec![];
    for first in 0..edges.len() {
        if used[first] {
            continue;
        }
        let mut e = first;
        let mut walk = vec![];
        let mut at = HashMap::new();
        // Ветви без продолжения и мосты между контурами не образуют комнат.
        while !used[e] {
            used[e] = true;
            at.insert(edges[e].0, walk.len());
            walk.push(e);
            e = next[e];
            if let Some(&pos) = at.get(&edges[e].0) {
                let mut path = Path::new(vec![], true);
                for k in walk.drain(pos..) {
                    let (i, g) = edges[k];
                    at.remove(&i);
                    path.pts.push(nodes.pts[i]);
                    path.bulges.push(g)
                }
                if path.pts.len() >= 3 && path.oriented_area() > EPS {
                    rooms.push(path)
                }
            }
        }
    }
    rooms
}
