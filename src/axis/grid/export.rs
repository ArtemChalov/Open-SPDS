//! Экспорт массива с размерами, которые можно править штатными ручками.
//! В drawing::Shape нет DIMENSION, для них используется HostApi::add_entities.
use super::*;
use ocs_plugin_api::host::document::acadrust::{
    entities::{Dimension, DimensionAligned, DimensionAngular3Pt},
    types::Color,
    xdata::{ExtendedDataRecord, XDataValue as X},
};

fn point(p: Pt) -> Vector3 {
    Vector3::new(p[0], p[1], p[2])
}

// Размеры используют исходный стиль. Переопределения относятся только
// к данному размеру и не меняют DIMSTYLE у объектов пользователя.
fn overrides(style: &styles::Dim, k: f64, angular: bool) -> ExtendedDataRecord {
    let mut r = ExtendedDataRecord::new("ACAD");
    r.add_value(X::String("DSTYLE".into()));
    r.add_value(X::ControlString("{".into()));
    for (code, v) in [
        (140, style.height),
        (141, style.height),
        (41, style.arrow),
        (143, 1. / 25.4),
        (46, 2.),
        (43, 3.75),
        (50, PI / 4.),
        (147, 0.625),
        (42, 0.625),
        (44, 1.25),
    ] {
        r.add_value(X::Integer16(code));
        r.add_value(X::Real(v * k));
    }
    let digits = if angular {
        0
    } else if style.name == "SPDS_mm" {
        2
    } else {
        style.digits as i16
    };
    for (code, v) in [(271, digits), (77, 1), (280, 0), (73, 0)] {
        r.add_value(X::Integer16(code));
        r.add_value(X::Integer16(v));
    }
    r.add_value(X::ControlString("}".into()));
    r
}

impl Grid {
    pub(crate) fn export_parts(
        &self,
        doc: &CadDocument,
        owner: Handle,
        parts: &mut Vec<Value>,
        native: &mut Vec<E>,
        pictures: &mut picture::Pictures,
    ) -> Result<(), String> {
        for i in [1, 0] {
            for j in 0..self.rows[i].len() {
                self.member(i, j).export_parts(parts)
            }
        }
        let k = self.a().factor();
        let fonts = crate::tools::metrics::Font::for_doc(doc);
        for i in [1, 0] {
            let d = &self.dims[i];
            if !d.chain && !d.total {
                continue;
            }
            let layer = styles::layer(doc, &self.header, "dln")?;
            let angular = self.polar && i == 0;
            let style = if angular { &self.angular } else { &self.linear };
            let font = doc
                .dim_styles
                .get(&style.name)
                .and_then(|s| {
                    doc.text_styles
                        .iter()
                        .find(|t| t.handle == s.dimtxsty_handle)
                        .or_else(|| doc.text_styles.get(&s.dimtxsty))
                })
                .and_then(|s| fonts.iter().find(|f| f.name == s.name));
            let geom = picture::Geometry::new(doc, style, font, k, angular);
            let mut add = |a: f64, b: f64, distance: f64| {
                let mid = (a + b) * 0.5;
                let d = distance * k;
                // В DIMENSION зазор измеряется от нижней границы надписи.
                let label = if angular {
                    format!("{}°", style.label(b - a))
                } else {
                    style.label(b - a)
                };
                let ink = font.map_or(style.height, |f| f.label_size(&label, style.height).1);
                let gap = (ink / 2. + 0.625) * k;
                let (mut dim, pos, text) = if angular {
                    let r = self.last(1);
                    let pt = |t, r| point(offset(self.origin, self.ray(t), r));
                    (
                        Dimension::Angular3Pt(DimensionAngular3Pt::new(
                            point(self.origin),
                            pt(a, r),
                            pt(b, r),
                        )),
                        pt(a + (b - a) * 2. / 3., r + d),
                        pt(mid, r + d + gap),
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
                    let pt = |t, d| point(offset(offset(self.origin, u, t), v, d));
                    (
                        Dimension::Aligned(DimensionAligned::new(pt(a, 0.), pt(b, 0.))),
                        pt(b, d),
                        pt(mid, d + if i == 0 || self.polar { -gap } else { gap }),
                    )
                };
                dim.set_definition_point(pos);
                let base = dim.base_mut();
                base.definition_point = pos;
                base.text_middle_point = text;
                base.style_name = style.name.clone();
                base.common.owner_handle = owner;
                base.common.layer = layer.clone();
                if self.dim_color != 0 {
                    base.common.color = Color::from_index(self.dim_color as i16);
                }
                base.common
                    .extended_data
                    .add_record(overrides(style, k, angular));
                if let Some(geom) = &geom {
                    pictures.prepare(native.len(), &dim, geom, &label, ink);
                }
                native.push(E::Dimension(Box::new(dim)));
            };
            if d.chain {
                let mut a = 0.;
                for r in &self.rows[i] {
                    if r.offset > a {
                        add(a, r.offset, d.distance)
                    }
                    a = r.offset;
                }
            }
            if d.total {
                add(0., self.last(i), d.reach())
            }
        }
        Ok(())
    }
}
