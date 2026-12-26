//! Штатная MOVE уже перенесла вершины. Дописываем только изменившиеся
//! показания, объединяя их с последним шагом редактора по версии события.
use super::*;
use ocs_plugin_api::host::HostNotification as N;
use std::sync::{Arc, OnceLock};

pub(super) type Baseline = Arc<OnceLock<Arc<Snapshot>>>;

#[derive(Default)]
pub(super) struct Tracker {
    baseline: HashMap<u64, Baseline>,
    before: HashMap<u64, Arc<Snapshot>>,
}

#[derive(Default)]
pub(super) struct Snapshot {
    native: HashMap<Handle, Mark>,
    blocks: HashMap<Handle, Mark>,
}

impl Snapshot {
    pub(super) fn read(doc: &ocs_plugin_api::host::Document) -> Self {
        let mut snapshot = Self::default();
        for entity in doc.model_space_entities() {
            match entity {
                E::LwPolyline(p) if p.common.extended_data.get_record("SPDS.NET").is_some() => {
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

    fn apply(
        &self,
        host: &mut dyn HostApi,
        tab_id: u64,
        version: u64,
        modified: Option<&[Handle]>,
    ) -> Result<(), String> {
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
        if let Some(handles) = modified {
            handles.iter().copied().for_each(visit);
        } else {
            self.native
                .keys()
                .chain(self.blocks.keys())
                .copied()
                .for_each(visit);
        }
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
        if changes.is_empty() && updates.is_empty() {
            return Ok(());
        }
        host.begin_undo_group_joining(TITLE, tab_id, version);
        let result = source::update(host, &changes).and_then(|_| {
            if updates.is_empty() {
                Ok(())
            } else {
                crate::level::properties::apply(host, updates)
            }
        });
        host.end_undo_group();
        result
    }
}

impl Tracker {
    // При быстром MOVE уведомление о начале иногда приходит, когда вершины
    // уже перемещены. Сохраняем отметки из последнего подтверждённого
    // снимка графики. Каждое изменение заменяет ячейку, так что старый
    // фоновый ответ не попадёт в следующее перемещение.
    pub(super) fn invalidate(&mut self, tab: u64) -> Baseline {
        let slot = Baseline::default();
        self.baseline.insert(tab, slot.clone());
        slot
    }

    pub(super) fn notify(&mut self, host: &mut dyn HostApi, event: &N) {
        match event {
            N::CommandStateChanged {
                tab_id,
                command: Some(name),
            } => {
                self.before.remove(tab_id);
                if host.tab_id() == *tab_id && name.eq_ignore_ascii_case("MOVE") {
                    let marks = self
                        .baseline
                        .get(tab_id)
                        .and_then(|b| b.get())
                        .cloned()
                        .unwrap_or_else(|| Arc::new(Snapshot::read(host.document())));
                    if !marks.native.is_empty() || !marks.blocks.is_empty() {
                        self.before.insert(*tab_id, marks);
                    }
                }
            }
            // О завершении команды OCS сообщает до списка изменений.
            N::DocumentChangedDelta {
                tab_id,
                version,
                modified,
                full_refresh_required,
                added,
                deleted,
                ..
            } => {
                if modified.is_empty()
                    && !*full_refresh_required
                    && added.is_empty()
                    && deleted.is_empty()
                {
                    return;
                }
                let Some(before) = self.before.remove(tab_id) else {
                    return;
                };
                if host.tab_id() != *tab_id || !added.is_empty() || !deleted.is_empty() {
                    return;
                }
                let result = before.apply(
                    host,
                    *tab_id,
                    *version,
                    (!*full_refresh_required).then_some(modified.as_slice()),
                );
                if let Err(e) = result {
                    host.push_error(&format!(
                        "Не удалось пересчитать отметки после перемещения. {e}"
                    ))
                }
            }
            N::DocumentTabClosed { tab_id } | N::DocumentOpened { tab_id } => {
                self.baseline.remove(tab_id);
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
