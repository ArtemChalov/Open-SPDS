//! События палитры на реальном Document, без запуска приложения.
use super::*;
use ocs_plugin_api::host::{
    document::acadrust::tables::BlockRecord, Document, DocumentReader, ExtendedDataRecord,
};
use std::any::Any;

#[derive(Default)]
struct Host {
    doc: Document,
    selected: Vec<Handle>,
    rows: Vec<Section>,
    errors: Vec<String>,
    groups: usize,
    depth: usize,
    fail_parts: bool,
    requests: Vec<ocs_plugin_api::ops::OpRequest>,
}

impl HostApi for Host {
    fn table_operation(
        &mut self,
        op: ocs_plugin_api::host::TableOperation,
    ) -> Result<Handle, String> {
        let ocs_plugin_api::host::TableOperation::TextStyleCreate { config } = op else {
            unreachable!()
        };
        let mut style = ocs_plugin_api::host::document::tables::TextStyle::new(&config.name);
        let id = self.doc.allocate_handle();
        style.handle = id;
        style.font_file = config.font_file.unwrap();
        style.width_factor = config.width_factor.unwrap();
        self.doc.text_styles.add(style).unwrap();
        Ok(id)
    }
    fn op_invoke(
        &mut self,
        req: &ocs_plugin_api::ops::OpRequest,
    ) -> Result<ocs_plugin_api::ops::OpResponse, String> {
        use ocs_plugin_api::ops::{self, OpItemOutcome, OpItemResult, OpResponse};
        if req.op_id != ocs_plugin_api::drawing::OP_DRAWING_WRITE {
            return ops::invoke_builtin(req);
        }
        assert_eq!(self.depth, 1);
        self.requests.push(req.clone());
        Ok(OpResponse {
            request_id: req.request_id,
            results: req
                .items
                .iter()
                .map(|item| OpItemResult {
                    item_id: item.item_id,
                    outcome: OpItemOutcome::Applied {
                        summary_json: "{}".into(),
                    },
                })
                .collect(),
            undo_step: None,
        })
    }

    fn tab_index(&self) -> usize {
        0
    }
    fn tab_id(&self) -> u64 {
        7
    }
    fn document(&self) -> &Document {
        &self.doc
    }
    fn document_mut(&mut self) -> &mut Document {
        &mut self.doc
    }
    fn add_entity(&mut self, e: E) -> Handle {
        self.doc.add_entity(e).unwrap()
    }
    fn bump_geometry(&mut self) {}
    fn read_record(&self, _: Handle, _: &str) -> Option<&ExtendedDataRecord> {
        unreachable!()
    }
    fn write_record(&mut self, _: Handle, _: ExtendedDataRecord) -> bool {
        unreachable!()
    }
    fn remove_record(&mut self, _: Handle, _: &str) -> bool {
        unreachable!()
    }
    fn push_undo(&mut self, _: &str) {
        unreachable!()
    }
    fn set_dirty(&mut self) {}
    fn push_info(&mut self, _: &str) {}
    fn push_output(&mut self, _: &str) {}
    fn push_error(&mut self, e: &str) {
        self.errors.push(e.into())
    }
    fn start_interactive(&mut self, _: Box<dyn InteractiveCommand>) {
        unreachable!()
    }
    fn plugin_state_any(&self, _: &str) -> Option<&(dyn Any + Send + Sync)> {
        None
    }
    fn plugin_state_any_mut(&mut self, _: &str) -> Option<&mut (dyn Any + Send + Sync)> {
        None
    }
    fn ensure_plugin_state_any(
        &mut self,
        _: &'static str,
        _: &mut dyn FnMut() -> Box<dyn Any + Send + Sync>,
    ) -> Option<&mut (dyn Any + Send + Sync)> {
        None
    }
    fn document_reader(&self) -> Box<dyn DocumentReader + '_> {
        unreachable!()
    }
    fn begin_undo_group(&mut self, _: &str) {
        self.groups += 1;
        self.depth += 1;
    }
    fn end_undo_group(&mut self) {
        self.depth -= 1;
    }
    fn selection(&self) -> Vec<Handle> {
        self.selected.clone()
    }
    fn entities_batch(&self, ids: &[Handle]) -> Result<Vec<Option<E>>, String> {
        Ok(ids
            .iter()
            .map(|id| self.doc.get_entity(*id).cloned())
            .collect())
    }
    fn set_editable_selection_properties(
        &mut self,
        tab: u64,
        rev: u64,
        rows: Vec<Section>,
    ) -> bool {
        assert_eq!((tab, rev), (7, 12));
        self.rows = rows;
        true
    }
    fn update_entities_transaction(&mut self, _: &str, items: Vec<E>) -> Result<(), String> {
        assert_eq!(self.depth, 1);
        if self.fail_parts && items.iter().any(|e| matches!(e, E::Line(_))) {
            return Err("test error".into());
        }
        for e in items {
            let id = e.common().handle;
            if let E::AttributeEntity(a) = e {
                let Some(E::Insert(i)) = self.doc.get_entity_mut(a.common.owner_handle) else {
                    panic!()
                };
                *i.attributes
                    .iter_mut()
                    .find(|old| old.common.handle == id)
                    .unwrap() = a;
            } else {
                *self.doc.get_entity_mut(id).unwrap() = e;
            }
        }
        Ok(())
    }
}

