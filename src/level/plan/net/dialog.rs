use super::*;
use ocs_plugin_api::dialog::{DialogActionResponse, DialogEvent};
use std::sync::LazyLock;
const APPLY: &str = "SPDS_LEVEL_PLAN_NET_APPLY";
static PENDING: LazyLock<Mutex<HashMap<u64, (Plan, Plan)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
struct Draw {
    tab: u64,
    initial: Plan,
    shown: Cell<bool>,
    ready: Option<Plan>,
}
pub(crate) fn start(host: &mut dyn HostApi, old: Option<Plan>) {
    let initial = match old.map(Ok).unwrap_or_else(|| fresh(host)) {
        Ok(m) => m,
        Err(e) => {
            host.push_error(&e);
            return;
        }
    };
    host.start_interactive(Box::new(Draw {
        tab: host.tab_id(),
        initial,
        shown: Cell::new(false),
        ready: None,
    }));
}
pub(crate) fn dispatch(host: &mut dyn HostApi, cmd: &str) -> bool {
    if cmd.eq_ignore_ascii_case(PREFIX) {
        start(host, None);
        return true;
    }
    if !cmd.eq_ignore_ascii_case(APPLY) {
        return false;
    }
    let Some((old, m)) = PENDING.lock().unwrap().remove(&host.tab_id()) else {
        return true;
    };
    host.begin_undo_group(TITLE);
    let result = if old.handle == Handle::NULL {
        m.create(host)
    } else {
        update(host, &[(old, m)])
    };
    host.end_undo_group();
    if let Err(e) = result {
        host.push_error(&e);
    }
    true
}
impl Draw {
    fn input(&self) -> String {
        let m = &self.initial;
        let digits = m.format.digits;
        let s = format!("{:.*}", digits, m.value);
        if s.parse::<f64>() == Ok(m.value) {
            s
        } else {
            m.value.to_string()
        }
        .replace('.', ",")
    }
    fn parse(&self, v: &crate::form::Values) -> Result<Plan, String> {
        let mut m = self.initial.clone();
        let (Some(V::Text(raw)), Some(V::Choice { index, .. }), Some(V::Bool(plus))) =
            (v.get("value"), v.get("border"), v.get("plus"))
        else {
            return Err(INVALID.into());
        };
        m.value = raw
            .trim()
            .replace('−', "-")
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| "Введите числовое значение в метрах.")?;
        m.border = *Border::ALL.get(*index).ok_or(INVALID)?;
        m.plus = *plus;
        m.validate()?;
        Ok(m)
    }
    fn finish(&self, m: Plan) -> CommandStep {
        PENDING
            .lock()
            .unwrap()
            .insert(self.tab, (self.initial.clone(), m));
        CommandStep::Dispatch(APPLY.into())
    }
}
impl InteractiveCommand for Draw {
    fn prompt(&self) -> String {
        "Укажите точку вставки отметки на плане".into()
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.shown.replace(true) {
            return None;
        }
        let form = DialogDef::new(TITLE)
            .width(370.)
            .submit_label("ОК")
            .cancel_label("Отмена")
            .with_control(C::Text {
                id: "value".into(),
                label: "Значение".into(),
                default: self.input(),
            })
            .with_control(C::Choice {
                id: "border".into(),
                label: "Оформление".into(),
                options: vec![
                    "в рамке".into(),
                    "подчеркнуто".into(),
                    "только текст".into(),
                ],
                default_index: self.initial.border as usize,
            })
            .with_control(C::Checkbox {
                id: "plus".into(),
                label: "показывать плюс".into(),
                default: self.initial.plus,
            });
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
            return self.finish(m);
        }
        self.ready = Some(m);
        CommandStep::NeedPoint
    }
    fn on_point(&mut self, p: Pt) -> CommandStep {
        if !valid(p) {
            return CommandStep::NeedPoint;
        }
        let Some(m) = self.ready.take() else {
            return CommandStep::NeedPoint;
        };
        self.finish(m.at(p))
    }
    fn on_cursor_move(&mut self, p: Pt) -> Vec<PreviewWire> {
        self.ready
            .as_ref()
            .map(|m| m.preview(p))
            .unwrap_or_default()
    }
}
