use super::*;
use ocs_plugin_api::host::{
    CustomGripEvent, PluginGrip, PluginGripBased, PluginGripShape as G, PreviewWire,
};
use serde_json::{json, Value};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
pub(super) fn dir(a: Pt, b: Pt) -> Pt {
    let v = delta(a, b);
    if norm(v) < 1e-8 {
        [1., 0., 0.]
    } else {
        unit(v)
    }
}
fn line(out: &mut Vec<Value>, a: Pt, b: Pt) {
    if norm(delta(a, b)) > 1e-10 {
        out.push(json!({"kind":"line","a":a,"b":b}))
    }
}
fn fill(out: &mut Vec<Value>, pts: &[Pt]) {
    out.push(json!({"kind":"fill","points":pts}))
}
fn readable(a: f64) -> f64 {
    let t = a.rem_euclid(TAU);
    if t > FRAC_PI_2 && t <= 3. * FRAC_PI_2 {
        t - PI
    } else if t > PI {
        t - TAU
    } else {
        t
    }
}
// Радиус до пересечения луча с двумя прямыми и полуокружностями контура.
pub(super) fn radius(u: Pt, rx: f64, ry: f64) -> f64 {
    let r = rx.min(ry);
    let l = (rx - ry).abs();
    let (x, y) = if rx >= ry {
        (u[0].abs(), u[1].abs())
    } else {
        (u[1].abs(), u[0].abs())
    };
    if x * r < l * y {
        r / y
    } else {
        l * x + (r * r - (l * y).powi(2)).max(0.).sqrt()
    }
}
impl Leader {
    pub(super) fn node_center(&self) -> Pt {
        let u = dir(self.pts[0], self.pts[1]);
        offset(self.pts[0], u, -radius(u, self.n("rh"), self.n("rv")))
    }
    pub(super) fn node_at(&mut self, c: Pt, p: Pt) -> Result<(), String> {
        let u = dir(c, p);
        let r = radius(u, self.n("rh"), self.n("rv"));
        if norm(delta(c, p)) <= r + 1e-8 {
            return Err("Укажите полку за контуром узла.".into());
        }
        self.pts = vec![offset(c, u, r), p];
        Ok(())
    }
    pub(super) fn comb_at(&mut self, a: Pt, p: Pt) -> Result<(), String> {
        let step = STEP
            .get(self.n("ls") as usize)
            .copied()
            .ok_or(BAD)?
            .to_radians();
        let mut t = angle(delta(a, p));
        if step > 0. {
            t = (t / step).round() * step
        }
        self.comb_angle(a, p[1], t)
    }
    pub(super) fn comb_angle(&mut self, a: Pt, y: f64, t: f64) -> Result<(), String> {
        let u = radial(t);
        if u[1].abs() < 1e-7 {
            return Err("Выберите ненулевой наклон гребёнки.".into());
        }
        let b = offset(a, u, (y - a[1]) / u[1]);
        self.set("la", t)?;
        self.pts = vec![a, b];
        let sign = if self.left() { -1. } else { 1. };
        let reach = self
            .vectors()?
            .iter()
            .map(|v| sign * (v[0] - v[1] * u[0] / u[1]))
            .fold(0., f64::max);
        if reach > 1e-8 {
            self.pts.push(offset(b, [sign, 0., 0.], reach))
        }
        Ok(())
    }
    fn arrow(&self, out: &mut Vec<Value>, a: Pt, u: Pt) {
        let l = self.n("as") * self.factor();
        let v = normal(u);
        let b = offset(a, u, l);
        let p = offset(b, v, l / 6.);
        let q = offset(b, v, -l / 6.);
        match self.val("at") {
            "1" => fill(out, &[a, b, p]),
            "2" => {
                // В API 107 одна заливка ограничена треугольником или четырёхугольником.
                // Небольшое перекрытие убирает светлые швы при растровом выводе.
                let rim = |t| offset(a, radial(t), l / 2.);
                for i in 0..10 {
                    let t = i as f64 * TAU / 10.;
                    let back = offset(a, radial(t), -0.1 * l);
                    fill(out, &[back, rim(t - 0.36), rim(t), rim(t + 0.36)]);
                }
            }
            "3" => {
                let d = radial(angle(u) + PI / 4.);
                let corner = |x, y| offset(offset(a, d, x * l / 2.), normal(d), y * l / 12.);
                fill(
                    out,
                    &[
                        corner(-1., -1.),
                        corner(1., -1.),
                        corner(1., 1.),
                        corner(-1., 1.),
                    ],
                )
            }
            "4" | "6" | "7" => {
                let (p, q) = if self.val("at") == "4" {
                    (offset(b, v, l * 0.45), offset(b, v, -l * 0.45))
                } else {
                    (p, q)
                };
                line(out, a, p);
                line(out, a, q);
                if self.val("at") == "7" {
                    line(out, p, q)
                }
            }
            "5" => {
                // У закрашенной стрелки СПДС.NET полный угол при вершине 20°.
                let half = l * 10_f64.to_radians().tan();
                fill(out, &[a, offset(b, v, half), offset(b, v, -half)])
            }
            _ => (),
        }
    }
    fn text(&self, out: &mut Vec<Value>, p: Pt, label: &str, h: f64, t: f64, f: &Font) {
        if label.is_empty() {
            return;
        }
        let t = readable(t);
        let label = label
            .replace("%%d", "°")
            .replace("%%D", "°")
            .replace("%%p", "±")
            .replace("%%P", "±")
            .replace("%%c", "Ø")
            .replace("%%C", "Ø");
        out.push(json!({"kind":"text","at":p,"value":label,"style":f.name,"height":h,"rotation_deg":t.to_degrees(),"anchor":"middle_center","width_factor":f.factor}))
    }
    fn shelf(&self, out: &mut Vec<Value>, base: Pt, t: f64, left: bool, linear: bool) {
        let k = self.factor();
        let h = self.n(self.kind.height()) * k;
        let h2 = match self.kind {
            Position => self.n("tp2") * k,
            Node | Cut => self.n("tph2") * k,
            _ => h,
        };
        let u = radial(readable(t));
        let v = normal(u);
        let s = if left { -1. } else { 1. };
        let dx = k * self.param("oh");
        let dy = k * self.param("ov");
        let rows = self.rows();
        let mut widths: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| self.font.measure(row, if i == 0 { h } else { h2 }).advance)
            .collect();
        let mut sheet = String::new();
        if self.kind.node() {
            if !rows[1].is_empty() {
                sheet = format!("({})", rows[1]);
            }
            widths[1] = self.small.measure(&sheet, h2).advance;
            widths[2] = self.small.measure(rows[2], h2).advance;
        }
        let gap = if sheet.is_empty() {
            0.
        } else {
            k * self.param("on")
        };
        let w = if self.kind.node() {
            (widths[0] + widths[1] + gap).max(widths[2])
        } else {
            widths.iter().copied().fold(0., f64::max)
        };
        let w = if matches!(self.kind, Comb | Chain) {
            // В экспорте СПДС.NET 24.1 обе короткие полки имеют длину
            // 10,7 мм при отступах oh=1,5 мм слева и справа.
            w.max(7.7 * k)
        } else {
            w
        };
        let l = w + 2. * dx;
        let start = if linear {
            offset(base, u, -l / 2.)
        } else {
            base
        };
        let low = if left { offset(start, u, -l) } else { start };
        let xy = |x, y| offset(offset(low, u, x), v, y);
        let align = |width| match self.val("ta") {
            "1" => dx + width / 2.,
            "0" => l - dx - width / 2.,
            _ => l / 2.,
        };
        if !linear {
            line(out, base, offset(start, u, s * l))
        }
        if self.kind == Multi {
            let pitch = h + 2. * dy;
            for (i, label) in rows.iter().enumerate() {
                let y = (rows.len() - 1 - i) as f64 * pitch;
                if y > 0. {
                    line(out, xy(0., y), xy(l, y))
                }
                self.text(
                    out,
                    xy(align(widths[i]), y + dy + h / 2.),
                    label,
                    h,
                    t,
                    &self.font,
                )
            }
            line(
                out,
                start,
                offset(start, v, (rows.len() - 1) as f64 * pitch),
            )
        } else if self.kind.node() {
            let total = widths[0] + widths[1] + gap;
            let x = align(total) - total / 2.;
            self.text(
                out,
                xy(x + widths[0] / 2., dy + h / 2.),
                rows[0],
                h,
                t,
                &self.font,
            );
            self.text(
                out,
                xy(x + widths[0] + gap + widths[1] / 2., dy + h2 / 2.),
                &sheet,
                h2,
                t,
                &self.small,
            );
            self.text(
                out,
                xy(align(widths[2]), -dy - h2 / 2.),
                rows[2],
                h2,
                t,
                &self.small,
            )
        } else {
            self.text(
                out,
                xy(align(widths[0]), dy + h / 2.),
                rows[0],
                h,
                t,
                &self.font,
            );
            self.text(
                out,
                xy(align(widths[1]), -dy - h2 / 2.),
                rows[1],
                h2,
                t,
                &self.font,
            )
        }
    }
    fn layout(&self) -> Vec<Value> {
        let mut out = vec![];
        let a = self.pts[0];
        let b = self.pts[1];
        let end = *self.pts.last().unwrap();
        let u = dir(a, b);
        let k = self.factor();
        match self.kind {
            Linear => {
                let base = offset(a, delta(a, b), self.n("so") / 100.);
                self.shelf(&mut out, base, angle(u), false, true)
            }
            Cut => {
                let gap = self.param("ho") * k;
                let len = self.param("hl") * k;
                let width = self.param("ht") * k / 2.;
                let span = self.n("hf");
                // hf задан в модели, ll хранится в единицах бумаги.
                let end = span + self.n("ll") * k;
                let p = |x| offset(a, u, x);
                let mut dash = |x, y| {
                    let v = normal(u);
                    fill(
                        &mut out,
                        &[
                            offset(p(x), v, width),
                            offset(p(y), v, width),
                            offset(p(y), v, -width),
                            offset(p(x), v, -width),
                        ],
                    )
                };
                if self.val("ht") == "1" {
                    dash(-gap, span + gap)
                } else {
                    dash(-gap, len - gap);
                    dash(span + gap - len, span + gap)
                }
                let d = self.param("ot") * k;
                line(
                    &mut out,
                    p(if end > span / 2. {
                        span + gap + d
                    } else {
                        -gap - d
                    }),
                    p(end),
                );
                self.shelf(&mut out, p(end), angle(u), self.left(), false)
            }
            Node => {
                let c = self.node_center();
                let rx = self.n("rh");
                let ry = self.n("rv");
                let r = rx.min(ry);
                let l = (rx - ry).abs();
                let axis = if rx >= ry { [1., 0., 0.] } else { [0., 1., 0.] };
                let v = normal(axis);
                for sign in [-1., 1.] {
                    let d = offset(c, axis, l * sign);
                    let e = offset(c, axis, -l * sign);
                    line(&mut out, offset(d, v, r * sign), offset(e, v, r * sign));
                    let start = (angle(axis).to_degrees() + if sign > 0. { -90. } else { 90. })
                        .rem_euclid(360.);
                    out.push(json!({"kind":"arc","center":d,"radius":r,"start_deg":start,"end_deg":start+180.}))
                }
                self.shelf(&mut out, end, 0., self.left(), false)
            }
            _ => {
                self.arrow(&mut out, a, u);
                if self.kind == Chain {
                    for distance in self.distances().unwrap_or_default() {
                        self.arrow(&mut out, offset(a, u, distance), u)
                    }
                }
                for r in self.vectors().unwrap_or_default() {
                    let tip = offset(if self.kind == Comb { a } else { end }, r, 1.);
                    let to = if self.kind == Comb && u[1].abs() > 1e-8 {
                        offset(tip, u, (b[1] - tip[1]) / u[1])
                    } else {
                        end
                    };
                    line(&mut out, tip, to);
                    self.arrow(&mut out, tip, dir(tip, to));
                }
                self.shelf(&mut out, end, self.n("tr").to_radians(), self.left(), false)
            }
        }
        out
    }
    pub(crate) fn graphics(&self, rev: Option<u64>) -> Value {
        let mode = if matches!(self.kind, Linear | Cut) {
            "replace"
        } else {
            "append"
        };
        let mut item =
            json!({"owner":format!("{:X}",self.handle.value()),"mode":mode,"parts":self.layout()});
        if let Some(rev) = rev {
            item["expected_rev"] = json!(rev)
        }
        item
    }
    pub(super) fn budget(&self) -> Result<(), String> {
        fn invalid(value: &Value) -> bool {
            match value {
                Value::Null => true,
                Value::Object(o) => o.values().any(invalid),
                Value::Array(a) => a.iter().any(invalid),
                _ => false,
            }
        }
        let g = self.graphics(Some(u64::MAX));
        if g["parts"]
            .as_array()
            .is_none_or(|a| a.is_empty() || a.len() > ocs_plugin_api::ops::MAX_GRAPHICS_PARTS)
            || g.to_string().len() + 80 > ocs_plugin_api::ops::MAX_OP_JSON_BYTES
            || invalid(&g)
        {
            return Err("Выноска выходит за пределы API 107 (256 элементов или 64 КиБ).".into());
        }
        Ok(())
    }
    pub(crate) fn written(&self, h: &str) -> Option<(u64, Value)> {
        let mut g = self.graphics(None);
        g["owner"] = json!(h);
        Some((u64::from_str_radix(h, 16).ok()?, g))
    }
    pub(super) fn wires(&self) -> Vec<PreviewWire> {
        let mut w = vec![];
        if !matches!(self.kind, Linear | Cut) {
            for pts in self.pts.windows(2) {
                w.push(PreviewWire::line(pts[0], pts[1], None))
            }
        }
        for part in self.layout() {
            let pt =
                |key: &str| serde_json::from_value::<Pt>(part[key].clone()).unwrap_or_default();
            let val = |key: &str| part[key].as_f64().unwrap_or_default();
            match part["kind"].as_str() {
                Some("line") => w.push(PreviewWire::line(pt("a"), pt("b"), None)),
                Some("fill") => {
                    if let Ok(mut pts) = serde_json::from_value::<Vec<Pt>>(part["points"].clone()) {
                        pts.push(pts[0]);
                        w.push(PreviewWire::new(pts))
                    }
                }
                Some("arc") => {
                    let a = val("start_deg").to_radians();
                    w.push(PreviewWire::new(
                        (0..=24)
                            .map(|i| {
                                offset(pt("center"), radial(a + i as f64 * PI / 24.), val("radius"))
                            })
                            .collect(),
                    ))
                }
                Some("text") => {
                    let p = pt("at");
                    let t = val("rotation_deg").to_radians();
                    for mut wire in self.font.preview_text(
                        part["value"].as_str().unwrap_or(""),
                        p,
                        val("height"),
                    ) {
                        if let PreviewWire::Polyline { points, .. } = &mut wire {
                            for q in points {
                                *q = offset(p, crate::axis::layout::rotate(delta(p, *q), t), 1.)
                            }
                        }
                        w.push(wire)
                    }
                }
                _ => (),
            }
        }
        w
    }
}

