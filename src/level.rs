//! Отметка уровня в виде стандартного блока с одним или двумя атрибутами.
pub(crate) mod native;
pub(crate) mod plan;
pub(crate) mod properties;
pub(crate) mod series;
pub(crate) mod style;
use ocs_plugin_api::dialog::{
    DialogControl as C, DialogDef, DialogResponse, DialogRow, DialogValue as V,
};
use ocs_plugin_api::host::document::acadrust::{
    entities::{
        attribute_definition::{HorizontalAlignment, VerticalAlignment},
        AttributeDefinition, AttributeEntity, Entity, Insert, Line,
    },
    types::Vector3,
};
use ocs_plugin_api::host::{
    CommandStep, EntityType as E, Handle, HostApi, InteractiveCommand, PluginRequestSender,
    PreviewWire, TableOperation,
};
use ocs_plugin_api::ipc::protocol::PluginRequest;
use std::{cell::Cell, collections::HashMap, sync::Mutex};

pub const CREATE: &str = "SPDS_LEVEL";
pub const APPLY: &str = "SPDS_LEVEL_APPLY";
type Pt = [f64; 3];
type XY = [f64; 2];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Label {
    pub value: String,
    pub center: XY,
    pub height: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Level {
    pub handle: Handle,
    pub plan: bool,
    pub auto: bool,
    pub lines: Vec<[XY; 2]>,
    pub labels: Vec<Label>,
}

impl Level {
    pub fn base(&self) -> XY {
        if self.plan {
            let [x, y] = self.lines[0][0];
            let [u, v] = self.lines[2][0];
            [(x + u) * 0.5, (y + v) * 0.5]
        } else {
            self.lines[1][0]
        }
    }
    pub fn wires(&self, z: f64) -> Vec<PreviewWire> {
        self.lines
            .iter()
            .map(|l| PreviewWire::new(l.map(|[x, y]| [x, y, z]).to_vec()))
            .collect()
    }
    pub fn block(&self, name: &str, z: f64) -> (Vec<E>, Insert) {
        self.block_at(name, z, self.base())
    }
    fn block_at(&self, name: &str, z: f64, [x, y]: XY) -> (Vec<E>, Insert) {
        let mut insert = Insert::new(name, Vector3::new(x, y, z));
        let transform = insert.get_transform();
        let mut shapes = Vec::new();
        for [[x1, y1], [x2, y2]] in &self.lines {
            shapes.push(E::Line(Line::from_coords(
                x1 - x,
                y1 - y,
                0.,
                x2 - x,
                y2 - y,
                0.,
            )));
        }
        for (i, label) in self.labels.iter().enumerate() {
            let tag = if i == 0 { "LEVEL" } else { "NOTE" };
            let prompt = if i == 0 {
                "Отметка"
            } else {
                "Подпись"
            };
            let location = Vector3::new(label.center[0] - x, label.center[1] - y, 0.);
            let mut def = AttributeDefinition::new(tag.into(), prompt.into(), label.value.clone())
                .with_height(label.height)
                .with_position(location);
            def.set_alignment(HorizontalAlignment::Center, VerticalAlignment::Middle);
            // Полки в контрольных чертежах рассчитаны на узкий шрифт.
            if !self.handle.is_null() {
                def.width_factor = 0.76;
            }
            def.alignment_point = location;
            let mut att = AttributeEntity::from_definition(&def, Some(label.value.clone()));
            att.apply_transform(&transform);
            insert.attributes.push(att);
            shapes.push(E::AttributeDefinition(def));
        }
        (shapes, insert)
    }
}

pub(crate) fn display(value: f64) -> String {
    let mm = (value * 1000.).round() as i64;
    if mm == 0 {
        return "0,000".into();
    }
    format!("{:+.3}", mm as f64 / 1000.).replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elevation_strings() {
        assert_eq!(display(-0.0004), "0,000");
        assert_eq!(display(2.13), "+2,130");
        assert_eq!(display(-0.2501), "-0,250");
    }
    #[test]
    fn arrow_and_plan_blocks() {
        for kind in 0..=4 {
            let opts = Settings {
                kind,
                scale: 25.,
                value: String::new(),
                note: "Чистый пол".into(),
                auto: true,
            };
            let l = opts.build([50., 2350., 0.], Some(220.));
            assert_eq!(l.labels[0].value, "+2,130");
            let (shapes, b) = l.block("SPDS_LEVEL_TEST", 0.);
            assert_eq!(shapes.len(), if kind == 4 { 6 } else { 7 });
            assert_eq!(b.attributes[0].tag, "LEVEL");
            assert_eq!(b.attributes[1].value, "Чистый пол");
            assert_eq!(b.insert_point, Vector3::new(50., 2350., 0.));
        }
    }
}

struct Settings {
    kind: usize,
    scale: f64,
    value: String,
    note: String,
    auto: bool,
}
impl Settings {
    fn parse(v: &HashMap<String, V>) -> Result<Self, String> {
        let kind = match v.get("kind") {
            Some(V::Choice { index, .. }) if *index <= 4 => *index,
            _ => return Err("Выберите вид отметки.".into()),
        };
        let scale = match v.get("scale") {
            Some(V::Number(n)) if (0.01..=100000.).contains(n) => *n,
            _ => return Err("Проверьте масштаб.".into()),
        };
        let text = |key: &str| match v.get(key) {
            Some(V::Text(s)) => s.trim().to_owned(),
            _ => String::new(),
        };
        let auto = matches!(v.get("auto"), Some(V::Bool(true)));
        let note = text("note");
        let value = if auto { String::new() } else { text("value") };
        if (!auto && value.is_empty())
            || value.chars().count() > 24
            || note.chars().count() > 24
            || note.chars().chain(value.chars()).any(char::is_control)
        {
            return Err(
                "Введите отметку и при необходимости подпись, до 24 символов в строке.".into(),
            );
        }
        let value = match value.replace(',', ".").parse::<f64>() {
            Ok(n) if n.abs() <= 1e9 => display(n),
            Ok(_) => return Err("Проверьте высоту.".into()),
            Err(_) => value,
        };
        Ok(Self {
            kind,
            scale,
            value,
            note,
            auto,
        })
    }
    fn build(&self, p: Pt, zero: Option<f64>) -> Level {
        let [x, y, _] = p;
        let s = self.scale;
        let val = if let Some(y0) = zero {
            display((y - y0) / 1000.)
        } else {
            self.value.clone()
        };
        let height = 2.5 * s;
        let n = val.chars().count().max(self.note.chars().count()) as f64;
        let w = (n * 1.95 + 3.).max(13.) * s;
        let mut lines = Vec::new();
        let mut labels = Vec::new();
        let mut label = |text: &str, center| {
            labels.push(Label {
                value: text.into(),
                center,
                height,
            })
        };
        if self.kind == 4 {
            let h = if self.note.is_empty() {
                2.3 * s
            } else {
                4. * s
            };
            let corners = [
                [x - w / 2., y - h],
                [x + w / 2., y - h],
                [x + w / 2., y + h],
                [x - w / 2., y + h],
            ];
            for i in 0..4 {
                lines.push([corners[i], corners[(i + 1) % 4]])
            }
            if self.note.is_empty() {
                label(&val, [x, y])
            } else {
                label(&val, [x, y + 1.65 * s]);
                label(&self.note, [x, y - 1.65 * s]);
            }
        } else {
            let right = if self.kind % 2 == 0 { 1. } else { -1. };
            let up = if self.kind < 2 { 1. } else { -1. };
            let shelf = y + up * (if self.note.is_empty() { 6. } else { 8. }) * s;
            let tip = [x, y];
            lines.push([[x - 5. * right * s, y], [x + 1.5 * right * s, y]]);
            lines.push([tip, [x, shelf]]);
            lines.push([[x, shelf], [x + right * w, shelf]]);
            for side in [-1., 1.] {
                lines.push([tip, [x + side * 2. * s, y + up * 2. * s]])
            }
            let cx = x + right * w / 2.;
            label(&val, [cx, shelf + 2.25 * s]);
            if !self.note.is_empty() {
                label(&self.note, [cx, shelf - 2.25 * s])
            }
        }
        Level {
            handle: Handle::default(),
            plan: self.kind == 4,
            auto: false,
            lines,
            labels,
        }
    }
}
fn dialog(scale: f64, preset: usize) -> DialogDef {
    DialogDef::new(if preset==4 {"Open SPDS · Отметка уровня на плане"}else{"Open SPDS · Отметка уровня"}).width(545.).submit_label("Указать точку").cancel_label("Отмена")
        .with_control(C::Choice{id:"kind".into(),label:"Вид отметки".into(),
            options:["Разрез · полка справа сверху","Разрез · полка слева сверху","Разрез · полка справа снизу","Разрез · полка слева снизу","План · в рамке"].map(String::from).to_vec(),default_index:preset})
        .with_row(DialogRow::new(vec![
            C::Text{id:"value".into(),label:"Высота, м или текст".into(),default:"0,000".into()},
            C::Number{id:"scale".into(),label:"Масштаб 1 :".into(),default:scale,min:Some(0.01),max:Some(100000.),step:None}
        ]))
        .with_control(C::Text{id:"note".into(),label:"Нижняя подпись".into(),default:String::new()})
        .with_control(C::Checkbox{id:"auto".into(),label:"Вычислить по Y от точки 0,000 вместо введённой высоты".into(),default:false})
        .with_control(C::InfoText{text:"Для расчёта укажите сначала ноль, затем точку отметки. Координаты в мм. Значение записывается в атрибут при вставке.".into(),align_h:None})
}

struct Draw {
    preset: usize,
    tab: u64,
    scale: f64,
    shown: Cell<bool>,
    settings: Option<Settings>,
    zero: Option<f64>,
    sender: Box<dyn PluginRequestSender>,
}
static PENDING: Mutex<Option<(u64, Level, f64)>> = Mutex::new(None);
pub fn start_manual(host: &mut dyn HostApi) {
    let Some(sender) = host.plugin_request_sender() else {
        host.push_error("Нет канала связи с редактором.");
        return;
    };
    let scale = crate::extra::style::scale(host, CREATE);
    host.start_interactive(Box::new(Draw {
        preset: 4,
        tab: host.tab_id(),
        scale,
        shown: Cell::new(false),
        settings: None,
        zero: None,
        sender,
    }));
}
impl InteractiveCommand for Draw {
    fn prompt(&self) -> String {
        match &self.settings {
            None => "Выберите вид отметки",
            Some(s) if s.auto && self.zero.is_none() => "Укажите точку нулевого уровня 0,000",
            Some(s) if s.kind == 4 => "Укажите центр рамки отметки",
            _ => "Укажите остриё стрелки отметки",
        }
        .into()
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        (!self.shown.replace(true)).then(|| {
            crate::form::checked(
                dialog(self.scale, self.preset),
                "Высоту можно ввести как 2,750 или 2.750.",
            )
        })
    }

    fn on_dialog_action(
        &mut self,
        e: ocs_plugin_api::dialog::DialogEvent,
    ) -> ocs_plugin_api::dialog::DialogActionResponse {
        crate::form::validate(e, |v| Settings::parse(&v))
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> CommandStep {
        let DialogResponse::Submitted(v) = r else {
            return CommandStep::Cancel;
        };
        match Settings::parse(&v) {
            Ok(s) => {
                self.settings = Some(s);
                CommandStep::NeedPoint
            }
            Err(msg) => {
                let _ = self.sender.request(PluginRequest::PushError(msg));
                CommandStep::Cancel
            }
        }
    }
    fn on_point(&mut self, p: Pt) -> CommandStep {
        let Some(s) = &self.settings else {
            return CommandStep::NeedPoint;
        };
        if !p.iter().all(|n| n.is_finite() && n.abs() < 1e12) {
            return CommandStep::NeedPoint;
        }
        if s.auto && self.zero.is_none() {
            self.zero = Some(p[1]);
            return CommandStep::NeedPoint;
        }
        *PENDING.lock().unwrap() = Some((self.tab, s.build(p, self.zero), p[2]));
        CommandStep::Dispatch(APPLY.into())
    }
    fn on_cursor_move(&mut self, p: Pt) -> Vec<PreviewWire> {
        match &self.settings {
            Some(s) if !s.auto || self.zero.is_some() => s.build(p, self.zero).wires(p[2]),
            _ => vec![],
        }
    }
    fn on_undo_step(&mut self) -> Option<CommandStep> {
        self.zero.take().map(|_| CommandStep::NeedPoint)
    }
}
pub fn apply(host: &mut dyn HostApi) {
    let pending = PENDING.lock().unwrap().take();
    let Some((_, level, z)) = pending.filter(|j| j.0 == host.tab_id()) else {
        return;
    };
    place_block(
        host,
        "SPDS_LEVEL",
        "Open SPDS · Отметка уровня",
        |name| level.block(name, z),
    );
}

pub(crate) fn place_block(
    host: &mut dyn HostApi,
    prefix: &str,
    title: &str,
    build: impl FnOnce(&str) -> (Vec<E>, Insert),
) {
    try_place_block(host, prefix, title, build);
}

fn try_place_block(
    host: &mut dyn HostApi,
    prefix: &str,
    title: &str,
    build: impl FnOnce(&str) -> (Vec<E>, Insert),
) -> bool {
    if crate::extra::style::group(prefix) == 1 {
        crate::extra::style::ensure_axis_line(host)
    }
    let doc = host.document();
    let style = crate::extra::style::current(prefix);
    let layer = style.layer(doc);
    if doc.layers.get(&layer).is_some_and(|l| l.is_locked()) {
        host.push_error("Текущий слой заблокирован.");
        return false;
    }
    let Some(name) = block_name(host, prefix) else {
        host.push_error("Не удалось выбрать имя блока.");
        return false;
    };
    let (mut entities, mut insert) = build(&name);
    let font = if matches!(prefix, series::PREFIX | plan::PREFIX) {
        None
    } else {
        style.font(doc)
    };
    let axis = crate::extra::style::axis_line(doc);
    style.decorate(&mut insert.common);
    for e in &mut entities {
        style.decorate(e.common_mut());
        if let (Some(line), true) = (&axis, e.common().linetype.eq_ignore_ascii_case("DASHDOT")) {
            e.common_mut().linetype = line.clone();
        }
        if let (Some(f), E::AttributeDefinition(d)) = (&font, e) {
            d.text_style = f.clone();
        }
    }
    for a in &mut insert.attributes {
        style.decorate(&mut a.common);
        if let Some(f) = &font {
            a.text_style = f.clone();
        }
    }
    insert.common.layer = layer;
    host.begin_undo_group(title);
    let result = crate::tools::metrics::gost::ensure(host)
        .and_then(|_| insert_block(host, entities, insert));
    host.end_undo_group();
    if let Err(e) = result {
        host.push_error(&e);
        return false;
    }
    true
}

pub(crate) fn block_name(host: &dyn HostApi, prefix: &str) -> Option<String> {
    let doc = host.document();
    let id = doc.header.handle_seed;
    (0..10000)
        .map(|k| format!("{prefix}_{id:X}_{k}"))
        .find(|n| doc.block_records.get(n).is_none())
}

// Вызывается внутри группы отмены, открытой вызывающей командой.
pub(crate) fn insert_block(
    host: &mut (impl crate::grips::BlockWriter + ?Sized),
    entities: Vec<E>,
    insert: Insert,
) -> Result<Handle, String> {
    let name = insert.block_name.clone();
    let count = entities.len();
    let ids = host.add_parts(entities);
    let create = if ids.len() == count && ids.iter().all(|h| !h.is_null()) {
        host.edit_table(TableOperation::BlockCreate {
            name: name.clone(),
            entities: ids.clone(),
            base_point: [0.; 3],
            erase_originals: true,
            description: None,
        })
        .map(|_| ())
    } else {
        Err("Не удалось создать графику блока.".into())
    };
    if let Err(e) = create {
        for id in ids.into_iter().filter(|h| !h.is_null()) {
            host.erase_part(id);
        }
        return Err(e);
    }

    let id = host.put_insert(insert);
    if id.is_null() {
        let _ = host.edit_table(TableOperation::BlockDelete { name });
        return Err("Не удалось вставить блок.".into());
    }
    host.mark_dirty();
    Ok(id)
}
