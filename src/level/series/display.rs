//! Штатная дополнительная графика Open CAD Studio. Каждый элемент пакета
//! принадлежит одной полилинии, запись в DWG не требуется.
use super::{net, Mark};
use crate::sign::breaks::Masks;
use ocs_plugin_api::{
    drawing::{OP_DRAWING_DRAWN, OP_DRAWING_READ},
    host::{HostApi, HostNotification as N, PluginRequestSender},
    ipc::protocol::{PluginRequest as Req, PluginResponse as Resp},
    ops::{
        self, OpItem, OpItemOutcome, OpRequest, OpResponse, ReadGrant, OP_GRAPHICS_CLEAR,
        OP_GRAPHICS_SET,
    },
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Display {
    queue: Option<Sender<Event>>,
    movement: super::movement::Tracker,
}

enum Event {
    Refresh(Job),
    Closed(u64),
}

impl Event {
    fn tab(&self) -> u64 {
        match self {
            Self::Refresh(job) => job.tab,
            Self::Closed(tab) => *tab,
        }
    }
}

struct Job {
    opened: bool,
    // Только версия полученной дельты. Ни ревизия чтения, ни последующий
    // BumpGeometry не подтверждают ещё не обработанную версию.
    version: Option<u64>,
    baseline: super::movement::Baseline,
    copies: Option<crate::sign::CopyEdits>,
    tab: u64,
    host: Box<dyn PluginRequestSender>,
    changed: Option<BTreeSet<u64>>,
}

#[derive(Default)]
struct Shown {
    // Если публикация уже прочитанного набора сорвалась, следующая
    // дельта должна восстановить и пропущенных владельцев.
    retry_full: bool,
    has_masks: bool,
    grant: Option<ReadGrant>,
    owners: BTreeSet<u64>,
}

// Во время интерактивной команды редактор иногда обслуживает вызов без
// документа. Повторяем только безопасные чтения и замену набора графики
// в рабочем потоке, не задерживая обработчик команды.
pub(crate) fn request(
    host: &dyn PluginRequestSender,
    make: impl Fn() -> Req,
) -> Result<Resp, String> {
    request_while(host, make, || true)
}
pub(crate) fn request_while(
    host: &dyn PluginRequestSender,
    make: impl Fn() -> Req,
    current: impl Fn() -> bool,
) -> Result<Resp, String> {
    for delay in [0, 10, 40, 120, 300, 500] {
        if delay != 0 {
            std::thread::sleep(Duration::from_millis(delay));
        }
        if !current() {
            return Err("Выделение изменилось".into());
        }
        match host.request(make()).map_err(|e| e.to_string())? {
            Resp::Error(e) if delay < 500 && e.contains("cannot be served inline") => continue,
            Resp::Error(e) => return Err(e),
            r => return Ok(r),
        }
    }
    unreachable!()
}

pub(crate) fn invoke(
    host: &dyn PluginRequestSender,
    req: &OpRequest,
) -> Result<OpResponse, String> {
    let resp = request(host, || Req::OpInvoke {
        request: Box::new(req.clone()),
    })?;
    match resp {
        Resp::OpResult(answer) if answer.results.len() == req.items.len() => Ok(*answer),
        _ => Err("Неполный ответ редактора на запрос СПДС".into()),
    }
}

// При отказе одного объекта остальным приходит NotApplied. Сохраняем
// конкретную причину, в том числе StaleRevision для повторного чтения.
pub(crate) fn check(answer: &OpResponse) -> Result<(), String> {
    let mut errors = answer.results.iter().filter_map(|r| r.outcome.refusal());
    if let Some(first) = errors.next() {
        let cause = if first.code == "NotApplied" {
            errors.find(|e| e.code != "NotApplied").unwrap_or(first)
        } else {
            first
        };
        return Err(cause.text());
    }
    Ok(())
}

fn graphics(mark: &Mark, rev: impl Into<Option<u64>>) -> Value {
    let mut g = mark.imported_geometry();
    let tip = mark.tip();
    let paper = mark.data.net.as_ref().is_some_and(|n| n.annotative);
    let scale = if paper { mark.data.scale } else { 1. };
    let point = |[x, y]: [f64; 2]| {
        if paper {
            [(x - tip[0]) / scale, (y - tip[1]) / scale, 0.]
        } else {
            [x, y, tip[2]]
        }
    };
    // Полилиния уже показывает участок до стрелки, добавляем только выступ.
    g.lines[0][0] = [tip[0], tip[1]];
    let mut parts: Vec<_> = g
        .lines
        .iter()
        .filter(|[a, b]| a != b)
        .map(|[a, b]| json!({"kind":"line","a":point(*a),"b":point(*b)}))
        .collect();
    for label in g.labels.iter().filter(|l| !l.value.is_empty()) {
        parts.push(
            json!({"kind":"text","at":point(label.center),"value":label.value,
            "height":label.height/scale,"style":mark.format.font.name,
            "anchor":"middle_center","width_factor":mark.format.font.factor}),
        );
    }
    let mut args = json!({"owner":format!("{:X}",g.handle.value()),"mode":"append",
        "parts":parts});
    if let Some(rev) = rev.into() {
        args["expected_rev"] = json!(rev);
    }
    if paper {
        args["paper_anchor"] = json!(tip);
    }
    args
}

// Учитываем и число владельцев, и размер сериализованного запроса.
// Обновляем локальный список только после подтверждения каждой порции.
fn send(
    mut submit: impl FnMut(&OpRequest) -> Result<OpResponse, String>,
    op: &str,
    items: impl IntoIterator<Item = (u64, Value)>,
    shown: &mut BTreeSet<u64>,
) -> Result<bool, String> {
    let mut changed = false;
    let mut req = OpRequest::new(1, op, 1, String::new());
    req.items.clear();
    let mut handles = Vec::new();
    let mut flush = |req: &mut OpRequest,
                     handles: &mut Vec<u64>,
                     shown: &mut BTreeSet<u64>|
     -> Result<(), String> {
        if !req.items.is_empty() {
            let response = submit(req)?;
            check(&response)?;
            for result in &response.results {
                if let OpItemOutcome::Applied { summary_json } = &result.outcome {
                    let info: Value =
                        serde_json::from_str(summary_json).map_err(|e| e.to_string())?;
                    changed |= info["changed"] == true || info["cleared"].as_u64().unwrap_or(0) > 0;
                }
            }
            for h in handles.drain(..) {
                if op == OP_GRAPHICS_CLEAR {
                    shown.remove(&h);
                } else {
                    shown.insert(h);
                }
            }
            req.items.clear();
        }
        Ok(())
    };
    let mut bytes = 0;
    for (h, item) in items {
        let args_json = item.to_string();
        let size = args_json.len() + 16;
        if req.items.len() >= ops::MAX_OP_ITEMS || bytes + size > ops::MAX_OP_REQUEST_BYTES - 256 {
            flush(&mut req, &mut handles, shown)?;
            bytes = 0;
        }
        req.items.push(OpItem {
            item_id: req.items.len() as u32 + 1,
            args_json,
        });
        handles.push(h);
        bytes += size;
    }
    flush(&mut req, &mut handles, shown)?;
    Ok(changed)
}

// Публикуем результат своей правки до возврата в редактор. Иначе при
// немедленном QSAVE фоновая перерисовка меняла бы геометрию уже после
// снимка для записи. Открытие DWG и Undo/Redo обслуживает очередь ниже.
pub(crate) fn publish_written(host: &mut dyn HostApi, marks: impl Iterator<Item = (u64, Value)>) {
    match send(
        |req| host.op_invoke(req),
        OP_GRAPHICS_SET,
        marks,
        &mut BTreeSet::new(),
    ) {
        Ok(true) => host.bump_geometry(),
        Ok(false) => {}
        Err(e) => eprintln!("[Open SPDS] Отложена перерисовка после записи. {e}"),
    }
}

pub(super) fn written(mark: &Mark, handle: &str) -> Option<(u64, Value)> {
    let owner = u64::from_str_radix(handle, 16).ok().filter(|h| *h != 0)?;
    let mut item = graphics(mark, None);
    item["owner"] = json!(handle);
    Some((owner, item))
}

fn owner_graphics(
    masks: &Masks,
    scales: &crate::sign::ViewScales,
    copies: Option<&crate::sign::CopyEdits>,
    doc: &ocs_plugin_api::host::Document,
    e: &ocs_plugin_api::host::EntityType,
    rev: Option<u64>,
) -> Option<Value> {
    if let Some(item) = masks.replacement(doc, e, rev) {
        Some(item)
    } else {
        spds_graphics(scales, copies, doc, e, rev)
    }
}

// Экспорт использует графику самого объекта. Временное перекрытие соседних
// линий при показе масок не превращает их в объекты СПДС.
pub(crate) fn spds_graphics(
    scales: &crate::sign::ViewScales,
    copies: Option<&crate::sign::CopyEdits>,
    doc: &ocs_plugin_api::host::Document,
    e: &ocs_plugin_api::host::EntityType,
    rev: Option<u64>,
) -> Option<Value> {
    if let Ok(Some(mark)) = net::read(doc, e) {
        Some(graphics(&mark, rev))
    } else if let Some(mark) = crate::level::plan::net::read(doc, e) {
        Some(mark.graphics(rev))
    } else if let Some(item) = crate::frame::net::graphics(doc, e, rev) {
        Some(item)
    } else if let Some(sign) = crate::sign::read(doc, e) {
        copies
            .and_then(|c| c.preview(&sign))
            .unwrap_or(&sign)
            .for_views(rev, scales.for_entity(e))
    } else if let Some(leader) = crate::leader::read(doc, e) {
        Some(leader.graphics(rev))
    } else if let Some(axis) = crate::axis::read(doc, e) {
        Some(axis.graphics(rev))
    } else {
        crate::axis::grid::read(doc, e).map(|grid| grid.graphics(rev))
    }
}

// При замене документа в одной вкладке дескриптор старого владельца
// может достаться обычной линии. При полной ручной перерисовке заменяем
// весь набор нашего плагина, включая больше не существующих владельцев.
pub(crate) fn regenerate(host: &mut dyn HostApi) -> Result<usize, String> {
    let doc = host.document();
    let masks = Masks::new(doc);
    let scales = crate::sign::ViewScales::new(doc);
    let items = crate::frame::paper::layouts(doc)
        .filter_map(|e| {
            Some((
                e.common().handle.value(),
                owner_graphics(&masks, &scales, None, doc, e, None)?,
            ))
        })
        .collect::<Vec<_>>();
    let mut owners = BTreeSet::new();
    let cleared = send(
        |req| host.op_invoke(req),
        OP_GRAPHICS_CLEAR,
        [(0, json!({"all":true}))],
        &mut owners,
    )?;
    if send(
        |req| host.op_invoke(req),
        OP_GRAPHICS_SET,
        items,
        &mut owners,
    )? || cleared
    {
        host.bump_geometry();
    }
    Ok(owners.len())
}

impl Job {
    fn update(&self, shown: &mut Shown) -> Result<(), String> {
        let host = self.host.as_ref();
        // Запрашиваем ревизию и наличие SPDS.NET. Для обычных DWG без
        // отметок не нужно передавать полный снимок документа.
        if self.changed.as_ref().is_some_and(BTreeSet::is_empty) {
            return Ok(());
        }
        let mut query = json!({"xdata_app":"SPDS.NET","limit":1});
        // Перемещение маски меняет и графику соседей. Снятие последней
        // маски должно очистить в том числе старые замены обычных линий.
        let mut changed = self.changed.as_ref().filter(|_| !shown.has_masks);
        if let Some(ids) = changed.filter(|ids| ids.len() <= ops::MAX_OP_ITEMS) {
            query["handles"] = json!(ids.iter().map(|h| format!("{h:X}")).collect::<Vec<_>>());
        }
        // Между выдачей разрешения и чтением во вкладке может смениться
        // документ. После двух отказов SDK возвращает общее сообщение.
        // Сохраняем код последнего отказа для очереди и диагностики.
        let mut grant_refusal = None;
        let answer = ops::read_with_grant(
            |req| {
                grant_refusal = None;
                let reply = invoke(host, req)?;
                if ReadGrant::refused(&reply) {
                    grant_refusal = reply.first_refusal();
                }
                Ok(reply)
            },
            &mut shown.grant,
            &OpRequest::new(1, OP_DRAWING_READ, 1, query.to_string()),
        )
        .map_err(|error| grant_refusal.map_or(error, |reason| reason.text()))?;
        check(&answer)?;
        let Some(OpItemOutcome::Applied { summary_json }) =
            answer.results.first().map(|r| &r.outcome)
        else {
            return Err("Нет ответа на чтение чертежа".into());
        };
        let page: ocs_plugin_api::drawing::DrawingPage =
            serde_json::from_str(summary_json).map_err(|e| e.to_string())?;
        let mut baseline = None;
        let mut owners = BTreeMap::new();
        let mut has_masks = false;
        if !page.objects.is_empty() {
            let Resp::Document(doc) = request(host, || Req::DocumentSnapshot)? else {
                return Err("Не удалось получить данные отметок".into());
            };
            baseline = Some(super::movement::Snapshot::read(&doc));
            let masks = Masks::new(&doc);
            let scales = crate::sign::ViewScales::new(&doc);
            has_masks = masks.active();
            if has_masks {
                changed = None;
            }
            // drawing.read ещё не отдаёт словарь полилинии с XRecord.
            for e in crate::frame::paper::layouts(&doc) {
                let h = e.common().handle.value();
                if changed.is_some_and(|ids| !ids.contains(&h)) {
                    continue;
                }
                if let Some(item) = owner_graphics(
                    &masks,
                    &scales,
                    self.copies.as_ref(),
                    &doc,
                    e,
                    Some(page.rev),
                ) {
                    owners.insert(h, item);
                }
            }
        }
        let remove: Vec<_> = shown
            .owners
            .iter()
            .copied()
            .filter(|h| changed.is_none_or(|ids| ids.contains(h)) && !owners.contains_key(h))
            .map(|h| (h, json!({"owner":format!("{h:X}")})))
            .collect();
        let updated = send(
            |req| invoke(host, req),
            OP_GRAPHICS_SET,
            owners,
            &mut shown.owners,
        )?;
        let cleared = send(
            |req| invoke(host, req),
            OP_GRAPHICS_CLEAR,
            remove,
            &mut shown.owners,
        )?;
        // BumpGeometry сам меняет номер геометрии, который редактор сверяет
        // при завершении сохранения. Повторный ответ без изменений пропускаем.
        if let Some(snapshot) = baseline {
            let _ = self.baseline.set(std::sync::Arc::new(snapshot));
        }
        shown.has_masks = has_masks;
        if updated || cleared {
            request(host, || Req::BumpGeometry)?;
        }
        Ok(())
    }
}

fn superseded(error: &str) -> bool {
    matches!(
        error.split_once(':').map(|(code, _)| code),
        Some("StaleRevision" | "UnknownHandle" | "NoReadGrant" | "UnknownGrant" | "GrantExpired")
    )
}

fn run(rx: mpsc::Receiver<Event>) {
    let mut tabs = BTreeMap::<u64, Shown>::new();
    let mut pending = VecDeque::new();
    while let Some(first) = pending.pop_front().or_else(|| rx.recv().ok()) {
        let mut latest = BTreeMap::<u64, Job>::new();
        for event in std::iter::once(first)
            .chain(pending.drain(..))
            .chain(rx.try_iter())
        {
            match event {
                Event::Closed(tab) => {
                    tabs.remove(&tab);
                    latest.remove(&tab);
                }
                Event::Refresh(mut job) => {
                    // Открытие документа и повторная активация вкладки
                    // приходят без номера дельты. Разрешение привязано
                    // к документу, даже если идентификатор вкладки прежний.
                    if job.version.is_none() {
                        tabs.entry(job.tab).or_default().grant = None;
                    }
                    if let Some(prev) = latest.remove(&job.tab) {
                        job.opened |= prev.opened;
                        job.version = job.version.or(prev.version);
                        if job.changed.as_ref().is_some_and(BTreeSet::is_empty) {
                            // Пустая дельта не меняет снимок, ожидаемый Tracker.
                            job.baseline = prev.baseline;
                        }
                        job.changed = match (prev.changed, job.changed) {
                            (Some(mut a), Some(b)) => {
                                a.extend(b);
                                Some(a)
                            }
                            _ => None,
                        };
                    }
                    latest.insert(job.tab, job);
                }
            }
        }
        'jobs: for (tab, mut job) in latest {
            let shown = tabs.entry(tab).or_default();
            if shown.retry_full {
                job.changed = None;
            }
            // Включаем ожидание до первого чтения. Ноль не подтверждает
            // ни одной дельты. Редактор хранит максимум по вкладке.
            if job.opened {
                if let Err(e) = drawn(job.host.as_ref(), 0, true) {
                    eprintln!("[Open SPDS] Не удалось включить ожидание перед сохранением. {e}");
                } else {
                    job.opened = false;
                }
            }
            let mut answer = job.update(shown);
            // Серия ERASE/отмена/OOPS может сменить документ несколько раз
            // за один проход. На устаревшей ревизии запрашиваем новый снимок.
            let mut delays = [0, 10, 40, 120].into_iter();
            loop {
                if !matches!(&answer,Err(e) if superseded(e)) {
                    break;
                }
                // Если уже поступила следующая дельта, объединяем её с
                // незавершённой работой. Не подтверждаем старую версию
                // и не теряем владельцев из ранее отправленных порций.
                pending.extend(rx.try_iter());
                job.changed = None;
                if pending.iter().any(|e| e.tab() == tab) {
                    pending.push_front(Event::Refresh(job));
                    continue 'jobs;
                }
                let Some(delay) = delays.next() else { break };
                std::thread::sleep(Duration::from_millis(delay));
                answer = job.update(shown);
            }
            shown.retry_full = answer.is_err();
            // Обрабатываем пустую дельту в той же очереди, чтобы она
            // не подтвердила незавершённое построение предыдущей версии.
            // COPY показывает размещённые марки до выхода из команды.
            // Подтверждаем запись только после обновления их XRecord.
            if let (Ok(()), Some(version), None) = (&answer, job.version, &job.copies) {
                answer = drawn(job.host.as_ref(), version, false);
            }
            if let Err(e) = answer {
                eprintln!("[Open SPDS] Не удалось обновить графику. {e}");
            }
        }
    }
}