impl Host {
    fn add(&mut self, (parts, mut i): (Vec<E>, Insert)) -> Handle {
        let mut b = BlockRecord::new(&i.block_name);
        let owner = self.doc.allocate_handle();
        b.handle = owner;
        b.block_entity_handle = self.doc.allocate_handle();
        b.block_end_handle = self.doc.allocate_handle();
        b.flags.has_attributes = !i.attributes.is_empty();
        self.doc.block_records.add(b).unwrap();
        for mut part in parts {
            part.common_mut().owner_handle = owner;
            self.add_entity(part);
        }
        i.common.handle = self.doc.allocate_handle();
        for a in &mut i.attributes {
            a.common.handle = self.doc.allocate_handle();
            a.common.owner_handle = i.common.handle;
        }
        self.add_entity(E::Insert(i))
    }
    fn insert(&self, id: Handle) -> &Insert {
        let E::Insert(i) = self.doc.get_entity(id).unwrap() else {
            panic!()
        };
        i
    }
    fn select(&mut self, p: &mut Palette, ids: &[Handle]) {
        self.selected = ids.to_vec();
        p.notify(
            self,
            &N::SelectionChangedDigest {
                tab_id: 7,
                revision: 12,
                count: ids.len() as u64,
            },
        );
    }
    fn edit(&mut self, p: &mut Palette, row: &str, value: Value) {
        let s = self
            .rows
            .iter()
            .find(|s| s.rows.iter().any(|r| r.id == row))
            .expect("нет поля");
        let n = N::SelectionPropertyEdited {
            tab_id: 7,
            revision: 12,
            section_id: s.id.clone(),
            row_id: row.into(),
            targets: s.targets.clone(),
            value,
        };
        p.notify(self, &n);
        assert_eq!(self.depth, 0);
    }
}

#[test]
fn shared_fields_rebuild_both_types_and_keep_unrelated_objects() {
    let mut h = Host::default();
    let mut p = Palette::default();
    let a = h.add(series::fixture("SPDS_LEVEL_AUTO_A", 6540.25, 100.));
    let b = h.add(plan::fixture("SPDS_LEVEL_PLAN_B"));
    let c = h.add_entity(E::Line(Line::from_coords(0., 0., 0., 1., 0., 0.)));
    h.select(&mut p, &[a, c, b]);
    assert_eq!(h.rows[0].targets, [a, b]);
    assert_eq!(h.rows[0].rows[2].value, Value::Mixed);
    assert_eq!(h.rows.len(), 1);
    h.edit(&mut p, "height", Value::Number(3.5));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.groups, 1);
    assert_eq!(h.insert(a).attributes[0].height, 350.);
    assert_eq!(h.insert(a).insert_point.y, 6540.25);
    assert_eq!(h.rows[0].rows[2].value, Value::Number(3.5));
    assert_eq!(
        plan::Mark::read(&h, h.insert(b)).unwrap().model_height(),
        175.
    );
    h.edit(&mut p, "digits", Value::Text("4".into()));
    assert_eq!(h.insert(a).attributes[0].value, "+6,4403");
    h.edit(&mut p, "value", Value::Text("-0.015".into()));
    assert_eq!(h.insert(a).insert_point.y, 85.);
    assert_eq!(h.insert(b).insert_point.y, 2000.);
    assert_eq!(h.insert(b).rotation, 0.5);
    assert_eq!(
        plan::Mark::read(&h, h.insert(b)).unwrap().value(),
        "-0,0150"
    );
    h.edit(&mut p, "scale", Value::Number(20.));
    assert_eq!(h.insert(a).attributes[0].height, 70.);
    assert_eq!(
        plan::Mark::read(&h, h.insert(b)).unwrap().model_height(),
        70.
    );
    assert_eq!(h.groups, 4);
    assert_eq!(h.selected, [a, c, b]);
}

#[test]
fn group_value_uses_each_zero_and_rejects_stale_or_invalid_input() {
    let mut h = Host::default();
    let mut p = Palette::default();
    let a = h.add(series::fixture("SPDS_LEVEL_AUTO_A", 100., 100.));
    let b = h.add(series::fixture("SPDS_LEVEL_AUTO_B", 3000., 400.));
    h.select(&mut p, &[a, b]);
    assert_eq!(h.rows.len(), 1);
    assert_eq!(h.rows[0].rows[0].value, Value::Mixed);
    h.edit(&mut p, "height", Value::Number(0.));
    assert_eq!(h.groups, 0);
    h.edit(&mut p, "value", Value::Number(6.425));
    assert_eq!(h.groups, 1);
    assert_eq!(h.insert(a).insert_point.y, 6525.);
    assert_eq!(h.insert(b).insert_point.y, 6825.);
    assert_eq!(h.insert(b).attributes[0].value, "+6,425");
    h.selected = vec![b];
    h.edit(&mut p, "value", Value::Number(0.));
    assert_eq!(h.groups, 1);
    assert_eq!(h.errors.len(), 2);
    assert_eq!(h.insert(b).insert_point.y, 6825.);
}

