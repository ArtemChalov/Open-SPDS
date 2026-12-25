//! Обычные DWG-мультивыноски с именованным блоком стрелки отметки.
use super::*;
use ocs_plugin_api::host::document::acadrust::entities::{LeaderContentType, MultiLeader};

const ARROW: &str = "стрелка отметки";

pub(crate) struct Native {
    pub tip: Vector3,
    pub elbow: Vector3,
    pub text: Vector3,
    pub height: f64,
    pub metres: f64,
    digits: usize,
}

pub(crate) fn arrow(host: &dyn HostApi) -> Option<Handle> {
    host.document()
        .block_records
        .iter()
        .find(|b| !b.flags.is_xref && b.name.to_lowercase() == ARROW)
        .map(|b| b.handle)
}

impl Native {
    pub(crate) fn read(m: &MultiLeader, arrow: Option<Handle>) -> Option<Self> {
        let c = &m.context;
        if arrow.is_none()
            || m.arrowhead_handle != arrow
            || m.content_type != LeaderContentType::MText
            || !c.has_text_contents
            || c.text_height <= 0.
            || !c.text_height.is_finite()
        {
            return None;
        }
        let [root] = c.leader_roots.as_slice() else {
            return None;
        };
        let [line] = root.lines.as_slice() else {
            return None;
        };
        let tip = *line.points.first()?;
        if [tip, c.text_location, root.connection_point]
            .iter()
            .any(|v| !series::valid([v.x, v.y, v.z]))
        {
            return None;
        }
        let text = c
            .text_string
            .trim()
            .replace(['−', '–'], "-")
            .replace(',', ".");
        let (whole, decimal) = text.trim_start_matches('±').split_once('.')?;
        let integer = whole.strip_prefix(['+', '-']).unwrap_or(whole);
        if integer.is_empty()
            || !(1..=4).contains(&decimal.len())
            || !integer
                .bytes()
                .chain(decimal.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let metres = text.trim_start_matches('±').parse::<f64>().ok()?;
        if metres.abs() > 1e9 {
            return None;
        }
        Some(Self {
            tip,
            elbow: root.connection_point,
            text: c.text_location,
            height: c.text_height,
            metres,
            digits: decimal.len(),
        })
    }

    pub(crate) fn align(
        &self,
        m: &mut MultiLeader,
        x: f64,
        zero: Option<f64>,
        font: Option<&Font>,
    ) {
        if let Some(y) = zero {
            let factor = 10_f64.powi(self.digits as i32);
            let rounded = ((self.tip.y - y) * factor / 1000.).round() / factor;
            let number = if rounded == 0. { 0. } else { rounded };
            let text = format!("{number:+.*}", self.digits).replace('.', ",");
            let c = &mut m.context;
            // При привязке текста к дальнему краю изменяется длина полки.
            if let Some(font) = font {
                let sign = c.leader_roots[0].direction.x.signum();
                if (sign > 0. && c.text_attachment_point == Anchor::TopRight
                    || sign < 0. && c.text_attachment_point == Anchor::TopLeft)
                    && c.text_rotation.sin().abs() < 1e-5
                {
                    let dx = sign
                        * (font.measure(&text, self.height).width
                            - font.measure(&c.text_string, self.height).width);
                    c.text_location.x += dx;
                    if sign < 0. {
                        c.content_base_point.x += dx;
                    }
                }
            }
            c.text_string = text;
        } else {
            m.translate(Vector3::new(x - self.tip.x, 0., 0.));
        }
    }
}

/// Используем только плоский образец с прямой стойкой. Храним его дескриптор
/// внутри команды, чтобы не переносить объекты и ссылки между документами.
#[derive(Clone, Copy, Debug)]
pub(super) struct Template {
    id: Handle,
    rise: f64,
    // Постоянная часть длины полки в мм на бумаге, без ширины текста.
    margin: f64,
    landing: f64,
    gap: f64,
    height: f64,
    scale: f64,
}

use super::series::Format;
use crate::tools::metrics::Font;
use ocs_plugin_api::host::document::acadrust::entities::multileader::TextAttachmentPointType as Anchor;

impl Template {
    pub(super) fn find(host: &dyn HostApi, fonts: &[Font]) -> Option<(Self, Format)> {
        let doc = host.document();
        let arrow = arrow(host)?;
        doc.model_space_entities()
            .filter_map(|e| {
                let E::MultiLeader(m) = e else { return None };
                let mark = Native::read(m, Some(arrow))?;
                let c = &m.context;
                let root = &c.leader_roots[0];
                let scale = c.scale_factor;
                let rise = (mark.elbow.y - mark.tip.y) / scale;
                let height = mark.height / scale;
                let reach = (mark.text.x - mark.elbow.x).abs() / scale;
                if !(0.01..=100000.).contains(&scale)
                    || !(0.01..=1000.).contains(&height)
                    || !(0.1..=1000.).contains(&rise)
                    || !(0.1..=10000.).contains(&reach)
                    || (mark.elbow.x - mark.tip.x).abs() > 1e-5 * scale
                    || root.direction.y.abs() > 1e-5
                    || !(0.0..=reach).contains(&(root.landing_distance / scale))
                    || !(0.0..=10.).contains(&((mark.text.y - mark.elbow.y) / mark.height))
                    || root.lines[0].points.len() != 1
                    || !c.text_rotation.is_finite()
                    || c.text_rotation.sin().abs() > 1e-5
                    || c.text_rotation.cos() < 0.
                    || !m.enable_dogleg
                    || !m.enable_landing
                    || !matches!(c.text_attachment_point, Anchor::TopLeft | Anchor::TopRight)
                    || doc
                        .layers
                        .get(&m.common.layer)
                        .is_some_and(|l| !l.is_visible())
                {
                    return None;
                }
                let style = c.text_style_handle.or(m.text_style_handle)?;
                let name = &doc.text_styles.iter().find(|s| s.handle == style)?.name;
                let font = fonts.iter().find(|f| f.name == *name)?.clone();
                let format = Format {
                    height,
                    font,
                    link: None,
                    digits: mark.digits,
                };
                let width = format.font.measure(&c.text_string, mark.height).width;
                let template = Self {
                    id: m.common.handle,
                    rise,
                    margin: reach - width / scale,
                    landing: root.landing_distance / scale,
                    gap: (mark.text.y - mark.elbow.y) / scale,
                    height,
                    scale,
                };
                Some((
                    (
                        mark.metres != 0.,
                        root.direction.x < 0.,
                        m.common.handle.value(),
                    ),
                    template,
                    format,
                ))
            })
            .min_by_key(|v| v.0)
            .map(|(_, t, f)| (t, f))
    }

