//! Штатная маска закрывает уже напечатанный штрих. Дополнительная
//! отсечка нужна лишь при точном совпадении линии с границей маски.
//! Если обрезать ось штриха и на косых пересечениях, у острого угла
//! пропадёт видимая часть пера за точкой пересечения.
use super::*;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::{overlay::OverlayOptions, simplify::SimplifyShape, single::SingleFloatOverlay},
};
use ocs_plugin_api::ops;
use serde_json::{json, Value};
use std::collections::HashMap;

type Ring = Vec<[f64; 2]>;

impl Sign {
    pub(in crate::sign) fn add_masks(&self, parts: &mut Vec<Value>) {
        if self.kind == Break {
            parts.extend(
                self.mask_contours()
                    .into_iter()
                    .map(|points| json!({"kind":"wipeout", "points":points})),
            );
        }
    }

    fn mask_contours(&self) -> Vec<Ring> {
        let profile = self.profile();
        let border = &profile.border;
        let rings = if self.area_break() {
            let (inner, outer) = border.split_at(border.len() - 4);
            vec![outline(outer), outline(inner)]
        } else {
            vec![outline(border)]
        };
        simple_parts(&rings)
    }
}

fn outline(edges: &[Edge]) -> Ring {
    let mut pts = vec![];
    for e in edges {
        // Каждая вершина добавляется в начале своего ребра. У дуг
        // стрела хорды не больше 0,013 % радиуса. Сами кромки остаются дугами.
        let n = match e {
            Line(..) => 1,
            Arc(_, _, _, w) => (w.abs() * 32.).ceil().max(1.) as usize,
        };
        for i in 0..n {
            let P(x, y) = e.at(i as f64 / n as f64);
            pts.push([x, y]);
        }
    }
    pts
}

// При малой ширине разрыва вершина зигзага или дуга может пересечь
// противоположную кромку. У wipeout допустим один простой многоугольник.
// Сначала находим закрашенные грани по чётности, затем делим кольца
// через внутренний вырез. Оба куска получают одну и ту же линию разреза.
fn simple_parts(rings: &[Ring]) -> Vec<Ring> {
    let mut opts = OverlayOptions::default();
    opts.ogc = true;
    opts.clean_result = true;
    let mut pending =
        rings.simplify_shape_custom_as::<i64>(FillRule::EvenOdd, opts, Default::default());
    let mut result = vec![];
    while let Some(mut shape) = pending.pop() {
        if shape.len() == 1 {
            let ring = shape.pop().unwrap();
            if usable(&ring) {
                result.push(ring);
            }
            continue;
        }
        let Some(hole) = shape.get(1) else { continue };
        let bounds = |r: &Ring| {
            r.iter().fold(
                [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ],
                |[l, b, r, t], &[x, y]| [l.min(x), b.min(y), r.max(x), t.max(y)],
            )
        };
        let [a, _, b, _] = bounds(hole);
        let x = a + (b - a) * 0.5;
        let [left, low, _, high] = bounds(&shape[0]);
        let cut = [[left, low], [x, low], [x, high], [left, high]];
        for rule in [OverlayRule::Intersect, OverlayRule::Difference] {
            let faces = shape.overlay_as::<i64>(&cut, rule, FillRule::EvenOdd);
            // Защита от вырожденного выреза, уже неразличимого при округлении.
            pending.extend(faces.into_iter().filter(|part| part.len() < shape.len()));
        }
    }
    result
}

// Очень узкая петля цилиндра иногда отсекает микроскопический
// треугольник. Проверяем разворот в его вершинах с допуском
// polygon_frame редактора, чтобы такой осколок не скрыл весь объект.
fn usable(ring: &Ring) -> bool {
    if !(3..=ops::MAX_GRAPHICS_MASK_POINTS).contains(&ring.len()) {
        return false;
    }
    if ring.len() != 3 {
        return true;
    }
    let p = |i: usize| P(ring[i % 3][0], ring[i % 3][1]);
    (0..3).all(|i| {
        let u = p(i + 1) - p(i);
        let v = p(i + 2) - p(i);
        u.dot(v) <= 0. || u.dot(v.n()).abs() > 1e-7 * u.len().max(v.len()).max(1.)
    })
}

struct Mask {
    owner: Handle,
    sides: Vec<(P, P)>,
}

impl Mask {
    fn new(sign: &Sign) -> Self {
        let sides = sign
            .profile()
            .border
            .into_iter()
            .filter_map(|edge| match edge {
                Line(a, b) if (b - a).len() > EPS => Some((a, b)),
                _ => None,
            })
            .collect();
        Self {
            owner: sign.handle,
            sides,
        }
    }
}

