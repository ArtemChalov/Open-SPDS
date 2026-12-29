//! Команды панели «Общие». Выделение до открытия окна остаётся отдельной
//! областью поиска, даже когда показ результата меняет выделение редактора.
mod catalog;
mod export;
mod find;
mod preview;
mod select;
use super::*;
use crate::{
    frame::paper,
    level::series::{display, source},
    ribbon::general::Kind,
};
use catalog::Item;
use ocs_plugin_api::host::{document::acadrust::objects::ObjectType, Document};
use std::collections::BTreeSet;

const APPLY: &str = "SPDS_GENERAL_APPLY";
const STALE: &str = "Объекты изменились. Повторите поиск.";
static PENDING: std::sync::LazyLock<Mutex<HashMap<u64, Session>>> =
    std::sync::LazyLock::new(Default::default);

enum Action {
    Done,
    Pick,
    Resume,
    Show,
    Select(Vec<Handle>),
    Replace(bool),
    Export,
}

struct Session {
    tab: u64,
    kind: Kind,
    base: BTreeSet<Handle>,
    items: Vec<Item>,
    scope: usize,
    filter: select::Filter,
    search: find::Search,
    action: Action,
    export: export::Summary,
}
impl Session {
    fn new(host: &dyn HostApi, kind: Kind) -> Self {
        let base: BTreeSet<_> = host.selection().into_iter().collect();
        let items = if matches!(kind, Kind::Find | Kind::Select) {
            catalog::inventory(host)
        } else {
            vec![]
        };
        let scope = if base.is_empty() { 0 } else { 2 };
        let export = if kind == Kind::Export {
            export::summary(host.document())
        } else {
            Default::default()
        };
        let mut s = Self {
            tab: host.tab_id(),
            kind,
            base,
            items,
            scope,
            filter: Default::default(),
            search: find::Search::restore(),
            action: Action::Resume,
            export,
        };
        if kind == Kind::Select {
            s.reset_filter()
        }
        s
    }
    fn in_scope(&self, m: &Item) -> bool {
        match self.scope {
            0 => true,
            1 => m.here,
            2 => self.base.contains(&m.id),
            _ => false,
        }
    }
    fn candidates(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|m| self.in_scope(m))
    }
    fn form(&self) -> Form {
        match self.kind {
            Kind::Select => self.select_form(),
            Kind::Find => self.search_form(),
            Kind::Export => self.export.form(),
            Kind::About => Form::new("О программе")
                .width(485.)
                .with_control(info(format!(
                    "Open SPDS  {}    ·    Plugin API {}",
                    crate::MANIFEST.version,
                    crate::MANIFEST.api_version.major
                )))
                .with_control(info(
                    "Независимое расширение для Open CAD Studio.\n\
                     Оформление строительных чертежей и обмен DWG.",
                ))
                .with_control(info(
                    "Готовый плагин — GNU GPL версии 3 (GPL-3.0-only).\n\
                     Собственный код Open SPDS — GPL-3.0-only или MIT.\n\
                     Шрифты GOST Type B oSPDS — SIL OFL 1.1.\n\
                     Сведения о компонентах и лицензиях приведены в README.md.",
                ))
                .with_control(info("github.com/ArtemChalov/Open-SPDS"))
                .submit_label("ОК")
                .cancel_label("Закрыть"),
        }
    }
    fn schedule(&mut self, action: Action) -> Result<Reply> {
        self.action = action;
        Ok(Reply::Submit)
    }
    fn event(&mut self, e: DialogEvent) -> Result<Reply> {
        let id = e.control_id.as_str();
        // Во время подтверждения кнопки редактор может прислать
        // оставшиеся события старой формы. Они не должны сбросить выбор.
        if !matches!(self.action, Action::Done) {
            return Ok(Reply::Submit);
        }
        let v = &e.current_values;
        if id == "pick" {
            if self.kind == Kind::Find {
                self.search_change(v, id)?;
            }
            if self.kind == Kind::Select {
                self.select_change(v);
            }
            return self.schedule(Action::Pick);
        }
        let accept = e.action == "submit" && id == "accept";
        match self.kind {
            Kind::Select => {
                let reply = self.select_change(v);
                if accept {
                    let ids = self.filtered()?;
                    self.schedule(Action::Select(ids))
                } else {
                    Ok(reply)
                }
            }
            Kind::Find if !accept => self.search_change(v, id),
            Kind::Export if accept => {
                self.export.check(v)?;
                self.schedule(Action::Export)
            }
            _ if accept => Ok(Reply::Submit),
            _ => Ok(Reply::None),
        }
    }
    fn resume(mut self, host: &mut dyn HostApi) -> Result<()> {
        match std::mem::replace(&mut self.action, Action::Done) {
            Action::Done => return Ok(()),
            Action::Select(mut ids) => {
                // Выбор в редакторе принадлежит одному пространству. Если всё
                // найдено на другом листе, открываем его перед выделением.
                let count = ids.len();
                let wanted: BTreeSet<_> = ids.iter().copied().collect();
                let matches = self
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| wanted.contains(&m.id));
                if !matches.clone().any(|(_, m)| m.here) {
                    if let Some((i, _)) = matches.into_iter().next() {
                        self.activate(host, i)?;
                    }
                }
                let remote: BTreeSet<_> = self
                    .items
                    .iter()
                    .filter(|m| !m.here)
                    .map(|m| m.id)
                    .collect();
                ids.retain(|id| !remote.contains(id));
                host.set_selection(&ids)?;
                let msg = if count == ids.len() {
                    format!("Выбрано объектов {}.", ids.len())
                } else {
                    format!(
                        "Выбрано объектов {} · в других пространствах {}.",
                        ids.len(),
                        count - ids.len()
                    )
                };
                host.push_output(&msg);
                return Ok(());
            }
            Action::Replace(all) => {
                if let Err(e) = self.replace(host, all) {
                    self.message(e)
                }
            }
            Action::Show => {
                if let Err(e) = self.show(host, true) {
                    self.message(e)
                }
            }
            Action::Export => return self.export.apply(host),
            Action::Pick => {
                host.set_selection(&[])?;
                host.start_interactive(Box::new(Dialog {
                    session: Some(self),
                    picking: true,
                    picks: vec![],
                }));
                return Ok(());
            }
            Action::Resume => {}
        }
        host.start_interactive(Box::new(Dialog {
            session: Some(self),
            picking: false,
            picks: vec![],
        }));
        Ok(())
    }
}

