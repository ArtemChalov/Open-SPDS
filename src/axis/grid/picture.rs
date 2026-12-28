//! Представление DIMENSION в координатах чертежа. Размер остаётся
//! редактируемым, все примитивы принадлежат только его блоку.
use super::*;
mod anonymous;
use anonymous::Blocks;
use ocs_plugin_api::host::{
    document::acadrust::{
        entities::{Arc, AttachmentPoint, Dimension, Insert, Line, MText, Point, Solid},
        tables::DimStyle,
        types::{Color, LineWeight, Transparency, Vector3 as V},
    },
    LayerConfig, TableOperation,
};

fn direction(a: f64) -> V {
    V::new(a.cos(), a.sin(), 0.)
}

fn bearing(v: V) -> f64 {
    v.y.atan2(v.x)
}

fn line(p: V, q: V, weight: i16) -> E {
    let mut l = Line::from_points(p, q);
    l.common.line_weight = LineWeight::from_value(weight);
    E::Line(l)
}

fn arrow(tip: V, base: V, axis: V) -> E {
    let half = V::new(-axis.y, axis.x, 0.) / 6.;
    E::Solid(Solid::new(base + half, base - half, tip, tip))
}

pub(super) struct Geometry<'a> {
    font: &'a Font,
    height: f64,
    style: &'a DimStyle,
    scale: f64,
    size: f64,
    tick: Option<&'a str>,
}

impl<'a> Geometry<'a> {
    pub(super) fn new(
        doc: &'a CadDocument,
        style: &styles::Dim,
        font: Option<&'a Font>,
        scale: f64,
        angular: bool,
    ) -> Option<Self> {
        let s = doc.dim_styles.get(&style.name)?;
        let font = font?;
        // Для подстилей, особых единиц, подавленных линий и нестандартных
        // стрелок оставляем построение редактору. Сами стили не меняем.
        let family = if angular { "$2" } else { "$0" };
        if !supported(s, angular)
            || doc.dim_styles.get(&format!("{}{family}", s.name)).is_some()
            || doc.text_styles.get(&font.name)?.height > 0.
            || ["0", "Defpoints"]
                .iter()
                .any(|name| doc.layers.get(name).is_some_and(|l| l.is_locked()))
        {
            return None;
        }
        let tick = if style.ticks {
            let b = doc.block_records.get("_Oblique")?;
            if angular
                || (!s.dimblk.is_null() && s.dimblk != b.handle)
                || (!s.dimblk_name.is_empty() && !s.dimblk_name.eq_ignore_ascii_case(&b.name))
            {
                return None;
            }
            Some(b.name.as_str())
        } else if s.dimblk.is_null() && s.dimblk_name.is_empty() {
            None
        } else {
            return None;
        };
        Some(Self {
            style: s,
            font,
            height: style.height * scale,
            scale,
            size: style.arrow * scale,
            tick,
        })
    }

    fn text(&self, dim: &Dimension, label: &str, ink: f64) -> MText {
        let value = if self.style.name == "SPDS_mm" {
            label.to_owned()
        } else {
            format!("\\A1;{}", label.replace('°', r"\U+00B0"))
        };
        let mut text = MText::with_value(value, dim.base().text_middle_point)
            .with_height(self.height)
            .with_width(0.);
        text.style = self.font.name.clone();
        text.attachment_point = AttachmentPoint::MiddleCenter;
        // MTEXT хранит габариты видимых штрихов без боковых полей набора.
        text.extents_width = self.font.measure(label, self.height).width;
        text.extents_height = ink * self.scale;
        if self.style.dimtfill == 1 {
            text.background_fill_flags = 3;
            text.background_scale = 1.1;
            text.background_color = Color::from_true_color_value(0xc8c8c8);
        }
        text
    }

    fn extension(&self, p: V, q: V) -> E {
        let v = (q - p).normalize() * self.scale;
        line(p + v * 0.625, q + v * 1.25, self.style.dimlwe)
    }