#[test]
fn single_value_rolls_back_if_geometry_is_rejected() {
    let mut h = Host::default();
    let mut p = Palette::default();
    let a = h.add(series::fixture("SPDS_LEVEL_AUTO_A", 6540., 100.));
    h.select(&mut p, &[a]);
    assert_eq!(h.rows[0].rows[0].display, "+6.440");
    h.fail_parts = true;
    h.edit(&mut p, "value", Value::Number(6.425));
    assert_eq!(h.insert(a).insert_point.y, 6540.);
    assert_eq!(h.errors, ["test error"]);
    h.fail_parts = false;
    h.edit(&mut p, "value", Value::Number(6.425));
    assert_eq!(h.insert(a).insert_point.y, 6525.);
    assert_eq!(h.insert(a).attributes[0].value, "+6,425");
}

#[test]
fn twelve_marks_change_style_in_one_step_without_moving() {
    let mut h = Host::default();
    let mut style = ocs_plugin_api::host::document::tables::TextStyle::new("Custom");
    style.handle = h.doc.allocate_handle();
    style.width_factor = 0.8;
    h.doc.text_styles.add(style).unwrap();
    let ids: Vec<_> = (0..12)
        .map(|k| {
            h.add(series::fixture(
                &format!("SPDS_LEVEL_AUTO_{k}"),
                k as f64 * 1000. + 0.25,
                0.,
            ))
        })
        .collect();
    let mut p = Palette::default();
    h.select(&mut p, &ids);
    h.edit(&mut p, "style", Value::Text("Custom".into()));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.groups, 1);
    for (k, id) in ids.iter().enumerate() {
        let i = h.insert(*id);
        assert_eq!(i.insert_point.y, k as f64 * 1000. + 0.25);
        assert_eq!(i.attributes[0].text_style, "Custom");
        assert_eq!(i.attributes[0].width_factor, 0.8);
    }
}

#[test]
fn stale_revisions_and_relocked_layers_cannot_write() {
    let mut h = Host::default();
    let mut p = Palette::default();
    let a = h.add(series::fixture("SPDS_LEVEL_AUTO_A", 100., 0.));
    let b = h.add(plan::fixture("SPDS_LEVEL_PLAN_B"));
    h.select(&mut p, &[a, b]);
    p.notify(
        &mut h,
        &N::SelectionPropertyEdited {
            tab_id: 7,
            revision: 11,
            section_id: MAIN.into(),
            row_id: "height".into(),
            targets: vec![a, b],
            value: Value::Number(9.),
        },
    );
    assert_eq!(h.groups, 0);
    let mut layer = ocs_plugin_api::host::document::tables::Layer::new("Locked");
    layer.handle = h.doc.allocate_handle();
    layer.lock();
    h.doc.layers.add(layer).unwrap();
    h.doc.get_entity_mut(b).unwrap().common_mut().layer = "Locked".into();
    h.edit(&mut p, "height", Value::Number(8.));
    assert_eq!(h.groups, 0);
    assert_eq!(h.insert(a).attributes[0].height, 500.);
    assert_eq!(h.rows[0].targets, [a]);
}

#[test]
fn link_and_unlink_existing_marks_without_moving_them() {
    let mut h = Host::default();
    let mut p = Palette::default();
    let a = h.add(series::fixture("SPDS_LEVEL_AUTO_A", 1234.5, 0.));
    let b = h.add(plan::fixture("SPDS_LEVEL_PLAN_B"));
    let c = h.add(plan::fixture("SPDS_LEVEL_PLAN_C"));
    h.select(&mut p, &[a, b]);
    h.edit(&mut p, "level_style", Value::Text("Основной".into()));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    let id = style::link(h.insert(a)).unwrap();
    assert_eq!(style::link(h.insert(b)), Some(id));
    assert_eq!(style::link(h.insert(c)), None);
    assert_eq!(h.insert(a).insert_point.y, 1234.5);
    assert_eq!(h.insert(b).rotation, 0.5);
    assert_eq!(
        plan::Mark::read(&h, h.insert(b)).unwrap().model_height(),
        250.
    );
    h.edit(&mut p, "digits", Value::Text("1".into()));
    assert_eq!(h.insert(a).attributes[0].value, "+1,2");
    h.select(&mut p, &[b]);
    h.edit(&mut p, "level_style", Value::Text(style::UNLINKED.into()));
    assert_eq!(style::link(h.insert(b)), None);
    let catalog = style::Catalog::load(&h, &Font::choices(&h)).unwrap();
    let updates = linked_updates(&h, &catalog.styles[0]).unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].before.common.handle, a);
    assert_eq!(updates[0].after.insert_point.y, 1234.5);
    assert_eq!(style::link(&updates[0].after), Some(id));
}

#[test]
fn style_edit_rejects_locked_group_before_any_writes() {
    let mut h = Host::default();
    let mut p = Palette::default();
    let a = h.add(series::fixture("SPDS_LEVEL_AUTO_A", 100., 0.));
    let b = h.add(plan::fixture("SPDS_LEVEL_PLAN_B"));
    h.select(&mut p, &[a, b]);
    h.edit(&mut p, "level_style", Value::Text("Основной".into()));
    h.edit(&mut p, "height", Value::Number(7.));
    let mut layer = ocs_plugin_api::host::document::tables::Layer::new("Locked");
    layer.handle = h.doc.allocate_handle();
    layer.lock();
    h.doc.layers.add(layer).unwrap();
    h.doc.get_entity_mut(b).unwrap().common_mut().layer = "Locked".into();
    let catalog = style::Catalog::load(&h, &Font::choices(&h)).unwrap();
    assert!(linked_updates(&h, &catalog.styles[0]).is_err());
    assert_eq!(h.insert(a).attributes[0].height, 700.);
}

