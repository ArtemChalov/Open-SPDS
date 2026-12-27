//! Лента Open SPDS для Open CAD Studio.

mod axis;
mod extra;
mod form;
mod frame;
mod graphics;
mod grips;
mod leader;
mod level;
mod ribbon;
mod selection;
mod sign;
mod styles;
mod tools;

use ocs_plugin_api::host::{
    BuiltinPlugin, CustomGripEvent, CustomGripResponse, HostApi, HostNotification,
};
use ocs_plugin_api::manifest::{ApiVersion, PluginManifest};
use ocs_plugin_api::ribbon::{CadModule, IconKind, ModuleEvent, RibbonGroup, RibbonItem, ToolDef};
use std::sync::LazyLock;

const AXIS: &str = "SPDS_AXIS";
static MANIFEST: PluginManifest = PluginManifest {
    id: "local.spds",
    name: "Open SPDS",
    version: env!("CARGO_PKG_VERSION"),
    description: "Прямые и дуговые оси, массивы осей, выноски, отметки уровня, обозначения, виды, разрезы, обрывы, соединения, граничные формы, форматы, таблицы, редактор стилей, выбор объектов, поиск и замена, экспорт в AutoCAD и штатные команды черчения и изменения Open CAD Studio",
    api_version: ApiVersion::CURRENT,
    ribbon_order: 160,
    command_prefixes: &["SPDS_"],
    xdata_apps: &[extra::APP, "SPDS.NET"],
};

#[derive(Default)]
struct Spds {
    grips: grips::Grips,
    observer: selection::Observer,
    properties: level::properties::Palette,
    display: level::series::display::Display,
}

impl CadModule for Spds {
    fn id(&self) -> &'static str {
        "spds"
    }

    fn title(&self) -> &'static str {
        MANIFEST.name
    }

    fn ribbon_groups(&self) -> &[RibbonGroup] {
        static GROUPS: LazyLock<Vec<RibbonGroup>> = LazyLock::new(ribbon::groups);
        &GROUPS
    }
}

impl BuiltinPlugin for Spds {
    fn declarations(&self) -> Option<&'static str> {
        Some(r#"{"capabilities":["drawing.write@1"]}"#)
    }

    fn manifest(&self) -> &'static PluginManifest {
        &MANIFEST
    }

    fn ribbon(&self) -> Box<dyn CadModule> {
        Box::new(Spds::default())
    }

    fn on_load(&mut self, host: &mut dyn HostApi) {
        self.display.load(host);
    }

    fn on_notification_with_host(
        &mut self,
        host: &mut dyn HostApi,
        _: Option<u64>,
        event: HostNotification,
    ) {
        self.display
            .notify(host, &event, self.observer.geometry(&event));
        if self
            .observer
            .handle(host, &event, &mut self.properties, &mut self.grips)
        {
            return;
        }
        self.properties.notify(host, &event);
        self.grips.notify(host, event);
    }

    fn on_double_click(
        &mut self,
        host: &mut dyn HostApi,
        handle: ocs_plugin_api::host::Handle,
        _point: [f64; 3],
    ) -> bool {
        frame::edit(host, handle, false)
            || axis::edit(host, handle)
            || leader::edit(host, handle)
            || sign::edit(host, handle)
            || level::plan::edit(host, handle)
            || level::series::edit(host, handle)
    }

    fn on_custom_grip_event(
        &mut self,
        host: &mut dyn HostApi,
        event: CustomGripEvent,
    ) -> CustomGripResponse {
        self.observer
            .collect(host.tab_id(), &mut self.properties, &mut self.grips);
        self.grips.drag(host, event)
    }

    fn dispatch(&self, host: &mut dyn HostApi, cmd: &str) -> bool {
        if cmd.eq_ignore_ascii_case("SPDS_REGEN") {
            match level::series::display::regenerate(host) {
                Ok(count) => {
                    host.push_output(&format!("СПДС. Графика обновлена для {count} объектов."))
                }
                Err(e) => host.push_error(&format!("Не удалось обновить графику СПДС. {e}")),
            }
            return true;
        }
        if cmd.eq_ignore_ascii_case("SPDS_DRAW_APPLY") {
            tools::apply(host);
            return true;
        }
        let kind = ribbon::Kind::lookup(cmd);
        if cmd.eq_ignore_ascii_case("SPDS_FRAME") {
            frame::start(host);
            return true;
        }
        if cmd.eq_ignore_ascii_case(frame::APPLY) {
            frame::apply(host);
            return true;
        }
        if frame::dispatch(host, cmd)
            || extra::dispatch(host, cmd)
            || sign::dispatch(host, cmd)
            || leader::dispatch(host, cmd)
            || axis::dispatch(host, cmd)
            || styles::dispatch(host, cmd)
            || level::plan::dispatch(host, cmd)
            || level::series::dispatch(host, cmd)
        {
            return true;
        }
        if kind == Some(ribbon::Kind::Level) {
            level::series::start(host, false);
            return true;
        }
        if cmd.eq_ignore_ascii_case("SPDS_LEVEL_MANUAL") {
            level::start_manual(host);
            return true;
        }
        if cmd.eq_ignore_ascii_case(level::APPLY) {
            level::apply(host);
            return true;
        }
        if let Some(k) = kind {
            tools::start(host, k);
            return true;
        }
        false
    }
}

