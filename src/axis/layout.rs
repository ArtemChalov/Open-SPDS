//! Общая геометрия для предпросмотра, печати, выбора и ручек.
use super::*;
use ocs_plugin_api::host::{
    CustomGripEvent, PluginGrip, PluginGripBased, PluginGripShape, PreviewWire,
};
use serde_json::{json, Value};

pub(crate) fn offset(p: Pt, d: Pt, k: f64) -> Pt {
    [p[0] + d[0] * k, p[1] + d[1] * k, 0.]
}
pub(crate) fn delta(a: Pt, b: Pt) -> Pt {
    [b[0] - a[0], b[1] - a[1], 0.]
}
pub(crate) fn norm(d: Pt) -> f64 {
    d[0].hypot(d[1])
}
pub(crate) fn unit(d: Pt) -> Pt {
    offset([0.; 3], d, 1. / norm(d))
}
pub(crate) fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
pub(crate) fn normal(d: Pt) -> Pt {
    [-d[1], d[0], 0.]
}

pub(crate) fn rotate(d: Pt, a: f64) -> Pt {
    let (s, c) = a.sin_cos();
    [c * d[0] - s * d[1], s * d[0] + c * d[1], 0.]
}
pub(crate) fn angle(d: Pt) -> f64 {
    d[1].atan2(d[0])
}
pub(crate) fn radial(a: f64) -> Pt {
    [a.cos(), a.sin(), 0.]
}
impl Axis {
    pub(super) fn sweep(&self) -> f64 {
        4. * self.bulge.atan()
    }
    pub(super) fn center(&self) -> Pt {
        let [a, b] = self.points;
        let chord = delta(a, b);
        offset(
            offset(a, chord, 0.5),
            normal(chord),
            (1. / self.bulge - self.bulge) * 0.25,
        )
    }
    pub(super) fn arc_radius(&self) -> f64 {
        norm(delta(self.center(), self.points[0]))
    }
    pub(super) fn resize_arc(&mut self, r: f64) -> Option<()> {
        if self.bulge == 0. || !(1e-6..=1e12).contains(&r) {
            return None;
        }
        let c = self.center();
        self.points = self.points.map(|p| offset(c, unit(delta(c, p)), r));
        Some(())
    }
    pub(super) fn set_sweep(&mut self, a: f64) -> Option<()> {
        if self.bulge == 0. || !(1e-8..std::f64::consts::TAU - 1e-8).contains(&a.abs()) {
            return None;
        }
        let c = self.center();
        self.points[1] = offset(c, rotate(delta(c, self.points[0]), a), 1.);
        self.bulge = (a / 4.).tan();
        Some(())
    }
    pub(super) fn concentric(&self, p: Pt) -> Option<Self> {
        let c = self.center();
        let r = dot(delta(c, p), unit(delta(c, self.points[1])));
        if (r - self.arc_radius()).abs() < 1e-7 {
            return None;
        }
        let mut m = self.clone();
        m.resize_arc(r)?;
        m.validate().ok()?;
        Some(m)
    }
}

pub(super) struct Tip {
    pub(super) root: Pt,
    pub(super) dir: Pt,
    pub(super) bend: Pt,
    pub(super) center: Pt,
    pub(super) tangent: Pt,
    pub(super) outer: Pt,
    marked: bool,
}
impl Tip {
    fn reach_grip(&self) -> Pt {
        if norm(delta(self.bend, self.tangent)) < 1e-7 {
            self.center
        } else {
            self.tangent
        }
    }
    fn lines(&self) -> impl Iterator<Item = [Pt; 2]> {
        let mut lines = vec![];
        if !self.marked {
            lines.push([self.root, self.bend]);
        } else {
            lines.extend([[self.root, self.bend], [self.bend, self.tangent]]);
        }
        lines
            .into_iter()
            .filter(|[a, b]| norm(delta(*a, *b)) > 1e-8)
    }
}

