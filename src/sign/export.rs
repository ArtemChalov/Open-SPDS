//! Нативные контуры DWG. Дуги и границы заливок записываем целиком,
//! до разбиения на короткие штрихи и треугольники экранной графики.
use super::*;
use serde_json::{json, Value};

fn vertex(p: P, b: f64) -> [f64; 3] {
    [p.0, p.1, b]
}
fn poly(pts: &[P]) -> Value {
    json!({"kind":"polyline","points":pts.iter().map(|p|p.pt(0.)).collect::<Vec<_>>()})
}
fn hatch(pts: Vec<[f64; 3]>) -> Value {
    json!({"kind":"hatch","loops":[pts]})
}

impl Sign {
    fn contour(&self) -> Value {
        let v: Vec<_> = self
            .path
            .pts
            .iter()
            .enumerate()
            .map(|(i, &p)| vertex(p, self.path.bulge(i)))
            .collect();
        json!({"kind":"polyline","closed":self.path.closed,"vertices":v})
    }
    fn hole_parts(&self, v: &mut Vec<Value>) {
        let c = self.path.pts[0];
        let k = self.factor();
        let r = self.n("dm") * k / 2.;
        let thread = if self.val("th") == "1" {
            self.n("to") * k
        } else {
            0.
        };
        let t = self.n("rt");
        let u = |i: i32| P::at(t + f64::from(i) * PI / 2.);
        let at = |i| c + u(i) * r;
        let g = (PI / 8.).tan();
        let mut rim: Vec<_> = (0..4).map(|i| vertex(at(i), g)).collect();
        rim.push(vertex(at(0), 0.));
        v.push(json!({"kind":"polyline","vertices":rim}));
        let reach = r + self.st("oa") * k + thread;
        for i in [1, 0] {
            v.push(poly(&[c + u(i) * reach, c - u(i) * reach]));
        }
        for (i, key) in ["q1", "q2", "q3", "q4"].iter().enumerate() {
            if self.val(key) == "1" {
                let j = 1 - i as i32;
                v.push(hatch(vec![
                    vertex(c, 0.),
                    vertex(at(j + 1), -g),
                    vertex(at(j), 0.),
                ]));
            }
        }
        if thread > 0. {
            draw::arc(v, c, r + thread, t + self.st("tr").to_radians(), 1.5 * PI);
        }
    }

    fn end_parts(&self, v: &mut Vec<Value>) {
        v.push(self.contour());
        let n = self.path.pts.len();
        let s = self.factor();
        for (i, j, g, key, l, h) in [
            (0, 1, self.path.bulge(0), "st", "a1", "b1"),
            (n - 1, n - 2, -self.path.bulge(n - 2), "et", "a2", "b2"),
        ] {
            let a = self.path.pts[i];
            let u = P::at((self.path.pts[j] - a).ang() - 2. * g.atan());
            let kind = self.n(key) as usize;
            let size = self.n(l) * s;
            if matches!(kind, 8 | 16) {
                let c = if kind == 8 { a } else { a - u * (size * 0.5) };
                v.push(hatch(vec![
                    vertex(c + u * (size * 0.5), 1.),
                    vertex(c - u * (size * 0.5), 1.),
                ]));
            } else {
                draw::end(v, a, u, kind, size, self.n(h) * s, s);
            }
        }
    }