ocs_plugin_api::export_plugin!(Spds::default());

#[test]
fn release_ribbon_has_only_tested_commands() {
    let ribbon = Spds::default().ribbon();
    assert_eq!(ribbon.title(), "Open SPDS");
    let [draw, modify, groups @ ..] = ribbon.ribbon_groups() else {
        panic!("Отсутствуют панели черчения")
    };
    assert_eq!(
        (draw.title, modify.title, groups[0].title),
        ("Draw", "Modify", "Оси")
    );
    let mut native = std::collections::HashSet::new();
    let mut menus = std::collections::HashSet::new();
    for item in draw.tools.iter().chain(&modify.tools) {
        match item {
            RibbonItem::LargeTool(t) | RibbonItem::Tool(t) => {
                assert!(matches!(&t.event, ModuleEvent::Command(cmd) if cmd == t.id));
                native.insert(t.id);
            }
            RibbonItem::LargeDropdown {
                id, items, default, ..
            }
            | RibbonItem::Dropdown {
                id, items, default, ..
            } => {
                assert!(id.starts_with("SPDS_") && menus.insert(id));
                assert_eq!(*default, items[0].0);
                native.extend(items.iter().map(|i| i.0));
            }
            _ => panic!(),
        }
    }
    assert_eq!(native.len(), 82);
    assert!(native.iter().all(|id| !id.starts_with("SPDS_")));
    assert_eq!(groups.len(), 11);
    assert!(groups[10].tools.iter().all(|t| matches!(t, RibbonItem::LargeTool(_))));
    // Порядок команд сам по себе не проверяет компактность панели.
    let [RibbonItem::LargeDropdown { items, default, .. }, RibbonItem::Tool(plan)] =
        groups[2].tools.as_slice()
    else {
        panic!("Для отметок нужны одно большое меню и маленькая кнопка плана")
    };
    assert_eq!(
        (*default, items.len(), plan.id),
        (level::CREATE, 3, level::plan::PREFIX)
    );
    let expected = [
        (
            "Оси",
            vec![AXIS, "SPDS_ARC_AXIS", "SPDS_GRID", "SPDS_POLAR_GRID"],
        ),
        (
            "Выноски",
            vec![
                "SPDS_POSITION",
                "SPDS_LEADER",
                "SPDS_LINEAR_MARK",
                "SPDS_DETAIL_LEADER",
                "SPDS_COMB",
                "SPDS_CHAIN",
                "SPDS_CUT_LEADER",
            ],
        ),
        (
            "Отметки уровня",
            vec![
                level::CREATE,
                "SPDS_LEVEL_BASE",
                "SPDS_LEVEL_ALIGN",
                level::plan::PREFIX,
            ],
        ),
        (
            "Обозначения",
            vec![
                "SPDS_NODE",
                "SPDS_SLOPE",
                "SPDS_END_MARK",
                "SPDS_FRAGMENT",
                "SPDS_CHANGE",
                "SPDS_MARKER",
                "SPDS_RANGE",
                "SPDS_ROOM",
                "SPDS_ROOM_POINT",
                "SPDS_HOLE",
                "SPDS_HOLE_CIRCLE",
            ],
        ),
        (
            "Виды, разрезы",
            vec![
                "SPDS_SECTION",
                "SPDS_SLICE",
                "SPDS_VIEW",
                "SPDS_VIEW_TITLE",
                "SPDS_SECTION_TITLE",
            ],
        ),
        (
            "Обрывы",
            vec![
                "SPDS_BREAK",
                "SPDS_BREAK_AREA",
                "SPDS_GAP",
                "SPDS_BREAK",
                "SPDS_WAVE_GAP",
                "SPDS_WAVE",
                "SPDS_CYLINDER",
            ],
        ),
        (
            "Соединения",
            vec![
                "SPDS_WELD",
                "SPDS_WELD_POLY",
                "SPDS_WELD_LEG",
                "SPDS_WELD_RODS",
                "SPDS_WELD_ROD_PLATE",
                "SPDS_WELD_LAP",
                "SPDS_WELD_BUTT",
                "SPDS_WELD_BUTT_DOUBLE",
                "SPDS_WELD_BUTT_V",
                "SPDS_WELD_BUTT_X",
                "SPDS_WELD_TEE",
                "SPDS_WELD_CORNER",
                "SPDS_WELD_BEVEL",
                "SPDS_JOINT_WELD",
                "SPDS_JOINT_SOLDER",
                "SPDS_JOINT_GLUE",
                "SPDS_JOINT_STITCH",
                "SPDS_JOINT_STAPLE",
                "SPDS_JOINT_ANGLE",
            ],
        ),
        (
            "Граничные формы",
            vec![
                "SPDS_HATCH",
                "SPDS_WATER",
                "SPDS_GROUND",
                "SPDS_HEAT",
                "SPDS_BAND",
                "SPDS_BOUNDARY_POLY",
            ],
        ),
        (
            "Форматы",
            vec![
                "SPDS_STAMP",
                "SPDS_STAMP_NEW",
                "SPDS_SCHEDULE",
                "SPDS_TABLE_COLLECT",
                "SPDS_NOTE",
                "SPDS_LIBRARY",
                "SPDS_TABLE",
                "SPDS_FRAME",
            ],
        ),
        ("Стили", vec![styles::COMMAND]),
        ("Общие", vec!["SPDS_SELECT", "SPDS_FIND", "SPDS_EXPORT_ACAD", "SPDS_ABOUT"]),
    ];
    for (group, (title, ids)) in groups.iter().zip(expected) {
        assert_eq!(group.title, title);
        let actual: Vec<_> = group
            .tools
            .iter()
            .flat_map(|item| match item {
                RibbonItem::LargeTool(t) | RibbonItem::LabeledTool(t) | RibbonItem::Tool(t) => {
                    assert!(matches!(&t.event, ModuleEvent::Command(cmd) if cmd == t.id));
                    vec![t.id]
                }
                RibbonItem::LargeDropdown { items, default, .. } => {
                    assert_eq!(*default, items[0].0);
                    items.iter().map(|t| t.0).collect()
                }
                RibbonItem::Dropdown { items, default, .. } => {
                    assert_eq!(*default, items[0].0);
                    items.iter().map(|t| t.0).collect()
                }
                _ => panic!("Лишнее меню"),
            })
            .collect();
        assert_eq!(actual, ids);
    }
}

#[test]
fn release_manifest_matches_binary() {
    assert_eq!(MANIFEST.api_version.major, 107);
    assert_eq!(ApiVersion::CURRENT.major, MANIFEST.api_version.major);
    let manifest = include_str!("../plugin.toml");
    for expected in [
        format!("api_version = {}", ApiVersion::CURRENT.major),
        format!("version = \"{}\"", MANIFEST.version),
    ] {
        assert!(manifest.lines().any(|line| line == expected), "{expected}");
    }
}
