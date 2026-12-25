//! Общий редактор стилей чертежа. Обе вкладки работают с черновиками до ОК.
use crate::{
    axis::editor as axes,
    form::{self, Values},
    level::style as levels,
};
use ocs_plugin_api::{
    dialog::{
        DialogActionResponse as Reply, DialogControl as C, DialogDef, DialogEvent, DialogResponse,
        DialogValue as V,
    },
    host::{CommandStep, HostApi, InteractiveCommand},
};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

pub(crate) const COMMAND: &str = "SPDS_STYLE";
const SAVE: &str = "SPDS_STYLE_APPLY";
const TABS: &str = "style_page";
const LABELS: [&str; 2] = ["Стили осей", "Стиль отметок"];
const LEVEL_HINT: &str = "level_hint";
static PENDING: LazyLock<Mutex<HashMap<u64, Changes>>> = LazyLock::new(Default::default);

struct Changes {
    axes: Option<axes::Changes>,
    levels: Option<levels::Changes>,
}

impl Changes {
    fn apply(self, host: &mut dyn HostApi) -> Result<(), String> {
        let axes_changed = self.axes.is_some();
        if let Some(change) = self.axes {
            change.save(host)?;
        }
        if let Some(change) = self.levels {
            change.save(host).map_err(|e| {
                if axes_changed {
                    format!("Стили осей записаны. Ошибка записи стиля отметок. {e} Для отмены всей правки нажмите Ctrl+Z.")
                } else {
                    format!("Ошибка записи стиля отметок. {e}")
                }
            })?;
        }
        Ok(())
    }
}

struct Editor {
    tab: u64,
    initial: usize,
    axes: Result<axes::Editor, String>,
    levels: Result<levels::Editor, String>,
    pending: Option<Changes>,
}

pub(crate) fn dispatch(host: &mut dyn HostApi, cmd: &str) -> bool {
    if cmd.eq_ignore_ascii_case(SAVE) {
        let changes = PENDING.lock().unwrap().remove(&host.tab_id());
        if let Some(changes) = changes {
            host.begin_undo_group("Редактор стилей");
            let result = changes.apply(host);
            host.end_undo_group();
            if let Err(message) = result {
                host.push_error(&message)
            }
        }
        return true;
    }
    let initial = if cmd.eq_ignore_ascii_case(levels::COMMAND) {
        1
    } else if cmd.eq_ignore_ascii_case(COMMAND) || cmd.eq_ignore_ascii_case("SPDS_AXIS_STYLE") {
        0
    } else {
        return false;
    };
    let editor = Editor {
        tab: host.tab_id(),
        initial,
        axes: axes::Editor::new(host),
        levels: levels::Editor::new(host),
        pending: None,
    };
    host.start_interactive(Box::new(editor));
    true
}

fn message(id: &str, text: &str) -> C {
    C::Label {
        id: id.into(),
        text: text.into(),
        align_h: None,
    }
}

fn page_error(page: usize, text: String) -> Reply {
    let hint = if page == 0 { form::HINT } else { LEVEL_HINT };
    Reply::UpdateValues(
        [
            (
                TABS.into(),
                V::Choice {
                    index: page,
                    text: LABELS[page].into(),
                },
            ),
            (hint.into(), V::Text(text)),
        ]
        .into(),
    )
}

impl Editor {
    fn dialog(&self, page: usize, values: &Values) -> DialogDef {
        // При смене стиля оси OCS заменяет форму. Восстанавливаем незаписанные
        // поля отметок, включая имя создаваемого стиля.
        let mut form = match &self.axes {
            Ok(axes) => axes.dialog(),
            Err(reason) => DialogDef::new("").with_control(message(form::HINT, reason)),
        };
        let axis_controls = std::mem::take(&mut form.rows)
            .into_iter()
            .flat_map(|r| r.controls)
            .collect();
        let levels = match &self.levels {
            Ok(levels) => levels.controls(values, LEVEL_HINT),
            Err(reason) => vec![message(LEVEL_HINT, reason)],
        };
        form.title = "Редактор стилей".into();
        form.width(820.)
            .submit_label("ОК")
            .cancel_label("Отмена")
            .validate_on_submit(true)
            .with_control(C::Tabs {
                id: TABS.into(),
                labels: LABELS.map(String::from).to_vec(),
                pages: vec![C::column(axis_controls), C::column(levels)],
                default_index: page,
            })
    }

    fn validate(&mut self, values: &Values) -> Reply {
        self.pending = None;
        let mut changes = Changes {
            axes: None,
            levels: None,
        };
        if let Ok(axes) = &self.axes {
            match axes.changes(values) {
                Ok(change) => changes.axes = change,
                Err(e) => return page_error(0, e),
            }
        }
        if let Ok(levels) = &self.levels {
            match levels.changes(values) {
                Ok(change) => changes.levels = change,
                Err(e) => return page_error(1, e.into()),
            }
        }
        if changes.axes.is_some() || changes.levels.is_some() {
            self.pending = Some(changes);
        }
        Reply::Submit
    }
}

impl InteractiveCommand for Editor {
    fn prompt(&self) -> String {
        "Редактор стилей".into()
    }
    fn on_point(&mut self, _: [f64; 3]) -> CommandStep {
        CommandStep::Cancel
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        Some(self.dialog(self.initial, &Values::new()))
    }
    fn on_dialog_action(&mut self, e: DialogEvent) -> Reply {
        if e.action == "submit" && e.control_id == "accept" {
            return self.validate(&e.current_values);
        }
        if e.control_id == TABS {
            return Reply::None;
        }
        if matches!(e.current_values.get(TABS), Some(V::Choice { index: 1, .. })) {
            return match &self.levels {
                Ok(levels) => levels.action(e, LEVEL_HINT),
                Err(_) => Reply::None,
            };
        }
        let Ok(axes) = &mut self.axes else {
            return Reply::None;
        };
        match axes.action(&e) {
            Some(reply) => reply,
            None => Reply::ReplaceDialog(Box::new(self.dialog(0, &e.current_values))),
        }
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        if let DialogResponse::Submitted(_) = response {
            if let Some(changes) = self.pending.take() {
                PENDING.lock().unwrap().insert(self.tab, changes);
                return CommandStep::Dispatch(SAVE.into());
            }
        }
        CommandStep::Cancel
    }
}
