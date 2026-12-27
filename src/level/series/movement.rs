//! Штатная MOVE уже перенесла вершины. Дописываем только изменившиеся
//! показания, объединяя их с последним шагом редактора по версии события.
use super::*;
use ocs_plugin_api::host::HostNotification as N;
use std::sync::{Arc, OnceLock};

pub(crate) type Baseline = Arc<OnceLock<Arc<Snapshot>>>;

#[derive(Default)]
pub(super) struct Tracker {
    seen: HashMap<u64, u64>,
    baseline: HashMap<u64, Baseline>,
    before: HashMap<u64, (String, Option<Arc<Snapshot>>)>,
    last: HashMap<u64, LastMove>,
    copies: HashMap<u64, CopyRun>,
}

// В одной команде COPY может быть несколько размещений. API 104
// объединяет запись с отменой редактора только для последней версии.
#[derive(Default)]
struct CopyRun {
    version: u64,
    before: Option<Arc<Snapshot>>,
    edits: crate::sign::CopyEdits,
    placements: Vec<crate::sign::native::Copies>,
}

impl CopyRun {
    fn placed(
        &mut self,
        host: &mut dyn HostApi,
        previous: u64,
        version: u64,
        added: &[Handle],
    ) -> Result<(), String> {
        if added.is_empty() {
            return Ok(());
        }
        let (matrices, placements) = crate::sign::native::changes(host, (previous, version), true);
        self.placements.extend(
            placements
                .into_iter()
                .filter(|m| m.values().any(|id| added.contains(&Handle::new(*id)))),
        );
        let before = self
            .before
            .get_or_insert_with(|| Arc::new(Snapshot::read(host.document())));
        let edits = before.signs.transformed(host, added, true, &matrices)?;
        self.edits.extend(edits);
        Ok(())
    }

    fn finish(self, host: &mut dyn HostApi, tab_id: u64) -> Result<(), String> {
        let records = if self.placements.is_empty() {
            vec![]
        } else {
            crate::frame::links::copied(host.document(), &self.placements)
        };
        self.edits.commit(host, tab_id, self.version, records)
    }
}

struct LastMove {
    handles: Vec<Handle>,
    history: crate::sign::AnchorHistory,
}

#[derive(Default, Clone)]
pub(crate) struct Snapshot {
    native: HashMap<Handle, Mark>,
    signs: crate::sign::Anchors,
    copy_slope: Option<bool>,
    frames: bool,
    blocks: HashMap<Handle, Mark>,
}

impl Snapshot {
    pub(crate) fn read(doc: &ocs_plugin_api::host::Document) -> Self {
        let mut snapshot = Self::default();
        snapshot.frames = crate::frame::paper::layouts(doc).any(|e| {
            matches!(e, E::LwPolyline(_))
                && matches!(crate::frame::net::read(doc, e), Some((19, _)))
        });
        for entity in doc.model_space_entities() {
            match entity {
                E::LwPolyline(p) if p.common.extended_data.get_record("SPDS.NET").is_some() => {
                    snapshot.signs.collect(doc, entity);
                    if let Some(mark) = source::from_document(doc, p.common.handle) {
                        snapshot.native.insert(mark.handle, mark);
                    }
                }
                E::Insert(i) if i.block_name.starts_with(PREFIX) => {
                    if let Some(mark) = Mark::read_block(doc, i) {
                        snapshot.blocks.insert(mark.handle, mark);
                    }
                }
                _ => {}
            }
        }
        snapshot
    }

    pub(crate) fn for_selection(doc: &ocs_plugin_api::host::Document, ids: &[Handle]) -> Self {
        let mut snapshot = Self::read(doc);
        snapshot.copy_slope = Some(snapshot.signs.needs_copy(ids));
        snapshot
    }

    fn restore(&mut self, matrices: &crate::sign::native::Changes) {
        self.signs.restore(matrices);
        for (id, matrix) in matrices {
            let Some([dx, dy]) = crate::sign::native::translation(matrix) else {
                continue;
            };
            let h = Handle::new(*id);
            if let Some(mark) = self.native.get_mut(&h) {
                mark.origin[0] -= dx;
                mark.origin[1] -= dy;
                // Для полилинии ноль рассчитан как Y минус сохранённое vl.
                mark.data.zero -= dy;
            }
            if let Some(mark) = self.blocks.get_mut(&h) {
                mark.origin[0] -= dx;
                mark.origin[1] -= dy;
            }
        }
    }

