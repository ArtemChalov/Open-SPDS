//! Создаём штамп по описанию или личному шаблону. В целевой файл попадают стандартные
//! BLOCK/ATTDEF и INSERT/ATTRIB, без ссылок на объекты исходной базы DWG.
use super::{PreviewWire, Pt, Sheet, Vector3, E};
use ocs_plugin_api::host::document::{
    acadrust::DwgReader,
    entities::{AttributeEntity, Entity, EntityCommon, Insert},
};
use ocs_plugin_api::host::{
    Document, Handle, HostApi, PluginRequestSender, TableOperation, TextStyleConfig,
};
use ocs_plugin_api::ipc::protocol::{PluginRequest as Req, PluginResponse as Resp};

pub(super) const STYLE: &str = "GOST-2.304_Type-B";

// В СПДС.NET начало пустого однострочного поля отстоит от центра
// на половину высоты шрифта в локальной системе текста, в том числе
// после очистки ранее заполненного реквизита.
pub(super) fn centered_start(center: Vector3, height: f64, rotation: f64) -> Vector3 {
    let (sin, cos) = rotation.sin_cos();
    center + Vector3::new(sin, -cos, 0.) * (0.5 * height)
}

pub(super) fn set_empty_start(a: &mut AttributeEntity) -> bool {
    if !a.value.is_empty()
        || a.is_multiline
        || a.embedded_mtext.is_some()
        || a.horizontal_alignment as i32 != 1
        || a.vertical_alignment as i32 != 2
        || !a.height.is_finite()
        || a.height <= 0.
        || !a.rotation.is_finite()
    {
        return false;
    }
    a.insertion_point = centered_start(a.alignment_point, a.height, a.rotation);
    true
}

fn custom_template(path: std::path::PathBuf, name: &str) -> Result<Vec<E>, String> {
    let file = format!("{name}.dwg");
    let dwg = DwgReader::from_file(path)
        .and_then(|mut reader| reader.read())
        .map_err(|e| format!("{name} — {e}"))?;
    let mut entities = Vec::new();
    for source in dwg.model_space_entities() {
        let mut entity = source.clone();
        match &mut entity {
            E::Line(_) | E::Text(_) | E::MText(_) => {}
            E::AttributeDefinition(def) => {
                if def.horizontal_alignment as i32 == 1
                    && def.vertical_alignment as i32 == 2
                    && def.default_value.is_empty()
                {
                    def.insertion_point =
                        centered_start(def.alignment_point, def.height, def.rotation);
                }
                if let Some(m) = &mut def.embedded_mtext {
                    m.common = EntityCommon::default();
                }
            }
            E::Viewport(_) => continue,
            _ => return Err(format!("Неизвестный объект в {file}")),
        }
        let old = entity.common();
        *entity.common_mut() = EntityCommon {
            color: old.color,
            line_weight: old.line_weight,
            invisible: old.invisible,
            linetype: "Continuous".into(),
            ..Default::default()
        };
        entities.push(entity);
    }
    if !entities
        .iter()
        .any(|e| matches!(e,E::AttributeDefinition(d) if d.tag=="ИДЕНТИФИКАТОР_НАДПИСИ"))
    {
        return Err(format!("В {file} отсутствует идентификатор штампа"));
    }
    Ok(entities)
}

pub(super) struct Block {
    name: String,
    origin: Pt,
    angle: f64,
    entities: Vec<E>,
    existing: bool,
    note: String,
}

impl Block {
    fn reference(&self, s: &Sheet, p: Pt) -> Insert {
        let [x, y, z] = s.at(p, self.origin[0], self.origin[1]);
        Insert::new(self.name.clone(), Vector3::new(x, y, z))
            .with_uniform_scale(s.scale)
            .with_rotation(self.angle)
    }
    pub(super) fn preview(&self, s: &Sheet, p: Pt, wires: &mut Vec<PreviewWire>) {
        let t = self.reference(s, p).get_transform();
        for e in &self.entities {
            if let E::Line(line) = e {
                let [a, b] = [line.start, line.end].map(|v| {
                    let v = t.apply(v);
                    [v.x, v.y, v.z]
                });
                wires.push(PreviewWire::new(vec![a, b]));
            }
        }
    }
    fn insert(&self, s: &Sheet, p: Pt, layer: &str) -> E {
        let mut insert = self.reference(s, p);
        insert.common.layer = layer.into();
        let transform = insert.get_transform();
        for e in &self.entities {
            if let E::AttributeDefinition(def) = e {
                if def.is_constant() || def.tag.eq_ignore_ascii_case("ИДЕНТИФИКАТОР_НАДПИСИ")
                {
                    continue;
                }
                let mut value = AttributeEntity::from_definition(def, s.value(&def.tag));
                // В ATTDEF предустановка остаётся свойством шаблона.
                // Вставка СПДС.NET хранит значение многострочного поля
                // в MTEXT, а однострочное представление оставляет пустым.
                value.flags.preset = false;
                if value.embedded_mtext.is_some() {
                    value.single_line_value = Some(String::new());
                }
                value.apply_transform(&transform);
                if value.horizontal_alignment as i32 == 1 && value.vertical_alignment as i32 == 2 {
                    value.insertion_point =
                        centered_start(value.alignment_point, value.height, value.rotation);
                }
                insert.attributes.push(value);
            }
        }
        E::Insert(insert)
    }
}

