//! Общий редактор стилей чертежа. Все вкладки работают с черновиками до ОК.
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
const LABELS: [&str; 11] = [
    "Стили осей",
    "Стиль отметок",
    "Массив координационных осей",
    "Массив полярных осей",
    "Выноски",
    "Обозначения",
    "Виды, разрезы",
    "Обрывы",
    "Форматы",
    "Граничные формы",
    "Соединения",
];
const HINTS: [&str; 11] = [
    form::HINT,
    LEVEL_HINT,
    "rect_hint",
    "polar_hint",
    "lead_hint",
    "sign_hint",
    "view_hint",
    "break_hint",
    "fmt_hint",
    "boundary_hint",
    "conn_hint",
];
const LEVEL_HINT: &str = "level_hint";
static PENDING: LazyLock<Mutex<HashMap<u64, Changes>>> = LazyLock::new(Default::default);

struct Changes {
    axes: Option<axes::Changes>,
    levels: Option<levels::Changes>,
}

impl Changes {
    fn apply(self, host: &mut dyn HostApi) -> Result<(), String> {
        if let Some(levels) = &self.levels {
            levels.check(host)?;
        }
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

pub(crate) fn page_error(page: usize, text: String) -> Reply {
    let hint = HINTS[page];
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
        let mut pages = vec![C::column(axis_controls), C::column(levels)];
        for i in 0..2 {
            let page = self
                .axes
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|a| a.grid_page(i, &mut form));
            pages.push(page.unwrap_or_else(|reason| message(HINTS[2 + i], &reason)));
        }
        pages.push(match &self.axes {
            Ok(axes) => axes.leader_page(&mut form),
            Err(e) => message("lead_hint", e),
        });
        pages.push(match &self.axes {
            Ok(axes) => axes.sign_page(&mut form),
            Err(e) => message("sign_hint", e),
        });
        pages.push(match &self.axes {
            Ok(axes) => axes.view_page(&mut form),
            Err(e) => message("view_hint", e),
        });
        pages.push(match &self.axes {
            Ok(axes) => axes.break_page(&mut form),
            Err(e) => message("break_hint", e),
        });
        pages.push(match &self.axes {
            Ok(axes) => axes.format_page(),
            Err(e) => message("fmt_hint", e),
        });
        pages.push(match &self.axes {
            Ok(axes) => axes.boundary_page(&mut form),
            Err(e) => message("boundary_hint", e),
        });
        pages.push(match &self.axes {
            Ok(axes) => axes.connections_page(&mut form),
            Err(e) => message("conn_hint", e),
        });
        form.title = "Редактор стилей".into();
        form.width(820.)
            .submit_label("ОК")
            .cancel_label("Отмена")
            .validate_on_submit(true)
            .with_control(C::Tabs {
                id: TABS.into(),
                labels: LABELS.map(String::from).to_vec(),
                pages,
                default_index: page,
            })
    }

    fn validate(&mut self, values: &Values) -> Reply {
        self.pending = None;
        let mut changes = Changes {
            axes: None,
            levels: None,
        };
        if let Ok(axes) = &mut self.axes {
            match axes.changes(values) {
                Ok(change) => changes.axes = change,
                Err((page, e)) => return page_error(page, e),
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
        if matches!(
            e.control_id.as_str(),
            "fmt_open"
                | "fmt_copy"
                | "fmt_select"
                | "fmt_delete"
                | "fmt_default"
                | "fmt_import"
                | "fmt_export"
        ) {
            return match axes.format_action(&e) {
                Ok(()) => Reply::ReplaceDialog(Box::new(self.dialog(8, &e.current_values))),
                Err((page, err)) => page_error(page, err),
            };
        }
        if e.control_id.starts_with("lead_") {
            return match axes.leader_action(&e) {
                Ok(Some(r)) => r,
                Ok(None) => Reply::ReplaceDialog(Box::new(self.dialog(4, &e.current_values))),
                Err((page, err)) => page_error(page, err),
            };
        }
        if e.control_id.starts_with("break_")
            || e.control_id.starts_with("conn_")
            || e.control_id.starts_with("boundary_")
            || e.control_id.starts_with("sign_")
            || e.control_id.starts_with("view_")
        {
            let page = if e.control_id.starts_with("conn_") {
                10
            } else if e.control_id.starts_with("boundary_") {
                9
            } else if e.control_id.starts_with("break_") {
                7
            } else if e.control_id.starts_with("view_") {
                6
            } else {
                5
            };
            return match axes.sign_action(&e) {
                Ok(Some(r)) => r,
                Ok(None) => Reply::ReplaceDialog(Box::new(self.dialog(page, &e.current_values))),
                Err((page, err)) => page_error(page, err),
            };
        }
        for (i, prefix) in ["rect_", "polar_"].into_iter().enumerate() {
            if e.control_id.starts_with(prefix) {
                return match axes.grid_action(i, &e) {
                    Ok(Some(reply)) => reply,
                    Ok(None) => {
                        Reply::ReplaceDialog(Box::new(self.dialog(i + 2, &e.current_values)))
                    }
                    Err((page, err)) => page_error(page, err),
                };
            }
        }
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