    fn apply(
        &self,
        host: &mut dyn HostApi,
        tab_id: u64,
        (version, matrices): (u64, &crate::sign::native::Changes),
        modified: Option<&[Handle]>,
        command: &str,
    ) -> Result<Option<crate::sign::AnchorHistory>, String> {
        let mut moved = Vec::new();
        let mut blocks = Vec::new();
        let visit = |h: Handle| {
            if let Some(old) = self.native.get(&h) {
                if let Some(now) = source::load(host, h).filter(|m| translated(old, m)) {
                    moved.push((old, now));
                }
            } else if let Some(old) = self.blocks.get(&h) {
                if let Some(E::Insert(i)) = host.document().get_entity(h) {
                    if let Some(now) = Mark::read(host, i).filter(|m| {
                        m.data == old.data
                            && m.format == old.format
                            && (m.origin[1] - old.origin[1]).abs() > EPS
                    }) {
                        blocks.push((old, now));
                    }
                }
            }
        };
        if command == "MOVE" {
            if let Some(handles) = modified {
                handles.iter().copied().for_each(visit);
            } else {
                self.native
                    .keys()
                    .chain(self.blocks.keys())
                    .copied()
                    .for_each(visit);
            }
        }
        let signs = if self.signs.is_empty() {
            vec![]
        } else {
            let all;
            let ids = if let Some(changed) = modified {
                changed
            } else {
                all = host
                    .document()
                    .model_space_entities()
                    .map(|e| e.common().handle)
                    .collect::<Vec<_>>();
                &all
            };
            self.signs.transformed(host, ids, false, matrices)?
        };
        let changes = recompute(&self.native, moved);
        // Старые INSERT хранят только Y нуля. Без X базы нельзя надёжно
        // отличить соседние серии, поэтому обновляем лишь выбранные блоки.
        let zeros: Vec<_> = blocks
            .iter()
            .filter(|(old, _)| (old.origin[1] - old.data.zero).abs() < EPS)
            .map(|(old, m)| (old.data.zero, m.origin[1]))
            .collect();
        let mut updates = vec![];
        for (old, now) in &blocks {
            let mut next = now.clone();
            if blocks.len() > 1 {
                if let Some((_, y)) = zeros
                    .iter()
                    .find(|(zero, _)| (old.data.zero - zero).abs() < EPS)
                {
                    next.data.zero = *y;
                }
            }
            updates.push(now.prepare(host, &next)?);
        }
        if changes.is_empty() && updates.is_empty() && signs.is_empty() {
            return Ok(Default::default());
        }
        let history = modified
            .and_then(|ids| crate::sign::AnchorHistory::capture(host, &self.signs, ids, &signs));
        host.begin_undo_group_joining(
            if signs.is_empty() {
                TITLE
            } else {
                "Обозначения"
            },
            tab_id,
            version,
        );
        let result = source::update(host, &changes)
            .and_then(|_| crate::sign::apply_anchors(host, &signs))
            .and_then(|_| {
                if updates.is_empty() {
                    Ok(())
                } else {
                    crate::level::properties::apply(host, updates)
                }
            });
        host.end_undo_group();
        result.map(|_| history)
    }
}

impl Tracker {
    pub(super) fn preview(&self, tab: u64) -> Option<crate::sign::CopyEdits> {
        self.copies
            .get(&tab)
            .filter(|run| !run.edits.is_empty())
            .map(|run| run.edits.clone())
    }

    pub(super) fn pending_copy(&self, tab: u64) -> Option<u64> {
        self.copies
            .get(&tab)
            .filter(|run| !run.edits.is_empty() || !run.placements.is_empty())
            .map(|run| run.version)
    }

    // При быстром MOVE уведомление о начале иногда приходит, когда вершины
    // уже перемещены. Сохраняем отметки из последнего подтверждённого
    // снимка графики. Каждое изменение заменяет ячейку, так что старый
    // фоновый ответ не попадёт в следующее перемещение.
    pub(super) fn invalidate(&mut self, tab: u64) -> Baseline {
        let slot = Baseline::default();
        self.baseline.insert(tab, slot.clone());
        slot
    }

