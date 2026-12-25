//! У плагина один набор ручек на документ. Штатные ручки INSERT остаются у редактора.
use ocs_plugin_api::host::{
    document::acadrust::entities::{EntityCommon, Insert},
    CustomGripEvent, CustomGripPhase, CustomGripResponse, EntityType as E, Handle, HostApi,
    HostNotification, TableOperation,
};
use std::collections::HashMap;

#[derive(Default)]
pub struct Grips {
    selected: HashMap<u64, Selected>,
    dragging: Option<u64>,
}
#[derive(PartialEq)]
enum Selected {
    Plan(crate::level::plan::Mark),
    Axis(crate::axis::Axis),
    Grid(crate::axis::grid::Grid),
    PlanNet(crate::level::plan::net::Plan),
    Level(crate::level::series::Mark),
}

impl Selected {
    fn read(host: &mut dyn HostApi, handle: Handle) -> Option<Self> {
        // Дешёвая проверка до запроса полного снимка чертежа.
        let i = match host.entities_batch(&[handle]).ok()?.pop()?? {
            E::Insert(i) => i,
            E::LwPolyline(p)
                if p.common.extended_data.get_record("SPDS.NET").is_some()
                    && crate::level::series::source::enabled(host) =>
            {
                return crate::level::series::source::load(host, handle)
                    .map(Self::Level)
                    .or_else(|| crate::level::plan::net::load(host, handle).map(Self::PlanNet))
                    .or_else(|| crate::axis::load(host, handle).map(Self::Axis))
                    .or_else(|| crate::axis::grid::load(host, handle).map(Self::Grid))
            }
            _ => return None,
        };
        if i.block_name.starts_with(crate::level::plan::PREFIX) {
            crate::level::plan::Mark::read(host, &i).map(Self::Plan)
        } else if i.block_name.starts_with(crate::level::series::PREFIX) {
            crate::level::series::Mark::read(host, &i).map(Self::Level)
        } else {
            None
        }
    }
    fn publish(&self, host: &mut dyn HostApi) -> Result<(), String> {
        match self {
            Self::Level(m) => m.publish(host),
            Self::Plan(m) => m.publish(host),
            Self::PlanNet(m) => m.publish(host),
            Self::Axis(m) => m.publish(host),
            Self::Grid(m) => m.publish(host),
        }
    }
    fn accepts(&self, event: &CustomGripEvent) -> bool {
        match self {
            Self::Level(m) => m.accepts(event),
            Self::Plan(m) => m.accepts(event),
            Self::PlanNet(m) => m.accepts(event),
            Self::Axis(m) => m.accepts(event),
            Self::Grid(m) => m.accepts(event),
        }
    }
}

impl Grips {
    pub fn notify(&mut self, host: &mut dyn HostApi, event: HostNotification) {
        match event {
            HostNotification::SelectionChangedDigest { tab_id, count, .. } => {
                // Быстрый повторный выбор после COPY может обогнать
                // уведомление о предыдущем снятии выделения.
                let check = count == 1 || self.selected.contains_key(&tab_id);
                self.refresh(host, tab_id, check, false)
            }
            HostNotification::DrawingChanged { tab_id, .. }
                if self.selected.contains_key(&tab_id) =>
            {
                self.refresh(host, tab_id, true, true)
            }
            HostNotification::DocumentOpened { tab_id } if self.selected.contains_key(&tab_id) => {
                self.selected.remove(&tab_id);
                let _ = host.set_plugin_grips(crate::MANIFEST.id, vec![]);
                self.refresh(host, tab_id, true, false);
            }
            HostNotification::DocumentTabClosed { tab_id } => {
                if self.dragging == Some(tab_id) {
                    self.dragging = None;
                }
                self.selected.remove(&tab_id);
            }
            _ => {}
        }
    }

    fn refresh(&mut self, host: &mut dyn HostApi, tab: u64, single: bool, drawing_changed: bool) {
        let current = if single {
            match host.selection().as_slice() {
                [h] => Selected::read(host, *h),
                _ => None,
            }
        } else {
            None
        };
        // Одно изменение определения может вызвать серию уведомлений.
        // Оставляем набор ручек без изменений, если данные те же.
        if drawing_changed && self.selected.get(&tab) == current.as_ref() {
            return;
        }
        if let Some(item) = current {
            match item.publish(host) {
                Ok(()) => {
                    self.selected.insert(tab, item);
                    return;
                }
                Err(e) => host.push_error(&e),
            }
        }
        if self.selected.remove(&tab).is_some() {
            let _ = host.set_plugin_grips(crate::MANIFEST.id, vec![]);
        }
    }