#[test]
fn invalid_mixed_value_keeps_plan_label_and_section_height() {
    let mut h = Host::default();
    let mut p = Palette::default();
    let a = h.add(plan::fixture("SPDS_LEVEL_PLAN_B"));
    let b = h.add(series::fixture("SPDS_LEVEL_AUTO_A", 100., 0.));
    h.select(&mut p, &[a, b]);
    h.edit(&mut p, "value", Value::Text("Текст".into()));
    assert_eq!(h.groups, 0);
    assert_eq!(h.insert(b).insert_point.y, 100.);
    assert_eq!(plan::Mark::read(&h, h.insert(a)).unwrap().value(), "+3,500");
    h.select(&mut p, &[a]);
    h.edit(&mut p, "value", Value::Text("Текст".into()));
    assert_eq!(plan::Mark::read(&h, h.insert(a)).unwrap().value(), "Текст");
    assert_eq!(h.rows[0].rows.len(), 6);
}

#[test]
fn net_marks_keep_raw_height_and_support_group_edits() {
    let mut h = Host::default();
    let mut p = Palette::default();
    let a = h.add(series::net::fixture("SPDS_LEVEL_AUTO_NET_A", 0.));
    let b = h.add(series::net::fixture("SPDS_LEVEL_AUTO_NET_B", 3508.522316));
    h.select(&mut p, &[a, b]);
    assert_eq!(h.rows[0].title, "СПДС");
    let row = |id: &str| h.rows[0].rows.iter().find(|r| r.id == id).unwrap();
    assert_eq!(row("value").value, Value::Mixed);
    assert_eq!(row("arrow").label, "Размер стрелки");
    assert_eq!(row("style").label, "Стиль текста");
    assert_eq!(row("digits").label, "Точность");
    assert_eq!(row("source_style").editor, Editor::ReadOnly);
    h.edit(&mut p, "height", Value::Number(4.));
    h.edit(&mut p, "arrow", Value::Number(2.));
    h.edit(&mut p, "note", Value::Text("чистый пол".into()));
    h.edit(&mut p, "small", Value::Number(2.));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    for id in [a, b] {
        let i = h.insert(id);
        assert_eq!(i.attributes[0].height, 300.);
        assert_eq!(i.attributes[1].height, 150.);
        assert_eq!(i.attributes[1].value, "чистый пол");
        assert_eq!(
            series::Mark::read(&h, i)
                .unwrap()
                .values()
                .net
                .unwrap()
                .arrow,
            2.
        );
    }
    assert_eq!(h.insert(a).attributes[0].value, "0,000");
    assert_eq!(h.insert(b).attributes[0].value, "+3,509");
    h.edit(&mut p, "plus", Value::Text("Нет".into()));
    h.edit(&mut p, "digits", Value::Text("4".into()));
    assert_eq!(h.insert(b).attributes[0].value, "3,5085");
    h.edit(&mut p, "replacement", Value::Text("Ур. пола".into()));
    assert_eq!(h.insert(b).attributes[0].value, "Ур. пола");
    h.edit(&mut p, "replacement", Value::Text(String::new()));
    h.edit(&mut p, "measure", Value::Number(1.));
    assert_eq!(h.insert(b).attributes[0].value, "3508,5223");
    assert_eq!(h.insert(b).insert_point.y, 3508.522316);
}

#[test]
#[ignore = "Требуется исходный DWG SPDS.NET в SPDS_NET_SAMPLE"]
fn api93_palette_submits_a_single_request_for_the_whole_selection() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let bytes = std::fs::read(std::env::var_os("SPDS_NET_SAMPLE").unwrap()).unwrap();
    let mut h = Host::default();
    *h.doc = DwgReader::from_stream(std::io::Cursor::new(bytes))
        .read()
        .unwrap();
    let ids: Vec<_> = h
        .doc
        .entities()
        .filter_map(|e| {
            let id = e.common().handle;
            series::source::load(&h, id).map(|_| id)
        })
        .collect();
    assert_eq!(ids.len(), 7);
    let mut p = Palette::default();
    h.select(&mut p, &ids);
    h.edit(&mut p, "height", Value::Number(4.75));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.requests.len(), 1);
    let request = &h.requests[0];
    assert!(request.undo.is_some());
    assert_eq!(request.items.len(), 7);
    for (id, item) in ids.iter().zip(&request.items) {
        let change: serde_json::Value = serde_json::from_str(&item.args_json).unwrap();
        let data = &change["update"];
        assert_eq!(data["handle"], format!("{:X}", id.value()));
        assert!(data.get("shape").is_none());
        assert_eq!(data["records"][0]["name"], "spds.net.levelmark");
        assert!(data["records"][0]["entries"][0]["value"]
            .as_str()
            .unwrap()
            .contains("|tph14.75|"));
    }
    h.select(&mut p, &ids[..1]);
    h.edit(&mut p, "value", Value::Number(-15.));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.requests.len(), 2);
    let req = &h.requests[1];
    assert_eq!(req.items.len(), 1);
    let change: serde_json::Value = serde_json::from_str(&req.items[0].args_json).unwrap();
    let data = &change["update"];
    let mark = series::source::load(&h, ids[0]).unwrap();
    let Some(E::LwPolyline(poly)) = h.doc.get_entity(ids[0]) else {
        panic!()
    };
    let zero = poly.vertices[0].location.y - mark.metres() * 1000.;
    let y = data["shape"]["vertices"][0][1].as_f64().unwrap();
    assert!((y - (zero - 15.)).abs() < 1e-4);
    assert!(data["records"][0]["entries"][0]["value"]
        .as_str()
        .unwrap()
        .contains("|vl-"));
}