    pub(super) fn notify(
        &mut self,
        host: &mut dyn HostApi,
        event: &N,
        selected: Option<&Baseline>,
    ) {
        if let N::CommandStateChanged { tab_id, .. } = event {
            if let Some(run) = self
                .copies
                .remove(tab_id)
                .filter(|_| host.tab_id() == *tab_id)
            {
                if let Err(e) = run.finish(host, *tab_id) {
                    host.push_error(&format!("Не удалось обновить записи копий. {e}"));
                }
            }
        }
        match event {
            N::CommandStateChanged {
                tab_id,
                command: Some(name),
            } => {
                self.before.remove(tab_id);
                let cmd = name.to_ascii_uppercase();
                if !matches!(cmd.as_str(), "MOVE" | "ROTATE") {
                    self.last.remove(tab_id);
                }
                if host.tab_id() == *tab_id && matches!(cmd.as_str(), "MOVE" | "ROTATE" | "COPY") {
                    // При Undo и быстром начале следующей команды фоновая
                    // перерисовка может ещё идти. Снимок для палитры
                    // сделан до показа свойств и до перемещения вершин.
                    let marks = selected
                        .and_then(|b| b.get())
                        .or_else(|| self.baseline.get(tab_id).and_then(|b| b.get()))
                        .cloned();
                    // На старте команды редактор может ждать ответа без
                    // документа. В таком вызове document() вернёт пустой
                    // чертёж. Недостающие данные восстановим по дельте.
                    if let Some(m) = &marks {
                        if cmd == "COPY" && !m.frames && m.copy_slope == Some(false) {
                            return;
                        }
                        if !(cmd == "COPY" && m.frames)
                            && m.signs.is_empty()
                            && (cmd != "MOVE" || m.native.is_empty() && m.blocks.is_empty())
                        {
                            return;
                        }
                    }
                    if cmd == "COPY" {
                        self.copies.insert(
                            *tab_id,
                            CopyRun {
                                before: marks,
                                ..Default::default()
                            },
                        );
                    } else {
                        self.before.insert(*tab_id, (cmd, marks));
                    }
                }
            }

            N::DocumentChangedDelta {
                tab_id,
                version,
                modified,
                full_refresh_required,
                added,
                deleted,
                ..
            } => {
                let previous = self
                    .seen
                    .insert(*tab_id, *version)
                    .unwrap_or_else(|| version.saturating_sub(1));
                // Обновление графики (в частности, после Undo) тоже присылает
                // пустую дельту с full_refresh_required. У неё другая версия,
                // объединять с ней результат следующей команды нельзя.
                if let Some(run) = self.copies.get_mut(tab_id) {
                    // U внутри COPY откатывает только последнее размещение.
                    // Для присоединения подписи к оставшимся копиям нужна
                    // граница после U, даже при полном обновлении чертежа.
                    run.version = *version;
                    if host.tab_id() == *tab_id {
                        if let Err(e) = run.placed(host, previous, *version, added) {
                            host.push_error(&format!(
                                "Не удалось вычислить положение подписи. {e}"
                            ));
                        }
                    }
                    return;
                }
                if modified.is_empty() && added.is_empty() && deleted.is_empty() {
                    return;
                }
                let Some((cmd, before)) = self.before.remove(tab_id) else {
                    if !added.is_empty()
                        || !deleted.is_empty()
                        || self
                            .last
                            .get(tab_id)
                            .is_some_and(|last| modified.iter().any(|h| !last.handles.contains(h)))
                    {
                        self.last.remove(tab_id);
                    }
                    return;
                };
                if host.tab_id() != *tab_id || !added.is_empty() || !deleted.is_empty() {
                    return;
                }
                let (matrices, _) = crate::sign::native::changes(host, (previous, *version), false);
                // После отмены или повтора снимок выделения может уже
                // содержать новые вершины, но ещё прежние значения vl.
                // Журнал редактора однозначно задаёт предыдущую геометрию.
                let mut before = if !matrices.is_empty() {
                    let mut snapshot = Snapshot::read(host.document());
                    snapshot.restore(&matrices);
                    Arc::new(snapshot)
                } else if let Some(snapshot) = before {
                    snapshot
                } else {
                    return;
                };
                if let Some(anchors) = self
                    .last
                    .remove(tab_id)
                    .filter(|last| !*full_refresh_required && *modified == last.handles)
                    .and_then(|last| last.history.recover(host))
                {
                    Arc::make_mut(&mut before).signs = anchors;
                }
                let result = before.apply(
                    host,
                    *tab_id,
                    (*version, &matrices),
                    (!*full_refresh_required).then_some(modified.as_slice()),
                    &cmd,
                );
                match result {
                    Ok(Some(history)) => {
                        self.last.insert(
                            *tab_id,
                            LastMove {
                                history,
                                handles: modified.clone(),
                            },
                        );
                    }
                    Err(e) => host.push_error(&format!(
                        "Не удалось обновить оформление после изменения. {e}"
                    )),
                    _ => {}
                }
            }
            N::DocumentTabClosed { tab_id } | N::DocumentOpened { tab_id } => {
                self.last.remove(tab_id);
                self.copies.remove(tab_id);
                self.baseline.remove(tab_id);
                self.seen.remove(tab_id);
                self.before.remove(tab_id);
            }
            _ => {}
        }
    }
}