    fn draw(&self, dim: &Dimension, mut text: MText) -> Option<Vec<E>> {
        let size = self.size;
        let mut out = Vec::with_capacity(10);
        let mut points = Vec::with_capacity(4);
        let rotation = match dim {
            Dimension::Aligned(d) => {
                let (a, b) = (d.first_point, d.second_point);
                let u = (b - a).normalize();
                let q = d.definition_point;
                let p = a + (q - b);
                if a.distance(&b) <= 2. * size + text.extents_width || b.distance(&q) < 1e-8 {
                    return None;
                }
                out.push(self.extension(a, p));
                out.push(self.extension(b, q));
                if let Some(name) = self.tick {
                    let extra = u * (2. * self.scale);
                    out.push(line(p - extra, q + extra, self.style.dimlwd));
                    for (at, dir) in [(p, -u), (q, u)] {
                        out.push(E::Insert(
                            Insert::new(name, at)
                                .with_uniform_scale(size)
                                .with_rotation(bearing(dir).rem_euclid(TAU)),
                        ));
                    }
                } else {
                    let arm = u * size;
                    out.push(line(p + arm, q - arm, self.style.dimlwd));
                    out.push(arrow(p, p + arm, arm));
                    out.push(arrow(q, q - arm, arm));
                }
                points.extend([a, b, q]);
                bearing(u)
            }
            Dimension::Angular3Pt(d) if self.tick.is_none() => {
                // У полярного массива углы возрастают по часовой стрелке.
                // Для ARC идём от второго луча к первому. Длина стрелки
                // измеряется по хорде от вершины до середины основания.
                let o = d.angle_vertex;
                let (a, b) = (d.second_point, d.first_point);
                let r = o.distance(&d.definition_point);
                let start = bearing(a - o);
                let span = (bearing(b - o) - start).rem_euclid(TAU);
                if r <= size || span > PI + 1e-9 || r <= o.distance(&a) {
                    return None;
                }
                let trim = 2. * (size / (2. * r)).asin();
                if (span - 2. * trim) * r <= text.extents_width {
                    return None;
                }
                let end = start + span;
                let at = |angle| o + direction(angle) * r;
                out.push(self.extension(a, at(start)));
                out.push(self.extension(b, at(end)));
                let mut arc = Arc::from_center_radius_angles(
                    o,
                    r,
                    (start + trim).rem_euclid(TAU),
                    (end - trim).rem_euclid(TAU),
                );
                arc.common.line_weight = LineWeight::from_value(self.style.dimlwd);
                out.push(E::Arc(arc));
                for (tip, base) in [(at(start), at(start + trim)), (at(end), at(end - trim))] {
                    out.push(arrow(tip, base, tip - base));
                }
                points.extend([o, a, b, d.definition_point]);
                start + span * 0.5 - PI * 0.5
            }
            _ => return None,
        };
        let rotation = rotation.rem_euclid(PI);
        text.rotation = if rotation > PI * 0.5 + 1e-10 {
            rotation - PI
        } else {
            rotation
        };
        out.push(E::MText(Box::new(text)));
        for p in points {
            let mut point = Point::at(p);
            point.common.layer = "Defpoints".into();
            out.push(E::Point(point));
        }
        for e in &mut out {
            let c = e.common_mut();
            c.color = Color::ByBlock;
            c.transparency = Transparency::ByBlock;
            c.owner_handle = dim.base().common.owner_handle;
        }
        Some(out)
    }
}

fn supported(s: &DimStyle, angular: bool) -> bool {
    let units = if angular {
        s.dimaunit == 0 && s.dimadec <= 0
    } else {
        s.dimlunit == 2 && s.dimlfac == 1. && s.dimrnd == 0. && s.dimdsep == 46
    };
    (s.name.eq_ignore_ascii_case("Standard") || s.name == "SPDS_mm")
        && units
        && !s.dimse1
        && !s.dimse2
        && !s.dimsd1
        && !s.dimsd2
        && !s.dimfxlon
        && !s.dimsah
        && s.dimtsz == 0.
        && !s.dimtxtdirection
        && !s.dimalt
        && !s.dimtol
        && !s.dimlim
        && s.dimjust == 0
        && s.dimpost.is_empty()
        && s.dimclrd == 0
        && s.dimclre == 0
        && s.dimclrt == 0
        && s.dimtfill <= 1
        && s.dimclrd_true_color.is_none()
        && s.dimclre_true_color.is_none()
        && s.dimclrt_true_color.is_none()
}

#[derive(Default)]
pub(crate) struct Pictures(Vec<(usize, Vec<E>)>);

impl Pictures {
    pub(super) fn prepare(
        &mut self,
        index: usize,
        dim: &Dimension,
        geom: &Geometry,
        label: &str,
        ink: f64,
    ) {
        let text = geom.text(dim, label, ink);
        if let Some(entities) = geom.draw(dim, text) {
            self.0.push((index, entities));
        }
    }