pub(super) struct Drawing(pub Box<dyn PluginRequestSender>);
impl Drawing {
    pub(super) fn error(&self, msg: String) {
        let _ = self.0.request(Req::PushError(format!("Open SPDS · {msg}")));
    }
    pub(super) fn output(&self, msg: String) {
        let _ = self.0.request(Req::PushOutput(msg));
    }
    pub(super) fn snapshot(&self) -> Result<Box<Document>, String> {
        snapshot(self.0.as_ref())
    }
    pub(super) fn prepare(&self, s: &Sheet) -> Result<Vec<Block>, String> {
        prepare(self.snapshot()?.as_ref(), s)
    }
}
pub(super) fn snapshot(sender: &dyn PluginRequestSender) -> Result<Box<Document>, String> {
    match sender
        .request(Req::DocumentSnapshot)
        .map_err(|e| format!("Ошибка обмена с чертежом — {e:?}"))?
    {
        Resp::Document(doc) => Ok(doc),
        Resp::Error(message) => Err(message),
        _ => Err("Не удалось прочитать чертёж".into()),
    }
}
pub(super) fn prepare(doc: &Document, s: &Sheet) -> Result<Vec<Block>, String> {
    s.stamps
        .iter()
        .map(|&(id, origin, angle)| {
            let name = format!("ACAD_SPDS_TB_{id:02}");
            let existing = doc.block_records.get(&name).is_some();
            let (entities, note) = if existing {
                let items: Vec<_> = doc.entities_in_block(&name).cloned().collect();
                if !items.iter().any(
                    |e| matches!(e,E::AttributeDefinition(d) if d.tag=="ИДЕНТИФИКАТОР_НАДПИСИ"),
                ) {
                    return Err(format!("Имя {name} занято другим блоком"));
                }
                // Сохраняем описание ранее вставленной формы при смене профиля.
                let saved = doc.entities().find_map(|e| {
                    let E::Insert(b) = e else { return None };
                    if b.block_name != name {
                        return None;
                    }
                    super::net::read(doc, e).map(|(_, raw)| raw)
                });
                let note = match saved.and_then(|v| v.split_once("|fln")) {
                    Some((info, _)) => format!("{info}|fln{name}.dwg"),
                    None => super::stamps::note(id)?,
                };
                (items, note)
            } else if let Some(pair) = super::net::custom(id).and_then(|(path, note)| {
                custom_template(path, &name).ok().map(|items| (items, note))
            }) {
                pair
            } else {
                (super::stamps::draw(id)?, super::stamps::note(id)?)
            };
            Ok(Block {
                name,
                origin,
                angle,
                entities,
                existing,
                note,
            })
        })
        .collect()
}

pub(super) fn remove(host: &mut dyn HostApi, ids: &[Handle]) {
    for &id in ids.iter().filter(|h| !h.is_null()) {
        host.remove_entity(id);
    }
}

fn add(host: &mut dyn HostApi, entities: Vec<E>) -> Result<Vec<Handle>, String> {
    let count = entities.len();
    let ids = host.add_entities(entities);
    if ids.len() == count && ids.iter().all(|h| !h.is_null()) {
        return Ok(ids);
    }
    remove(host, &ids);
    Err(format!(
        "Редактор отклонил часть объектов ({count}). Проверьте блокировку слоёв."
    ))
}

fn objects(
    host: &mut dyn HostApi,
    s: &Sheet,
    blocks: &[Block],
    p: Pt,
    layer: &str,
    layer_frame: bool,
) -> Result<Vec<E>, String> {
    if host.document().text_styles.get(STYLE).is_none() {
        host.table_operation(TableOperation::TextStyleCreate {
            config: TextStyleConfig {
                name: STYLE.into(),
                font_file: Some("GOST Common.ttf".into()),
                true_type_font: Some("GOST Common".into()),
                ..Default::default()
            },
        })?;
    }
    let mut objects = if layer_frame {
        s.borders(p, layer)
    } else {
        Vec::new()
    };
    for b in blocks {
        if !b.existing {
            // BlockCreate принимает только дескрипторы уже добавленных объектов.
            let ids = add(host, b.entities.clone())?;
            if let Err(e) = host.table_operation(TableOperation::BlockCreate {
                name: b.name.clone(),
                entities: ids.clone(),
                base_point: [0.; 3],
                erase_originals: true,
                description: None,
            }) {
                remove(host, &ids);
                return Err(e);
            }
        }
        objects.push(b.insert(s, p, layer));
    }
    for e in &mut objects {
        let (layer, color) =
            super::net::appearance(host.document(), usize::from(matches!(e, E::Insert(_))))?;
        e.common_mut().layer = layer;
        e.common_mut().color = color;
        super::net::mark(e)
    }
    Ok(objects)
}

