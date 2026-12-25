use ocs_plugin_api::host::document::entities::{
    Circle, Line, Text, TextHorizontalAlignment, TextVerticalAlignment,
};
use ocs_plugin_api::host::{
    CommandStep, EntityType, InteractiveCommand, InteractiveInputKind, PreviewWire,
};

type Point = [f64; 3];

enum Step {
    Mark,
    Start,
    End(Point),
}

pub struct Axis {
    step: Step,
    mark: String,
    layer: String,
    radius: f64,
    pub style: crate::extra::style::Style,
    pub font: Option<String>,
    pub linetype: String,
    pub linetype_scale: f64,
}

impl Axis {
    pub fn new(layer: String, scale: f64) -> Self {
        Self {
            step: Step::Mark,
            mark: "1".into(),
            layer,
            style: Default::default(),
            font: None,
            radius: 5.0 * scale,
            linetype: "ByLayer".into(),
            linetype_scale: 1.0,
        }
    }

    // Марка касается начала оси снаружи. Обе точки лежат на высоте первой.
    fn geometry(&self, mut end: Point) -> Option<(Point, Point, Point)> {
        let Step::End(start) = self.step else {
            return None;
        };
        end[2] = start[2];
        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        let length = dx.hypot(dy);
        if !length.is_finite() || length < 1e-9 {
            return None;
        }
        let center = [
            start[0] - dx / length * self.radius,
            start[1] - dy / length * self.radius,
            start[2],
        ];
        Some((start, end, center))
    }
}

impl InteractiveCommand for Axis {
    fn prompt(&self) -> String {
        match self.step {
            Step::Mark => "Марка оси (1–3 буквы или цифры) <1>".into(),
            Step::Start => "Укажите начало оси со стороны марки".into(),
            Step::End(_) => "Укажите другую точку оси".into(),
        }
    }

    fn input_kind(&self) -> InteractiveInputKind {
        match self.step {
            Step::Mark => InteractiveInputKind::FreeText,
            _ => InteractiveInputKind::Point,
        }
    }

    fn on_text_input(&mut self, text: &str) -> CommandStep {
        if matches!(self.step, Step::Mark) {
            let text = text.trim();
            if text.chars().count() > 3 || !text.chars().all(char::is_alphanumeric) {
                return CommandStep::NeedPoint;
            }
            if !text.is_empty() {
                self.mark = text.into();
            }
            self.step = Step::Start;
        }
        CommandStep::NeedPoint
    }

    fn on_enter(&mut self) -> CommandStep {
        match self.step {
            Step::Mark => self.on_text_input(""),
            _ => CommandStep::Cancel,
        }
    }

    fn on_undo_step(&mut self) -> Option<CommandStep> {
        self.step = match self.step {
            Step::End(_) => Step::Start,
            Step::Start => {
                self.mark = "1".into();
                Step::Mark
            }
            Step::Mark => return Some(CommandStep::Cancel),
        };
        Some(CommandStep::NeedPoint)
    }

    fn on_cursor_move(&mut self, pt: Point) -> Vec<PreviewWire> {
        let Some((start, end, center)) = self.geometry(pt) else {
            return Vec::new();
        };
        vec![
            PreviewWire::new(vec![start, end]),
            PreviewWire::Circle {
                center,
                radius: self.radius,
                color: None,
            },
        ]
    }

    fn on_point(&mut self, pt: Point) -> CommandStep {
        if !pt.iter().all(|v| v.is_finite()) {
            return CommandStep::NeedPoint;
        }
        if matches!(self.step, Step::Start) {
            self.step = Step::End(pt);
            return CommandStep::NeedPoint;
        }
        let Some(([x, y, z], [ex, ey, _], [cx, cy, _])) = self.geometry(pt) else {
            return CommandStep::NeedPoint;
        };
        let mut line = Line::from_coords(x, y, z, ex, ey, z);
        let mut circle = Circle::from_coords(cx, cy, z, self.radius);
        let height = self.radius
            * if self.mark.chars().count() == 3 {
                0.5
            } else {
                0.7
            };
        let mut text = Text::with_value(&self.mark, circle.center).with_height(height);
        text.horizontal_alignment = TextHorizontalAlignment::Center;
        text.vertical_alignment = TextVerticalAlignment::Middle;
        text.alignment_point = Some(circle.center);
        line.common.layer.clone_from(&self.layer);
        line.common.linetype.clone_from(&self.linetype);
        line.common.linetype_scale = self.linetype_scale;
        circle.common.layer.clone_from(&self.layer);
        circle.common.linetype = "Continuous".into();
        text.common.layer.clone_from(&self.layer);
        for common in [&mut text.common, &mut line.common, &mut circle.common] {
            self.style.decorate(common);
            crate::extra::tag(common, "AXIS");
        }
        if let Some(font) = &self.font {
            text.style = font.clone();
        }
        CommandStep::CommitManyAndEnd(vec![
            EntityType::Line(line),
            EntityType::Circle(circle),
            EntityType::Text(text),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_matches_commit_on_current_layer() {
        let mut axis = Axis::new("Оси".into(), 100.0);
        axis.on_text_input(" Б2 ");
        axis.on_point([10.0, 20.0, 3.0]);
        let end = [310.0, 420.0, 0.0];
        let preview = axis.on_cursor_move(end);
        assert_eq!(
            preview[1],
            PreviewWire::Circle {
                center: [-290.0, -380.0, 3.0],
                radius: 500.0,
                color: None,
            }
        );
        let CommandStep::CommitManyAndEnd(items) = axis.on_point(end) else {
            panic!()
        };
        let [EntityType::Line(line), EntityType::Circle(circle), EntityType::Text(text)] =
            items.as_slice()
        else {
            panic!()
        };
        assert_eq!(line.end.z, 3.0);
        assert_eq!(circle.center.x, -290.0);
        assert_eq!(circle.center.y, -380.0);
        assert_eq!(text.alignment_point, Some(circle.center));
        assert_eq!(text.value, "Б2");
        assert!(items.iter().all(|e| e.common().layer == "Оси"));
    }

    #[test]
    fn invalid_mark_and_coincident_points_do_not_commit() {
        let mut axis = Axis::new("0".into(), 1.0);
        axis.on_text_input("1234");
        assert_eq!(axis.input_kind(), InteractiveInputKind::FreeText);
        axis.on_enter();
        assert_eq!(axis.input_kind(), InteractiveInputKind::Point);
        axis.on_point([0.0; 3]);
        assert!(axis.on_cursor_move([0.0; 3]).is_empty());
        assert!(matches!(
            axis.on_point([0.0, 0.0, 7.0]),
            CommandStep::NeedPoint
        ));
        axis.on_undo_step();
        assert!(axis.on_cursor_move([10.0; 3]).is_empty());
        assert!(matches!(axis.on_enter(), CommandStep::Cancel));
    }
}