    // API 108 резервирует имена *D за редактором. Для каждого размера
    // создаём отдельное определение и никогда не меняем существующие.
    pub(crate) fn create(self, host: &mut dyn HostApi, native: &mut [E]) -> Result<Blocks, String> {
        if self.0.is_empty() {
            return Ok(Blocks::default());
        }
        if !host.document().layers.contains("Defpoints") {
            host.table_operation(TableOperation::LayerCreate {
                config: LayerConfig {
                    name: "Defpoints".into(),
                    plottable: Some(false),
                    ..Default::default()
                },
            })?;
        }
        let mut blocks = Blocks::default();
        let occupied: std::collections::HashSet<_> = host
            .document()
            .block_records
            .iter()
            .map(|r| r.name.to_ascii_uppercase())
            .collect();
        let mut n = 0;
        for (index, members) in self.0 {
            let E::Dimension(d) = &mut native[index] else {
                unreachable!()
            };
            let name = loop {
                n += 1;
                let name = format!("_SPDS_DIM_{n}");
                if !occupied.contains(&name) {
                    break name;
                }
            };
            let count = members.len();
            let ids = host.add_entities(members);
            let result = if ids.len() == count && ids.iter().all(|h| !h.is_null()) {
                host.table_operation(TableOperation::BlockCreate {
                    name: name.clone(),
                    entities: ids.clone(),
                    base_point: [0.; 3],
                    erase_originals: true,
                    description: None,
                })
            } else {
                Err("Не удалось добавить графику размера.".to_owned())
            };
            if let Err(e) = result {
                host.remove_entities(ids.into_iter().filter(|h| !h.is_null()).collect());
                blocks.remove(host);
                return Err(e);
            }
            d.base_mut().block_name = name.clone();
            blocks.0.push((index, name));
        }
        Ok(blocks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ocs_plugin_api::host::document::acadrust::entities::{
        DimensionAligned, DimensionAngular3Pt,
    };

    fn geometry<'a>(style: &'a DimStyle, font: &'a Font, scale: f64) -> Geometry<'a> {
        Geometry {
            style,
            font,
            height: 2.5 * scale,
            size: 2.5 * scale,
            scale,
            tick: None,
        }
    }

    #[test]
    fn rotated_chain_trims_to_bases_and_extends_past_ticks() {
        let style = DimStyle::standard();
        let font = Font::standard();
        for k in [1., 25., 100.] {
            let mut geom = geometry(&style, &font, k);
            let u = direction(PI / 6.);
            let v = V::new(u.y, -u.x, 0.);
            let a = V::new(124., -800., 0.);
            let b = a + u * 5000.;
            let p = a + v * (20. * k);
            let q = b + v * (20. * k);
            let mut dim = Dimension::Aligned(DimensionAligned::new(a, b));
            dim.set_definition_point(q);
            let parts = geom.draw(&dim, MText::new()).unwrap();
            let (E::Line(ext), E::Line(body), E::Solid(head)) = (&parts[0], &parts[2], &parts[3])
            else {
                panic!()
            };
            assert!(ext.start.distance(&(a + v * (0.625 * k))) < 1e-8);
            assert!(ext.end.distance(&(p + v * (1.25 * k))) < 1e-8);
            assert!(body.start.distance(&(p + u * geom.size)) < 1e-8);
            assert!(body.end.distance(&(q - u * geom.size)) < 1e-8);
            assert!(head.third_corner.distance(&p) < 1e-8);
            assert!(
                (head.first_corner.distance(&head.second_corner) - geom.size / 3.).abs() < 1e-8
            );
            geom.tick = Some("_Oblique");
            let parts = geom.draw(&dim, MText::new()).unwrap();
            let (E::Line(body), E::Insert(tick)) = (&parts[2], &parts[3]) else {
                panic!()
            };
            assert!(body.start.distance(&(p - u * (2. * k))) < 1e-8);
            assert!(body.end.distance(&(q + u * (2. * k))) < 1e-8);
            assert!(direction(tick.rotation).distance(&(-u)) < 1e-8);
            assert_eq!(tick.x_scale(), geom.size);
        }
    }

    #[test]
    fn arc_crossing_zero_ends_on_arrow_chords() {
        let style = DimStyle::standard();
        let font = Font::standard();
        let geom = geometry(&style, &font, 50.);
        let o = V::new(-200., 300., 0.);
        let a = direction(-PI / 6.);
        let b = direction(PI / 6.);
        let mut d =
            Dimension::Angular3Pt(DimensionAngular3Pt::new(o, o + b * 4000., o + a * 4000.));
        d.set_definition_point(o + V::UNIT_X * 5000.);
        let parts = geom.draw(&d, MText::new()).unwrap();
        let E::Arc(arc) = &parts[2] else { panic!() };
        assert!(arc.start_angle > arc.end_angle);
        for (i, p) in [(3, arc.start_point()), (4, arc.end_point())] {
            let E::Solid(head) = &parts[i] else { panic!() };
            assert!(p.distance(&((head.first_corner + head.second_corner) * 0.5)) < 1e-8);
            assert!((p.distance(&head.third_corner) - geom.size).abs() < 1e-8);
        }
        assert_eq!(
            parts
                .iter()
                .filter(|e| e.common().layer == "Defpoints")
                .count(),
            4
        );
    }

    #[test]
    fn unsupported_style_or_cramped_dimension_keeps_host_layout() {
        let mut style = DimStyle::standard();
        assert!(supported(&style, false));
        style.dimse1 = true;
        assert!(!supported(&style, false));
        style.dimse1 = false;
        let font = Font::standard();
        let geom = geometry(&style, &font, 100.);
        let mut d = Dimension::Aligned(DimensionAligned::new(V::ZERO, V::UNIT_X * 500.));
        d.set_definition_point(V::new(500., -2000., 0.));
        assert!(geom.draw(&d, MText::new()).is_none());
    }
}