impl Axis {
    pub(super) fn tip(&self, i: usize) -> Tip {
        let e = &self.ends[i];
        let k = self.factor();
        let root = self.points[i];
        let dir = rotate(
            unit(delta(self.points[1 - i], root)),
            self.sweep() * if i == 0 { -0.5 } else { 0.5 },
        );
        let bend = offset(root, dir, e.extension * k);
        // Излом в файле задаёт проекцию от сгиба до центра марки.
        let (s, c) = e.angle.sin_cos();
        let arm = offset(offset([0.; 3], dir, c), normal(dir), s);
        // Если излом короче радиуса, марка касается сгиба.
        let center = offset(bend, arm, (e.reach / c).max(self.radius) * k);
        Tip {
            root,
            dir,
            bend,
            center,
            tangent: offset(center, arm, -self.radius * k),
            outer: offset(center, arm, self.radius * k),
            marked: i == 1 || self.both,
        }
    }
    fn text_center(&self, center: Pt) -> Pt {
        let ink = self.font.measure(&self.name, self.height);
        offset(center, [1., 0., 0.], ink.offset * self.factor())
    }
    /// В экспортированном чертеже линия оси и сплошное оформление
    /// могут иметь разные типы линий. Дробить окружность на дуги не нужно.
    pub(crate) fn export_parts(&self, parts: &mut Vec<Value>) {
        let [a, b] = self.points;
        parts.push(if self.bulge == 0. {
            json!({"kind":"line","a":a,"b":b})
        } else {
            json!({"kind":"polyline","vertices":[[a[0],a[1],self.bulge],[b[0],b[1]]]})
        });
        let h = self.height * self.factor();
        for tip in [self.tip(0), self.tip(1)] {
            for [a, b] in tip.lines() {
                parts.push(json!({"kind":"line","a":a,"b":b,"linetype":"Continuous"}));
            }
            if tip.marked {
                parts.push(json!({"kind":"circle","center":tip.center,"radius":self.radius*self.factor(),"linetype":"Continuous"}));
                let [x, y, z] = tip.center;
                let width = self.font.measure(&self.name, h).advance;
                parts.push(json!({"kind":"text","at":[x-width/2.,y-h/2.,z],"value":self.name,
                    "style":self.font.name,"height":h,"anchor":"baseline_left","width_factor":self.font.factor,"linetype":"ByLayer"}));
            }
        }
    }
    pub(crate) fn graphics(&self, rev: Option<u64>) -> Value {
        self.graphics_with_arc_limit(rev, 96)
    }
    pub(super) fn graphics_with_arc_limit(&self, rev: Option<u64>, max_arcs: usize) -> Value {
        // API 104 допускает единственный paper_anchor на весь объект.
        // Оба конца вычисляем в модели при текущем масштабе аннотаций.
        let mut parts = vec![];
        for tip in [self.tip(0), self.tip(1)] {
            for [a, b] in tip.lines() {
                parts.push(json!({"kind":"line","a":a,"b":b}));
            }
            if tip.marked {
                // При печати части наследуют DASHDOT_axis полилинии.
                // Контур из коротких дуг вписывается в сплошной штрих.
                let radius = self.radius * self.factor();
                let count = (std::f64::consts::TAU * radius / (self.paper * 12.))
                    .ceil()
                    .clamp(4., max_arcs as f64) as usize;
                let step = 360. / count as f64;
                for i in 0..count {
                    parts.push(json!({"kind":"arc","center":tip.center,"radius":radius,
                        "start_deg":step*i as f64,"end_deg":step*(i+1) as f64}));
                }
                parts.push(
                    json!({"kind":"text","at":self.text_center(tip.center),"value":self.name,
                    "style":self.font.name,"height":self.height*self.factor(),"rotation_deg":0.,
                    "anchor":"middle_center","width_factor":self.font.factor}),
                );
            }
        }
        let mut item =
            json!({"owner":format!("{:X}",self.handle.value()),"mode":"append","parts":parts});
        if let Some(rev) = rev {
            item["expected_rev"] = json!(rev);
        }
        item
    }
    pub(crate) fn written(&self, h: &str) -> Option<(u64, Value)> {
        let owner = u64::from_str_radix(h, 16).ok().filter(|h| *h != 0)?;
        let mut item = self.graphics(None);
        item["owner"] = json!(h);
        Some((owner, item))
    }
    pub(super) fn wires(&self) -> Vec<PreviewWire> {
        let mut wires = vec![];
        let [a, b] = self.points;
        let sweep = self.sweep();
        let k = if self.annotative { self.paper } else { 1. };
        let chord = delta(a, b);
        let len = if self.bulge == 0. {
            norm(chord)
        } else {
            self.arc_radius() * sweep.abs()
        };
        let mut segment = |lo: f64, hi: f64| {
            if self.bulge == 0. {
                wires.push(PreviewWire::line(
                    offset(a, chord, lo / len),
                    offset(a, chord, hi / len),
                    None,
                ));
            } else {
                let center = self.center();
                let start = angle(delta(center, a));
                let (l, h) = if sweep > 0. { (lo, hi) } else { (hi, lo) };
                wires.push(PreviewWire::Arc {
                    center,
                    radius: self.arc_radius(),
                    start_angle_rad: start + sweep * l / len,
                    end_angle_rad: start + sweep * h / len,
                    color: None,
                });
            }
        };
        let count = (len / (24. * k)).floor().min(120.) as usize;
        let mut start = 0.;
        let mut stop = (len - count as f64 * 24. * k) * 0.5 + 10. * k;
        for _ in 0..count {
            segment(start, stop);
            segment(stop + 1.5 * k, stop + 2.5 * k);
            start = stop + 4. * k;
            stop += 24. * k;
        }
        segment(start, len);
        for tip in [self.tip(0), self.tip(1)] {
            for [a, b] in tip.lines() {
                wires.push(PreviewWire::line(a, b, None));
            }
            if tip.marked {
                wires.push(PreviewWire::Circle {
                    center: tip.center,
                    radius: self.radius * self.factor(),
                    color: None,
                });
                wires.extend(self.font.preview_text(
                    &self.name,
                    self.text_center(tip.center),
                    self.height * self.factor(),
                ));
            }
        }
        if let Ok(ObjectColor::Index(i)) = catalog::color(&self.style) {
            if let Some((r, g, b)) =
                ocs_plugin_api::host::document::acadrust::types::Color::from_index(i as i16).rgb()
            {
                for w in &mut wires {
                    let color = match w {
                        PreviewWire::Polyline { color, .. }
                        | PreviewWire::Circle { color, .. }
                        | PreviewWire::Arc { color, .. } => color,
                    };
                    *color = Some([r as f32 / 255., g as f32 / 255., b as f32 / 255., 1.]);
                }
            }
        }
        wires
    }
    pub(crate) fn grip_points(&self) -> Vec<PluginGripBased> {
        let mut grips = vec![];
        for i in 0..2 {
            let t = self.tip(i);
            let mut add = |id: u64, point, base, axis, shape| {
                grips.push(PluginGripBased {
                    grip: PluginGrip {
                        grip_id: 30 + 3 * i as u64 + id,
                        point,
                        anchor: Some(self.handle),
                        axis,
                        xy_plane: true,
                        shape,
                    },
                    drafting_base: Some(base),
                });
            };
            add(0, t.bend, t.root, Some(t.dir), PluginGripShape::Triangle);
            if t.marked {
                let point = t.reach_grip();
                add(1, point, t.bend, None, PluginGripShape::Triangle);
                add(2, t.outer, t.bend, None, PluginGripShape::Circle);
            }
        }
        if self.bulge != 0. {
            let center = self.center();
            grips.push(PluginGripBased {
                grip: PluginGrip {
                    grip_id: 36,
                    point: center,
                    anchor: Some(self.handle),
                    axis: None,
                    xy_plane: true,
                    shape: PluginGripShape::Square,
                },
                drafting_base: Some(center),
            });
        }
        grips
    }
    pub(crate) fn accepts(&self, e: &CustomGripEvent) -> bool {
        e.anchor == Some(self.handle)
            && ((30..36).contains(&e.grip_id) || (self.bulge != 0. && e.grip_id == 36))
            && (self.both || !matches!(e.grip_id, 31 | 32))
    }
    pub(super) fn drag(&self, id: u64, p: Pt) -> Option<Self> {
        if !valid(p) {
            return None;
        }
        let mut next = self.clone();
        if id == 36 && self.bulge != 0. {
            let motion = delta(self.center(), p);
            next.points = self.points.map(|q| offset(q, motion, 1.));
            next.validate().ok()?;
            return Some(next);
        }
        let i = (id.checked_sub(30)? / 3) as usize;
        let e = next.ends.get_mut(i)?;
        let t = self.tip(i);
        match id % 3 {
            0 => e.extension = (dot(delta(t.root, p), t.dir) / self.factor()).max(0.),
            1 => {
                let grip = t.reach_grip();
                e.reach = (e.reach.max(self.radius * e.angle.cos())
                    + dot(delta(grip, p), t.dir) / self.factor())
                .max(0.);
                if e.reach == 0. {
                    e.angle = 0.;
                }
            }
            _ => {
                let v = delta(t.bend, p);
                if norm(v) < 1e-8 || e.reach == 0. {
                    return None;
                }
                e.angle = dot(v, normal(t.dir))
                    .atan2(dot(v, t.dir))
                    .to_degrees()
                    .round()
                    .clamp(-45., 45.)
                    .to_radians();
            }
        }
        next.validate().ok()?;
        Some(next)
    }
    pub(crate) fn preview(&self, e: &CustomGripEvent) -> Vec<PreviewWire> {
        self.drag(e.grip_id, e.point)
            .map(|m| m.wires())
            .unwrap_or_default()
    }
    pub(crate) fn commit(&self, host: &mut dyn HostApi, e: &CustomGripEvent) -> Result<(), String> {
        let next = self.drag(e.grip_id, e.point).ok_or(INVALID)?;
        update(host, &[(self.clone(), next)])
    }
}