fn drawn(host: &dyn PluginRequestSender, version: u64, register: bool) -> Result<(), String> {
    let mut args = json!({"version":version});
    if register {
        args["before_save"] = json!(true);
    }
    let req = OpRequest::new(1, OP_DRAWING_DRAWN, 1, args.to_string());
    check(&invoke(host, &req)?)
}

impl Display {
    pub(crate) fn load(&mut self, host: &dyn HostApi) {
        self.schedule(host, host.tab_id(), None, None, true);
    }

    pub(crate) fn notify(
        &mut self,
        host: &mut dyn HostApi,
        event: &N,
        selected: Option<&super::movement::Baseline>,
    ) {
        let commit = match event {
            N::CommandStateChanged { tab_id, .. } => {
                self.movement.pending_copy(*tab_id).map(|v| (*tab_id, v))
            }
            _ => None,
        };
        self.movement.notify(host, event, selected);
        if let Some((tab, version)) = commit {
            self.schedule(host, tab, None, Some(version), false);
        }
        match event {
            N::DocumentOpened { tab_id } | N::TabActivated { tab_id } => {
                self.schedule(host, *tab_id, None, None, true)
            }
            N::DocumentChangedDelta {
                tab_id,
                version,
                added,
                modified,
                deleted,
                records,
                full_refresh_required,
                ..
            } => {
                let exact = !*full_refresh_required && records.is_empty();
                let changed = exact.then(|| {
                    added
                        .iter()
                        .chain(modified)
                        .chain(deleted)
                        .map(|h| h.value())
                        .collect::<BTreeSet<_>>()
                });
                self.schedule(host, *tab_id, changed, Some(*version), false);
            }
            N::DocumentTabClosed { tab_id } => {
                if let Some(queue) = &self.queue {
                    let _ = queue.send(Event::Closed(*tab_id));
                }
            }
            _ => (),
        }
    }

