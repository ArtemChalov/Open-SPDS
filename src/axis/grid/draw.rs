use super::*;

// Локальная ось X направлена вправо у прямоугольного массива и влево
// у полярного. Углы лучей отсчитываются по часовой стрелке.
impl Grid {
    pub(super) fn dir(&self, i: usize) -> Pt {
        radial(self.rotation + if i == 0 { 0. } else { PI * 0.5 })
    }
    pub(super) fn ray(&self, deg: f64) -> Pt {
        radial(self.rotation + PI - deg.to_radians())
    }
    fn position(&self, i: usize, j: usize) -> (Pt, Pt) {
        let t = self.rows[i][j].offset;
        if self.polar {
            if i == 0 {
                (self.origin, self.ray(t))
            } else {
                (self.origin, self.ray(0.))
            }
        } else {
            (offset(self.origin, self.dir(i), t), self.dir(1 - i))
        }
    }
    pub(super) fn member(&self, i: usize, j: usize) -> Axis {
        let r = &self.rows[i][j];
        let mut m = r.axis.clone();
        m.name = r.name();
        m.ends[1].extension += self.dims[i].reach();
        let (a, d) = self.position(i, j);
        m.points = if !self.polar {
            [offset(a, d, self.last(1 - i)), a]
        } else if i == 0 {
            [a, offset(a, d, self.last(1))]
        } else {
            m.bulge = (self.last(0).to_radians() / 4.).tan();
            [
                offset(a, self.ray(self.last(0)), r.offset),
                offset(a, d, r.offset),
            ]
        };
        m
    }
    pub(super) fn base(&self, i: usize, j: usize) -> (Pt, Pt) {
        let m = self.member(i, j);
        let a = m.points[1];
        let d = if self.polar {
            if i == 0 {
                self.ray(self.rows[0][j].offset)
            } else {
                normal(self.ray(0.))
            }
        } else {
            offset([0.; 3], self.dir(1 - i), -1.)
        };
        (a, d)
    }
    fn dimension(&self, i: usize, a: f64, b: f64, d: f64, parts: &mut Vec<Value>) {
        let k = self.a().factor();
        let mid = (a + b) * 0.5;
        let angular = self.polar && i == 0;
        let style = if angular { &self.angular } else { &self.linear };
        let (from, to, pos, u, v, start, end, label) = if angular {
            let r = self.last(1) + d;
            let pt = |t| offset(self.origin, self.ray(t), r);
            let tangent = |t| rotate(self.ray(t), -PI / 2.);
            let first = angle(self.ray(b)).rem_euclid(TAU).to_degrees();
            parts.push(json!({"kind":"arc","center":self.origin,"radius":r,"start_deg":first,"end_deg":first+b-a}));
            (
                pt(a),
                pt(b),
                pt(mid),
                tangent(mid),
                self.ray(mid),
                tangent(a),
                tangent(b),
                format!("{}°", style.label(b - a)),
            )
        } else {
            let u = if self.polar {
                self.ray(0.)
            } else {
                self.dir(i)
            };
            let v = if self.polar {
                normal(u)
            } else {
                offset([0.; 3], self.dir(1 - i), -1.)
            };
            let pt = |t| offset(offset(self.origin, u, t), v, d);
            parts.push(json!({"kind":"line","a":pt(a),"b":pt(b)}));
            let label = style.label(b - a);
            (pt(a), pt(b), pt(mid), u, v, u, u, label)
        };
        let mut text_dir = angle(u).to_degrees().rem_euclid(180.);
        if text_dir > 90.00001 {
            text_dir -= 180.;
        }
        let sign = if (i == 0 || self.polar) && !angular {
            -1.
        } else {
            1.
        };
        let text = offset(pos, v, sign * (style.height / 2. + 0.65) * k);
        parts.push(
            json!({"kind":"text","at":text,"height":style.height*k,"rotation_deg":text_dir,"value":label,
        "style":if style.font.is_empty(){&self.a().font.name}else{&style.font},"anchor":"middle_center"}),
        );
        for (p, t, sign) in [(from, start, 1.), (to, end, -1.)] {
            if style.ticks {
                let diag = rotate(t, PI / 4.);
                parts.push(
                    json!({"kind":"line","a":offset(p,diag,-1.7*k),"b":offset(p,diag,1.7*k)}),
                );
            } else {
                let back = offset(p, t, sign * style.arrow * k);
                parts.push(json!({"kind":"fill","points":[p,offset(back,normal(t),0.4*k),offset(back,normal(t),-0.4*k)]}));
            }
        }
    }
    fn dimensions(&self, parts: &mut Vec<Value>) {
        let k = self.a().factor();
        for i in 0..2 {
            let d = &self.dims[i];
            let mut a = 0.;
            if d.chain {
                for row in &self.rows[i] {
                    if row.offset > a {
                        self.dimension(i, a, row.offset, d.distance * k, parts);
                    }
                    a = row.offset;
                }
            }
            if d.total {
                self.dimension(i, 0., self.last(i), d.reach() * k, parts);
            }
            if self.dim_color != 0 && d.reach() > 0. {
                for j in 0..self.rows[i].len() {
                    let (p, u) = self.base(i, j);
                    parts.push(json!({"kind":"line","a":p,"b":offset(p,u,d.reach()*k)}));
                }
            }
            if self.polar && i == 1 && d.reach() > 0. {
                parts.push(json!({"kind":"line","a":self.origin,"b":offset(self.origin,normal(self.ray(0.)),(d.reach()+2.)*k)}));
            }
        }
    }
    pub(crate) fn graphics(&self, rev: Option<u64>) -> Value {
        let normal = self.render(rev, false);
        // Когда бумажный масштаб мал, одна марка может занять до 96 частей.
        // Четыре точных четверти окружности сохраняют радиус и положение.
        if Self::fits(&normal) {
            normal
        } else {
            self.render(rev, true)
        }
    }
    fn render(&self, rev: Option<u64>, compact: bool) -> Value {
        let mut parts = vec![];
        let mut details = vec![];
        for i in 0..2 {
            for j in 0..self.rows[i].len() {
                let m = self.member(i, j);
                let [a, b] = m.points;
                if m.bulge == 0. {
                    parts.push(json!({"kind":"line","a":a,"b":b}));
                } else {
                    let start = angle(delta(self.origin, a)).rem_euclid(TAU).to_degrees();
                    parts.push(
                        json!({"kind":"arc","center":self.origin,"radius":self.rows[i][j].offset,
                    "start_deg":start,"end_deg":start+self.last(0)}),
                    );
                }
                details.append(
                    m.graphics_with_arc_limit(None, if compact { 4 } else { 96 })["parts"]
                        .as_array_mut()
                        .unwrap(),
                );
            }
        }
        let begin = details.len();
        self.dimensions(&mut details);
        if self.dim_color != 0 {
            for p in &mut details[begin..] {
                p["color"] = json!(self.dim_color);
            }
        }
        // API 104 передаёт тип линии владельца оформлению при печати.
        // Короткие участки сохраняют сплошную размерную линию. При
        // больших пролётах приоритет имеет показ всех осей и размеров.
        if compact {
            parts.extend(details)
        } else {
            let mut split = Vec::new();
            let limit = self.a().paper * 19.;
            for part in &details {
                solid_parts(part, limit, &mut split);
                if split.len() + parts.len() > ocs_plugin_api::ops::MAX_GRAPHICS_PARTS {
                    break;
                }
            }
            if split.len() + parts.len() <= ocs_plugin_api::ops::MAX_GRAPHICS_PARTS {
                parts.extend(split);
            } else {
                parts.extend(details);
            }
        }
        let mut v =
            json!({"owner":format!("{:X}",self.handle.value()),"mode":"replace","parts":parts});
        if let Some(rev) = rev {
            v["expected_rev"] = json!(rev);
        }
        v
    }
    pub(super) fn wires(&self) -> Vec<PreviewWire> {
        let mut wires = vec![];
        for i in 0..2 {
            for j in 0..self.rows[i].len() {
                wires.extend(self.member(i, j).wires());
            }
        }
        let mut dims = vec![];
        self.dimensions(&mut dims);
        for part in dims {
            let pt = |key: &str| serde_json::from_value::<Pt>(part[key].clone()).unwrap();
            match part["kind"].as_str() {
                Some("line") => wires.push(PreviewWire::line(pt("a"), pt("b"), None)),
                Some("arc") => wires.push(PreviewWire::Arc {
                    center: pt("center"),
                    radius: part["radius"].as_f64().unwrap(),
                    start_angle_rad: part["start_deg"].as_f64().unwrap().to_radians(),
                    end_angle_rad: part["end_deg"].as_f64().unwrap().to_radians(),
                    color: None,
                }),
                Some("fill") => {
                    let mut pts: Vec<Pt> = serde_json::from_value(part["points"].clone()).unwrap();
                    pts.push(pts[0]);
                    wires.push(PreviewWire::new(pts));
                }
                Some("text") => {
                    let a = part["rotation_deg"].as_f64().unwrap().to_radians();
                    let p = pt("at");
                    for mut wire in self.a().font.preview_text(
                        part["value"].as_str().unwrap(),
                        p,
                        part["height"].as_f64().unwrap(),
                    ) {
                        if let PreviewWire::Polyline { points, .. } = &mut wire {
                            for q in points {
                                *q = offset(p, rotate(delta(p, *q), a), 1.);
                            }
                        }
                        wires.push(wire);
                    }
                }
                _ => {}
            }
        }
        wires
    }
    pub(crate) fn grip_points(&self) -> Vec<PluginGripBased> {
        use PluginGripShape::*;
        let k = self.a().factor();
        let mut grips = Vec::new();
        let mut add = |grip_id, point, base, axis, shape| {
            grips.push(PluginGripBased {
                grip: PluginGrip {
                    grip_id,
                    anchor: Some(self.handle),
                    point,
                    axis,
                    xy_plane: true,
                    shape,
                },
                drafting_base: Some(base),
            });
        };
        add(90, self.origin, self.origin, None, Square);
        for i in 0..2 {
            let dims = &self.dims[i];
            for (j, row) in self.rows[i].iter().enumerate() {
                let id = 100 + (j * 2 + i) as u64 * 10;
                let (base, dir) = self.base(i, j);
                let m = self.member(i, j);
                let mid = if self.polar {
                    if i == 0 {
                        offset(
                            self.origin,
                            dir,
                            (self.last(1) + self.rows[1][0].offset) / 2.,
                        )
                    } else {
                        offset(self.origin, self.ray(self.last(0) / 2.), row.offset)
                    }
                } else {
                    offset(m.points[0], delta(m.points[0], base), 0.5)
                };
                if j > 0 || self.polar && i == 1 {
                    let ax = if !self.polar {
                        Some(self.dir(i))
                    } else if i == 1 {
                        Some(unit(delta(self.origin, mid)))
                    } else {
                        None
                    };
                    add(
                        id,
                        mid,
                        if self.polar { self.origin } else { mid },
                        ax,
                        Square,
                    );
                }
                let at = |d: f64| offset(base, dir, d * k);
                if dims.chain {
                    add(id + 1, at(dims.distance), base, Some(dir), Triangle);
                }
                if dims.total {
                    add(id + 2, at(dims.reach()), base, Some(dir), Triangle);
                }
                let start = m.tip(0);
                let end = m.tip(1);
                if !(i == 0 && self.polar) {
                    add(id + 3, start.bend, start.root, Some(start.dir), Triangle);
                }
                add(id + 4, end.bend, at(dims.reach()), Some(dir), Triangle);
                add(id + 5, end.tangent, end.bend, Some(dir), Triangle);
                add(id + 6, end.outer, end.bend, None, Circle);
            }
        }
        grips
    }
    pub(crate) fn accepts(&self, e: &CustomGripEvent) -> bool {
        e.anchor == Some(self.handle)
            && (e.grip_id == 90 || e.grip_id >= 100 && self.row_id(e.grip_id).is_some())
    }
    fn row_id(&self, id: u64) -> Option<(usize, usize)> {
        let n = usize::try_from(id.checked_sub(100)? / 10).ok()?;
        self.rows[n % 2].get(n / 2)?;
        Some((n % 2, n / 2))
    }
    fn drag(&self, id: u64, p: Pt) -> Option<Self> {
        if !valid(p) {
            return None;
        }
        let mut next = self.clone();
        if id == 90 {
            next.origin = p;
        } else {
            let (i, j) = self.row_id(id)?;
            let (base, dir) = self.base(i, j);
            let d = &mut next.dims[i];
            let dist = dot(delta(base, p), dir) / self.a().factor();
            match id % 10 {
                0 => {
                    let v = delta(self.origin, p);
                    next.rows[i][j].offset = if !self.polar {
                        dot(v, self.dir(i))
                    } else if i == 1 {
                        norm(v)
                    } else {
                        (angle(self.ray(0.)) - angle(v))
                            .rem_euclid(TAU)
                            .to_degrees()
                    };
                }
                1 => d.distance = dist.max(0.),
                2 => {
                    if d.chain {
                        d.step = (dist - d.distance).max(0.)
                    } else {
                        d.distance = dist.max(0.)
                    }
                }
                // Выступ за последней размерной линией общий для группы.
                // Углы и длины изломов у марок остаются индивидуальными.
                4 => {
                    let extension = (dist - d.reach()).max(0.);
                    if self.polar {
                        next.rows[i][j].axis.ends[1].extension = extension;
                    } else {
                        for row in &mut next.rows[i] {
                            row.axis.ends[1].extension = extension;
                        }
                    }
                }
                3 | 5 | 6 => {
                    let grip = if id % 10 == 3 { 30 } else { 33 + id % 10 - 4 };
                    let mut changed = self.member(i, j).drag(grip, p)?;
                    changed.ends[1].extension = self.rows[i][j].axis.ends[1].extension;
                    next.rows[i][j].axis.ends = changed.ends;
                }
                _ => return None,
            }
        }
        next.validate().ok()?;
        next.spacing(Some(self)).ok()?;
        Some(next)
    }
    pub(crate) fn preview(&self, e: &CustomGripEvent) -> Vec<PreviewWire> {
        self.drag(e.grip_id, e.point)
            .map(|g| g.wires())
            .unwrap_or_default()
    }
    pub(crate) fn commit(&self, host: &mut dyn HostApi, e: &CustomGripEvent) -> Result<(), String> {
        self.drag(e.grip_id, e.point)
            .ok_or(INVALID_GRID)?
            .write(host, Some(self))
    }
}
// Деление касается только графики, записанные в DWG точки и дуги точны.
fn solid_parts(v: &Value, limit: f64, out: &mut Vec<Value>) {
    let count = |length: f64| (length / limit).ceil().clamp(1., 64.) as usize;
    if v["kind"] == "line" {
        let a: Pt = serde_json::from_value(v["a"].clone()).unwrap();
        let b: Pt = serde_json::from_value(v["b"].clone()).unwrap();
        let d = delta(a, b);
        let n = count(norm(d));
        let p = |i: usize| offset(a, d, i as f64 / n as f64);
        for i in 0..n {
            let mut line = v.clone();
            line["a"] = json!(p(i));
            line["b"] = json!(p(i + 1));
            out.push(line);
        }
    } else if v["kind"] == "arc" {
        let start = v["start_deg"].as_f64().unwrap();
        let span = v["end_deg"].as_f64().unwrap() - start;
        let n = count(v["radius"].as_f64().unwrap() * span.to_radians());
        let angle = |i: usize| start + span * i as f64 / n as f64;
        for i in 0..n {
            let mut item = v.clone();
            item["start_deg"] = json!(angle(i));
            item["end_deg"] = json!(angle(i + 1));
            out.push(item);
        }
    } else {
        out.push(v.clone());
    }
}
