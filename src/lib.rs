//! Лента Open SPDS для Open CAD Studio.

mod axis;
mod extra;
mod form;
mod graphics;
mod grips;
mod level;
mod ribbon;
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
    description: "Отметки уровня на плане и разрезе, оси (предварительная версия) и штатные команды черчения и изменения Open CAD Studio",
    api_version: ApiVersion::CURRENT,
    ribbon_order: 160,
    command_prefixes: &["SPDS_"],
    xdata_apps: &[extra::APP, "SPDS.NET"],
};

#[derive(Default)]
struct Spds {
    grips: grips::Grips,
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
        self.display.notify(host, &event);
        self.properties.notify(host, &event);
        self.grips.notify(host, event);
    }

    fn on_double_click(
        &mut self,
        host: &mut dyn HostApi,
        handle: ocs_plugin_api::host::Handle,
        _point: [f64; 3],
    ) -> bool {
        level::plan::edit(host, handle) || level::series::edit(host, handle)
    }

    fn on_custom_grip_event(
        &mut self,
        host: &mut dyn HostApi,
        event: CustomGripEvent,
    ) -> CustomGripResponse {
        self.grips.drag(host, event)
    }

    fn dispatch(&self, host: &mut dyn HostApi, cmd: &str) -> bool {
        if cmd.eq_ignore_ascii_case("SPDS_DRAW_APPLY") {
            tools::apply(host);
            return true;
        }
        let kind = ribbon::Kind::lookup(cmd);
        if level::style::dispatch(host, cmd)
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
        if !cmd.eq_ignore_ascii_case(AXIS) {
            if let Some(k) = kind {
                tools::start(host, k);
                return true;
            }
            return false;
        }
        extra::style::ensure_axis_line(host);
        let doc = host.document();
        let scale = extra::style::scale(host, AXIS);
        let style = extra::style::current(AXIS);
        let mut axis = axis::Axis::new(style.layer(doc), scale);
        axis.font = style.font(doc);
        axis.style = style;
        if let Some(line) = extra::style::axis_line(doc)
            .or_else(|| doc.line_types.get("DASHDOT").map(|l| l.name.clone()))
        {
            axis.linetype = line;
            axis.linetype_scale = scale / doc.header.linetype_scale.max(1e-8);
        }
        host.start_interactive(Box::new(axis));
        true
    }
}

ocs_plugin_api::export_plugin!(Spds::default());

#[test]
fn release_ribbon_has_only_four_panels() {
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
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[1].title, "Отметки уровня");
    let expected = [
        (
            [AXIS, "SPDS_GRID", "SPDS_POLAR_GRID", "SPDS_ARC_AXIS"],
            ["SPDS_GRID", "SPDS_POLAR_GRID", "SPDS_ARC_AXIS"],
        ),
        (
            [
                level::CREATE,
                "SPDS_LEVEL_BASE",
                "SPDS_LEVEL_ALIGN",
                level::plan::PREFIX,
            ],
            [level::style::COMMAND, level::CREATE, level::plan::PREFIX],
        ),
    ];
    for (group, (commands, quick)) in groups.iter().zip(expected) {
        let [RibbonItem::LargeDropdown { items, default, .. }, RibbonItem::ToolGrid { columns }] =
            group.tools.as_slice()
        else {
            panic!("Проверьте состав панели")
        };
        assert_eq!(*default, commands[0]);
        assert!(items.iter().map(|item| item.0).eq(commands));
        assert!(columns.iter().flatten().map(|t| t.id).eq(quick));
        for id in commands {
            assert_eq!(ribbon::Kind::lookup(id).unwrap().item().0, id);
        }
    }
}