pub(super) fn dispatch(host: &mut dyn HostApi, id: &str) -> bool {
    let job = if id.eq_ignore_ascii_case(APPLY) {
        PENDING.lock().unwrap().remove(&host.tab_id())
    } else if let Some(kind) = Kind::lookup(id) {
        Some(Session::new(host, kind))
    } else {
        return false;
    };
    if let Some(job) = job {
        if let Err(e) = job.resume(host) {
            host.push_error(&e)
        }
    }
    true
}

struct Dialog {
    session: Option<Session>,
    picking: bool,
    picks: Vec<Handle>,
}
impl Dialog {
    fn finish(&mut self) -> Step {
        let Some(s) = self.session.take() else {
            return Step::Cancel;
        };
        if matches!(s.action, Action::Done) {
            return Step::Done;
        }
        PENDING.lock().unwrap().insert(s.tab, s);
        Step::Dispatch(APPLY.into())
    }
}
impl InteractiveCommand for Dialog {
    fn prompt(&self) -> String {
        if self.picking {
            format!(
                "Выберите объекты по одному или рамкой · {} · Enter для возврата",
                self.picks.len()
            )
        } else {
            self.session
                .as_ref()
                .map(|s| s.kind.item().1.replace('\n', " "))
                .unwrap_or_default()
        }
    }
    fn modal_dialog(&self) -> Option<Form> {
        if self.picking {
            return None;
        }
        self.session.as_ref().map(Session::form)
    }
    fn on_dialog_action(&mut self, e: DialogEvent) -> Reply {
        let Some(s) = &mut self.session else {
            return Reply::Close;
        };
        s.event(e).unwrap_or_else(hint)
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> Step {
        let DialogResponse::Submitted(v) = r else {
            if let Some(s) = &mut self.session {
                if s.kind == Kind::Find && s.search.has_preview() {
                    s.action = Action::Select(vec![]);
                    return self.finish();
                }
            }
            return Step::Cancel;
        };
        let Some(s) = &mut self.session else {
            return Step::Cancel;
        };
        if matches!(s.action, Action::Done) {
            match s.kind {
                Kind::Select => {
                    s.select_change(&v);
                    let Ok(ids) = s.filtered() else {
                        return Step::Cancel;
                    };
                    s.action = Action::Select(ids);
                }
                Kind::Export if s.export.check(&v).is_ok() => s.action = Action::Export,
                Kind::Find => s.action = Action::Select(vec![]),
                _ => {}
            }
        }
        self.finish()
    }
    fn on_point(&mut self, _: [f64; 3]) -> Step {
        Step::NeedPoint
    }
    fn is_selection_gathering(&self) -> bool {
        self.picking
    }
    fn accepts_drag_selection(&self) -> bool {
        self.picking
    }
    fn on_selection_complete(&mut self, handles: Vec<Handle>) -> Step {
        self.picks = handles;
        Step::NeedPoint
    }
    fn on_enter(&mut self) -> Step {
        let Some(s) = self.session.as_mut().filter(|_| self.picking) else {
            return Step::Cancel;
        };
        if !self.picks.is_empty() {
            s.base = self.picks.iter().copied().collect();
            s.scope = 2;
            if s.kind == Kind::Select {
                s.reset_filter()
            } else {
                s.search.clear()
            }
        }
        s.action = Action::Resume;
        self.finish()
    }
}