    pub(super) fn scale(self) -> f64 {
        self.scale
    }

    pub(super) fn geometry(
        self,
        start: Pt,
        tip: Pt,
        up: bool,
        format: &Format,
        scale: f64,
        value: String,
    ) -> Level {
        let [x, y, _] = tip;
        let sign = (x - start[0]).signum();
        let height = format.height * scale;
        let width = (self.margin * scale + format.font.measure(&value, height).width)
            .max(self.landing * scale + height);
        let rise = self.rise * scale;
        let shelf = if up {
            y + rise
        } else {
            y - rise - height * (self.gap / self.height + 0.5)
        };
        let wing = 1.6 * scale;
        let side = if up { wing } else { -wing };
        Level {
            handle: Handle::NULL,
            plan: false,
            auto: false,
            lines: vec![
                [[start[0], y], [x + 2. * scale * sign, y]],
                [[x, y], [x, shelf]],
                [[x, shelf], [x + sign * width, shelf]],
                [[x, y], [x - wing, y + side]],
                [[x, y], [x + wing, y + side]],
            ],
            labels: vec![Label {
                value,
                height,
                center: [x + sign * width * 0.5, shelf + height * 0.5],
            }],
        }
    }

    pub(super) fn place(
        self,
        host: &mut dyn HostApi,
        level: Level,
        z: f64,
        format: &Format,
        scale: f64,
    ) -> Result<(), String> {
        let Some(E::MultiLeader(source)) = host.document().get_entity(self.id) else {
            return Err("Образец отметки удалён.".into());
        };
        let layer = source.common.layer.clone();
        if host
            .document()
            .layers
            .get(&layer)
            .is_some_and(|l| l.is_locked() || !l.is_visible())
        {
            return Err("Слой образца заблокирован или скрыт.".into());
        }
        let mut m = source.clone();
        format.font.ensure(host)?;
        let doc = host.document();
        let font = doc
            .text_styles
            .get(&format.font.name)
            .ok_or("Не найден стиль текста.")?
            .handle;
        let c = &mut m.context;
        let point = |[x, y]: XY| Vector3::new(x, y, z);
        let [a, b] = level.lines[0].map(point);
        let [tip, elbow] = level.lines[1].map(point);
        let end = point(level.lines[2][1]);
        let dir = (end.x - tip.x).signum();
        let anchor = if dir > 0. {
            Anchor::TopRight
        } else {
            Anchor::TopLeft
        };
        let ratio = scale / self.scale;
        // Не копируем владельца, словари аннотаций, реакторы и XData исходника.
        let source_color = m.common.color.clone();
        let source_weight = m.common.line_weight;
        m.common = Default::default();
        m.common.layer = layer.clone();
        m.common.color = source_color;
        m.common.line_weight = source_weight;
        m.text_style_handle = Some(font);
        m.text_attachment_point = anchor;
        c.text_style_handle = Some(font);
        c.text_attachment_point = anchor;
        c.scale_factor = scale;
        if (ratio - 1.).abs() > 1e-9 {
            c.scale_handle = None;
        }
        c.arrowhead_size *= ratio;
        c.landing_gap *= ratio;
        c.text_height = level.labels[0].height;
        c.text_width = 0.;
        c.text_string = level.labels[0].value.clone();
        c.text_location = Vector3::new(end.x, elbow.y + c.text_height * self.gap / self.height, z);
        c.content_base_point = Vector3::new(
            if dir > 0. {
                elbow.x + self.landing * scale
            } else {
                end.x - c.landing_gap
            },
            elbow.y,
            z,
        );
        c.base_point = c.content_base_point;
        let root = &mut c.leader_roots[0];
        root.connection_point = elbow;
        root.direction = Vector3::new(dir, 0., 0.);
        root.landing_distance = self.landing * scale;
        root.break_points.clear();
        let line = &mut root.lines[0];
        line.points = vec![tip];
        line.break_points.clear();
        line.break_infos.clear();
        line.break_info_count = 0;
        let mut baseline = Line::from_coords(a.x, a.y, z, b.x, b.y, z);
        baseline.common.layer = layer;
        baseline.common.color = m.common.color.clone();
        baseline.common.line_weight = m.common.line_weight;
        let ids = host.add_entities(vec![E::Line(baseline), E::MultiLeader(m)]);
        if ids.len() != 2 || ids.iter().any(|id| id.is_null()) {
            for id in ids.into_iter().filter(|id| !id.is_null()) {
                host.remove_entity(id);
            }
            return Err("Не удалось создать линию уровня и мультивыноску.".into());
        }
        host.set_dirty();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> MultiLeader {
        let mut m = MultiLeader::with_text(
            "+0,000",
            Vector3::new(110., 65., 0.),
            vec![Vector3::new(2., 0., 0.)],
        );
        m.context.leader_roots[0].connection_point = Vector3::new(2., 30., 0.);
        m.context.text_height = 30.;
        m.arrowhead_handle = Some(Handle::new(63));
        m
    }

    #[test]
    fn only_numeric_height_with_the_right_arrow_and_one_leader() {
        let mut m = example();
        let arrow = m.arrowhead_handle;
        assert!(Native::read(&m, arrow).is_some());
        assert!(Native::read(&m, None).is_none());
        assert!(Native::read(&m, Some(Handle::new(9))).is_none());
        for text in ["низ плиты", "±0.00000", "−5,250 м", "1e3", "1,5,0"] {
            m.context.text_string = text.into();
            assert!(Native::read(&m, arrow).is_none());
        }
        m.context.text_string = "−0,480".into();
        assert_eq!(Native::read(&m, arrow).unwrap().metres, -0.48);
        m.add_leader_root();
        assert!(Native::read(&m, arrow).is_none());
    }

    #[test]
    fn native_alignment_and_height_use_distinct_coordinates() {
        let mut m = example();
        let mark = Native::read(&m, m.arrowhead_handle).unwrap();
        mark.align(&mut m, 52., None, None);
        let shifted = Native::read(&m, m.arrowhead_handle).unwrap();
        assert_eq!(shifted.tip, Vector3::new(52., 0., 0.));
        assert_eq!(shifted.elbow.x, 52.);
        assert_eq!(shifted.text.x, 160.);
        shifted.align(&mut m, 0., Some(15.), None);
        assert_eq!(m.context.text_string, "-0,015");
        assert_eq!(m.context.leader_roots[0].lines[0].points[0], shifted.tip);
        shifted.align(&mut m, 0., Some(0.1), None);
        assert_eq!(m.context.text_string, "+0,000");
    }
}