#[derive(Default)]
pub(crate) struct Masks {
    masks: Vec<Mask>,
    order: HashMap<Handle, u64>,
}
impl Masks {
    pub(crate) fn new(doc: &CadDocument) -> Self {
        if !doc
            .objects
            .values()
            .any(|o| matches!(o,ObjectType::XRecord(r) if r.name.eq_ignore_ascii_case(Break.key())))
        {
            return Self::default();
        }
        let masks: Vec<_> = doc
            .model_space_entities()
            .filter(|e| {
                matches!(e, E::LwPolyline(_))
                    && !e.common().invisible
                    && doc
                        .layers
                        .get(&e.common().layer)
                        .is_some_and(|l| l.is_visible())
            })
            .filter_map(|e| {
                read(doc, e)
                    .filter(|m| m.kind == Break)
                    .map(|m| Mask::new(&m))
            })
            .collect();
        if masks.is_empty() {
            return Self::default();
        }
        // DRAWORDER меняет SORTENTSTABLE, дескрипторы остаются прежними.
        let mut order = HashMap::new();
        for obj in doc.objects.values() {
            if let ObjectType::SortEntitiesTable(table) = obj {
                order.extend(
                    table
                        .entries()
                        .map(|e| (e.entity_handle, e.sort_handle.value())),
                );
            }
        }
        Self { masks, order }
    }
    fn key(&self, h: Handle) -> (u64, u64) {
        (self.order.get(&h).copied().unwrap_or(h.value()), h.value())
    }
    pub(crate) fn active(&self) -> bool {
        !self.masks.is_empty()
    }
    fn clip(&self, h: Handle, e: Edge, out: &mut Vec<Value>) -> bool {
        let (a, b) = match e {
            Arc(c, r, t, w) => {
                draw::arc(out, c, r, t, w);
                return false;
            }
            Line(a, b) => (a, b),
        };
        let len = (b - a).len();
        if len <= EPS {
            return false;
        }
        let u = (b - a) * (1. / len);
        let normal = u.n();
        let mut hidden = Vec::new();
        let order = self.key(h);
        for mask in &self.masks {
            if self.key(mask.owner) <= order {
                continue;
            }
            for &(p, q) in &mask.sides {
                if (p - a).dot(normal).abs() > EPS || (q - a).dot(normal).abs() > EPS {
                    continue;
                }
                let x = (p - a).dot(u);
                let y = (q - a).dot(u);
                let start = x.min(y).max(0.);
                let end = x.max(y).min(len);
                if end - start > EPS {
                    hidden.push((start, end));
                }
            }
        }
        // Маски могут перекрываться. Выдаём промежутки между ними
        // в порядке обхода исходного отрезка, сохраняя его направление.
        hidden.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut pos = 0.;
        for &(start, end) in &hidden {
            if start - pos > EPS {
                draw::line(out, a + u * pos, a + u * start);
            }
            pos = pos.max(end);
        }
        if len - pos > EPS {
            draw::line(out, a + u * pos, b);
        }
        !hidden.is_empty()
    }
    pub(crate) fn replacement(&self, doc: &CadDocument, e: &E, rev: Option<u64>) -> Option<Value> {
        let h = e.common().handle;
        if !self.masks.iter().any(|m| self.key(m.owner) > self.key(h)) {
            return None;
        }
        let mut parts = vec![];
        let mut changed = false;
        let mut add = |edge| {
            changed |= self.clip(h, edge, &mut parts);
            parts.len() <= ops::MAX_GRAPHICS_PARTS
        };
        if e.common().extended_data.get_record(APP).is_some() {
            let sign = read(doc, e).filter(|s| s.kind == Break)?;
            if !sign.profile().ink.into_iter().all(&mut add) {
                return None;
            }
            sign.add_masks(&mut parts);
        } else {
            for (a, b, g) in Path::from_entity(e)?.edges() {
                if !add(Edge::bulge(a, b, g)) {
                    return None;
                }
            }
        }
        if !changed || parts.len() > ops::MAX_GRAPHICS_PARTS {
            return None;
        }
        if parts.is_empty() {
            // Пустой список снимает замену. У пустой строки нет штрихов.
            let p = Path::from_entity(e)?.pts[0];
            parts.push(json!({"kind":"text","at":p.pt(0.),"height":1.,"value":""}));
        }
        let mut item = json!({"owner":format!("{:X}",h.value()),"mode":"replace","parts":parts});
        if let Some(rev) = rev {
            item["expected_rev"] = json!(rev)
        }
        (item.to_string().len() + 80 <= ops::MAX_OP_JSON_BYTES).then_some(item)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::sample;
    use super::*;

    fn inside(rings: &[Ring], [x, y]: [f64; 2]) -> bool {
        rings.iter().any(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .filter(|&(&[a, b], &[c, d])| {
                    (b > y) != (d > y) && x < a + (c - a) * (y - b) / (d - b)
                })
                .count()
                % 2
                == 1
        })
    }

