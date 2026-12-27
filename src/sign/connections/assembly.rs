use super::*;
const CONTACT: &str = "Проверьте взаимное положение и размеры деталей.";

// Локальная система прямоугольной пластины. Направление задаёт длинное ребро,
// порядок обхода и поворот обеих пластин произвольны.
#[derive(Clone, Copy)]
struct Plate {
    c: P,
    u: P,
    l: f64,
    h: f64,
}
impl Plate {
    fn new(s: &geometry::Support) -> Result<Self, String> {
        let [a, b, c, d] = s.path.pts[..] else {
            return Err("Выберите прямоугольную пластину.".into());
        };
        let (mut x, mut y) = (b - a, d - a);
        if !s.path.closed || (a + x + y - c).len() > EPS || x.unit().dot(y.unit()).abs() > EPS {
            return Err(CONTACT.into());
        }
        if x.len() < y.len() {
            std::mem::swap(&mut x, &mut y);
        }
        Ok(Self {
            c: (a + c) * 0.5,
            u: x.unit(),
            l: x.len() * 0.5,
            h: y.len() * 0.5,
        })
    }
    fn end(self, p: P) -> P {
        self.c + self.u * ((p - self.c).dot(self.u).signum() * self.l)
    }
}
fn loop_path(pts: Vec<P>, bulges: Vec<f64>) -> Path {
    Path {
        pts,
        bulges,
        closed: false,
    }
}
fn butt(o: P, u: P, n: P, wt: usize) -> Path {
    let two = wt == 2 || wt == 4;
    let n = if two { n } else { n * 0.5 };
    let (a, b) = if wt < 3 {
        (o + n, o + n + u)
    } else {
        (o + n - u * 0.414, o + n + u * 0.414)
    };
    let start = if two { o } else { o - n };
    let d = -n.dot(u.n()).signum() * 0.2;
    if two {
        let c = if wt == 2 {
            o - n + u
        } else {
            o - n - u * 0.414
        };
        let e = if wt == 2 { o - n } else { o - n + u * 0.414 };
        loop_path(
            vec![o, a, b, o, c, e, o],
            vec![0., d, 0., 0., if wt == 2 { d } else { -d }, 0., 0.],
        )
    } else {
        loop_path(vec![start, a, b, start], vec![0., d, 0., 0.])
    }
}
impl Sign {
    pub(in crate::sign) fn needs_side(&self) -> bool {
        self.kind == Assembly && !matches!(self.val("tp"), "1" | "6")
    }
    pub(in crate::sign) fn part_prompt(&self, n: usize) -> &'static str {
        if n == 2 {
            return "Выберите сторону";
        }
        match (self.kind, self.val("tp"), n) {
            (Leg, _, 0) => "Выберите первую кромку",
            (Leg, _, _) => "Выберите вторую кромку",
            (_, "0", 0) => "Выберите первый стержень",
            (_, "0", _) => "Выберите второй стержень",
            (_, "1", 0) => "Выберите стержень",
            (_, "1", _) => "Выберите пластину",
            (_, _, 0) => "Выберите первую пластину",
            _ => "Выберите вторую пластину",
        }
    }
    pub(in crate::sign) fn leg(mut self, picks: &[Pick]) -> Result<Self, String> {
        let [(_, a, u), (_, b, v)] = picks else {
            return Err(BAD.into());
        };
        let den = u.dot(v.n());
        if den.abs() <= EPS * u.len() * v.len() {
            return Err("Кромки параллельны.".into());
        }
        let o = *a + *u * ((*b - *a).dot(v.n()) / den);
        if (*a - o).len() < EPS || (*b - o).len() < EPS {
            return Err("Выберите кромку дальше от вершины.".into());
        }
        self.path = Path::new(vec![o, *a, *b, o], false);
        self.resize();
        self.check()?;
        Ok(self)
    }
    pub(in crate::sign) fn join(mut self, picks: &[Pick], p: P) -> Result<Self, String> {
        let [(a, c, r), (b, d, s)] = picks else {
            return Err(BAD.into());
        };
        if a.handle == b.handle {
            return Err("Нужны две разные детали.".into());
        }
        self.path = match self.val("tp") {
            "0" if a.circle && b.circle => {
                let u = *d - *c;
                if (u.len() - r.len() - s.len()).abs() > EPS {
                    return Err(CONTACT.into());
                }
                let o = *c + u.unit() * r.len();
                let x = u.unit() * r.len().min(s.len());
                self.set("sl", usize::from((p - o).dot(x.n()) >= 0.))?;
                self.set("sr", usize::from((p - o).dot(x.n()) < 0.))?;
                let y = x.n() * (3f64.sqrt() * 0.5);
                let z = x * 0.5;
                let g = (PI / 12.).tan();
                loop_path(
                    vec![o, o + z + y, o - z + y, o, o - z - y, o + z - y, o],
                    vec![-g, g, -g, -g, g, -g, 0.],
                )
            }
            "1" if a.circle && !b.circle => {
                let t = Plate::new(b)?;
                let o = c.project(t.c - t.u * t.l, t.c + t.u * t.l);
                let n = (*c - o).unit();
                let radius = r.len();
                if ((*c - o).len() - radius - t.h).abs() > EPS || n.dot(t.u).abs() > EPS {
                    return Err(CONTACT.into());
                }
                let o = *c - n * radius;
                let x = n.n() * (-radius);
                let y = n * radius;
                // Запись хранит вспомогательную окружность и два одноимённых поля p1x2/y2.
                let aux = o + x * 0.22344204809916 - y * 0.0719601910245;
                self.set("c1r1", radius * 1.645)?;
                self.set("c1x1", aux.0)?;
                self.set("c1y1", aux.1)?;
                self.raw = self.raw.replacen(
                    "p1x20|p1y20|p1x20|p1y20",
                    &format!("p1x2{}|p1y2{}|p1x2{}|p1y2{}", c.0, c.1, o.0, o.1),
                    1,
                );
                let u = x * 1.41998325;
                let v = x * 0.99998325 + y * 1.005786125;
                loop_path(
                    vec![o, o + u, o + v, o, o - u, o + v - x * 1.9999665, o],
                    vec![0., 0.1692, -0.415909, 0., -0.1692, 0.415909, 0.],
                )
            }
            "0" | "1" => return Err("Выберите стержень и подходящую вторую деталь.".into()),
            _ => self.plates(Plate::new(a)?, Plate::new(b)?, p)?,
        };
        self.check()?;
        Ok(self)
    }
    fn plates(&mut self, a: Plate, b: Plate, p: P) -> Result<Path, String> {
        let parallel = a.u.dot(b.u.n()).abs() < EPS;
        let delta = b.c - a.c;
        let u = a.u * delta.dot(a.u).signum();
        let n = u.n();
        let x = a.end(b.c);
        let y = b.end(a.c);
        let wt = self.n("wt") as usize;
        match self.val("tp") {
            "2" if parallel && (delta.dot(n).abs() - a.h - b.h).abs() < EPS => {
                let n = n * (-delta.dot(n).signum());
                let o = x - n * a.h;
                let q = y + n * b.h;
                if (o - q).dot(u) < EPS {
                    return Err(CONTACT.into());
                }
                let reverse = (p - (o + q) * 0.5).dot(n) < 0.;
                let g = -(PI / 16.) * n.dot(u.n());
                let mut pts = vec![
                    o,
                    o + u * (2. * a.h),
                    o + n * (2. * a.h),
                    o,
                    q,
                    q - u * (2. * b.h),
                    q - n * (2. * b.h),
                    q,
                ];
                if reverse {
                    pts.rotate_left(4);
                }
                Ok(loop_path(pts, vec![0., g, 0., 0., 0., g, 0., 0.]))
            }
            "3" if parallel
                && delta.dot(n).abs() < EPS
                && (y - x).dot(u) >= -EPS
                && (y - x).len() <= a.h + b.h =>
            {
                let o = (x + y) * 0.5;
                let h = a.h.min(b.h) * if wt % 2 == 0 { 1. } else { 2. };
                Ok(butt(
                    o,
                    u * (h * (p - o).dot(u).signum()),
                    n * (h * (p - o).dot(n).signum()),
                    wt,
                ))
            }
            "4" if a.u.dot(b.u).abs() < EPS => {
                let n = n * ((y - a.c).dot(n).signum());
                if ((y - a.c).dot(n) - a.h).abs() > EPS || (y - a.c).dot(u).abs() + b.h > a.l + EPS
                {
                    return Err(CONTACT.into());
                }
                let w = n.n() * b.h;
                let h = n * (2. * b.h);
                self.set("sl", usize::from((p - y).dot(w) < 0.))?;
                self.set("sr", usize::from((p - y).dot(w) >= 0.))?;
                Ok(Path::new(vec![y + w + h, y + w, y - w, y - w + h], false))
            }
            "5" | "6" if a.u.dot(b.u).abs() < EPS => {
                let n = n * ((a.c - b.c).dot(n).signum());
                let o = x - n * a.h;
                let q = y - u * b.h;
                let bevel = self.val("tp") == "6";
                if (q - o - n * if bevel { 2. * a.h } else { 0. }).len() > EPS {
                    return Err(CONTACT.into());
                }
                if bevel {
                    self.set("tp", 5)?;
                    return Ok(butt(x, u * (-2. * a.h), n * (2. * a.h), 1));
                }
                if (p - o).dot(n + u) < 0. {
                    let u = u * (-2. * a.h);
                    let w = n * (-2. * b.h);
                    return Ok(loop_path(
                        vec![o, o + u, o + w, o],
                        vec![0., u.n().dot(w).signum() * 0.2, 0., 0.],
                    ));
                }
                let first = o + n * (2. * a.h);
                let last = o + u * (2. * b.h);
                Ok(loop_path(
                    vec![first, o, last, first],
                    vec![0., 0., n.dot(u.n()) * 0.414, 0.],
                ))
            }
            _ => Err(CONTACT.into()),
        }
    }
    // В xd25 пары p1x2 / p1y2 повторяются для центра и точки касания.
    // Сохраняем их порядок, нулевые резервные поля и незнакомые значения.
    pub(in crate::sign) fn transform_rod_plate(
        &mut self,
        map: impl Fn(P) -> P,
    ) -> Result<(), String> {
        if self.val("tp") != "1" || self.n("c1r1") <= 0. {
            return Ok(());
        }
        let mut fields: Vec<_> = self.raw.split('|').map(str::to_owned).collect();
        for (x, y, count) in [("c1x1", "c1y1", 1), ("p1x2", "p1y2", 2)] {
            let indices = |prefix: &str| {
                fields
                    .iter()
                    .enumerate()
                    .filter_map(|(i, f)| f.starts_with(prefix).then_some(i))
                    .collect::<Vec<_>>()
            };
            let xs = indices(x);
            let ys = indices(y);
            if xs.len() != count || ys.len() != count {
                return Ok(());
            }
            for (i, j) in xs.into_iter().zip(ys) {
                let read = |text: &str| {
                    text[4..]
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or(BAD)
                };
                let p = map(P(read(&fields[i])?, read(&fields[j])?));
                fields[i] = format!("{x}{}", p.0);
                fields[j] = format!("{y}{}", p.1);
            }
        }
        self.raw = fields.join("|");
        Ok(())
    }

    pub(in crate::sign) fn valid_assembly(&self) -> bool {
        let n = self.path.pts.len();
        match self.val("tp") {
            "0" | "1" => n == 7,
            "2" => n == 8,
            "3" => matches!((self.val("wt"), n), ("1" | "3", 4) | ("2" | "4", 7)),
            "4" | "5" => n == 4,
            _ => false,
        }
    }
    pub(in crate::sign) fn change_butt(&mut self, wt: usize) -> Result<(), String> {
        let pts = &self.path.pts;
        if self.val("tp") != "3" || pts.len() < 4 || !(1..=4).contains(&wt) {
            return Err(BAD.into());
        }
        let old = self.n("wt") as usize;
        let top = if old <= 2 {
            pts[1]
        } else {
            (pts[1] + pts[2]) * 0.5
        };
        let center = if old % 2 == 0 {
            pts[0]
        } else {
            (pts[0] + top) * 0.5
        };
        let normal = top - center;
        let h = normal.len() * if wt % 2 == 0 { 1. } else { 2. };
        self.path = butt(center, (pts[2] - pts[1]).unit() * h, normal.unit() * h, wt);
        self.set("wt", wt)
    }
    pub(in crate::sign) fn draw_assembly(&self, v: &mut Vec<Value>) {
        self.assembly_loops(|pts, bulges| fill_loop(v, pts, bulges));
    }
    pub(in crate::sign) fn assembly_loops(&self, mut emit: impl FnMut(&[P], &[f64])) {
        let pts = &self.path.pts;
        let left = self.val("sl") == "1";
        let right = self.val("sr") == "1";
        let opposite = self.val("op") == "1";
        match self.val("tp") {
            "4" => {
                // Двусторонний тавр делит толщину пластины поровну между швами.
                let k = if left && right { 0.5 } else { 1. };
                for (show, a, b, c) in [
                    (right, pts[2], pts[1], pts[0]),
                    (left, pts[1], pts[2], pts[3]),
                ] {
                    if !show {
                        continue;
                    }
                    let a = b + (a - b) * k;
                    let c = b + (c - b) * k;
                    let q = b + (b - a) * 0.414;
                    let g = 0.2 * (b - a).n().dot(c - b).signum();
                    emit(&[a, q, c, a], &[0., g, 0.]);
                }
            }
            tp => {
                let (first, second) = match tp {
                    "0" => (left, right),
                    "2" => (true, opposite),
                    _ => (true, pts.len() >= 7),
                };
                if first {
                    emit(&pts[..4], &self.path.bulges)
                }
                if second && pts.len() >= 7 {
                    let start = pts.len() - 4;
                    emit(
                        &pts[start..],
                        self.path.bulges.get(start..).unwrap_or_default(),
                    );
                }
            }
        }
    }
}
fn fill_loop(v: &mut Vec<Value>, pts: &[P], bulges: &[f64]) {
    let mut outline = vec![];
    for (i, pair) in pts.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        outline.push(a);
        if let Some((c, r, t, w)) =
            geometry::curvature(a, b, bulges.get(i).copied().unwrap_or_default())
        {
            let count = (w.abs() * 18.).ceil().clamp(2., 40.) as usize;
            for j in 1..count {
                outline.push(c + P::at(t + w * j as f64 / count as f64) * r);
            }
        }
    }
    // В API 107 заливка принимает треугольник или четырёхугольник.
    // Дуги стержней образуют вогнутые области, веер из центра вышел бы за контур.
    let winding = geometry::signed_area(&outline).signum();
    while outline.len() > 3 {
        let n = outline.len();
        let mut ear = None;
        for i in 0..n {
            let a = outline[(i + n - 1) % n];
            let b = outline[i];
            let c = outline[(i + 1) % n];
            let left = |x: P, y: P, p: P| (y - x).n().dot(p - x) * winding;
            if left(a, b, c) <= 0. {
                continue;
            }
            if outline.iter().any(|&p| {
                p != a
                    && p != b
                    && p != c
                    && left(a, b, p) >= 0.
                    && left(b, c, p) >= 0.
                    && left(c, a, p) >= 0.
            }) {
                continue;
            }
            // Перекрытие внутренних рёбер убирает волосные просветы экрана.
            let dir = (a + c) * 0.5 - b;
            let extend = (dir.len() * 0.02).min((a - c).len() * 0.015);
            let edge = (c - a).n().unit() * winding;
            fill(v, &[a, b, c, (a + c) * 0.5 + edge * extend]);
            ear = Some(i);
            break;
        }
        let Some(i) = ear else { return };
        outline.remove(i);
    }
    fill(v, &outline)
}
