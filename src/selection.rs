//! Палитра и ручки относятся к одной ревизии выделения. Во время вызова
//! команды редактор вправе отклонить вложенный запрос. Повторяем только
//! чтение и публикацию интерфейса в рабочем потоке, не блокируя команду.
use crate::{
    grips::Grips,
    level::{
        plan,
        properties::{Palette, Selection},
        series::{self, display},
    },
};
use ocs_plugin_api::{
    drawing::OP_DRAWING_WRITE,
    host::{EntityType as E, HostApi, HostNotification as N, PluginRequestSender},
    ipc::protocol::{PluginRequest as Req, PluginResponse as Resp},
    ops::{OpItemOutcome, OpRequest, OP_CATALOG},
};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};

#[derive(Default)]
pub(crate) struct Observer {
    queue: Option<mpsc::Sender<Job>>,
    publishing: Arc<Mutex<()>>,
    tabs: HashMap<u64, Arc<Ticket>>,
    copies: CopySelection,
}

// В COPY редактор выделяет новую полилинию раньше, чем сообщает матрицу
// копирования. До переноса марки уклона её XRecord ещё принадлежит исходной
// геометрии. Не отдаём этот промежуточный снимок ни палитре, ни ручкам.
#[derive(Default)]
struct CopySelection(HashMap<u64, Option<(u64, u64)>>);

impl CopySelection {
    fn command(&mut self, tab: u64, name: Option<&str>) -> Option<(u64, u64)> {
        if name.is_some_and(|s| s.eq_ignore_ascii_case("COPY")) {
            self.0.entry(tab).or_default();
            None
        } else {
            self.0.remove(&tab).flatten()
        }
    }

    fn count(&mut self, tab: u64, revision: u64, count: u64) -> u64 {
        let Some(pending) = self.0.get_mut(&tab) else {
            return count;
        };
        *pending = (count > 0).then_some((revision, count));
        0
    }
}

struct Ticket {
    revision: u64,
    count: u64,
    cancelled: AtomicBool,
    geometry: series::movement::Baseline,
    ready: Mutex<Option<Selection>>,
}

impl Ticket {
    fn current(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
    }
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}
struct Job {
    tab: u64,
    ticket: Arc<Ticket>,
    sender: Box<dyn PluginRequestSender>,
    inline: bool,
}

impl Observer {
    pub(crate) fn geometry(&self, event: &N) -> Option<&series::movement::Baseline> {
        let N::CommandStateChanged {
            tab_id,
            command: Some(_),
        } = event
        else {
            return None;
        };
        self.tabs
            .get(tab_id)
            .filter(|t| t.current() && t.count > 0)
            .map(|t| &t.geometry)
    }

    // Пока редактор принимает новые строки, возможна первая правка.
    // Данные передаём обработчику без ожидания завершения всей задачи.
    pub(crate) fn collect(&self, tab: u64, properties: &mut Palette, grips: &mut Grips) {
        if let Some(ticket) = self.tabs.get(&tab) {
            if let Some(data) = ticket.ready.lock().unwrap().take() {
                grips.replace(tab, data.single());
                properties.replace(tab, Some(data));
            }
        }
    }

    pub(crate) fn handle(
        &mut self,
        host: &mut dyn HostApi,
        event: &N,
        properties: &mut Palette,
        grips: &mut Grips,
    ) -> bool {
        let (tab, revision, count) = match *event {
            N::DocumentOpened { tab_id } | N::DocumentTabClosed { tab_id } => {
                self.copies.0.remove(&tab_id);
                if let Some(ticket) = self.tabs.remove(&tab_id) {
                    ticket.cancel();
                }
                return false;
            }
            N::CommandStateChanged {
                tab_id,
                ref command,
            } => {
                let Some((revision, count)) = self.copies.command(tab_id, command.as_deref())
                else {
                    return false;
                };
                (tab_id, revision, count)
            }
            N::SelectionChangedDigest {
                tab_id,
                revision,
                count,
            } => (tab_id, revision, self.copies.count(tab_id, revision, count)),
            N::DrawingChanged { tab_id, .. } | N::SelectionPropertyEdited { tab_id, .. } => {
                let Some(ticket) = self.tabs.get(&tab_id) else {
                    return false;
                };
                if ticket.count == 0 {
                    return true;
                }
                self.collect(tab_id, properties, grips);
                if matches!(event, N::SelectionPropertyEdited { .. }) {
                    properties.notify(host, event);
                }
                (tab_id, ticket.revision, ticket.count)
            }
            _ => return false,
        };
        let Some(sender) = host.plugin_request_sender() else {
            return false;
        };
        if let Some(prev) = self.tabs.get(&tab) {
            if prev.revision > revision {
                return true;
            }
            prev.cancel();
        }
        if matches!(event, N::SelectionChangedDigest { .. }) {
            properties.replace(tab, None);
            grips.replace(tab, None);
        }
        let ticket = Arc::new(Ticket {
            revision,
            count,
            cancelled: AtomicBool::new(false),
            geometry: Default::default(),
            ready: Mutex::new(None),
        });
        self.tabs.insert(tab, ticket.clone());
        let mut job = Job {
            tab,
            ticket,
            sender,
            inline: true,
        };
        // Обычно уведомление обрабатываем сразу. Не ставим в очередь
        // следующий захват ручки позади фонового чтения документа.
        if let Ok(_guard) = self.publishing.try_lock() {
            match job.run() {
                Ok(()) => {
                    self.collect(tab, properties, grips);
                    return true;
                }
                Err(e) if e.contains("cannot be served inline") => (),
                Err(e) => {
                    eprintln!("[Open SPDS] Не удалось обновить выделение. {e}");
                    return true;
                }
            }
        }
        job.inline = false;
        let tx = self.queue.get_or_insert_with(|| {
            let publishing = self.publishing.clone();
            let (tx, rx) = mpsc::channel::<Job>();
            std::thread::spawn(move || {
                for job in rx {
                    let _guard = publishing.lock().unwrap();
                    if !job.ticket.current() {
                        continue;
                    }
                    if let Err(e) = job.run() {
                        if job.ticket.current() {
                            eprintln!("[Open SPDS] Не удалось обновить выделение. {e}");
                        }
                    }
                }
            });
            tx
        });
        if tx.send(job).is_err() {
            self.queue = None;
            self.tabs.remove(&tab);
            return false;
        }
        true
    }
}