    #[test]
    fn native_wipeout_uses_owner_and_keeps_area_open() {
        let mut m = sample();
        m.path.pts[1] = P(40., 27.);
        m.set("ir", "True").unwrap();
        let rings = m.mask_contours();
        assert!(inside(&rings, [-5., 7.]));
        assert!(inside(&rings, [45., 7.]));
        assert!(!inside(&rings, [12., 10.]));
        assert!(!inside(&rings, [60., 7.]));
        let item = m.graphics(Some(12));
        let masks: Vec<_> = item["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["kind"] == "wipeout")
            .collect();
        assert_eq!(item["owner"], "1B");
        assert_eq!(masks.len(), rings.len());
        for p in masks {
            assert!(p.get("color").is_none());
            let pts = p["points"].as_array().unwrap();
            assert!(pts.len() >= 3 && pts.first() != pts.last());
        }
    }
    #[test]
    fn crossing_and_touching_edges_are_separate_faces() {
        let bow = vec![[0., 0.], [8., 8.], [0., 8.], [8., 0.]];
        let rings = simple_parts(&[bow]);
        assert_eq!(rings.len(), 2);
        assert!(rings.iter().all(|r| r.len() == 3));
        assert!(inside(&rings, [4., 1.]) && inside(&rings, [4., 7.]));
        assert!(!inside(&rings, [1., 4.]));
        let mut m = sample();
        m.set("hh", 2).unwrap();
        let rings = m.mask_contours();
        assert!(rings.len() >= 2);
        assert!(inside(&rings, [5., 1.]));
    }
    #[test]
    fn narrow_wave_and_cylinder_stay_within_host_limits() {
        let mut m = sample();
        m.set("fl", 2).unwrap();
        m.style = m.style.replace("wa10", "wa1.001");
        for kind in [1, 2] {
            m.set("ft", kind).unwrap();
            let rings = m.mask_contours();
            assert!(!rings.is_empty());
            for pts in rings {
                assert!(pts.len() <= ops::MAX_GRAPHICS_MASK_POINTS);
                assert!(pts.iter().flatten().all(|v| v.is_finite()));
            }
            m.budget().unwrap();
        }
    }
    #[test]
    fn cylinder_on_grid_at_scale_100() {
        let mut m = sample();
        m.paper = 100.;
        m.set("ft", 2).unwrap();
        m.path = m
            .break_path(&[P(22500., 10500.), P(22500., 6000.)], P(24800., 7700.))
            .unwrap();
        let rings = m.mask_contours();
        assert!(inside(&rings, [21000., 8250.]));
        assert!(!inside(&rings, [21000., 10501.]));
        assert!(!inside(&rings, [21000., 5999.]));
    }

    #[test]
    fn almost_tangent_cylinder_does_not_invalidate_owner() {
        let mut m = sample();
        m.style = m.style.replace("wa10", "wa4");
        m.set("ft", 2).unwrap();
        m.set("fl", 2).unwrap();
        m.set_break_dimension("hl", 15.).unwrap();
        m.set_break_dimension("hh", 0.8).unwrap();
        m.set_break_dimension("ha", PI / 3.).unwrap();
        let rings = m.mask_contours();
        assert!(!rings.is_empty());
        assert!(rings.iter().all(|pts| pts.len() != 3 || {
            let a = P(pts[0][0], pts[0][1]);
            let b = P(pts[1][0], pts[1][1]);
            let c = P(pts[2][0], pts[2][1]);
            (b - a).dot((c - a).n()).abs() > 1e-7
        }));
    }
    #[test]
    fn collinear_end_caps_and_draw_order() {
        let m = sample();
        let mut masks = Masks {
            masks: vec![Mask::new(&m)],
            ..Default::default()
        };
        let mut parts = vec![];
        let e = Line(P(0., -10.), P(0., 30.));
        let h = Handle::new(5);
        assert!(masks.clip(h, e, &mut parts));
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["b"][1], 0.);
        assert_eq!(parts[1]["a"][1], 12.);
        masks.order.insert(h, 40);
        assert!(!masks.clip(h, e, &mut vec![]));
    }
    #[test]
    fn reverse_line_and_overlapping_collinear_masks() {
        let masks = Masks {
            masks: vec![Mask {
                owner: Handle::new(27),
                sides: vec![(P(2., 0.), P(8., 0.)), (P(10., 0.), P(4., 0.))],
            }],
            ..Default::default()
        };
        let mut parts = vec![];
        assert!(masks.clip(Handle::new(1), Line(P(15., 0.), P(-5., 0.)), &mut parts));
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["b"][0], 10.);
        assert_eq!(parts[1]["a"][0], 2.);
    }

    #[test]
    fn oblique_crossing_keeps_whole_stroke_for_native_mask() {
        let masks = Masks {
            masks: vec![Mask {
                owner: Handle::new(27),
                sides: vec![(P(10., 55.), P(110., 65.))],
            }],
            ..Default::default()
        };
        let mut parts = vec![];
        let h = Handle::new(1);
        assert!(!masks.clip(h, Line(P(0., 60.), P(260., 60.)), &mut parts));
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0]["b"][0], 260.);
        assert!(!masks.clip(h, Arc(P(6., 0.), 4., 0., TAU), &mut vec![]));
    }
}