    pub fn drag(&mut self, host: &mut dyn HostApi, event: CustomGripEvent) -> CustomGripResponse {
        use CustomGripPhase::*;
        if event.phase == Cancel {
            self.dragging = None;
            return Default::default();
        }
        if event.phase == Begin {
            self.dragging = Some(host.tab_id());
        }
        let Some(tab) = self.dragging else {
            return Default::default();
        };
        if event.phase == Settle {
            self.dragging = None;
        }
        let Some(item) = self.selected.get(&tab).filter(|s| s.accepts(&event)) else {
            return Default::default();
        };
        if event.phase == Settle {
            if host.tab_id() == tab {
                let result = match item {
                    Selected::Level(m) => m.commit(host, &event),
                    Selected::Plan(m) => m.commit(host, event.point),
                    Selected::PlanNet(m) => m.commit(host, event.point),
                    Selected::Axis(m) => m.commit(host, &event),
                    Selected::Grid(m) => m.commit(host, &event),
                };
                if let Err(e) = result {
                    host.push_error(&e)
                }
                self.refresh(host, tab, true, false);
            }
            return Default::default();
        }
        let preview = match item {
            Selected::Level(m) => m.preview(&event),
            Selected::Plan(m) => m.preview(event.point),
            Selected::PlanNet(m) => m.preview(event.point),
            Selected::Axis(m) => m.preview(&event),
            Selected::Grid(m) => m.preview(&event),
        };
        CustomGripResponse {
            preview,
            ..Default::default()
        }
    }
}

// API 81 не допускает смену определения внутри обновления INSERT.
// При редактировании копии не разрываем внешние связи и заменяем
// только выбранное вхождение после успешного создания отдельного блока.
pub(crate) fn detach(common: &mut EntityCommon) -> Result<(), String> {
    if !common.reactors.is_empty() || common.xdictionary_handle.is_some_and(|h| !h.is_null()) {
        return Err("У блока есть внешние связи. Сохраните его как отдельный блок.".into());
    }
    common.handle = Handle::NULL;
    common.owner_handle = Handle::NULL;
    common.entity_mode = None;
    common.graphic_data = None;
    common.raw_record = None;
    Ok(())
}
// Один алгоритм разделения копий для команды редактора и отложенного Enter.
pub(crate) trait BlockWriter {
    fn add_parts(&mut self, parts: Vec<E>) -> Vec<Handle>;
    fn put_insert(&mut self, insert: Insert) -> Handle;
    fn erase_part(&mut self, id: Handle) -> bool;
    fn edit_table(&mut self, op: TableOperation) -> Result<Handle, String>;
    fn mark_dirty(&mut self);
}
impl<T: HostApi + ?Sized> BlockWriter for T {
    fn add_parts(&mut self, parts: Vec<E>) -> Vec<Handle> {
        self.add_entities(parts)
    }
    fn put_insert(&mut self, insert: Insert) -> Handle {
        self.add_entity(E::Insert(insert))
    }
    fn erase_part(&mut self, id: Handle) -> bool {
        self.remove_entity(id)
    }
    fn edit_table(&mut self, op: TableOperation) -> Result<Handle, String> {
        self.table_operation(op)
    }
    fn mark_dirty(&mut self) {
        self.set_dirty()
    }
}

pub(crate) fn detach_copy(parts: &mut [E], copy: &mut Insert) -> Result<(), String> {
    detach(&mut copy.common)?;
    copy.seqend_handle = None;
    for attr in &mut copy.attributes {
        detach(&mut attr.common)?;
        // ATTDEF старого определения не принадлежит новой копии. Как
        // при первичной вставке, редактор привязывает атрибут по тегу.
        attr.attdef_handle = Handle::NULL;
    }
    for part in parts {
        detach(part.common_mut())?;
    }
    Ok(())
}