impl Job {
    fn request(&self, make: impl Fn() -> Req) -> Result<Resp, String> {
        if self.inline {
            return match self.sender.request(make()).map_err(|e| e.to_string())? {
                Resp::Error(e) => Err(e),
                answer => Ok(answer),
            };
        }
        display::request_while(self.sender.as_ref(), make, || self.ticket.current())
    }
    fn run(&self) -> Result<(), String> {
        let ticket = &self.ticket;
        // API 104 убирает строки старой ревизии при смене выбора, но
        // оставляет объявленные ручки. Пустой набор сбрасываем явно.
        if ticket.count == 0 {
            return self.grips(&[]);
        }
        let Resp::Selection(handles) = self.request(|| Req::GetSelection)? else {
            return Err("Не удалось прочитать выделение".into());
        };
        if handles.len() as u64 != ticket.count {
            return Ok(());
        }
        let mut relevant = false;
        for chunk in handles.chunks(256) {
            let Resp::GetEntitiesBatchResult(batch) = self.request(|| Req::GetEntitiesBatch {
                handles: chunk.to_vec(),
            })?
            else {
                return Err("Нет данных выбранных объектов".into());
            };
            relevant = batch?.iter().flatten().any(|e| match e {
                E::Insert(i) => {
                    i.block_name.starts_with(series::PREFIX)
                        || i.block_name.starts_with(plan::PREFIX)
                }
                E::Circle(p) => p.common.extended_data.get_record("SPDS.NET").is_some(),
                E::LwPolyline(p) => p.common.extended_data.get_record("SPDS.NET").is_some(),
                _ => false,
            });
            if relevant {
                break;
            }
        }
        let mut sections = Vec::new();
        let mut points = Vec::new();
        if relevant {
            let Resp::Document(doc) = self.request(|| Req::DocumentSnapshot)? else {
                return Err("Нет снимка для палитры".into());
            };
            // Тот же документ нужен после команды для переноса подписей.
            // Никаких повторных запросов к редактору здесь не требуется.
            ticket.geometry.get_or_init(|| {
                Arc::new(series::movement::Snapshot::for_selection(&doc, &handles))
            });
            let query = OpRequest::new(1, OP_CATALOG, 1, "{}".into());
            let Resp::OpResult(answer) = self.request(|| Req::OpInvoke {
                request: Box::new(query.clone()),
            })?
            else {
                return Err("Нет каталога операций".into());
            };
            display::check(&answer)?;
            let Some(OpItemOutcome::Applied { summary_json }) =
                answer.results.first().map(|r| &r.outcome)
            else {
                return Err("Неполный каталог операций".into());
            };
            let catalog: serde_json::Value =
                serde_json::from_str(summary_json).map_err(|e| e.to_string())?;
            let enabled = catalog["ops"]
                .as_array()
                .is_some_and(|items| items.iter().any(|v| v["op_id"] == OP_DRAWING_WRITE));
            let next = Selection::from_document(
                &doc,
                ticket.revision,
                handles,
                enabled,
                |path, key| match self.request(|| Req::ReadXRecord {
                    dictionary_path: path.iter().map(|s| s.to_string()).collect(),
                    name: key.into(),
                })? {
                    Resp::XRecordEntries(result) => result,
                    _ => Err("Нет данных стиля".into()),
                },
                || match self.request(|| Req::DocumentPath { tab_id: self.tab }) {
                    Ok(Resp::DocumentPath(Some(s))) => Some(s.into()),
                    _ => None,
                },
            );
            points = next.grip_points();
            sections = next.rows.clone();
            *ticket.ready.lock().unwrap() = Some(next);
        }
        // Редактор проверяет ревизию и состав целей перед заменой строк.
        // В отличие от свойств, ручки собственного номера ревизии не имеют.
        match self.request(|| Req::SetEditableSelectionProperties {
            tab_id: self.tab,
            revision: ticket.revision,
            sections: sections.clone(),
        })? {
            Resp::Bool(true) => self.grips(&points),
            Resp::Bool(false) => Ok(()),
            _ => Err("Нет подтверждения приёма свойств".into()),
        }
    }
    fn grips(&self, points: &[ocs_plugin_api::host::PluginGripBased]) -> Result<(), String> {
        match self.request(|| Req::SetPluginGripsBased {
            grips: points.to_vec(),
        })? {
            Resp::SetPluginGripsResult(result) => result,
            _ => Err("Нет подтверждения приёма ручек".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ocs_plugin_api::host::{Handle, PluginRequestError};
    use std::collections::VecDeque;

    struct Script(Mutex<VecDeque<(fn(&Req) -> bool, Resp)>>);
    impl PluginRequestSender for Script {
        fn request(&self, q: Req) -> Result<Resp, PluginRequestError> {
            let (matches, resp) = self
                .0
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected request");
            assert!(matches(&q));
            Ok(resp)
        }
    }

    fn job(count: u64, script: Vec<(fn(&Req) -> bool, Resp)>) -> Job {
        Job {
            tab: 2,
            ticket: Arc::new(Ticket {
                revision: 17,
                count,
                cancelled: AtomicBool::new(false),
                geometry: Default::default(),
                ready: Mutex::new(None),
            }),
            sender: Box::new(Script(Mutex::new(script.into()))),
            inline: false,
        }
    }
    fn selection(q: &Req) -> bool {
        matches!(q, Req::GetSelection)
    }
    fn clear(q: &Req) -> bool {
        matches!(q,Req::SetPluginGripsBased{grips} if grips.is_empty())
    }

    #[test]
    fn copy_waits_for_the_last_selection_in_its_own_tab() {
        let mut pending = CopySelection::default();
        assert_eq!(pending.command(1, Some("copy")), None);
        assert_eq!(pending.count(1, 11, 1), 0);
        assert_eq!(pending.count(2, 12, 1), 1);
        assert_eq!(pending.count(1, 13, 2), 0);
        assert_eq!(pending.command(1, None), Some((13, 2)));
        assert_eq!(pending.command(1, None), None);
        pending.command(1, Some("COPY"));
        pending.count(1, 14, 1);
        pending.count(1, 15, 0);
        assert_eq!(pending.command(1, Some("MOVE")), None);
        assert_eq!(pending.count(1, 16, 1), 1);
    }

    #[test]
    fn move_uses_only_the_current_tabs_live_selection() {
        let mut observer = Observer::default();
        let active = job(1, vec![]);
        observer.tabs.insert(active.tab, active.ticket.clone());
        let start = |tab_id| N::CommandStateChanged {
            tab_id,
            command: Some("MOVE".to_owned()),
        };
        assert!(observer.geometry(&start(3)).is_none());
        let geometry = observer.geometry(&start(2)).unwrap();
        assert!(Arc::ptr_eq(geometry, &active.ticket.geometry));
        active.ticket.cancel();
        assert!(observer.geometry(&start(2)).is_none());
        observer.tabs.insert(2, job(0, vec![]).ticket);
        assert!(observer.geometry(&start(2)).is_none());
    }

    #[test]
    fn cancelled_selection_never_publishes() {
        let j = job(0, vec![]);
        j.ticket.cancel();
        assert!(j.run().is_err());
    }

    #[test]
    fn clear_does_not_read_another_selection() {
        job(0, vec![(clear, Resp::SetPluginGripsResult(Ok(())))])
            .run()
            .unwrap();
    }

    #[test]
    fn busy_read_retries_without_simulating_deselection() {
        let j = job(
            1,
            vec![
                (selection, Resp::Error("cannot be served inline".into())),
                (
                    selection,
                    Resp::Selection(vec![Handle::new(1), Handle::new(2)]),
                ),
            ],
        );
        let Resp::Selection(h) = j.request(|| Req::GetSelection).unwrap() else {
            panic!()
        };
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn rejected_revision_never_overwrites_current_grips() {
        job(
            1,
            vec![
                (selection, Resp::Selection(vec![Handle::new(1)])),
                (
                    |q| matches!(q, Req::GetEntitiesBatch { .. }),
                    Resp::GetEntitiesBatchResult(Ok(vec![None])),
                ),
                (
                    |q| {
                        matches!(
                            q,
                            Req::SetEditableSelectionProperties {
                                tab_id: 2,
                                revision: 17,
                                ..
                            }
                        )
                    },
                    Resp::Bool(false),
                ),
            ],
        )
        .run()
        .unwrap();
    }
}
