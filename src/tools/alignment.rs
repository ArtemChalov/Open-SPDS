//! Обе команды работают с владельцами графики OCS. Только подтверждённая
//! группа попадает в align(), временная подсветка не записывается в DWG.
use super::*;
use crate::level::{native, plan, series};
use ocs_plugin_api::ipc::protocol::PluginResponse;
use ocs_plugin_api::ops::{OpRequest, OP_STAGE, OP_STAGE_DISCARD};
use serde_json::json;
use std::sync::{
    mpsc::{self, Sender},
    Arc,
};

enum Symbol {
    Section(Box<series::Mark>),
    Plan(Box<plan::Mark>),
    Other(Vec<PreviewWire>),
}

struct Candidate {
    symbol: Symbol,
    locked: bool,
    source: bool,
}

impl Candidate {
    fn highlight(&self) -> Vec<PreviewWire> {
        let mut wires = match &self.symbol {
            Symbol::Section(mark) => mark.preview_wires(None),
            Symbol::Plan(mark) => mark.highlight(),
            Symbol::Other(w) => w.clone(),
        };
        // Очень длинное примечание не должно сорвать показ самой отметки.
        wires.truncate(ocs_plugin_api::ops::MAX_STAGE_WIRES);
        for w in &mut wires {
            let (PreviewWire::Polyline { color, .. }
            | PreviewWire::Arc { color, .. }
            | PreviewWire::Circle { color, .. }) = w;
            *color = Some([1.0, 0.60, 0.03, 1.0]);
        }
        wires
    }
}

struct Alignment {
    tab: u64,
    kind: Kind,
    levels: HashMap<Handle, Candidate>,
    base: Option<Reference>,
    targets: Vec<Handle>,
    sender: Arc<dyn PluginRequestSender>,
}

