//! Команды и кнопки зарегистрированы вместе, чтобы меню и быстрые кнопки не расходились.
mod native;
use super::*;
type Item = (&'static str, &'static str, IconKind);
macro_rules! glyph {
    ($line:literal, $accent:literal) => {
        IconKind::Svg(concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round"><path stroke="#e1e7ee" d=""##,
            $line, r##""/><path stroke="#4a9eff" d=""##, $accent, r#""/></svg>"#
        ).as_bytes())
    };
}
macro_rules! file {
    ($name:literal) => {
        IconKind::Svg(include_bytes!(concat!("../assets/", $name, ".svg")))
    };
}
macro_rules! commands {
    ($( $kind:ident, $id:expr, $title:literal, $icon:expr; )*) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        pub enum Kind { $($kind,)* }
        impl Kind {
            pub fn item(self)->Item {match self {$(Self::$kind=>($id,$title,$icon),)*}}
            pub fn lookup(cmd:&str)->Option<Self> {
                [$(Self::$kind,)*].into_iter().find(|k|k.item().0.eq_ignore_ascii_case(cmd))
            }
        }
    }
}
commands! {
    Axis, AXIS, "Ось", file!("axis");
    ArcAxis, "SPDS_ARC_AXIS","Дуговая ось",glyph!("M2 14A16 16 0 0 1 18 2M6 4l4 4","M10 17a4 4 0 1 1-8 0 4 4 0 1 1 8 0M6 16v2");
    Grid,"SPDS_GRID","Массив координационных осей",glyph!("M9 2v14M18 2v14M6 6h16M6 13h16","M6 19a3 3 0 1 0 6 0 3 3 0 1 0-6 0M15 19a3 3 0 1 0 6 0 3 3 0 1 0-6 0M1 4h4v4H1zM1 11h4v4H1z");
    Polar,"SPDS_POLAR_GRID","Массив полярных осей",glyph!("M3 21V5M3 21 15 9M3 21h15M3 13a8 8 0 0 1 8 8","M3 8a13 13 0 0 1 13 13M1 1h4v4H1zM15 5h4v4h-4zM18 19h4v4h-4z");
    Level,level::CREATE,"Отметка уровня",file!("level");
    Align,"SPDS_LEVEL_BASE","Выровнять по базовой",glyph!("M2 7h9l-3 3-3-3M8 15h13l-3 3-3-3","M8 2v3m0 7v1m0 5v4M17 11h-6l3-3");
    Recalc,"SPDS_LEVEL_ALIGN","Выровнять отметки",glyph!("M2 7h9L8 10 5 7M2 17h9l-3 3-3-3","M17 4v16m-3-13 3-3 3 3m-6 10 3 3 3-3");
    Plan,"SPDS_LEVEL_PLAN","Отметка уровня на плане",glyph!("M2 6h20v12H2z","M5 12h5m-2.5-2.5v5M14 10h4v4h-4z");
}
fn button((id, label, icon): Item) -> ToolDef {
    ToolDef {
        id,
        label,
        icon,
        event: ModuleEvent::Command(id.into()),
    }
}
pub fn groups() -> Vec<RibbonGroup> {
    use Kind::*;
    let panels = [
        RibbonGroup {
            title: "Оси",
            tools: vec![
                RibbonItem::LargeDropdown {
                    id: "SPDS_AXES".into(),
                    label: "Ось",
                    icon: Axis.item().2,
                    items: vec![Axis.item(), ArcAxis.item()],
                    default: AXIS,
                },
                RibbonItem::Tool(button(Grid.item())),
                RibbonItem::Tool(button(Polar.item())),
            ],
        },
        RibbonGroup {
            title: "Выноски",
            tools: vec![
                RibbonItem::LargeTool(button((
                    "SPDS_POSITION",
                    "Поз.\nвыноска",
                    glyph!("M3 21 9 10H22M14 5l2-2v5", "M3 14v7l6-3"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_LEADER",
                    "Выноска для многослойных конструкций",
                    glyph!(
                        "M2 21 9 14V8h13M9 14h13M9 20h13",
                        "M2 16v5l5-1M13 5h6M13 11h6M13 17h6"
                    ),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_LINEAR_MARK",
                    "Маркировка линейных конструкций",
                    glyph!("M2 12H22M9 9l2-6 2 6M10 7h2", "M10 15h4l-3 6"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_DETAIL_LEADER",
                    "Узловая выноска",
                    glyph!(
                        "M11 13 16 7h6M18 3h2",
                        "M4 12h4a5 5 0 1 1 0 10H4a5 5 0 0 1 0-10"
                    ),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_COMB",
                    "Гребенчатая выноска",
                    glyph!("M2 21 8 8h14M11 21l6-13M19 3h2", "M2 16v5l4-3M11 16v5l4-3"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_CHAIN",
                    "Цепная выноска",
                    glyph!("M2 16h20M16 11l2-3v5", "M6 13l-4 3 4 3M13 13l-4 3 4 3"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_CUT_LEADER",
                    "Узловая секущая выноска",
                    glyph!("M7 5v4M7 5h15M14 2h3M14 9h3", "M6 8h2v5H6zM6 16h2v5H6z"),
                ))),
            ],
        },
        RibbonGroup {
            title: "Отметки уровня",
            tools: vec![
                RibbonItem::LargeTool(button((level::CREATE, "Отметка\nуровня", Level.item().2))),
                RibbonItem::LargeTool(button((
                    level::plan::PREFIX,
                    "Отметка\nна плане",
                    Plan.item().2,
                ))),
                RibbonItem::LabeledTool(button(Align.item())),
                RibbonItem::LabeledTool(button(Recalc.item())),
            ],
        },
        RibbonGroup {
            title: "Стили",
            tools: vec![RibbonItem::LargeTool(button((
                styles::COMMAND,
                "Редактор\nстилей",
                glyph!(
                    "M3 4h15v6M3 4v16h7M6 8h9M6 12h6M6 16h3",
                    "M12 21l1-4 7-7 2 2-7 7zM18 12l2 2"
                ),
            )))],
        },
    ];
    native::groups().into_iter().chain(panels).collect()
}