pub(super) fn replace(
    host: &mut dyn HostApi,
    s: &Sheet,
    p: Pt,
    old: &[E],
) -> Result<(Vec<Handle>, Vec<String>), String> {
    if s.stamps.is_empty() {
        return Ok((vec![], vec![]));
    }
    let (layer, _) = super::net::appearance(host.document(), 1)?;
    let blocks = prepare(host.document(), s)?;
    let mut objects = objects(host, s, &blocks, p, &layer, false)?;
    for (e, (id, _, _)) in objects.iter_mut().zip(&s.stamps) {
        let E::Insert(b) = e else { unreachable!() };
        // Переносим только значения одноимённых полей на той же стороне.
        let prior = old.iter().find_map(|e| {
            let E::Insert(a) = e else { return None };
            let n = a.block_name.strip_prefix("ACAD_SPDS_TB_")?.parse().ok()?;
            (super::net::slot(n) == super::net::slot(*id)).then_some(a)
        });
        if let Some(prior) = prior {
            for a in &mut b.attributes {
                if let Some(before) = prior
                    .attributes
                    .iter()
                    .find(|x| x.tag == a.tag && !x.value.is_empty())
                {
                    a.set_value(before.value.clone());
                }
            }
        }
    }
    let notes = blocks.into_iter().map(|b| b.note).collect();
    Ok((add(host, objects)?, notes))
}

fn write(
    host: &mut dyn HostApi,
    s: &Sheet,
    blocks: &[Block],
    p: Pt,
    layer: &str,
) -> Result<(), String> {
    let notes = blocks.iter().map(|b| b.note.clone()).collect();
    let objects = objects(host, s, blocks, p, layer, true)?;
    let ids = add(host, objects)?;
    if let Err(e) = super::net::attach(host, s, &ids, notes) {
        remove(host, &ids);
        return Err(e);
    }
    host.set_dirty();
    Ok(())
}

pub(super) fn place(
    host: &mut dyn HostApi,
    s: &Sheet,
    blocks: &[Block],
    p: Pt,
    owner: Option<Handle>,
) -> Result<(), String> {
    if super::paper::active(host).map(|l| l.block_record) != owner && !s.name.is_empty() {
        return Err("Сменился текущий лист.".into());
    }
    let doc = host.document();
    let (layer, _) = super::net::appearance(doc, usize::from(s.name.is_empty()))?;
    if !blocks.is_empty() {
        super::net::appearance(doc, 1)?;
    }

    host.begin_undo_group("Open SPDS · Рамка листа");
    let create = |host: &mut dyn HostApi| write(host, s, blocks, p, &layer);
    let result = if let Some(h) = owner.filter(|_| super::paper::enabled(&s.values)) {
        super::paper::sync(
            host,
            h,
            super::index(&s.values, "size"),
            super::index(&s.values, "multiple") + 1,
            create,
        )
    } else {
        create(host)
    };
    host.end_undo_group();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use ocs_plugin_api::host::document::acadrust::entities::attribute_definition::{
        HorizontalAlignment, VerticalAlignment,
    };

    #[test]
    fn cleared_stamp_field_keeps_its_rotated_baseline() {
        let mut a = AttributeEntity::new("ЛИСТ".into(), "9".into());
        a.horizontal_alignment = HorizontalAlignment::Center;
        a.vertical_alignment = VerticalAlignment::Middle;
        a.alignment_point = Vector3::new(100., 50., 2.);
        a.height = 2.5;
        let old = a.insertion_point;
        assert!(!set_empty_start(&mut a));
        assert_eq!(a.insertion_point, old);
        a.set_value("");
        assert!(set_empty_start(&mut a));
        assert_eq!(a.insertion_point, Vector3::new(100., 48.75, 2.));
        a.rotation = std::f64::consts::FRAC_PI_2;
        assert!(set_empty_start(&mut a));
        assert!((a.insertion_point - Vector3::new(101.25, 50., 2.)).length() < 1e-8);
        a.is_multiline = true;
        assert!(!set_empty_start(&mut a));
        a.is_multiline = false;
        a.horizontal_alignment = HorizontalAlignment::Left;
        assert!(!set_empty_start(&mut a));
    }
}