    pub(crate) fn export_parts(&self, doc: &CadDocument) -> Result<Vec<Value>, String> {
        let mut parts = vec![];
        match self.kind {
            Hole => self.hole_parts(&mut parts),
            Assembly => self.assembly_loops(|points, bulges| {
                let vs = points
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| {
                        let bulge = if i + 1 < points.len() {
                            bulges.get(i).copied().unwrap_or_default()
                        } else {
                            0.
                        };
                        vertex(p, bulge)
                    })
                    .collect();
                parts.push(hatch(vs));
            }),
            End => self.end_parts(&mut parts),
            Boundary => {
                if let Some(hatch) = self.boundary_hatch() {
                    parts.extend([self.contour(), hatch]);
                } else {
                    parts = self.layout()
                }
            }
            Weld => {
                if self.n("tp") as usize & 1 == 0 {
                    parts.push(self.contour());
                }
                self.weld_parts(&mut parts, true);
            }
            Joint => self.joint_parts(&mut parts, true),
            Break => {
                parts = self.break_export().unwrap_or_else(|| {
                    self.graphics(None)["parts"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                })
            }
            Room => {
                if self.val("sb") == "True" {
                    let mut edge = self.contour();
                    let name = self.val("bln");
                    let layer = if name == "*Текущий*" || name.is_empty() {
                        doc.header.current_layer_name.as_str()
                    } else {
                        name
                    };
                    let l = doc
                        .layers
                        .get(layer)
                        .filter(|l| !l.is_locked())
                        .ok_or("Слой контура помещения отсутствует или заблокирован.")?;
                    edge["layer"] = json!(layer);
                    if let Some(i) = l.color.index().filter(|i| (1..=255).contains(i)) {
                        edge["color"] = json!(i);
                    }
                    parts.push(edge)
                }
                // Третья компонента mv — высота подписи, а контур помещения
                // остаётся на собственной отметке исходной полилинии.
                let z = self
                    .val("mv")
                    .split(';')
                    .nth(2)
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|z| z.is_finite())
                    .unwrap_or_default();
                for mut symbol in self.layout() {
                    for key in ["at", "a", "b", "center"] {
                        if let Some(point) = symbol
                            .get_mut(key)
                            .and_then(|p| p.as_array_mut())
                            .filter(|v| v.len() == 3)
                        {
                            point[2] = json!(z);
                        }
                    }
                    parts.push(symbol);
                }
            }
            Change => {
                let pts = &self.path.pts;
                if pts.len() == 2 {
                    draw::line(&mut parts, pts[0], pts[1]);
                } else {
                    parts.push(self.contour());
                }
                parts.extend(self.layout());
            }
            _ => parts = self.layout(),
        }
        if matches!(self.kind, Change | Marker) {
            // Рамка марки передаётся одной полилинией с повтором начальной точки.
            if let Some(i) = parts.windows(4).position(|w| {
                w.iter().all(|v| v["kind"] == "line")
                    && w[0]["a"] == w[3]["b"]
                    && w.windows(2).all(|p| p[0]["b"] == p[1]["a"])
            }) {
                let mut pts: Vec<_> = parts[i..i + 4].iter().map(|v| v["a"].clone()).collect();
                if self.kind == Marker && self.val("sh") == "3" {
                    pts.rotate_left(1);
                }
                pts.push(pts[0].clone());
                parts.splice(i..i + 4, [json!({"kind":"polyline","points":pts})]);
            }
        }
        if matches!(self.kind, End | Range) {
            for part in &mut parts {
                if part["kind"] == "fill" {
                    if let Some(pts) = part["points"].as_array_mut().filter(|v| v.len() == 3) {
                        pts.swap(1, 2);
                    }
                }
                if self.kind == Range
                    && part["kind"] == "line"
                    && [self.path.pts[0], self.path.pts[2]]
                        .iter()
                        .any(|a| part["a"] == json!(a.pt(0.)))
                {
                    let a = part["a"].take();
                    part["a"] = part["b"].take();
                    part["b"] = a;
                }
            }
        }
        if self.kind == Cut {
            for part in &mut parts {
                if part["kind"] != "fill" {
                    continue;
                }
                let pts: Vec<[f64; 3]> =
                    serde_json::from_value(part["points"].clone()).map_err(|_| BAD)?;
                if let [a, b, c, d] = pts.as_slice() {
                    let width = (a[0] - d[0]).hypot(a[1] - d[1]);
                    let mid = |p: &[f64; 3], q: &[f64; 3]| {
                        [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5, 0., width, width]
                    };
                    *part = json!({"kind":"polyline","vertices":[mid(a,d),mid(b,c)]});
                }
            }
        }
        // Экранная графика делит окружность на две полуокружности.
        let mut out: Vec<Value> = Vec::new();
        for p in parts {
            if p["kind"] == "arc" {
                if let Some(last) = out.last_mut().filter(|q| {
                    q["kind"] == "arc"
                        && q["center"] == p["center"]
                        && q["radius"] == p["radius"]
                        && q["end_deg"] == p["start_deg"]
                        && (p["end_deg"].as_f64().unwrap_or_default()
                            - q["start_deg"].as_f64().unwrap_or_default()
                            - 360.)
                            .abs()
                            < 1e-8
                }) {
                    *last = json!({"kind":"circle","center":p["center"],"radius":p["radius"]});
                    continue;
                }
            }
            out.push(p)
        }
        Ok(out)
    }
}