#[test]
#[ignore = "Требуется исходный DWG SPDS.NET в SPDS_NET_SAMPLE"]
fn native_properties_edit_only_their_own_fields() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let bytes = std::fs::read(std::env::var_os("SPDS_NET_SAMPLE").unwrap()).unwrap();
    let mut h = Host::default();
    *h.doc = DwgReader::from_stream(std::io::Cursor::new(bytes))
        .read()
        .unwrap();
    let ids = h
        .doc
        .entities()
        .filter_map(|e| {
            let id = e.common().handle;
            series::source::load(&h, id).map(|_| id)
        })
        .collect::<Vec<_>>();
    let mut p = Palette::default();
    h.select(&mut p, &ids);
    assert_eq!(
        h.rows[0]
            .rows
            .iter()
            .map(|r| r.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Высота текста",
            "Аннотативный",
            "Стиль",
            "Стиль текста",
            "Масштаб измерений",
            "Размер стрелки",
            "Высота малого текста",
            "Точность",
            "Значение",
            "Переопределение текста",
            "Показывать плюс",
            "Примечание",
            "Координата X базовой точки",
            "Координата Y базовой точки",
            "Масштаб",
            "Высота полки",
        ]
    );
    for (field, value, token) in [
        ("base_x", Value::Number(12.345), "px12.345"),
        ("base_y", Value::Number(-500.), "py-500"),
        ("symbol_scale", Value::Number(10.), "us10"),
        ("replacement", Value::Text("4000".into()), "nv4000"),
    ] {
        h.edit(&mut p, field, value);
        assert!(h.errors.is_empty(), "{:?}", h.errors);
        let req = h.requests.last().unwrap();
        assert_eq!(req.items.len(), 7);
        for item in &req.items {
            let change: serde_json::Value = serde_json::from_str(&item.args_json).unwrap();
            let data = &change["update"];
            assert!(data.get("shape").is_none());
            let text = data["records"][0]["entries"][0]["value"].as_str().unwrap();
            assert!(text.split('|').any(|s| s == token));
            let handle = data["handle"].as_str().unwrap();
            let id = ids
                .iter()
                .find(|h| format!("{:X}", h.value()) == handle)
                .unwrap();
            let mark = series::source::load(&h, *id).unwrap();
            let vl = text
                .split('|')
                .find_map(|s| s.strip_prefix("vl"))
                .unwrap()
                .parse::<f64>()
                .unwrap();
            let expected = if field == "base_y" {
                mark.tip()[1] + 500.
            } else {
                mark.metres() * 1000.
            };
            assert!((vl - expected).abs() < 1e-7);
        }
    }
    let count = h.requests.len();
    h.edit(&mut p, "symbol_scale", Value::Number(0.));
    h.edit(&mut p, "replacement", Value::Text("x|vl500".into()));
    assert_eq!(h.requests.len(), count);
    assert_eq!(h.errors.len(), 2);
}

