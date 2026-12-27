use super::export::{paper_scale, primitive, Point};
use super::*;
use crate::tools::metrics::Font;
use ocs_plugin_api::drawing::Shape;

// Независимый предпросмотр не меняет вкладку, даже для строки другого листа.
pub(super) fn render(doc: &Document, id: Handle) -> Option<(String, [f64; 4])> {
    let e = doc.get_entity(id)?;
    let g = display::spds_graphics(&Default::default(), None, doc, e, None)?;
    let scale = paper_scale(doc, e, &g).ok()?;
    let mut strokes = vec![];
    let mut labels = vec![];
    let mut filled = BTreeSet::new();
    if g["mode"] == "append" {
        if let E::LwPolyline(l) = e {
            let mut line = vec![];
            for (i, v) in l.vertices.iter().enumerate() {
                let a = P(v.location.x, v.location.y);
                line.push(a.pt(0.));
                let Some(next) = l
                    .vertices
                    .get(i + 1)
                    .or_else(|| l.vertices.first().filter(|_| l.is_closed))
                else {
                    break;
                };
                if v.bulge.abs() > 1e-8 {
                    let b = P(next.location.x, next.location.y);
                    let center = (a + b) * 0.5 + (b - a).n() * ((1. / v.bulge - v.bulge) * 0.25);
                    let prev = a - center;
                    let rotation = prev.ang();
                    for i in 1..48 {
                        let p = center
                            + P::at(rotation + 4. * v.bulge.atan() * i as f64 / 48.) * prev.len();
                        line.push(p.pt(0.));
                    }
                }
            }
            if l.is_closed {
                line.push(*line.first()?);
            }
            strokes.push(line);
        }
    }
    for p in g["parts"].as_array()? {
        if p["kind"] == "wipeout" {
            continue;
        }
        match primitive(p, scale).ok()? {
            Some(Shape::Line { start, end }) => strokes.push(vec![start, end]),
            Some(Shape::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            }) => strokes.push(
                (0..=24)
                    .map(|i| {
                        let a = (start_deg + (end_deg - start_deg) * i as f64 / 24.).to_radians();
                        [
                            center[0] + radius * a.cos(),
                            center[1] + radius * a.sin(),
                            0.,
                        ]
                    })
                    .collect(),
            ),
            Some(Shape::Circle { center, radius, .. }) => strokes.push(
                (0..=48)
                    .map(|i| {
                        let a = std::f64::consts::TAU * i as f64 / 48.;
                        [
                            center[0] + radius * a.cos(),
                            center[1] + radius * a.sin(),
                            0.,
                        ]
                    })
                    .collect(),
            ),
            Some(Shape::Polyline {
                vertices, closed, ..
            }) => {
                let mut path = vertices
                    .iter()
                    .map(|p| [p[0], p[1], 0.])
                    .collect::<Vec<_>>();
                if closed {
                    path.push(*path.first()?);
                }
                strokes.push(path);
            }
            Some(Shape::Hatch { loops, .. }) => {
                for ring in loops {
                    filled.insert(strokes.len());
                    strokes.push(ring);
                }
            }
            Some(Shape::Text {
                at,
                value,
                height,
                rotation_deg,
                style,
                anchor,
                width_factor,
                ..
            }) => labels.push((at, value, height, rotation_deg, anchor, style, width_factor)),
            _ => {}
        }
    }
    let (mut x, mut y, mut a, mut b) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for p in strokes.iter().flatten().chain(labels.iter().map(|l| &l.0)) {
        x = x.min(p[0]);
        y = y.min(p[1]);
        a = a.max(p[0]);
        b = b.max(p[1]);
    }
    for (p, value, h, ..) in &labels {
        let w = h * value.chars().count() as f64;
        x = x.min(p[0] - w);
        a = a.max(p[0] + w);
        y = y.min(p[1] - h);
        b = b.max(p[1] + h);
    }
    let k = (590. / (a - x)).min(102. / (b - y));
    if !k.is_finite() || k <= 0. {
        return None;
    }
    let pos = |p: Point| {
        (
            320. + (p[0] - (x + a) / 2.) * k,
            60. - (p[1] - (y + b) / 2.) * k,
        )
    };
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="120" viewBox="0 0 640 120"><rect width="640" height="120" fill="#192633"/>"##,
    );
    for (i, stroke) in strokes.into_iter().enumerate() {
        let pts = stroke
            .into_iter()
            .map(|p| {
                let (x, y) = pos(p);
                format!("{x:.2},{y:.2}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        if filled.contains(&i) {
            svg.push_str(&format!(r##"<polygon points="{pts}" fill="#c0d8e9"/>"##));
        } else {
            svg.push_str(&format!(
                r##"<polyline points="{pts}" stroke="#c0d8e9" stroke-width="1.2" fill="none"/>"##
            ));
        }
    }
    let fonts = Font::for_doc(doc);
    for (p, value, h, rot, anchor, style, factor) in labels {
        let mut font = fonts
            .iter()
            .find(|f| f.name == style)
            .cloned()
            .or_else(|| fonts.first().cloned())?;
        font.factor = factor;
        let width = font.measure(&value, h).advance;
        let dx = if anchor.ends_with("left") {
            width / 2.
        } else if anchor.ends_with("right") {
            -width / 2.
        } else {
            0.
        };
        let dy = if anchor.starts_with("top") {
            -h / 2.
        } else if anchor.starts_with("bottom") || anchor.starts_with("baseline") {
            h / 2.
        } else {
            0.
        };
        let (sin, cos) = rot.to_radians().sin_cos();
        // Встроенный SVG-рендерер не обязан поддерживать системные шрифты.
        for wire in font.preview_text(&value, [dx, dy, 0.], h) {
            if let PreviewWire::Polyline { points, .. } = wire {
                let pts = points
                    .into_iter()
                    .map(|[u, v, _]| {
                        let (x, y) = pos([p[0] + cos * u - sin * v, p[1] + sin * u + cos * v, 0.]);
                        format!("{x:.2},{y:.2}")
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                svg.push_str(&format!(
                    r##"<polyline points="{pts}" stroke="#6cc5ff" stroke-width="1" fill="none"/>"##
                ));
            }
        }
        if svg.len() > 256_000 {
            break;
        }
    }
    svg.push_str("</svg>");
    let pad = (a - x).max(b - y) * 0.18;
    Some((svg, [x - pad, y - pad, a + pad, b + pad]))
}