pub(super) fn start(host: &mut dyn HostApi, kind: Kind, sender: Box<dyn PluginRequestSender>) {
    let doc = host.document();
    let arrow = native::arrow(host);
    let mut levels = HashMap::new();
    for entity in doc.model_space_entities() {
        let layer = doc.layers.get(&entity.common().layer);
        if layer.is_some_and(|l| !l.is_visible()) {
            continue;
        }
        let symbol = match entity {
            E::LwPolyline(_) => {
                if let Ok(Some(mark)) = series::net::read(doc, entity) {
                    Symbol::Section(Box::new(mark))
                } else if let Some(m) = plan::net::read(doc, entity) {
                    Symbol::Other(m.preview(m.base()))
                } else {
                    continue;
                }
            }
            E::MultiLeader(m) => {
                let Some(mark) = native::Native::read(m, arrow) else {
                    continue;
                };
                let z = mark.tip.z;
                Symbol::Other(vec![PreviewWire::new(vec![
                    P::from(mark.tip).pt(z),
                    P::from(mark.elbow).pt(z),
                    P(mark.text.x, mark.elbow.y).pt(z),
                ])])
            }
            E::Insert(i) if i.block_name.to_ascii_uppercase().starts_with("SPDS_LEVEL_") => {
                if let Some(mark) = series::Mark::read(host, i) {
                    Symbol::Section(Box::new(mark))
                } else if i.block_name.starts_with(series::PREFIX) {
                    // Пропускаем повреждённые или неподдерживаемые серии.
                    continue;
                } else if let Some(mark) = plan::Mark::read(host, i) {
                    Symbol::Plan(Box::new(mark))
                } else if i
                    .attributes
                    .iter()
                    .any(|a| a.tag.eq_ignore_ascii_case("LEVEL"))
                {
                    let transform = i.get_transform();
                    let lines = doc
                        .entities_in_block(&i.block_name)
                        .filter_map(|part| {
                            let E::Line(l) = part else { return None };
                            let mut l = l.clone();
                            l.apply_transform(&transform);
                            Some(PreviewWire::line(
                                P::from(l.start).pt(l.start.z),
                                P::from(l.end).pt(l.end.z),
                                None,
                            ))
                        })
                        .collect();
                    Symbol::Other(lines)
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        levels.insert(
            entity.common().handle,
            Candidate {
                symbol,
                locked: layer.is_some_and(|l| l.is_locked()),
                source: matches!(entity, E::LwPolyline(_)),
            },
        );
    }
    if levels.len() < 2 {
        host.push_error("Нужны хотя бы две видимые отметки уровня.");
        return;
    }
    if !host.selection().is_empty() {
        if let Err(e) = host.set_selection(&[]) {
            host.push_error(&e);
            return;
        }
    }
    host.start_interactive(Box::new(Alignment {
        tab: host.tab_id(),
        kind,
        levels,
        base: None,
        targets: Vec::new(),
        sender: sender.into(),
    }));
}

impl Alignment {
    fn error(&self, msg: &str) -> CommandStep {
        let _ = self.sender.request(PluginRequest::PushError(msg.into()));
        CommandStep::NeedPoint
    }
}

// Пока OCS ждёт ответ на щелчок, API 93 не принимает операции
// временной графики. Канал принадлежит одному выбору базы и одной вкладке.
struct Reference {
    id: Handle,
    corrections: Sender<Correction>,
}

struct Correction {
    observed: Vec<Handle>,
    keep: Vec<Handle>,
}

impl Correction {
    fn apply(mut self, host: &dyn PluginRequestSender) {
        // Рамка может захватить саму базу и посторонние объекты.
        // Не перезаписываем выбор, если за это время он уже изменился.
        let Ok(PluginResponse::Selection(mut current)) =
            series::display::request(host, || PluginRequest::GetSelection)
        else {
            return;
        };
        current.sort_unstable_by_key(|h| h.value());
        self.observed.sort_unstable_by_key(|h| h.value());
        if current == self.observed {
            let _ = host.request(PluginRequest::SetSelection { handles: self.keep });
        }
    }
}

fn highlight(host: Arc<dyn PluginRequestSender>, wires: Vec<PreviewWire>) -> Sender<Correction> {
    let (tx, rx) = mpsc::channel::<Correction>();
    std::thread::spawn(move || {
        let key = format!("spds-align-{}", uuid::Uuid::new_v4());
        let overlay = |op: &str, args: serde_json::Value| {
            let req = OpRequest::new(1, op, 1, args.to_string());
            let answer = series::display::invoke(host.as_ref(), &req)?;
            series::display::check(&answer)
        };
        let staged = overlay(OP_STAGE, json!({"key":key,"wires":wires}));
        if let Err(e) = &staged {
            let _ = host.request(PluginRequest::PushInfo(format!(
                "Не удалось подсветить базовую отметку. {e}"
            )));
        }
        // После Enter, Esc, сброса базы или закрытия вкладки канал закрыт.
        for correction in rx {
            correction.apply(host.as_ref());
        }
        if staged.is_ok() {
            let _ = overlay(OP_STAGE_DISCARD, json!({"key":key}));
        }
    });
    tx
}

impl InteractiveCommand for Alignment {
    fn prompt(&self) -> String {
        if self.base.is_none() {
            "Укажите любую часть базовой отметки".into()
        } else {
            format!(
                "Отметки по одной или рамкой · выбрано {} · Enter применить",
                self.targets.len()
            )
        }
    }
    fn needs_object_pick(&self) -> bool {
        self.base.is_none()
    }
    fn is_selection_gathering(&self) -> bool {
        self.base.is_some()
    }
    fn accepts_drag_selection(&self) -> bool {
        self.base.is_some()
    }
    fn selection_rejects_locked_layers(&self) -> bool {
        self.base.is_some()
    }
    fn on_point(&mut self, _: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
    fn on_object_pick(&mut self, id: Handle, _: [f64; 3]) -> CommandStep {
        let Some(candidate) = self.levels.get(&id) else {
            return self.error("Выберите отметку уровня.");
        };
        self.base = Some(Reference {
            id,
            corrections: highlight(self.sender.clone(), candidate.highlight()),
        });
        CommandStep::NeedPoint
    }
    fn on_selection_complete(&mut self, handles: Vec<Handle>) -> CommandStep {
        let Some(base) = &self.base else {
            return CommandStep::NeedPoint;
        };
        let mut seen = std::collections::HashSet::new();
        self.targets = handles
            .iter()
            .copied()
            .filter(|h| {
                *h != base.id && self.levels.get(h).is_some_and(|c| !c.locked) && seen.insert(*h)
            })
            .collect();
        if self.targets.len() != handles.len() {
            let _ = base.corrections.send(Correction {
                observed: handles,
                keep: self.targets.clone(),
            });
        }
        CommandStep::NeedPoint
    }
    fn on_undo_step(&mut self) -> Option<CommandStep> {
        let base = self.base.as_ref()?;
        if self.targets.is_empty() {
            self.base = None;
        } else {
            let observed = self.targets.clone();
            self.targets.pop();
            let _ = base.corrections.send(Correction {
                observed,
                keep: self.targets.clone(),
            });
        }
        Some(CommandStep::NeedPoint)
    }
    fn on_enter(&mut self) -> CommandStep {
        let Some(base) = &self.base else {
            return self.error("Укажите базовую отметку.");
        };
        let Some(first) = self.targets.first() else {
            return self.error("Выберите хотя бы одну выравниваемую отметку.");
        };
        if self
            .targets
            .iter()
            .any(|h| self.levels[h].source != self.levels[first].source)
        {
            return self.error("Выравнивайте полилинии SPDS.NET и блоки отдельными группами.");
        }
        let mut ids = vec![base.id];
        ids.append(&mut self.targets);
        self.base = None;
        *PENDING.lock().unwrap() = Some((self.tab, self.kind, Job::Edit(ids)));
        CommandStep::Dispatch("SPDS_DRAW_APPLY".into())
    }
}