#[test]
#[ignore = "Два контрольных DWG в SPDS_PLAN_SAMPLE и SPDS_PLAN_VARIANTS"]
fn plan_samples_properties_and_group_writes() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    use plan::net::Border;
    for file in ["SPDS_PLAN_SAMPLE", "SPDS_PLAN_VARIANTS"] {
        let bytes = std::fs::read(std::env::var_os(file).unwrap()).unwrap();
        let mut h = Host::default();
        *h.doc = DwgReader::from_stream(std::io::Cursor::new(bytes))
            .read()
            .unwrap();
        let marks = h
            .doc
            .entities()
            .filter_map(|e| plan::net::load(&h, e.common().handle))
            .collect::<Vec<_>>();
        assert_eq!(marks.len(), 3);
        let mut ids = Vec::new();
        for m in &marks {
            ids.push(m.handle);
            let (label, border) = match m.value {
                0. => ("0,000", Border::Frame),
                3. => ("+3,000", Border::Text),
                3.6 => ("+3,600", Border::Underline),
                _ => panic!(),
            };
            assert_eq!(
                m.border,
                if file == "SPDS_PLAN_SAMPLE" {
                    Border::Frame
                } else {
                    border
                }
            );
            let graphics = m.graphics(Some(37));
            assert_eq!(graphics["mode"], "replace");
            assert_eq!(graphics["expected_rev"], 37);
            let (owner, written) = m.written("AC").unwrap();
            assert_eq!(owner, 0xAC);
            assert_eq!(written["owner"], "AC");
            assert_eq!(written["mode"], "replace");
            assert!(written.get("expected_rev").is_none());
            assert_eq!(written["parts"], graphics["parts"]);
            let parts = graphics["parts"].as_array().unwrap();
            let visible = match m.border {
                Border::Frame => 5,
                Border::Underline => 2,
                Border::Text => 1,
            };
            assert_eq!(parts.len(), visible + usize::from(m.mask));
            assert_eq!(parts.last().unwrap()["value"], label);
            assert_eq!(parts.last().unwrap()["height"], 3.5);
            assert_eq!(graphics["owner"], format!("{:X}", m.handle.value()));
            let mut scaled = m.clone();
            scaled.scale = 10.;
            let g = scaled.graphics(None);
            assert_eq!(
                g["parts"].as_array().unwrap().last().unwrap()["height"],
                35.
            );
            assert_eq!(g["paper_anchor"], graphics["paper_anchor"]);
        }
        let mut p = Palette::default();
        h.select(&mut p, &ids);
        assert_eq!(h.rows.len(), 1);
        assert_eq!(h.rows[0].title, "СПДС");
        assert_eq!(
            h.rows[0]
                .rows
                .iter()
                .map(|r| r.label.as_str())
                .collect::<Vec<_>>(),
            [
                "Высота текста",
                "Аннотативный",
                "Стиль",
                "Стиль текста",
                "Точность",
                "Значение",
                "Показывать плюс",
                "Маскировка",
                "Тип границы",
                "Масштаб"
            ]
        );
        assert_eq!(h.rows[0].rows[5].value, Value::Mixed);
        for (field, value, token) in [
            ("value", Value::Number(-1.25), "vl-1.25"),
            ("plus", Value::Text("Нет".into()), "spFalse"),
            ("mask", Value::Text("Да".into()), "msTrue"),
            ("style", Value::Text("Standard".into()), "tps17"),
            ("digits", Value::Text("4".into()), "pr4"),
            ("height", Value::Number(4.5), "tph4.5"),
            ("annotative", Value::Text("Нет".into()), "anFalse"),
            ("symbol_scale", Value::Number(2.), "us2"),
            ("border", Value::Text("Только текст".into()), "bt0"),
        ] {
            h.edit(&mut p, field, value);
            assert!(h.errors.is_empty(), "{:?}", h.errors);
            let req = h.requests.last().unwrap();
            let skipped = usize::from(field == "border" && file == "SPDS_PLAN_VARIANTS");
            assert_eq!(req.items.len(), 3 - skipped);
            for item in &req.items {
                let change: serde_json::Value = serde_json::from_str(&item.args_json).unwrap();
                let data = &change["update"];
                assert!(data.get("shape").is_none());
                let text = data["records"][0]["entries"][0]["value"].as_str().unwrap();
                for expected in [token, "xd11", "vr2", "si11", "tpr0"] {
                    assert!(text.split('|').any(|s| s == expected), "{text}");
                }
            }
        }
        let m = marks.iter().find(|m| m.value == 3.).unwrap();
        h.select(&mut p, &[m.handle]);
        assert_eq!(h.rows[0].rows[5].value, Value::Number(3.));
    }
}

#[test]
#[ignore = "DWG с четырьмя осями в SPDS_AXIS_SAMPLE"]
fn axis_palette_writes_only_the_selected_axes_in_one_undo_group() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let mut h = Host::default();
    *h.doc = DwgReader::from_file(std::env::var("SPDS_AXIS_SAMPLE").unwrap())
        .unwrap()
        .read()
        .unwrap();
    let ids = h
        .doc
        .model_space_entities()
        .map(|e| e.common().handle)
        .collect::<Vec<_>>();
    let mut p = Palette::default();
    h.select(&mut p, &ids);
    assert_eq!(h.rows.len(), 1);
    assert_eq!(h.rows[0].id, "axis_source");
    assert_eq!(h.rows[0].targets.len(), 4);
    assert_eq!(h.rows[0].rows[0].value, Value::Mixed);
    h.edit(&mut p, "ef", Value::Number(12.5));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.requests.len(), 1);
    let req = &h.requests[0];
    assert!(req.undo.is_some());
    assert_eq!(req.items.len(), 4);
    for item in &req.items {
        let data: serde_json::Value = serde_json::from_str(&item.args_json).unwrap();
        let change = &data["update"];
        assert!(change.get("shape").is_none());
        assert_eq!(change["records"][0]["name"], "spds.net.axisline");
        assert!(change["records"][0]["entries"][0]["value"]
            .as_str()
            .unwrap()
            .contains("|ef12.5|"));
    }
    h.edit(&mut p, "mark", Value::Text("bad|tn1".into()));
    assert_eq!(h.errors.len(), 1);
    assert_eq!(h.requests.len(), 1);
}

