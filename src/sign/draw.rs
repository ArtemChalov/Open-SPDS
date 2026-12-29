use super::*;
use ocs_plugin_api::host::{
    CustomGripEvent, PluginGrip, PluginGripBased, PluginGripShape as G, PreviewWire,
};
use serde_json::{json, Value};
mod views;
type Parts = Vec<Value>;
pub(super) fn line(v: &mut Parts, a: P, b: P) {
    if (b - a).len() > EPS {
        v.push(json!({"kind":"line","a":a.pt(0.),"b":b.pt(0.)}))
    }
}
fn lines(v: &mut Parts, pts: &[P]) {
    for pair in pts.windows(2) {
        line(v, pair[0], pair[1])
    }
}
pub(super) fn arc(v: &mut Parts, c: P, r: f64, start: f64, span: f64) {
    if span.abs() < EPS || r < EPS {
        return;
    }
    let a = if span < 0. { start + span } else { start };
    let count = (span.abs() / PI).ceil() as usize;
    let step = span.abs() / count as f64;
    for i in 0..count {
        let t = a + step * i as f64;
        v.push(json!({"kind":"arc","center":c.pt(0.),"radius":r,"start_deg":t.to_degrees(),"end_deg":(t+step).to_degrees()}))
    }
}
pub(super) fn fill(v: &mut Parts, p: &[P]) {
    v.push(json!({"kind":"fill","points":p.iter().map(|p|p.pt(0.)).collect::<Vec<_>>()}))
}
pub(super) fn disk(v: &mut Parts, c: P, r: f64, start: f64, span: f64) {
    // Для четвертей отверстия достаточно места даже при четырёх заливках.
    // У конечных маркеров остальные примитивы занимает исходная полилиния.
    let density = if span <= PI / 2. { 32. } else { 8. };
    let n = (span * density).ceil() as usize;
    // Перекрытие соседних секторов предотвращает просветы при растеризации.
    let rim = |i: f64| c + P::at(start + span * i.clamp(0., n as f64) / n as f64) * r;
    for i in 0..n {
        let j = i as f64;
        fill(v, &[c, rim(j - 0.18), rim(j + 0.5), rim(j + 1.18)])
    }
}
fn arrow(v: &mut Parts, a: P, u: P, len: f64) {
    let b = a + u * len;
    let d = u.n() * (len / 6.);
    fill(v, &[a, b + d, b - d])
}
// u направлен от конца полилинии внутрь. Параметр a задаёт размер
// знака, b — длину хвоста крюка или отступ поперечины от торца.
pub(super) fn end(v: &mut Parts, a: P, u: P, i: usize, size: f64, offset: f64, scale: f64) {
    let n = u.n();
    let r = size * 0.5;
    let d = n * r;
    let side = if i % 2 == 1 { -1. } else { 1. };
    match i {
        0 => (),
        1 | 2 => {
            arc(v, a + d * side, r, u.ang() - side * PI / 2., -side * PI);
            let q = a + n * (size * side);
            line(v, q, q + u * offset)
        }
        3 | 4 => line(v, a, a + n * (size * side)),
        5 | 6 => line(v, a, a + (u + n * side).unit() * size),
        7 | 8 | 15 | 16 => {
            let c = if i < 15 { a } else { a - u * r };
            if i % 2 == 1 {
                arc(v, c, r, 0., TAU)
            } else {
                disk(v, c, r, 0., TAU)
            }
        }
        9 => {
            for dir in [(u + n).unit(), (u - n).unit()] {
                line(v, a - dir * r, a + dir * r)
            }
        }
        10 | 11 => {
            let c = if i == 11 { a + u * offset } else { a };
            line(v, c - d, c + d)
        }
        12 | 13 | 19..=22 => {
            let (tip, base) = match i {
                12 => (a + u * (offset + size), a + u * offset),
                21 | 22 => (a - u * size, a),
                _ => (a, a - u * size),
            };
            if matches!(i, 20 | 22) {
                fill(v, &[tip, base + d, base - d])
            } else {
                lines(v, &[tip, base + d, base - d, tip])
            }
        }
        14 => {
            // Две дуги по 120°, с противоположными направлениями обхода.
            for sign in [-1., 1.] {
                let b = a + (u + n * 3f64.sqrt()) * (sign * r * 0.5);
                if let Some((c, r, t, span)) = geometry::curvature(a, b, -1. / 3f64.sqrt()) {
                    arc(v, c, r, t, span)
                }
            }
        }
        17 | 18 => {
            let b = a - u * size;
            let p = [a - d, a + d, b + d, b - d];
            if i == 18 {
                fill(v, &p)
            } else {
                lines(v, &p);
                line(v, p[3], p[0])
            }
        }
        23 | 24 => {
            let theta = if i == 23 { PI / 4. } else { PI / 18. };
            let t = u * (size * theta.cos());
            let w = n * (size * theta.sin());
            lines(v, &[a + t + w, a, a + t - w])
        }
        25..=28 => {
            let b = a + u * size;
            let tail = if i == 28 { b } else { a + u * (2.69 * scale) };
            let w = n * (0.53 * scale);
            if i != 26 {
                fill(v, &[a, b - w, tail])
            }
            if i != 25 {
                fill(v, &[a, b + w, tail])
            }
        }
        _ => (),
    }
}
impl Sign {
    pub(super) fn text(&self, v: &mut Parts, p: P, s: &str, h: f64, t: f64) {
        if s.is_empty() {
            return;
        }
        let t = (t + PI / 2.).rem_euclid(PI) - PI / 2.;
        // Начало строки задаётся явно. Повторное центрирование в редакторе
        // смещало подпись при разных метриках знака угловых минут.
        let u = P::at(t);
        let at = p - u * (self.font.measure(s, h).advance * 0.5) - u.n() * (h * 0.5);
        v.push(json!({"kind":"text","at":at.pt(0.),"value":s,"height":h,"rotation_deg":t.to_degrees(),"style":self.font.name,"anchor":"baseline_left","width_factor":self.font.factor}))
    }
    fn bubble(&self, v: &mut Parts, p: P, r: f64, h: f64, h2: f64, a: &str, b: &str) {
        arc(v, p, r, 0., TAU);
        if b.is_empty() {
            self.text(v, p, a, h, 0.)
        } else {
            line(v, p - X * r, p + X * r);
            let pad = if self.kind == Room {
                self.st("vo") * self.factor()
            } else {
                h * 0.2
            };
            let t = Y * (pad + h2 / 2.);
            let top = if self.kind == Node { h } else { h2 };
            self.text(v, p + Y * (pad + top / 2.), a, top, 0.);
            self.text(v, p - t, b, h2, 0.)
        }
    }
    pub(super) fn area_label(&self) -> String {
        let n = (self.n("pc") as usize).min(8);
        let area = self.path.area() / self.n("ms");
        format!("{area:.n$} м²").replace('.', field(&self.style, "ds").unwrap_or(","))
    }
    fn room(&self, v: &mut Parts, p: P, h: f64, s: f64) {
        let r = self.st("mr") * s;
        let gap = self.st("vo") * s;
        let small = self.n("ph2") * s;
        let label = if self.val("tv").is_empty() {
            self.area_label()
        } else {
            let ds = field(&self.style, "ds").unwrap_or(",");
            format!("{} м²", self.val("tv").replace(['.', ','], ds))
        };
        let kind = self.n("rm") as usize;
        let name = match kind {
            2 => self.val("on"),
            3 | 4 => self.val("nn"),
            _ => "",
        };
        let pad = self.st("ho") * s;
        let width = |text: &str| self.font.measure(text, h).advance;
        let w = if kind == 4 {
            width(name)
        } else {
            width(&label).max(width(name))
        } + 2. * pad;
        let at = p + X * (w * 0.5);
        // Нижний зазор при GOST Common без запятой равен одной
        // единице шрифта на 1320 единиц высоты прописной буквы.
        let descender = if label.contains(',') {
            h * 0.2
        } else if self.font.name.starts_with("GOST-2.304") {
            h / 1320.
        } else {
            0.
        };
        let row = h + 2. * gap + descender;
        let shelf = if matches!(kind, 2 | 3) {
            p + Y * row
        } else {
            p
        };
        line(v, shelf, shelf + X * w);
        let left = |text: &str| p + X * (pad + width(text) * 0.5);
        self.text(v, left(&label) + Y * (h / 2. + gap), &label, h, 0.);
        match kind {
            2 | 3 => self.text(v, left(name) + Y * (row + h / 2. + gap), name, h, 0.),
            4 => {
                let cat = fields::CATEGORIES[self.n("et") as usize - 1];
                let mid = at + Y * (row + gap + h * 0.5);
                let x = X * (width(cat) * 0.5 + pad);
                let y = Y * (h * 0.5 + gap);
                let low = mid - y - Y * if cat == "Д" { h * 0.15 } else { 0. };
                self.text(v, mid, cat, h, 0.);
                lines(v, &[low - x, mid + y - x, mid + y + x, low + x, low - x]);
                self.text(v, left(name) + Y * (row * 2. + h / 2. + gap), name, h, 0.)
            }
            _ => self.bubble(
                v,
                at + Y * (r + row),
                r,
                h,
                small,
                self.val("on"),
                if kind == 5 { self.val("ft") } else { "" },
            ),
        }
    }
    fn slope(&self, v: &mut Parts, a: P, b: P, p: P, s: f64, h: f64) {
        let d = b - a;
        let u = d.unit();
        let q = p.project(a, b);
        let dist = (p - q).len();
        let n = (self.n("pr") as usize).min(8);
        let ratio = (d.1 / d.0).abs();
        let dash = self.n("vt") == 0. && (u.0.abs() < EPS || u.1.abs() < EPS);
        let label = match self.n("vt") as usize {
            _ if dash => "-".into(),
            4 => {
                let minutes = (ratio.atan().to_degrees() * 60. + 1e-8).floor() as u32;
                format!("{}°{:02}'", minutes / 60, minutes % 60)
            }
            _ if !ratio.is_finite() => "90°".into(),
            0 => format!("1:{:.n$}", 1. / ratio),
            1 => format!("{ratio:.n$}"),
            2 => format!("{:.0}%", 100. * ratio),
            _ => format!("{:.0}‰", 1000. * ratio),
        };
        let w = self.font.measure(&label, h).advance;
        let gap = self.st("ov") * s;
        let pad = self.st("oh") * s;
        let plan = self.val("op") == "1";
        let on = dist < 2.1 * s || plan;
        let dir = if !on {
            X
        } else if u.0 < 0. {
            u * (-1.)
        } else {
            u
        };
        let base = dir.n() * (gap + h / 2.);
        let forward = d.0 * d.1 >= 0.;
        let cone = self.val("cv") == "1";
        let symbol = match (forward, cone) {
            (true, false) => "\u{e949}",
            (false, false) => "\u{e94a}",
            (true, true) => "\u{e94b}",
            (false, true) => "\u{e94c}",
        };
        let glyph = !dash
            && !plan
            && self.font.name.starts_with("GOST-2.304")
            && self.font.has_glyph(symbol.chars().next().unwrap());
        let sw = if dash || plan {
            0.
        } else if glyph {
            self.font.measure(symbol, h).advance
        } else if cone {
            h * 1.4
        } else {
            h * 1.7
        };
        if plan {
            let l = self.n("as") * s + s;
            let tip = q + dir * (l + w);
            line(v, q - dir * l, tip);
            arrow(v, tip, dir * (-1.), self.n("as") * s);
            self.text(v, q + dir * (w / 2.) + base, &label, h, dir.ang());
            return;
        }
        let start = if on {
            q
        } else {
            line(v, q, p);
            arrow(v, q, (p - q).unit(), self.n("as") * s);
            let side = if p.0 < q.0 { -1. } else { 1. };
            let end = p + X * (side * (w + pad + sw));
            line(v, p, end);
            if side < 0. {
                end - X * pad
            } else {
                p + X * pad
            }
        };
        // Одна строка, включая знак уклона, сохраняет форму знака, левый
        // отступ и ширину пробела из установленного шрифта. Без глифа
        // оставляем геометрическое начертание для других шрифтов.
        if glyph {
            self.text(
                v,
                start + dir * ((sw + w) / 2.) + base,
                &format!("{symbol}{label}"),
                h,
                dir.ang(),
            );
            return;
        }
        let rise = dir.n() * h;
        if !dash {
            let t = start + dir.n() * gap + dir * (0.08 * h);
            let long = dir * (sw - 0.16 * h).max(h * 0.5);
            let (tip, base) = if forward {
                (t, t + long)
            } else {
                (t + long, t)
            };
            if cone {
                lines(v, &[tip + rise * 0.5, base, base + rise, tip + rise * 0.5])
            } else {
                lines(v, &[tip, base + rise]);
                line(v, tip, base)
            }
        }
        self.text(v, start + dir * (sw + w / 2.) + base, &label, h, dir.ang())
    }
    fn fragment(&self, v: &mut Parts, a: P, b: P, p: P, s: f64, h: f64) {
        let u = (b - a).unit();
        let c = (a + b) * 0.5;
        let d = u.n() * if (p - c).dot(u.n()) < 0. { -1. } else { 1. };
        let r = (self.n("rd") * s).min((b - a).len() / 4.);
        let tip = c + d * (2. * r);
        for sign in [-1., 1.] {
            let t = u * sign;
            let q = if sign < 0. { a } else { b };
            let start = q - t * r;
            let corner = tip + t * r;
            arc(v, start, r, t.ang(), d.dot(t.n()) * PI / 2.);
            line(v, start + d * r, corner - d * r);
            arc(v, corner, r, (t * (-1.)).ang(), d.dot(t.n()) * PI / 2.);
        }
        let text = self.val("fv");
        let w = self.font.measure(text, h).advance + 2. * self.st("oh") * s;
        if (p - c).dot(d).abs() <= 2. * r + self.n("ml") * s
            && (p - c).dot(u).abs() <= self.n("ml") * s
        {
            self.text(
                v,
                tip + d * (h / 2.) - u * (self.st("ov") * s),
                text,
                h,
                u.ang(),
            )
        } else {
            let left = p - X * (self.st("oh") * s) - Y * (self.st("ov") * s);
            let right = left + X * w;
            line(
                v,
                tip,
                if tip.0 > (left.0 + right.0) * 0.5 {
                    right
                } else {
                    left
                },
            );
            line(v, left, right);
            self.text(
                v,
                p + X * (w / 2. - self.st("oh") * s) + Y * (h / 2.),
                text,
                h,
                0.,
            )
        }
    }
    pub(super) fn layout(&self) -> Parts {
        let mut v = vec![];
        let a = self.path.pts[0];
        let b = self.path.pts[1];
        let s = self.factor();
        let h = self.n(self.kind.height()) * s;
        let p = self.marker().unwrap_or(a);
        match self.kind {
            Weld => self.draw_weld(&mut v),
            Leg => fill(&mut v, &self.path.pts[..3]),
            Assembly => self.draw_assembly(&mut v),
            Joint => self.draw_joint(&mut v),
            Boundary => self.draw_boundary(&mut v),
            Break => {
                for edge in self.profile().ink {
                    match edge {
                        breaks::Edge::Line(a, b) => line(&mut v, a, b),
                        breaks::Edge::Arc(c, r, t, w) => arc(&mut v, c, r, t, w),
                    }
                }
            }
            View | Cut | Caption => self.draw_view(&mut v, false),
            Node => self.bubble(
                &mut v,
                a,
                self.n("dm") * s / 2.,
                h,
                self.n("tph2") * s,
                self.val("nn"),
                self.val("sn"),
            ),
            Room => self.room(&mut v, p, h, s),
            Marker => {
                let r = self.n("sz") * s / 2.;
                match self.val("sh") {
                    "1" => arc(&mut v, a, r, 0., TAU),
                    "2" => lines(
                        &mut v,
                        &[
                            a - X * r - Y * r,
                            a - X * r + Y * r,
                            a + X * r + Y * r,
                            a + X * r - Y * r,
                            a - X * r - Y * r,
                        ],
                    ),
                    _ => {
                        let d = Y * (r * 3f64.sqrt());
                        lines(&mut v, &[a - d, a - X * r, a + d, a + X * r, a - d])
                    }
                }
                self.text(&mut v, a, self.val("tv"), h, 0.)
            }
            Hole => {
                let r = self.n("dm") * s * 0.5;
                arc(&mut v, a, r, 0., TAU);
                let t = self.n("rt");
                for (i, key) in ["q1", "q2", "q3", "q4"].iter().enumerate() {
                    let angle = t + (1. - i as f64) * PI / 2.;
                    let u = P::at(angle);
                    let thread = if self.val("th") == "1" {
                        self.n("to")
                    } else {
                        0.
                    };
                    line(&mut v, a, a + u * (r + (self.st("oa") + thread) * s));
                    if self.val(key) == "1" {
                        disk(&mut v, a, r, angle, PI / 2.)
                    }
                }
                if self.val("th") == "1" {
                    arc(
                        &mut v,
                        a,
                        r + self.n("to") * s,
                        t + self.st("tr").to_radians(),
                        1.5 * PI,
                    )
                }
            }
            Slope => self.slope(&mut v, a, b, p, s, h),
            Fragment => self.fragment(&mut v, a, b, p, s, h),
            Change => {
                let gap = self.st("vo") * s;
                let w = self.font.measure(self.val("tv"), h).advance + h * 3f64.sqrt() * 0.5;
                let ht = w * 3f64.sqrt() * 0.5;
                let rise = Y * ht + X * (ht / 3f64.sqrt());
                let note = self.val("nt");
                let small = self.n("ph2") * s;
                let side = if b.0 < a.0 { -1. } else { 1. };
                let offset = if note.is_empty() {
                    0.
                } else {
                    self.font.measure(note, small).advance + 2. * self.st("ho") * s
                };
                let joint = b + X * (offset * side);
                line(&mut v, b, joint);
                self.text(
                    &mut v,
                    (b + joint) * 0.5 + Y * (gap + small * 0.5),
                    note,
                    small,
                    0.,
                );
                let left = if side > 0. { joint } else { joint - X * w };
                lines(
                    &mut v,
                    &[left, left + X * w, left + X * w + rise, left + rise, left],
                );
                self.text(
                    &mut v,
                    left + X * (w / 2.) + rise * 0.5,
                    self.val("tv"),
                    h,
                    0.,
                );
            }
            Range => {
                let r = self.st("pr") * s;
                arc(&mut v, b, r, 0., TAU);
                for q in [a, self.path.pts[2]] {
                    let u = (b - q).unit();
                    let d = u.n() * (self.st("el") * s / 2.);
                    line(&mut v, q - d, q + d);
                    line(&mut v, q, b - u * r);
                    arrow(&mut v, q, u, self.st("as") * s)
                }
            }
            End => {
                let n = self.path.pts.len();
                for (a, b, g) in self.path.edges() {
                    if let Some((c, r, t, span)) = geometry::curvature(a, b, g) {
                        arc(&mut v, c, r, t, span)
                    } else {
                        line(&mut v, a, b)
                    }
                }
                for (i, j, g, key, l, h) in [
                    (0, 1, self.path.bulge(0), "st", "a1", "b1"),
                    (n - 1, n - 2, -self.path.bulge(n - 2), "et", "a2", "b2"),
                ] {
                    let p = self.path.pts[i];
                    let u = P::at((self.path.pts[j] - p).ang() - 2. * g.atan());
                    end(
                        &mut v,
                        p,
                        u,
                        self.n(key) as usize,
                        self.n(l) * s,
                        self.n(h) * s,
                        s,
                    );
                }
            }
        }
        v
    }
    fn append(&self) -> bool {
        matches!(self.kind, Change | Slope) || self.kind == Room && self.val("sb") == "True"
    }
    pub(crate) fn graphics(&self, rev: Option<u64>) -> Value {
        let mut parts = self.layout();
        self.add_masks(&mut parts);
        let mut g = json!({"owner":format!("{:X}",self.handle.value()),"mode":if self.append(){"append"}else{"replace"},"parts":parts});
        if let Some(rev) = rev {
            g["expected_rev"] = json!(rev)
        }
        g
    }
    pub(crate) fn written(&self, h: &str, scales: &[f64]) -> Option<(u64, Value)> {
        let mut g = self.for_views(None, scales)?;
        g["owner"] = json!(h);
        Some((u64::from_str_radix(h, 16).ok()?, g))
    }
    pub(crate) fn display_graphics(&self, rev: Option<u64>) -> Option<Value> {
        let g = self.graphics(rev);
        (!matches!(self.kind, Boundary | Weld) || Self::fits(&g)).then_some(g)
    }
    pub(super) fn budget(&self) -> Result<(), String> {
        let g = self.graphics(Some(u64::MAX));
        if self.kind == Boundary
            && g["parts"].as_array().is_some_and(|a| a.is_empty())
            && self
                .path
                .edges()
                .any(|(a, b, g)| geometry::curvature(a, b, g).is_some())
        {
            return Err("Проверьте радиус дуги, ширину полосы и шаг рисунка.".into());
        }
        Self::fits(&g)
            .then_some(())
            .ok_or_else(|| "Превышен объём графики API.".into())
    }
    pub(super) fn fits(g: &Value) -> bool {
        g["parts"]
            .as_array()
            .is_some_and(|a| !a.is_empty() && a.len() <= ocs_plugin_api::ops::MAX_GRAPHICS_PARTS)
            && g.to_string().len() + 80 <= ocs_plugin_api::ops::MAX_OP_JSON_BYTES
    }
    pub(super) fn wires(&self) -> Vec<PreviewWire> {
        let mut out = vec![];
        if self.append() {
            for (a, b, g) in self.path.edges() {
                if let Some((c, r, t, span)) = geometry::curvature(a, b, g) {
                    let count = (span.abs() * 12.).ceil().max(2.) as usize;
                    out.push(PreviewWire::new(
                        (0..=count)
                            .map(|i| (c + P::at(t + span * i as f64 / count as f64) * r).pt(0.))
                            .collect(),
                    ))
                } else {
                    out.push(PreviewWire::line(a.pt(0.), b.pt(0.), None))
                }
            }
        }
        if self.kind == Break {
            for edge in self.profile().guide {
                if let breaks::Edge::Line(a, b) = edge {
                    out.push(PreviewWire::line(a.pt(0.), b.pt(0.), None))
                }
            }
        }
        for part in self.layout() {
            let pt =
                |k: &str| serde_json::from_value::<[f64; 3]>(part[k].clone()).unwrap_or_default();
            let val = |k: &str| part[k].as_f64().unwrap_or_default();
            match part["kind"].as_str() {
                Some("line") => out.push(PreviewWire::line(pt("a"), pt("b"), None)),
                Some("arc") => {
                    let [x, y, _] = pt("center");
                    let a = val("start_deg");
                    let span = val("end_deg") - a;
                    out.push(PreviewWire::new(
                        (0..=24)
                            .map(|i| {
                                (P(x, y)
                                    + P::at((a + span * i as f64 / 24.).to_radians())
                                        * val("radius"))
                                .pt(0.)
                            })
                            .collect(),
                    ))
                }
                Some("fill") => {
                    if let Ok(mut pts) =
                        serde_json::from_value::<Vec<[f64; 3]>>(part["points"].clone())
                    {
                        pts.push(pts[0]);
                        out.push(PreviewWire::new(pts))
                    }
                }
                Some("text") => {
                    let [x, y, _] = pt("at");
                    let a = val("rotation_deg").to_radians();
                    let u = P::at(a);
                    let text = part["value"].as_str().unwrap_or_default();
                    let h = val("height");
                    let c = (P(x, y)
                        + u * (self.font.measure(text, h).advance / 2.)
                        + u.n() * (h / 2.))
                        .pt(0.);
                    for mut w in self.font.preview_text(text, c, h) {
                        if let PreviewWire::Polyline { points, .. } = &mut w {
                            for q in points {
                                let d = P(q[0] - c[0], q[1] - c[1]);
                                *q = (P(c[0], c[1]) + P::at(a) * d.0 + P::at(a).n() * d.1).pt(0.)
                            }
                        }
                        out.push(w)
                    }
                }
                _ => (),
            }
        }
        out
    }
    fn grips(&self) -> Vec<(u64, P, G)> {
        let mut v: Vec<_> = self
            .path
            .pts
            .iter()
            .enumerate()
            .map(|(i, p)| (100 + i as u64, *p, G::Square))
            .collect();
        if matches!(self.kind, Assembly | Leg) {
            v.truncate(if self.kind == Leg { 3 } else { 1 });
        }
        if self.kind == Break {
            return self.break_grips();
        }
        if self.kind.views() {
            return self.view_grips(v);
        }
        if matches!(self.kind, Node | Marker | Hole) {
            let a = self.path.pts[0];
            let u = (self.path.pts[1] - a).unit();
            let size = self.n(if self.kind == Marker { "sz" } else { "dm" });
            v[1].1 = a + u * (0.5 * size * self.factor());
        }
        if matches!(self.kind, Room | Slope | Fragment) {
            v.push((99, self.marker().unwrap_or_default(), G::Circle))
        }
        if self.kind == Hole {
            let a = self.path.pts[0];
            let offset = (X + Y) * (self.n("dm") * self.factor() * 0.5);
            v.push((97, a + offset, G::Triangle));
            v.push((98, a - offset, G::Circle))
        }
        v
    }
    pub(crate) fn grip_points(&self) -> Vec<PluginGripBased> {
        self.grips()
            .into_iter()
            .map(|(grip_id, p, shape)| PluginGripBased {
                grip: PluginGrip {
                    grip_id,
                    point: p.pt(0.),
                    shape,
                    anchor: Some(self.handle),
                    axis: None,
                    xy_plane: true,
                },
                drafting_base: Some(
                    if matches!(self.kind, Break | Boundary | Weld | Leg | Assembly)
                        || self.kind.views() && !(self.kind == View && grip_id == 101)
                    {
                        p.pt(0.)
                    } else {
                        self.path.pts[usize::from(grip_id == 100)].pt(0.)
                    },
                ),
            })
            .collect()
    }
    pub(crate) fn accepts(&self, e: &CustomGripEvent) -> bool {
        e.anchor == Some(self.handle) && self.grips().iter().any(|g| g.0 == e.grip_id)
    }
    fn shifted(&self, e: &CustomGripEvent) -> Result<Self, String> {
        let mut m = self.clone();
        let p = P(e.point[0], e.point[1]);
        let a = self.path.pts[0];
        let b = self.path.pts[1];
        match (self.kind, e.grip_id) {
            (Leg | Assembly, 100) => {
                if m.has_world_points() {
                    m.transform_record(|q| q + (p - a))?;
                }
                for q in &mut m.path.pts {
                    *q = *q + (p - a);
                }
            }
            (Leg, 101 | 102) => {
                m.set("cl", (p - a).len() / m.factor())?;
                m.resize();
            }
            (Break, id) => m.drag_break(id, p)?,
            (Cut | View, 98 | 99) => m.move_label(e.grip_id, p)?,
            (Cut, id) if id >= 1000 => {
                let i = (id - 1000) as usize;
                if (p - m.path.pts[i]).len() < EPS || (p - m.path.pts[i + 1]).len() < EPS {
                    return Err(BAD.into());
                }
                m.path.pts.insert(i + 1, p);
                m.path = Path::new(m.path.pts, false)
            }
            (Cut, id) if id >= 100 => {
                let i = (id - 100) as usize;
                let last = m.path.pts.len() - 1;
                if i > 0
                    && i < last
                    && ((p - m.path.pts[i - 1]).len() < EPS || (p - m.path.pts[i + 1]).len() < EPS)
                {
                    m.path.pts.remove(i);
                    m.path = Path::new(m.path.pts, false);
                } else {
                    m.path.pts[i] = p;
                }
            }
            (View, 101) => {
                if (p - a).len() < EPS {
                    return Err(BAD.into());
                }
                m.path.pts[1] = a + (p - a).unit();
            }
            (Hole, 97) => {
                if (p - a).len() < EPS {
                    return Err(BAD.into());
                }
                let q = (((p - a).ang() - self.n("rt")).rem_euclid(TAU) / (PI * 0.5)) as usize;
                let key = ["q2", "q1", "q4", "q3"][q % 4];
                m.set(key, usize::from(self.val(key) != "1"))?;
            }
            (Hole, 98) => {
                if (p - a).len() < EPS {
                    return Err(BAD.into());
                }
                // Ручка остаётся в углу габарита. К повернутому радиусу
                // добавляется смещение от этой ручки, в rt записан угол между векторами.
                let r = self.n("dm") * self.factor() * 0.5;
                let t = self.n("rt");
                let old = P::at(t - 3. * PI / 4.) * (r * 2f64.sqrt());
                let new = old + (p - a) + (X + Y) * r;
                if new.len() < EPS {
                    return Err(BAD.into());
                }
                m.set("rt", old.n().dot(new).atan2(old.dot(new)))?;
            }
            (Change, 101) => m.path.pts[1] = self.revision_point(a, p),
            (Room | Fragment | Slope, 99) => m.place(p)?,
            (Node | Marker | Hole | View | Caption, 100) => m.path.pts = vec![p, p + (b - a)],
            (Node | Marker | Hole, 101) => {
                let r = (p - a).len();
                m.set(
                    if self.kind == Marker { "sz" } else { "dm" },
                    2. * r / self.factor(),
                )?;
                m.resize()
            }
            (Range, 101) => {
                for q in &mut m.path.pts {
                    *q = *q + (p - b)
                }
            }
            (Range, 100 | 102) => {
                let i = (e.grip_id - 100) as usize;
                let axis = (self.path.pts[i] - b).unit();
                let t = (p - b).dot(axis);
                if t.abs() < 0.01 {
                    return Err(BAD.into());
                }
                m.path.pts[i] = b + axis * t;
                if (m.path.pts[0] - m.path.pts[2]).len() < EPS {
                    return Err(BAD.into());
                }
                m.place(p)?
            }
            (_, id) if id >= 100 => {
                *m.path.pts.get_mut((id - 100) as usize).ok_or(BAD)? = p;
                if matches!(m.kind, Room | Slope) {
                    m.place(self.marker()?)?
                }
            }
            _ => return Err(BAD.into()),
        }
        m.check()?;
        Ok(m)
    }
    pub(crate) fn preview(&self, e: &CustomGripEvent) -> Vec<PreviewWire> {
        self.shifted(e).map(|m| m.wires()).unwrap_or_default()
    }
    pub(crate) fn commit(&self, host: &mut dyn HostApi, e: &CustomGripEvent) -> Result<(), String> {
        update(host, &[(self.clone(), self.shifted(e)?)])
    }
}