const EPS: f64 = 1e-7;
fn translated(old: &Mark, now: &Mark) -> bool {
    old.format == now.format
        && old.data.net == now.data.net
        && old.data.up == now.data.up
        && (now.data.dx - old.data.dx).abs() < EPS
        && ((now.origin[1] - now.data.zero) - (old.origin[1] - old.data.zero)).abs() < EPS
        && ((now.origin[0] - old.origin[0]).abs() > EPS
            || (now.origin[1] - old.origin[1]).abs() > EPS)
}

fn recompute(before: &HashMap<Handle, Mark>, moved: Vec<(&Mark, Mark)>) -> Vec<(Mark, Mark)> {
    // Группы определяет исходная базовая точка, даже если у двух
    // независимых серий на чертеже одинаковая отметка 0,000.
    if moved.is_empty() {
        return vec![];
    }
    let mut bases = Vec::new();
    if moved.len() > 1 {
        for (old, now) in &moved {
            if (old.origin[1] - old.data.zero).abs() < EPS {
                let base = old.data.net.as_ref().unwrap().base;
                bases.push((
                    base,
                    [base[0] + (now.origin[0] - old.origin[0]), now.origin[1]],
                ));
            }
        }
    }
    let mut moved = moved
        .into_iter()
        .map(|(old, m)| (old.handle, m))
        .collect::<HashMap<_, _>>();
    let mut changes = Vec::new();
    for (&h, old) in before {
        let base = old.data.net.as_ref().unwrap().base;
        let new_base = bases
            .iter()
            .find(|(b, _)| (b[0] - base[0]).abs() < EPS && (b[1] - base[1]).abs() < EPS);
        let now = match moved.remove(&h) {
            Some(m) => m,
            None if new_base.is_some() => old.clone(),
            None => continue,
        };
        let mut next = now.clone();
        if let Some((_, b)) = new_base {
            next.data.net.as_mut().unwrap().base = *b;
            next.data.zero = b[1];
        } else {
            // У части исходных DWG локальное показание откалибровано
            // независимо от py. Сохраняем тот же отсчёт, что у ручки BASE.
            next.data.zero = old.data.zero;
        }
        if now != next {
            changes.push((now, next))
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_move_preserves_the_local_datum_and_neighbours() {
        let h = Handle::new(0xB);
        let mut now = net::fixture_mark(2985.);
        now.handle = h;
        now.origin[0] = 1050.;
        now.data.zero = 985.;
        let mut snapshot = Snapshot::default();
        snapshot.native.insert(h, now.clone());
        let other = net::fixture_mark(8000.);
        snapshot.native.insert(Handle::new(0xC), other.clone());
        snapshot.restore(
            &[(
                h.value(),
                [
                    1., 0., 0., 50., 0., 1., 0., -15., 0., 0., 1., 0., 0., 0., 0., 1.,
                ],
            )]
            .into(),
        );
        let old = &snapshot.native[&h];
        assert_eq!(&old.origin[..2], &[1000., 3000.]);
        assert_eq!(old.data.zero, 1000.);
        assert!(translated(old, &now));
        let updates = recompute(&snapshot.native, vec![(old, now)]);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].1.metres(), 1.985);
        assert_eq!(snapshot.native[&Handle::new(0xC)], other);
    }
}