#[test]
#[ignore = "Нужен снимок СПДС.NET в SPDS_AXIS_STYLES"]
fn axis_styles_palette_assigns_only_different_styles() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let mut h = Host::default();
    *h.doc = DwgReader::from_file(std::env::var("SPDS_AXIS_STYLES").unwrap())
        .unwrap()
        .read()
        .unwrap();
    let ids = h
        .doc
        .model_space_entities()
        .map(|e| e.common().handle)
        .collect::<Vec<_>>();
    let mut p = Palette::default();
    h.select(&mut p, &ids);
    let r = h.rows[0]
        .rows
        .iter()
        .find(|r| r.id == "source_style")
        .unwrap();
    assert_eq!(r.value, Value::Mixed);
    assert!(
        matches!(&r.editor,Editor::Choice(options) if options==&["Отдельная ось","Новый стиль"])
    );
    h.edit(&mut p, "source_style", Value::Text("Новый стиль".into()));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.requests.len(), 1);
    let req = &h.requests[0];
    assert!(req.undo.is_some());
    assert_eq!(req.items.len(), 3);
    for item in &req.items {
        let data: serde_json::Value = serde_json::from_str(&item.args_json).unwrap();
        let change = &data["update"];
        assert!(change.get("shape").is_none());
        assert_eq!(change["color"], 3);
        let raw = change["records"][0]["entries"][0]["value"]
            .as_str()
            .unwrap();
        assert!(
            raw.contains("|si134426877089017270|r08|as4|")
                && raw.contains("|mae0|")
                && raw.contains("|tph6|")
        );
    }
}

#[test]
#[ignore = "Две дуги и два массива в SPDS_AXIS_ARRAY"]
fn grid_and_arc_palette_writes_are_scoped() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let mut h = Host::default();
    *h.doc = DwgReader::from_file(std::env::var("SPDS_AXIS_ARRAY").unwrap())
        .unwrap()
        .read()
        .unwrap();
    let mut palette = Palette::default();
    let mut grids = vec![];
    let mut arcs = vec![];
    for entity in h.doc.model_space_entities() {
        if crate::axis::grid::read(&h.doc, entity).is_some() {
            grids.push(entity.common().handle);
        }
        if crate::axis::read(&h.doc, entity).is_some() {
            arcs.push(entity.common().handle);
        }
    }
    assert_eq!((grids.len(), arcs.len()), (2, 2));
    h.select(&mut palette, &grids);
    assert_eq!(h.rows.len(), 1);
    assert_eq!(h.rows[0].id, "axis_grid");
    h.edit(&mut palette, "dod", Value::Number(12.5));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.requests.len(), 1);
    let request = &h.requests[0];
    assert!(request.undo.is_some());
    assert_eq!(request.items.len(), 2);
    for item in &request.items {
        let data: serde_json::Value = serde_json::from_str(&item.args_json).unwrap();
        let update = &data["update"];
        assert!(update.get("shape").is_none());
        let record = update["records"][0]["entries"][0]["value"]
            .as_str()
            .unwrap();
        assert!(record.contains("!doa20!dod12.5!"));
    }
    h.select(&mut palette, &arcs);
    assert_eq!(h.rows[0].id, "axis_source");
    h.edit(&mut palette, "arc_radius", Value::Number(5000.));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.requests.len(), 2);
    for item in &h.requests[1].items {
        let data: serde_json::Value = serde_json::from_str(&item.args_json).unwrap();
        assert_eq!(data["update"]["records"][0]["name"], "spds.net.axisarc");
        assert!(data["update"].get("shape").is_some());
    }
    h.edit(&mut palette, "sweep", Value::Number(360.));
    assert_eq!(h.errors.len(), 1);
    assert_eq!(h.requests.len(), 2);
}

#[test]
#[ignore = "Два прямоугольных и один полярный массив с общими каталогами SPDS_GRID_STYLES"]
fn grid_style_palette_is_typed_and_batch_updates_preserve_geometry() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let mut h = Host::default();
    *h.doc = DwgReader::from_file(std::env::var("SPDS_GRID_STYLES").unwrap())
        .unwrap()
        .read()
        .unwrap();
    let mut palette = Palette::default();
    let mut grids: Vec<_> = h
        .doc
        .model_space_entities()
        .filter_map(|e| crate::axis::grid::read(&h.doc, e).map(|_| e.common().handle))
        .collect();
    grids.sort_by_key(|h| h.value());
    assert_eq!(grids.len(), 3);
    h.select(&mut palette, &grids);
    assert!(!h.rows[0]
        .rows
        .iter()
        .any(|r| r.id == "grid_style" || r.id == "dsr"));
    h.select(&mut palette, &grids[..2]);
    assert_eq!(
        h.rows[0]
            .rows
            .iter()
            .find(|r| r.id == "grid_style")
            .unwrap()
            .value,
        Value::Mixed
    );
    h.edit(&mut palette, "grid_style", Value::Text("Сектор 25".into()));
    assert!(h.requests.is_empty());
    assert_eq!(h.errors.len(), 1);
    h.errors.clear();
    h.edit(&mut palette, "grid_style", Value::Text("Сетка 25".into()));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.groups, 1);
    assert_eq!(h.requests[0].items.len(), 2);
    for item in &h.requests[0].items {
        let data: serde_json::Value = serde_json::from_str(&item.args_json).unwrap();
        let update = &data["update"];
        assert!(update.get("shape").is_none());
        let raw = update["records"][0]["entries"][0]["value"]
            .as_str()
            .unwrap();
        assert!(
            raw.contains("!doa31!dod20!dsa7!dsd12!")
                && raw.contains("!dhtFalse!dvtFalse!dhcTrue!dvcTrue!")
        );
        let axis = raw.split("!asi").nth(1).unwrap().split('!').next().unwrap();
        assert!(axis.len() > 16);
        assert_eq!(raw.matches(&format!("~si{axis}~r06~")).count(), 6);
        for mark in ["1", "2", "3", "А", "Б", "В"] {
            assert!(raw.contains(&format!("~tn1{mark}~")))
        }
    }
    h.select(&mut palette, &grids[2..]);
    assert!(h.rows[0].rows.iter().any(|r| r.id == "dsr"));
    h.edit(
        &mut palette,
        "grid_style",
        Value::Text("Массив полярных осей".into()),
    );
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.requests.len(), 2);
    let raw = &h.requests[1].items[0].args_json;
    assert!(raw.contains("!sti3!asi1!") && raw.contains("!dstSPDS_mm!dsrStandard!"));
    assert!(raw.contains("!ofs45!stp45!") && raw.contains("!ofs15000!stp5000!"));
}

