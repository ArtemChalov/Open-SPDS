use super::*;

fn chain(v: &mut Vec<Value>, pts: &[P]) {
    for pair in pts.windows(2) {
        line(v, pair[0], pair[1])
    }
}
fn tip(v: &mut Vec<Value>, a: P, x: P, kind: &str) {
    let n = x.n();
    let b = a + x;
    let c = b + n * 10_f64.to_radians().tan();
    let d = b - n * 10_f64.to_radians().tan();
    match kind {
        "1" => fill(v, &[a, b, c]),
        "2" => draw::disk(v, a, x.len() * 0.5, 0., TAU),
        "3" => line(v, a - (x + n) * 0.35, a + (x + n) * 0.35),
        "4" => chain(v, &[a + (x + n) * 0.7, a, a + (x - n) * 0.7]),
        "5" => fill(v, &[a, c, d]),
        "6" => chain(v, &[c, a, d]),
        "7" => chain(v, &[c, a, d, c]),
        _ => (),
    }
}
// При экспорте СПДС.NET это ширина полилинии, не вес пера. Поэтому
// толщина меняется вместе с масштабом объекта и видна при LWDISPLAY=0.
fn stroke(v: &mut Vec<Value>, pts: &[P], half: f64) {
    let mut normal = (pts[1] - pts[0]).unit().n();
    let mut offset = normal * half;
    for (i, pair) in pts.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let next = pts.get(i + 2).map_or(normal, |&c| (c - b).unit().n());
        let end = (normal + next) * (half / (1. + normal.dot(next)).max(EPS));
        fill(v, &[a - offset, b - end, b + end, a + offset]);
        normal = next;
        offset = end;
    }
}
fn ring(v: &mut Vec<Value>, m: P, r: f64, start: f64, sweep: f64, half: f64) {
    let count = (sweep * 10.).ceil() as usize;
    let u = |k: f64| P::at(start + sweep * k.clamp(0., count as f64) / count as f64);
    for i in 0..count {
        let a = u(i as f64 - 0.18);
        let b = u(i as f64 + 1.18);
        fill(
            v,
            &[
                m + a * (r - half),
                m + a * (r + half),
                m + b * (r + half),
                m + b * (r - half),
            ],
        );
    }
}
fn symbol(v: &mut Vec<Value>, m: P, u: P, s: f64, kind: &str) {
    let x = u * (3. * s);
    let y = x.n();
    let half = 0.125 * s;
    match kind {
        "1" => ring(v, m, x.len(), x.ang() + PI * 0.5, PI, half),
        "2" => {
            stroke(v, &[m + y, m - y], half);
            stroke(v, &[m + x + y, m, m + x - y], half)
        }
        "3" => stroke(v, &[m - x - y, m - x + y, m + x - y, m + x + y], half),
        "4" => stroke(v, &[m - x - y, m - y, m + y, m - x + y], half),
        "5" => {
            let b = m - u * (2.6 * s);
            stroke(v, &[b - y * 0.5, m, b + y * 0.5], half)
        }
        _ => (),
    }
}
fn auxiliary(v: &mut Vec<Value>, p: P, h: f64, dir: f64, code: &str) {
    let x = X * (h * 0.5);
    let y = Y * (h * dir);
    match code {
        "1" => {
            line(v, p - x, p + x);
            arc(v, p + y * 0.55, h * 0.45, 0., TAU);
        }
        "2" => chain(v, &[p - x, p + x, p + x + y * 0.5, p - x + y * 0.5]),
        "3" => {
            line(v, p - x * 2., p + x * 2.);
            for sign in [-1., 1.] {
                arc(v, p + x * sign + y * 0.64, h * 0.5, 0., -dir * PI);
            }
        }
        _ => (),
    }
}
impl Sign {
    pub(in crate::sign) fn joint_style(&mut self, style: &str) -> Result<(), String> {
        for (key, src) in [
            ("tph2", "sh"),
            ("as", "az"),
            ("at", "at"),
            ("gs", "gt"),
            ("cn", "cc"),
            ("nm", "jn"),
            ("wm", "sm"),
            ("ls", "cs"),
            ("ds", "jc"),
            ("js", "js"),
            ("st", "jz"),
        ] {
            self.set(key, field(style, src)?)?;
        }
        self.set("cl", source::flag(field(style, "cw")? == "1"))?;
        self.set("mn", source::flag(field(style, "mj")? == "1"))?;
        Ok(())
    }
    pub(in crate::sign) fn draw_joint(&self, v: &mut Vec<Value>) {
        self.joint_parts(v, false)
    }
    pub(in crate::sign) fn joint_parts(&self, v: &mut Vec<Value>, export: bool) {
        let a = self.path.pts[0];
        let b = self.path.pts[1];
        let u = (b - a).unit();
        let s = self.factor();
        let h = self.n("tph1") * s;
        let small = self.n("tph2") * s;
        let side = if b.0 < a.0 { -1. } else { 1. };
        let above = if self.val("ex") == "True" { 1. } else { -1. };
        let pad = self.st("oh") * s;
        let dy = self.st("ov") * s;
        let radius = if self.val("cl") == "True" { 2. * s } else { 0. };
        let weld = self.val("ot") == "0";
        if !export {
            line(v, a, b);
        }
        let start = v.len();
        tip(v, a, u * (self.n("as") * s), self.val("at"));
        if export && matches!(self.val("at"), "1" | "5") && v.len() > start {
            if let Some(pts) = v[start]["points"].as_array_mut() {
                if pts.len() == 3 {
                    pts.swap(1, 2);
                }
            }
            v.push(serde_json::json!({"kind":"polyline","points":v[start]["points"]}));
        }
        let mid = (a + b) * 0.5;
        symbol(v, mid, u, s, self.val("ot"));
        let mut label = self.val("cn").to_string();
        if !self.val("nm").is_empty() {
            label.push('№');
            label.push_str(self.val("nm"));
        }
        for (text, dir) in [(label.as_str(), 1.), (self.val("ct"), -1.)] {
            let height = if dir > 0. || (export && text.is_empty()) {
                h
            } else {
                small
            };
            let offset = self.font.measure(text, height).advance * 0.5
                + match self.val("ot") {
                    "2" | "3" => pad + 3. * s,
                    "0" => 0.,
                    _ => pad,
                };
            let center = mid + u * offset + u.n() * ((dy + 0.5 * height) * side * dir);
            if export && text.is_empty() {
                let t = (u.ang() + PI / 2.).rem_euclid(PI) - PI / 2.;
                let at = center - P::at(t).n() * (height * 0.5);
                v.push(
                    serde_json::json!({"kind":"text","value":"","keep_empty":true,"height":height,
                    "style":self.font.name,"at":at.pt(0.),"rotation_deg":t.to_degrees()}),
                );
            } else {
                self.text(v, center, text, height, u.ang());
            }
        }
        arc(v, b, radius, 0., TAU);
        if weld && self.val("mn") == "True" {
            let top = b + Y * (5. * s);
            let end = top - X * (side * 3. * s);
            if export {
                v.push(serde_json::json!({"kind":"polyline","points":[b.pt(0.),top.pt(0.),end.pt(0.)]}));
            } else {
                line(v, b, top);
                line(v, top, end);
            }
        }
        let mut text = self.val("gs").to_string();
        let mut suffix = String::new();
        if weld {
            // Если обозначение не задано, СПДС.NET подставляет способ
            // сварки также на его место. В записи ds при этом остаётся пустым.
            let designation = if self.val("ds").is_empty() {
                self.val("wm")
            } else {
                self.val("ds")
            };
            for part in [designation, self.val("wm")] {
                if !part.is_empty() {
                    if !text.is_empty() {
                        text.push('-')
                    }
                    text.push_str(part);
                }
            }
            if !text.is_empty() && (!self.val("ls").is_empty() || !self.val("js").is_empty()) {
                text.push('-');
            }
            if !self.val("ls").is_empty() && self.font.has_glyph('\u{e951}') {
                text.push('\u{e951}');
            }
            suffix.push_str(self.val("ls"));
            if !suffix.is_empty() && !self.val("js").is_empty() {
                suffix.push('-')
            }
            suffix.push_str(self.val("js"));
            suffix.push_str(match self.val("jk") {
                "1" if self.font.has_glyph('\u{e952}') => "\u{e952}",
                "1" => "/",
                "2" if self.font.has_glyph('\u{e953}') => "\u{e953}",
                "2" => "Z",
                _ => "",
            });
            suffix.push_str(self.val("st"));
        }
        let leg = weld && !self.val("ls").is_empty() && !self.font.has_glyph('\u{e951}');
        let extra = if leg { h + pad } else { 0. };
        let width = self.font.measure(&text, h).advance;
        let tail = self.font.measure(&suffix, h).advance;
        // Оба ряда знаков занимают одну колонку полки. Ширину задаёт больший ряд.
        let mark = |key: &str| {
            let glyph = match (key, self.val(key)) {
                ("se", "1") => "\u{e940}",
                ("se" | "sn", "2") => "\u{e942}",
                ("se", "3") => "\u{e941}",
                ("sn", "1") => "\u{e943}",
                ("sn", "3") => "\u{e944}",
                _ => return None,
            };
            self.font.has_glyph(glyph.chars().next()?).then_some(glyph)
        };
        let marks = if weld {
            ["se", "sn"]
                .map(|k| match mark(k) {
                    Some(glyph) => self.font.measure(glyph, h).advance,
                    None => match self.val(k) {
                        "0" => 0.,
                        "3" => 2. * h,
                        _ => h,
                    },
                })
                .into_iter()
                .fold(0., f64::max)
        } else {
            0.
        };
        // СПДС.NET оставляет горизонтальный отступ после колонки знаков.
        // Размер галочки шероховатости в бумажных единицах постоянен,
        // а вылет надписей влево и вправо зависит от их ширины.
        let arm = 2.02 * s;
        let upper = weld && self.val("r1") != "0";
        let lower = weld && self.val("r3") != "0";
        let extent = |key| self.font.measure(self.val(key), h).advance - arm * 0.5;
        let left = if upper { arm.max(extent("r2")) } else { arm };
        let right = match (upper, lower) {
            // У левой полки СПДС.NET резервирует два отступа,
            // если в паре задан только верхний текст шероховатости.
            (true, true) if side < 0. && self.val("r4").is_empty() => arm + 2. * pad,
            (true, true) => arm.max(extent("r4")),
            // У одиночной нижней галочки со стороны выноски
            // добавляется место под длинное значение.
            (false, true) if side < 0. => (2. * arm).max(extent("r4") + 2. * pad - arm),
            _ => 2. * arm,
        };
        let rough = if upper || lower {
            left + right + pad
        } else {
            0.
        };
        let title = width + tail + extra;
        let after_marks = title + marks + if marks > 0. { pad } else { 0. };
        let length = after_marks + 2. * pad + rough;
        let base = b + X * (radius * side);
        let end = base + X * (length * side);
        if export {
            let mut pts = vec![a.pt(0.), b.pt(0.)];
            if length > 2. * pad {
                pts.push(end.pt(0.));
            }
            v.push(serde_json::json!({"kind":"polyline","points":pts}));
        } else if length > 2. * pad {
            line(v, b, end);
        }
        // Обе полки читаются слева направо, дополнительные знаки справа.
        let start = if side > 0. { base } else { end };
        // При размещении под полкой учитывается габарит всей строки,
        // включая знаки катета и чередования, а не только высота букв.
        let baseline = if above > 0. {
            dy
        } else {
            -dy - self.font.label_size(&format!("{text}{suffix}"), h).1
        };
        let pos = start + X * pad + Y * (baseline + 0.5 * h);
        if export && !leg {
            text.push_str(&suffix);
            suffix.clear();
            self.text(v, pos + X * (title * 0.5), &text, h, 0.);
        } else {
            self.text(v, pos + X * (width * 0.5), &text, h, 0.);
        }
        if leg {
            let p = pos + X * (width + pad * 0.5) - Y * (h * 0.5);
            chain(v, &[p, p + X * h, p + Y * h, p]);
        }
        self.text(v, pos + X * (width + extra + tail * 0.5), &suffix, h, 0.);
        if weld {
            let center = start + X * (pad + title + marks * 0.5);
            let p = start + X * (title + marks + 2. * pad + left);
            for (dir, key, value, aux) in [(1., "r1", "r2", "se"), (-1., "r3", "r4", "sn")] {
                if let Some(glyph) = mark(aux) {
                    let baseline = if dir > 0. {
                        dy
                    } else {
                        // Знак плавного перехода снизу имеет второй зазор.
                        let gap = if self.val(aux) == "3" { 2. * dy } else { dy };
                        -gap - self.font.label_size(glyph, h).1
                    };
                    self.text(v, center + Y * (baseline + 0.5 * h), glyph, h, 0.);
                } else {
                    auxiliary(v, center + Y * (dy * dir), h, dir, self.val(aux));
                }
                if self.val(key) == "0" {
                    continue;
                }
                let d = Y * (3.5 * s * dir);
                let x = X * (arm * dir);
                let half = 0.125 * s;
                let tip = p + Y * (dir * 2. * half);
                let top = p + x * 2. + d * 2.;
                if self.val(key) == "2" {
                    stroke(v, &[p + x + d, p - x + d, tip, top], half);
                } else {
                    stroke(v, &[p - x + d, tip, top], half);
                }
                if self.val(key) == "3" {
                    ring(v, p + d * 0.5 + Y * (dir * dy), s, 0., TAU, half);
                }
                let t = self.val(value);
                let w = self.font.measure(t, h).advance;
                let origin = if dir > 0. {
                    p + d + X * (0.5 * arm - w) + Y * pad
                } else {
                    p + d - X * (0.5 * arm) - Y * (dy + self.font.label_size(t, h).1)
                };
                self.text(v, origin + X * (0.5 * w) + Y * (0.5 * h), t, h, 0.);
            }
        }
    }
}
