//! Единая геометрия для предпросмотра в модели и записи в локальных координатах блока.
use super::*;
use ocs_plugin_api::host::document::acadrust::entities::{
    attribute_definition::{HorizontalAlignment, VerticalAlignment},
    Arc, AttributeDefinition, AttributeEntity, Circle, Insert, Line,
};
use std::ops::{Add, Mul, Sub};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct P(pub f64, pub f64);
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
    pub fn project(self, a: P, b: P) -> P {
        let v = b - a;
        let w = self - a;
        let t = (w.0 * v.0 + w.1 * v.1) / (v.0 * v.0 + v.1 * v.1);
        a + v * t.clamp(0., 1.)
    }
    pub fn len(self) -> f64 {
        self.0.hypot(self.1)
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
    pub fn v(self, z: f64) -> Vector3 {
        Vector3::new(self.0, self.1, z)
    }
}
enum Shape {
    Line(P, P, bool),
    Circle(P, f64),
    Arc(P, f64, f64, f64, bool),
    Label(String, String, P, f64, f64, f64),
}
pub struct Drawing {
    base: P,
    z: f64,
    shapes: Vec<Shape>,
    pub s: f64,
}
impl Drawing {
    pub fn new(base: P, z: f64, s: f64) -> Self {
        Self {
            base,
            z,
            shapes: vec![],
            s,
        }
    }
    pub fn line(&mut self, a: P, b: P) {
        if (b - a).len() > EPS {
            self.shapes.push(Shape::Line(a, b, false))
        }
    }
    pub fn cell(&mut self, tag: String, value: String, at: P, h: f64, w: f64) {
        self.shapes.push(Shape::Label(tag, value, at, h, w, 0.));
    }
    pub fn axis(&mut self, a: P, b: P) {
        self.shapes.push(Shape::Line(a, b, true))
    }
    pub fn circle(&mut self, p: P, r: f64) {
        self.shapes.push(Shape::Circle(p, r))
    }
    pub fn arc(&mut self, c: P, r: f64, a: f64, b: f64, dash: bool) {
        self.shapes
            .push(Shape::Arc(c, r, a.rem_euclid(TAU), b.rem_euclid(TAU), dash))
    }
    pub fn text(&mut self, tag: &str, value: &str, at: P, h: f64, w: f64, angle: f64) {
        if !value.is_empty() {
            self.shapes
                .push(Shape::Label(tag.into(), value.into(), at, h, w, angle))
        }
    }
    pub fn bubble(&mut self, tag: &str, mark: &str, c: P, r: f64) {
        self.circle(c, r);
        self.text(tag, mark, c, 0.82 * r, 1.55 * r, 0.)
    }
    pub fn preview(&self) -> Vec<PreviewWire> {
        let pt = |p: P| p.pt(self.z);
        self.shapes
            .iter()
            .map(|x| match x {
                Shape::Line(a, b, _) => PreviewWire::new(vec![pt(*a), pt(*b)]),
                Shape::Circle(p, r) => PreviewWire::Circle {
                    center: pt(*p),
                    radius: *r,
                    color: None,
                },
                Shape::Arc(p, r, a, b, _) => PreviewWire::Arc {
                    center: pt(*p),
                    radius: *r,
                    start_angle_rad: *a,
                    end_angle_rad: *b,
                    color: None,
                },
                Shape::Label(_, value, p, h, w, a) => {
                    let u = P::at(*a) * (0.5 * w.min(value.chars().count() as f64 * h * 0.85));
                    PreviewWire::new(vec![pt(*p - u), pt(*p + u)])
                }
            })
            .collect()
    }
    pub fn block(self, name: &str, dash: Option<f64>) -> (Vec<E>, Insert) {
        let mut insert = Insert::new(name, self.base.v(self.z));
        let transform = insert.get_transform();
        let loc = |p: P| (p - self.base).v(0.);
        let mut parts = Vec::new();
        for shape in self.shapes {
            let axis = matches!(
                shape,
                Shape::Line(_, _, true) | Shape::Arc(_, _, _, _, true)
            );
            let mut e = match shape {
                Shape::Line(a, b, _) => {
                    let (a, b) = (loc(a), loc(b));
                    E::Line(Line::from_coords(a.x, a.y, 0., b.x, b.y, 0.))
                }
                Shape::Circle(p, r) => {
                    let p = loc(p);
                    E::Circle(Circle::from_coords(p.x, p.y, 0., r))
                }
                Shape::Arc(p, r, a, b, _) => {
                    let p = loc(p);
                    E::Arc(Arc::from_coords(p.x, p.y, 0., r, a, b))
                }
                Shape::Label(tag, value, p, h, w, angle) => {
                    let pos = loc(p);
                    let mut def = AttributeDefinition::new(tag.clone(), tag, value.clone())
                        .with_height(h)
                        .with_position(pos);
                    def.set_alignment(HorizontalAlignment::Center, VerticalAlignment::Middle);
                    def.alignment_point = pos;
                    def.rotation = angle;
                    def.width_factor =
                        (w / (value.chars().count().max(1) as f64 * h * 0.93)).clamp(0.18, 1.);
                    let mut att = AttributeEntity::from_definition(&def, Some(value));
                    att.apply_transform(&transform);
                    insert.attributes.push(att);
                    E::AttributeDefinition(def)
                }
            };
            if let (true, Some(scale)) = (axis, dash) {
                e.common_mut().linetype = "DASHDOT".into();
                e.common_mut().linetype_scale = self.s * scale;
            }
            parts.push(e)
        }
        (parts, insert)
    }
}