// Общая палитра и повторная проверка слоя перед групповой правкой.
#[test]
#[ignore]
fn seven_leaders_share_one_property_transaction() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let mut h = Host::default();
    *h.doc = DwgReader::from_file(std::env::var("SPDS_LEADERS_RETURN").unwrap())
        .unwrap()
        .read()
        .unwrap();
    let mut p = Palette::default();
    let handles: Vec<_> = h
        .doc
        .model_space_entities()
        .map(|e| e.common().handle)
        .collect();
    assert_eq!(handles.len(), 7);
    h.select(&mut p, &handles);
    assert_eq!(h.rows[0].targets.len(), 7);
    assert!(!h.rows[0]
        .rows
        .iter()
        .any(|r| r.id == "source_style" || r.id == "side"));
    h.edit(&mut p, "ta", Value::Text("По центру".into()));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.groups, 1);
    assert_eq!(h.requests.len(), 1);
    assert_eq!(h.requests[0].items.len(), 7);
    for item in &h.requests[0].items {
        let data: serde_json::Value = serde_json::from_str(&item.args_json).unwrap();
        let update = &data["update"];
        assert!(update.get("shape").is_none());
        let raw = update["records"][0]["entries"][0]["value"]
            .as_str()
            .unwrap();
        assert!(raw.contains("|ta2|"));
        assert_eq!(
            raw.split("|si")
                .nth(1)
                .unwrap()
                .split('|')
                .next()
                .unwrap()
                .len(),
            18
        );
    }
    h.select(&mut p, &handles);
    h.doc.layers.get_mut("0").unwrap().lock();
    h.edit(&mut p, "height", Value::Number(12.));
    assert_eq!(h.requests.len(), 1);
    assert!(!h.errors.is_empty());
}

#[test]
#[ignore]
fn signs_share_a_transaction_and_recheck_locked_layers() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let mut h = Host::default();
    *h.doc = DwgReader::from_file(std::env::var("SPDS_SIGNS").unwrap())
        .unwrap()
        .read()
        .unwrap();
    let handles = h
        .doc
        .model_space_entities()
        .filter(|e| crate::sign::read(&h.doc, e).is_some())
        .map(|e| e.common().handle)
        .collect::<Vec<_>>();
    let mut palette = Palette::default();
    h.select(&mut palette, &handles);
    assert_eq!(h.rows[0].targets.len(), 12);
    assert_eq!(h.rows[0].id, "signs");
    h.edit(&mut palette, "us", Value::Number(1.5));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.groups, 1);
    assert_eq!(h.requests.len(), 1);
    assert_eq!(h.requests[0].items.len(), 12);
    for item in &h.requests[0].items {
        assert!(item.args_json.contains("|us1.5"))
    }
    h.select(&mut palette, &handles);
    h.doc.layers.get_mut("0").unwrap().lock();
    h.edit(&mut palette, "us", Value::Number(2.));
    assert_eq!(h.requests.len(), 1);
    assert!(!h.errors.is_empty())
}

#[test]
#[ignore]
fn views_share_a_transaction_and_recheck_locked_layers() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let mut h = Host::default();
    *h.doc = DwgReader::from_file(std::env::var("SPDS_VIEWS").unwrap())
        .unwrap()
        .read()
        .unwrap();
    let handles = h
        .doc
        .model_space_entities()
        .filter(|e| crate::sign::read(&h.doc, e).is_some())
        .map(|e| e.common().handle)
        .collect::<Vec<_>>();
    let mut palette = Palette::default();
    h.select(&mut palette, &handles);
    assert_eq!(h.rows[0].targets.len(), 6);
    assert_eq!(h.rows[0].id, "signs");
    h.edit(&mut palette, "sh", Value::Text("42".into()));
    assert!(h.errors.is_empty(), "{:?}", h.errors);
    assert_eq!(h.groups, 1);
    assert_eq!(h.requests.len(), 1);
    assert_eq!(h.requests[0].items.len(), 6);
    for item in &h.requests[0].items {
        assert!(item.args_json.contains("|sh42|"))
    }
    h.select(&mut palette, &handles);
    h.doc.layers.get_mut("0").unwrap().lock();
    h.edit(&mut palette, "us", Value::Number(2.));
    assert_eq!(h.requests.len(), 1);
    assert!(!h.errors.is_empty())
}