impl Leader {
    fn grips(&self) -> Vec<(u64, Pt, G)> {
        let a = self.pts[0];
        let b = self.pts[1];
        let end = *self.pts.last().unwrap();
        let u = dir(a, b);
        let mut v = vec![(100, a, G::Square), (101, b, G::Square)];
        match self.kind {
            Linear => v.push((102, offset(a, delta(a, b), self.n("so") / 100.), G::Circle)),
            Node => {
                let c = self.node_center();
                v[0].1 = c;
                v.push((
                    102,
                    offset(c, [self.n("rh"), self.n("rv"), 0.], 1.),
                    G::Triangle,
                ))
            }
            Cut => {
                v[1].1 = offset(a, u, self.n("hf"));
                v.push((
                    102,
                    offset(v[1].1, u, self.n("ll") * self.factor()),
                    G::Circle,
                ))
            }
            _ => {
                if matches!(self.kind, Position | Multi) {
                    v[1].1 = end;
                    for (i, p) in self.pts[1..self.pts.len() - 1].iter().enumerate() {
                        v.push((400 + i as u64, *p, G::Square));
                    }
                }
                if self.kind == Position {
                    v.push((
                        103,
                        offset(
                            end,
                            radial(self.n("tr").to_radians()),
                            if self.left() { -10. } else { 10. } * self.factor(),
                        ),
                        G::Circle,
                    ))
                }
                for (i, p) in self.vectors().unwrap_or_default().into_iter().enumerate() {
                    v.push((
                        200 + i as u64,
                        offset(if self.kind == Comb { a } else { end }, p, 1.),
                        G::Square,
                    ))
                }
                for (i, d) in self.distances().unwrap_or_default().into_iter().enumerate() {
                    v.push((200 + i as u64, offset(a, u, d), G::Square))
                }
                if matches!(self.kind, Position | Chain | Comb) {
                    v.push((
                        104,
                        offset(b, [0., 1., 0.], -4. * self.factor()),
                        G::Triangle,
                    ))
                }
            }
        }
        v
    }
    pub(crate) fn grip_points(&self) -> Vec<PluginGripBased> {
        self.grips()
            .into_iter()
            .map(|(grip_id, point, shape)| PluginGripBased {
                grip: PluginGrip {
                    grip_id,
                    point,
                    shape,
                    anchor: Some(self.handle),
                    axis: None,
                    xy_plane: true,
                },
                drafting_base: Some(if grip_id == 100 {
                    self.pts[1]
                } else {
                    self.pts[0]
                }),
            })
            .collect()
    }
    pub(crate) fn accepts(&self, e: &CustomGripEvent) -> bool {
        e.anchor == Some(self.handle) && self.grips().iter().any(|g| g.0 == e.grip_id)
    }
    pub(super) fn shift(&mut self, id: u64, p: Pt) -> Result<(), String> {
        if !valid(p) {
            return Err(BAD.into());
        }
        let a = self.pts[0];
        let b = self.pts[1];
        let u = dir(a, b);
        let end = *self.pts.last().unwrap();
        match (self.kind, id) {
            (Linear, 102) => self.set("so", 100. * dot(delta(a, p), u) / norm(delta(a, b)))?,
            (Node, 100) => self.node_at(p, b)?,
            (Node, 101) => self.node_at(self.node_center(), p)?,
            (Node, 102) => {
                let c = self.node_center();
                self.set("rh", (p[0] - c[0]).abs())?;
                self.set("rv", (p[1] - c[1]).abs())?;
                self.node_at(c, b)?
            }
            (Cut, 100 | 101) => {
                let (first, second) = if id == 100 {
                    (p, offset(a, u, self.n("hf")))
                } else {
                    (a, p)
                };
                self.set("hf", norm(delta(first, second)))?;
                self.pts = vec![first, offset(first, dir(first, second), 1.)]
            }
            (Cut, 102) => self.set("ll", (dot(delta(a, p), u) - self.n("hf")) / self.factor())?,
            (Position, 103) => self.set("tr", readable(angle(delta(end, p))).to_degrees())?,
            (Position | Multi, 400..) => {
                let i = (id - 400) as usize + 1;
                if i >= self.pts.len() - 1 {
                    return Err(BAD.into());
                }
                self.pts[i] = p;
            }
            (Multi, 101) => *self.pts.last_mut().unwrap() = p,
            (Chain, 104 | 200..) => {
                let mut aps = self.distances()?;
                let dist = dot(delta(a, p), u);
                if id == 104 {
                    aps.push(dist)
                } else {
                    *aps.get_mut((id - 200) as usize).ok_or(BAD)? = dist
                }
                self.many("ap", aps.iter().map(|v| v.to_string()).collect())?
            }
            (Comb | Position, 104 | 200..) => {
                let mut pts = self.vectors()?;
                let r = delta(if self.kind == Comb { a } else { end }, p);
                if id == 104 {
                    pts.push(r)
                } else {
                    *pts.get_mut((id - 200) as usize).ok_or(BAD)? = r
                }
                self.save_vectors(pts)?
            }
            (Comb, 100) => {
                let pts = self
                    .vectors()?
                    .into_iter()
                    .map(|r| delta(p, offset(a, r, 1.)))
                    .collect();
                self.pts[0] = p;
                self.save_vectors(pts)?
            }
            (Comb, 101) => self.comb_at(a, p)?,
            (Position, 101) => {
                let pts = self
                    .vectors()?
                    .into_iter()
                    .map(|r| delta(p, offset(end, r, 1.)))
                    .collect();
                *self.pts.last_mut().unwrap() = p;
                self.save_vectors(pts)?
            }
            (_, 100 | 101) => self.pts[(id - 100) as usize] = p,
            _ => return Err(BAD.into()),
        }
        self.check()
    }
    pub(super) fn save_vectors(&mut self, v: Vec<Pt>) -> Result<(), String> {
        self.many(
            "av",
            v.iter().map(|p| format!("{};{}", p[0], p[1])).collect(),
        )?;
        if self.kind == Comb {
            self.comb_at(self.pts[0], self.pts[1])?
        }
        Ok(())
    }
    pub(crate) fn preview(&self, e: &CustomGripEvent) -> Vec<PreviewWire> {
        let mut m = self.clone();
        m.shift(e.grip_id, e.point)
            .map(|_| m.wires())
            .unwrap_or_default()
    }
    pub(crate) fn commit(&self, host: &mut dyn HostApi, e: &CustomGripEvent) -> Result<(), String> {
        let mut m = self.clone();
        m.shift(e.grip_id, e.point)?;
        update(host, &[(self.clone(), m)])
    }
}
