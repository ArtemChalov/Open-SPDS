use super::layout::*;
use super::*;
use ocs_plugin_api::{
    dialog::{
        DialogActionResponse, DialogControl as C, DialogDef, DialogEvent, DialogResponse,
        DialogValue as V,
    },
    host::{CommandStep, InteractiveCommand, PreviewWire},
};
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{LazyLock, Mutex},
};
const APPLY: &str = "SPDS_AXIS_APPLY";
enum Pending {
    Create(Axis, String, usize),
    Edit(Axis, Axis),
}
static PENDING: LazyLock<Mutex<HashMap<u64, Pending>>> = LazyLock::new(Default::default);

enum Step {
    First,
    Second(Pt),
    Center,
    Start(Pt),
    End(Pt, Pt),
    Offset { first: String, index: usize },
}
struct Draw {
    tab: u64,
    axis: Axis,
    shown: Cell<bool>,
    styles: Vec<String>,
    step: Step,
}
fn start(host: &mut dyn HostApi, axis: Axis, step: Step) {
    host.start_interactive(Box::new(Draw {
        tab: host.tab_id(),
        styles: catalog::Catalog::load(host.document())
            .map(|c| c.styles)
            .unwrap_or_else(|_| vec![axis.style.clone()]),
        axis,
        shown: Cell::new(matches!(step, Step::Offset { .. })),
        step,
    }));
}
pub(crate) fn edit(host: &mut dyn HostApi, h: Handle) -> bool {
    let Some(axis) = load(host, h) else {
        return grid::edit(host, h);
    };
    start(host, axis, Step::First);
    true
}
pub(crate) fn dispatch(host: &mut dyn HostApi, cmd: &str) -> bool {
    if grid::dispatch(host, cmd) {
        return true;
    }
    let arc = cmd.eq_ignore_ascii_case("SPDS_ARC_AXIS");
    if arc || cmd.eq_ignore_ascii_case(crate::AXIS) {
        match fresh(host) {
            Ok(axis) => start(host, axis, if arc { Step::Center } else { Step::First }),
            Err(e) => host.push_error(&e),
        }
        return true;
    }
    if cmd.eq_ignore_ascii_case("SPDS_AXIS_EDIT")
        || cmd.eq_ignore_ascii_case("SPDS_AXIS_PROPERTIES")
    {
        if let [h] = host.selection().as_slice() {
            return edit(host, *h);
        }
    }
    if !cmd.eq_ignore_ascii_case(APPLY) {
        return false;
    }
    let Some(item) = PENDING.lock().unwrap().remove(&host.tab_id()) else {
        return true;
    };
    host.begin_undo_group(TITLE);
    let result = match &item {
        Pending::Create(axis, ..) => axis.create(host),
        Pending::Edit(old, new) => assign(host, old, &new.style).and_then(|mut m| {
            m.name = new.name.clone();
            m.both = new.both;
            update(host, &[(old.clone(), m)])
        }),
    };
    host.end_undo_group();
    if let Err(e) = result {
        host.push_error(&e);
    } else if let Pending::Create(mut axis, first, index) = item {
        axis.name = crate::tools::axes::serial(&first, index);
        if axis.validate().is_ok() {
            start(host, axis, Step::Offset { first, index });
        }
    }
    true
}
impl Draw {
    fn parse(&self, values: &crate::form::Values) -> Result<Axis, String> {
        let (Some(V::Text(name)), Some(V::Bool(both))) = (values.get("mark"), values.get("both"))
        else {
            return Err(INVALID.into());
        };
        let mut m = self.axis.clone();
        m.name = name.trim().into();
        m.both = *both;
        if let Some(V::Choice { index, .. }) = values.get("source_style") {
            m.style = self.styles.get(*index).ok_or(STALE)?.clone();
        }
        m.validate()?;
        Ok(m)
    }
    fn finish(&self, pending: Pending) -> CommandStep {
        PENDING.lock().unwrap().insert(self.tab, pending);
        CommandStep::Dispatch(APPLY.into())
    }
    fn at(&self, p: Pt) -> Option<Axis> {
        if !valid(p) {
            return None;
        }
        let mut m = self.axis.clone();
        m.points = match self.step {
            Step::First => [p, [p[0], p[1] - 40. * m.factor(), 0.]],
            Step::Second(a) => [a, p],
            Step::Center => return None,
            Step::Start(c) => {
                if norm(delta(c, p)) < 1e-6 {
                    return None;
                }
                m.bulge = (std::f64::consts::FRAC_PI_2 / 4.).tan();
                [p, offset(c, normal(delta(c, p)), 1.)]
            }
            Step::End(c, a) => {
                let dir = delta(c, p);
                if norm(dir) < 1e-8 {
                    return None;
                }
                let r = delta(c, a);
                let sweep = (angle(dir) - angle(r)).rem_euclid(std::f64::consts::TAU);
                if !(1e-8..std::f64::consts::TAU - 1e-8).contains(&sweep) {
                    return None;
                }
                m.bulge = (sweep * 0.25).tan();
                [a, offset(c, unit(dir), norm(r))]
            }
            Step::Offset { .. } if m.bulge != 0. => return m.concentric(p),
            Step::Offset { .. } => {
                let [a, b] = m.points;
                if (b[0] - p[0]).hypot(b[1] - p[1]) < 1e-8 {
                    return None;
                }
                [[a[0] + (p[0] - b[0]), a[1] + (p[1] - b[1]), 0.], p]
            }
        };
        m.validate().ok()?;
        Some(m)
    }
}
impl InteractiveCommand for Draw {
    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.shown.replace(true) {
            return None;
        }
        let title = if self.axis.handle == Handle::NULL {
            if matches!(self.step, Step::Center) {
                "Дуговая ось"
            } else {
                TITLE
            }
        } else {
            "Изменить маркер оси"
        };
        let mut form = DialogDef::new(title)
            .width(340.)
            .submit_label("ОК")
            .cancel_label("Отмена")
            .with_control(C::Text {
                id: "mark".into(),
                label: "Марка оси".into(),
                default: self.axis.name.clone(),
            })
            .with_control(C::Checkbox {
                id: "both".into(),
                label: "Маркеры с двух сторон".into(),
                default: self.axis.both,
            });
        if self.axis.handle == Handle::NULL {
            form = form.with_control(C::InfoText {
                text: format!("Стиль по умолчанию — {}", catalog::name(&self.axis.style)),
                align_h: None,
            });
        } else {
            form = form.with_control(C::Choice {
                id: "source_style".into(),
                label: "Стиль".into(),
                options: self
                    .styles
                    .iter()
                    .map(|s| catalog::name(s).into())
                    .collect(),
                default_index: self
                    .styles
                    .iter()
                    .position(|s| s == &self.axis.style)
                    .unwrap_or(0),
            });
        }
        Some(crate::form::checked(form, ""))
    }
    fn on_dialog_action(&mut self, e: DialogEvent) -> DialogActionResponse {
        crate::form::validate(e, |v| self.parse(&v))
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> CommandStep {
        let DialogResponse::Submitted(v) = r else {
            return CommandStep::Cancel;
        };
        let Ok(m) = self.parse(&v) else {
            return CommandStep::Cancel;
        };
        if m.handle != Handle::NULL {
            return self.finish(Pending::Edit(self.axis.clone(), m));
        }
        self.axis = m;
        CommandStep::NeedPoint
    }
    fn prompt(&self) -> String {
        match self.step {
            Step::Center => "Укажите центр дуговой оси",
            Step::Start(_) => "Укажите начало дуги (радиус и направление)",
            Step::End(..) => "Укажите направление конца дуги против часовой стрелки",
            Step::First => "Укажите первую точку оси",
            Step::Second(_) => "Укажите вторую точку со стороны марки",
            Step::Offset { .. } => "Укажите отступ следующей оси или нажмите Enter для завершения",
        }
        .into()
    }
    fn drafting_base(&self) -> Option<Pt> {
        match self.step {
            Step::First | Step::Center => None,
            Step::Start(c) | Step::End(c, _) => Some(c),
            Step::Second(a) => Some(a),
            Step::Offset { .. } => Some(self.axis.points[1]),
        }
    }
    fn on_cursor_move(&mut self, p: Pt) -> Vec<PreviewWire> {
        if let Step::Start(c) = self.step {
            return vec![PreviewWire::line(c, p, None)];
        }
        self.at(p).map(|m| m.wires()).unwrap_or_default()
    }
    fn on_point(&mut self, p: Pt) -> CommandStep {
        if matches!(self.step, Step::Center) {
            if valid(p) {
                self.step = Step::Start(p);
            }
            return CommandStep::NeedPoint;
        }
        let Some(m) = self.at(p) else {
            return CommandStep::NeedPoint;
        };
        match &self.step {
            Step::First => {
                self.step = Step::Second(p);
                CommandStep::NeedPoint
            }
            Step::Center => CommandStep::NeedPoint,
            Step::Start(c) => {
                self.step = Step::End(*c, p);
                CommandStep::NeedPoint
            }
            Step::End(..) | Step::Second(_) => {
                self.finish(Pending::Create(m, self.axis.name.clone(), 1))
            }
            Step::Offset { first, index } => {
                self.finish(Pending::Create(m, first.clone(), index + 1))
            }
        }
    }
    fn on_enter(&mut self) -> CommandStep {
        CommandStep::Done
    }
    fn on_undo_step(&mut self) -> Option<CommandStep> {
        self.step = match self.step {
            Step::Start(_) => Step::Center,
            Step::End(c, _) => Step::Start(c),
            Step::Second(_) => Step::First,
            _ => return None,
        };
        Some(CommandStep::NeedPoint)
    }
}