    fn schedule(
        &mut self,
        host: &dyn HostApi,
        tab: u64,
        changed: Option<BTreeSet<u64>>,
        version: Option<u64>,
        opened: bool,
    ) {
        if tab != host.tab_id() {
            return;
        }
        let Some(host) = host.plugin_request_sender() else {
            return;
        };
        let queue = self.queue.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || run(rx));
            tx
        });
        let baseline = if changed.as_ref().is_some_and(BTreeSet::is_empty) {
            Default::default()
        } else {
            self.movement.invalidate(tab)
        };
        let _ = queue.send(Event::Refresh(Job {
            opened,
            version,
            tab,
            host,
            changed,
            baseline,
            copies: self.movement.preview(tab),
        }));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    use std::{fs, io::Cursor};

    #[test]
    fn only_a_stale_read_or_publication_is_retried() {
        for code in [
            "UnknownGrant",
            "GrantExpired",
            "NoReadGrant",
            "UnknownHandle",
            "StaleRevision",
        ] {
            assert!(superseded(&ops::OpRefusal::new(code, "stale").text()));
        }
        for code in ["ReadBudgetExhausted", "InvalidRequest", "PermissionDenied"] {
            assert!(!superseded(&ops::OpRefusal::new(code, "stop").text()));
        }
    }

    #[test]
    fn stale_batch_reloads_all_owners_before_acknowledging_the_newest_delta() {
        use ocs_plugin_api::{host::PluginRequestError, ops::OpItemResult};
        use std::sync::{Arc, Mutex};

        struct Script {
            enqueue: Option<Sender<Event>>,
            versions: Arc<Mutex<Vec<u64>>>,
        }
        impl Script {
            fn refresh(self, version: u64) -> Event {
                Event::Refresh(Job {
                    opened: version == 1,
                    version: Some(version),
                    tab: 42,
                    host: Box::new(self),
                    changed: Some([version].into()),
                    baseline: Default::default(),
                    copies: None,
                })
            }
        }
        impl PluginRequestSender for Script {
            fn request(&self, req: Req) -> Result<Resp, PluginRequestError> {
                let Req::OpInvoke { request } = req else {
                    panic!("unexpected request")
                };
                let args: Value = serde_json::from_str(&request.items[0].args_json).unwrap();
                let summary = match request.op_id.as_str() {
                    ops::OP_READ_GRANT => json!({"grant_id":"test"}),
                    OP_DRAWING_READ => {
                        if let Some(tx) = &self.enqueue {
                            assert_eq!(args["handles"], json!(["1"]));
                            for version in [2, 3] {
                                tx.send(
                                    Script {
                                        enqueue: None,
                                        versions: self.versions.clone(),
                                    }
                                    .refresh(version),
                                )
                                .unwrap();
                            }
                            return Ok(Resp::Error("StaleRevision: superseded".into()));
                        }
                        assert!(args.get("handles").is_none());
                        json!({"rev":3,"objects":[],"next":null})
                    }
                    OP_DRAWING_DRAWN => {
                        assert_eq!(
                            args.get("before_save").and_then(Value::as_bool),
                            (args["version"] == 0).then_some(true)
                        );
                        self.versions
                            .lock()
                            .unwrap()
                            .push(args["version"].as_u64().unwrap());
                        args
                    }
                    op => panic!("unexpected operation {op}"),
                };
                Ok(Resp::OpResult(Box::new(OpResponse {
                    request_id: request.request_id,
                    results: vec![OpItemResult {
                        item_id: 1,
                        outcome: OpItemOutcome::Applied {
                            summary_json: summary.to_string(),
                        },
                    }],
                    undo_step: None,
                })))
            }
        }
        let (tx, rx) = mpsc::channel();
        let versions = Arc::new(Mutex::new(Vec::new()));
        tx.send(
            Script {
                enqueue: Some(tx.clone()),
                versions: versions.clone(),
            }
            .refresh(1),
        )
        .unwrap();
        drop(tx);
        run(rx);
        assert_eq!(*versions.lock().unwrap(), [0, 3]);
    }

    #[test]
    fn redraw_depends_on_host_changes_not_the_number_of_sent_items() {
        use ocs_plugin_api::ops::OpItemResult;
        for (summary, changed) in [
            (json!({"changed":false}), false),
            (json!({"changed":true}), true),
            (json!({"cleared":0}), false),
            (json!({"cleared":1}), true),
        ] {
            let op = if summary.get("changed").is_some() {
                OP_GRAPHICS_SET
            } else {
                OP_GRAPHICS_CLEAR
            };
            let mut shown = BTreeSet::new();
            let redraw = send(
                |req| {
                    Ok(OpResponse {
                        request_id: req.request_id,
                        results: vec![OpItemResult {
                            item_id: 1,
                            outcome: OpItemOutcome::Applied {
                                summary_json: summary.to_string(),
                            },
                        }],
                        undo_step: None,
                    })
                },
                op,
                [(1, json!({"owner":"1"}))],
                &mut shown,
            )
            .unwrap();
            assert_eq!(redraw, changed);
            assert_eq!(shown.contains(&1), op == OP_GRAPHICS_SET);
        }
    }

    #[test]
    fn scaled_paper_graphics_retain_annotation_scaling() {
        let mut m = net::fixture_mark(2811.64);
        m.data.net.as_mut().unwrap().symbol_scale = 10.;
        for scale in [1., 75., 100.] {
            m.data.scale = scale;
            let info = graphics(&m, 42);
            assert_eq!(info["paper_anchor"], json!(m.tip()));
            assert_eq!(info["parts"][0]["b"][0], 15.);
            assert_eq!(info["parts"][1]["b"][1], -70.);
            assert_eq!(info["parts"][5]["height"], 35.);
            assert_eq!(info["parts"][5]["value"], "+2,812");
        }
    }

    #[test]
    fn coincident_endpoints_keep_the_arrow_shelf_label_and_overrun() {
        for (y, label) in [(0., "0,000"), (1250., "+1,250")] {
            for dx in [0., -0.] {
                let mut m = net::fixture_mark(y);
                m.origin[0] = 1000.;
                m.data.dx = dx;
                let item = graphics(&m, 42);
                let parts = item["parts"].as_array().unwrap();
                assert_eq!(parts.len(), 6);
                assert_eq!(item["paper_anchor"], json!(m.origin));
                assert_eq!(parts[0]["a"], json!([0., 0., 0.]));
                assert_eq!(parts[0]["b"], json!([1.5, 0., 0.]));
                assert_eq!(parts[1]["a"], parts[0]["a"]);
                assert_eq!(parts[1]["b"], parts[2]["a"]);
                assert!(parts[2]["b"][0].as_f64().unwrap() > 0.);
                assert_eq!(parts[5]["value"], label);
                assert_eq!(m.origin, m.tip());
            }
        }
    }

    #[test]
    fn nonannotative_parts_remain_in_model_units() {
        let mut mark = net::fixture_mark(0.);
        mark.data.net.as_mut().unwrap().annotative = false;
        mark.data.scale = 1.;
        mark.origin[0] = 100.;
        let item = graphics(&mark, 19);
        assert!(item.get("paper_anchor").is_none());
        assert_eq!(item["parts"][0]["a"], json!(mark.tip()));
        assert_eq!(item["parts"][0]["b"], json!([851.5, 0., 0.]));
        assert_eq!(item["parts"][5]["height"], 3.5);
        assert_eq!(item["mode"], "append");
    }

    #[test]
    fn extension_follows_direction_and_paper_scale() {
        for y in [0., 4100.] {
            let mut mark = net::fixture_mark(y);
            mark.origin[0] = 123.;
            for dx in [-750., 750.] {
                mark.data.dx = dx;
                for scale in [1., 75., 100.] {
                    mark.data.scale = scale;
                    for length in [1.5, 2.25, 0.] {
                        mark.data.net.as_mut().unwrap().extension = length;
                        let end = 123. + dx + dx.signum() * length * scale;
                        let full = mark.imported_geometry();
                        assert_eq!(full.lines[0], [[123., y], [end, y]]);
                        let item = graphics(&mark, 42);
                        let parts = item["parts"].as_array().unwrap();
                        assert_eq!(parts.len(), if length == 0. { 5 } else { 6 });
                        assert_eq!(item["paper_anchor"], json!(mark.tip()));
                        assert_eq!(parts[0]["a"], json!([0., 0., 0.]));
                        if length != 0. {
                            assert_eq!(parts[0]["b"], json!([dx.signum() * length, 0., 0.]));
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "Требуется исходный DWG SPDS.NET в SPDS_NET_SAMPLE"]
    fn original_owners_only_no_extra_baseline() {
        let bytes = fs::read(std::env::var_os("SPDS_NET_SAMPLE").unwrap()).unwrap();
        let doc = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
        let mut values = Vec::new();
        for entity in doc.model_space_entities() {
            if let Some(mark) = net::read(&doc, entity).unwrap() {
                let item = graphics(&mark, 42);
                assert_eq!(
                    item["owner"],
                    format!("{:X}", entity.common().handle.value())
                );
                assert_eq!(item["expected_rev"], 42);
                let parts = item["parts"].as_array().unwrap();
                assert_eq!(parts.len(), 6);
                assert!(parts[..5]
                    .iter()
                    .all(|p| p["kind"] == "line" && p["a"].as_array().unwrap().len() == 3));
                assert_eq!(item["paper_anchor"], json!(mark.tip()));
                assert_eq!(parts[0]["a"], json!([0., 0., 0.]));
                assert_eq!(parts[0]["b"], json!([1.5, 0., 0.]));
                assert_eq!(parts[1]["a"], parts[0]["a"]);
                assert_eq!(parts[1]["a"][0], parts[1]["b"][0]);
                assert_eq!(parts[5]["kind"], "text");
                assert_eq!(parts[5]["height"], 3.5);
                assert_eq!(parts[5]["anchor"], "middle_center");
                assert_eq!(parts[5]["style"], "Standard");
                values.push(parts[5]["value"].as_str().unwrap().to_string());
            }
        }
        values.sort();
        assert_eq!(
            values,
            ["+11,606", "+3,509", "+4,100", "+7,454", "+8,108", "+9,764", "0,000"]
        );
    }
}