// Значки выбора построены теми же функциями, что и геометрия чертежа.
pub(super) fn end_svg(index: usize, right: bool) -> String {
    use std::fmt::Write;
    let (a, u) = if right {
        (P(7., 0.), X * (-1.))
    } else {
        (P(5., 0.), X)
    };
    let mut parts = vec![];
    line(&mut parts, a, a + u * 7.);
    end(&mut parts, a, u, index, 4., 2., 1.25);
    let mut body = String::new();
    for part in parts {
        let xy = |p: &Value| {
            format!(
                "{:.3},{:.3}",
                p[0].as_f64().unwrap_or_default(),
                p[1].as_f64().unwrap_or_default()
            )
        };
        let num = |key: &str| part[key].as_f64().unwrap_or_default();
        match part["kind"].as_str() {
            Some("line") => {
                let _ = write!(body, "<path d='M{} L{}'/>", xy(&part["a"]), xy(&part["b"]));
            }
            Some("arc") => {
                let r = num("radius");
                let p = |k| {
                    let c = &part["center"];
                    let d = P::at(num(k).to_radians()) * r;
                    format!(
                        "{:.3},{:.3}",
                        c[0].as_f64().unwrap() + d.0,
                        c[1].as_f64().unwrap() + d.1
                    )
                };
                let _ = write!(
                    body,
                    "<path d='M{} A{r:.3},{r:.3} 0 0,1 {}'/>",
                    p("start_deg"),
                    p("end_deg")
                );
            }
            Some("fill") => {
                let pts = part["points"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(xy)
                    .collect::<Vec<_>>()
                    .join(" ");
                let _ = write!(
                    body,
                    "<polygon points='{pts}' fill='#267ac4' stroke-width='0.12'/>"
                );
            }
            _ => (),
        }
    }
    format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='-1 -5 14 10' width='42' height='30'><g transform='scale(1,-1)' stroke='#349ad7' fill='none' stroke-linejoin='round' stroke-linecap='round' stroke-width='0.72'>{body}</g></svg>")
}

impl Sign {
    pub(super) fn sketch(
        &self,
        width: f64,
        height: f64,
    ) -> Vec<ocs_plugin_api::dialog::SketchItem> {
        let mut lo = P(f64::INFINITY, f64::INFINITY);
        let mut hi = P(f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut paths = Vec::new();
        for wire in self.wires() {
            if let PreviewWire::Polyline { points, .. } = wire {
                for p in &points {
                    lo = P(lo.0.min(p[0]), lo.1.min(p[1]));
                    hi = P(hi.0.max(p[0]), hi.1.max(p[1]));
                }
                paths.push(points);
            }
        }
        let mid = (hi + lo) * 0.5;
        let size = hi - lo;
        let scale = ((width - 24.) / size.0.max(EPS)).min((height - 20.) / size.1.max(EPS));
        // Sketch поддерживает контуры. Для сплошных четвертей заполняем
        // промежутки между радиусами с шагом менее пикселя на образце.
        if self.kind == Boundary && self.val("ft") == "1" {
            // Закрашенные участки гидроизоляции в образце стиля и диалоге.
            for i in 0..paths.len() {
                let [a, b, c, d, _] = paths[i].as_slice() else {
                    continue;
                };
                let (a, b, c, d) = (*a, *b, *c, *d);
                let steps = ((self.n("ww") * self.factor() * scale).ceil() as usize).min(128);
                for j in 1..steps {
                    if paths.len() >= ocs_plugin_api::dialog::MAX_SKETCH_ITEMS {
                        break;
                    }
                    let t = j as f64 / steps as f64;
                    let lerp = |p: [f64; 3], q: [f64; 3]| {
                        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, 0.]
                    };
                    paths.push(vec![lerp(a, d), lerp(b, c)]);
                }
            }
        }
        if self.kind == Hole {
            let a = self.path.pts[0];
            let r = self.n("dm") * self.factor() * 0.5;
            let steps = (PI * r * scale).ceil().clamp(2., 512.) as usize;
            for (i, key) in ["q1", "q2", "q3", "q4"].iter().enumerate() {
                if self.val(key) != "1" {
                    continue;
                }
                for j in 0..=steps {
                    let t = self.n("rt") + (1. - i as f64 + j as f64 / steps as f64) * PI / 2.;
                    paths.push(vec![a.pt(0.), (a + P::at(t) * r).pt(0.)]);
                }
            }
        }
        paths
            .into_iter()
            .take(ocs_plugin_api::dialog::MAX_SKETCH_ITEMS)
            .map(|p| ocs_plugin_api::dialog::SketchItem::Polyline {
                points: p
                    .into_iter()
                    .map(|q| {
                        [
                            (width / 2. + (q[0] - mid.0) * scale) as f32,
                            (height / 2. - (q[1] - mid.1) * scale) as f32,
                        ]
                    })
                    .collect(),
                closed: false,
                color: None,
            })
            .collect()
    }
}
