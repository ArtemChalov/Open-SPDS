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
    Plan,level::plan::PREFIX,"Отметка уровня на плане",glyph!("M3 3h18v18H3z","M17.5 12a5.5 5.5 0 1 1-11 0 5.5 5.5 0 1 1 11 0");
}
pub(crate) mod general {
    use super::*;
    commands! {
        Select,"SPDS_SELECT","Выбор\nобъектов СПДС",glyph!("M3 3h4m4 0h4m4 0h2v3M3 7v4m0 4v3h4m4 0h2M21 10v2","M6 6h11v4M6 6v9h5m2-5 8 6-4 1-2 4z");
        Find,"SPDS_FIND","Найти\nи заменить",glyph!("M6 13l4-9 4 9m-7-3h6","M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0m-2 6 6 6");
        Export,"SPDS_EXPORT_ACAD","Экспорт\nв AutoCAD",glyph!("M15 20H4V3h10l5 5v3M14 3v5h5","M9 15h13m-4-4 4 4-4 4");
        About,"SPDS_ABOUT","О программе",glyph!("M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0","M10 10h2v7m-2 0h4M12 6v.5");
    }
}
pub(crate) mod formats {
    use super::*;
    commands! {
     Stamp,"SPDS_STAMP","Основная надпись",glyph!("M2 5h20v14H2zM2 10h20M2 14h10M12 10v9M6 10v9","M15 13h4m-4 3h2");
     NewStamp,"SPDS_STAMP_NEW","Новая основная надпись",glyph!("M2 5h20v6M2 5v14h9M2 10h17M2 14h9M6 10v9","M17 13v9M13 17h8");
     Schedule,"SPDS_SCHEDULE","Штампы, ведомости",glyph!("M2 3h17v4M2 3v14h4M6 7h16v14H6zM6 15h16M6 18h16M10 12v9M18 12v9","M6 12h16M9 10h9");
     Table,"SPDS_TABLE","Создать таблицу",glyph!("M2 4h20v8M2 4v15h10M2 9h20M2 14h10M8 9v10M15 9v3","M18 13v9M14 17.5h8");
     Collect,"SPDS_TABLE_COLLECT","Собрать таблицу",glyph!("M3 3v10M7 3v10M11 3v6M1 5h12M1 9h8M11 12h11v9H11zM11 16h11M16 16v5","M3 16v4h5m-2-2 2 2-2 2M16 4h4v5m-2-2 2 2 2-2");
     Note,"SPDS_NOTE","Технические надписи",glyph!("M8 5h13M8 9h11M8 14h13M8 18h9","M3 4v5m-1 0h2m-2 6q2-3 3 0l-3 4h3");
     Library,"SPDS_LIBRARY","Редактор библиотеки",glyph!("M2 4h7l3 3h10v5M2 4v15h8M5 9h9M5 12h6","M13 21l1-4 6-6 2 2-6 7z");
    }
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
    let hatch = glyph!("M2 4H22V20H2Z", "M2 11L9 4M2 18L16 4M7 20L22 5M14 20L22 12");
    let linear = glyph!("M2 12h6m8 0h6", "M8 12l2-6 4 12 2-6");
    let area = (
        "SPDS_BREAK_AREA",
        "Область обрыва",
        glyph!(
            "M2 8V3h6m8 0h6v5m0 8v5h-6m-8 0H2v-5",
            "M2 8l3 4-3 4m6 5 4-3 4 3m6-5-3-4 3-4M8 3l4 3 4-3"
        ),
    );
    let wave_gap = (
        "SPDS_WAVE_GAP",
        "Криволинейный разрыв",
        glyph!("M2 4v16M22 4v16", "M2 7q5-6 10 0t10 0M2 17q5-6 10 0t10 0"),
    );
    let cut = (
        "SPDS_SECTION",
        "Разрез",
        glyph!(
            "M2 14h5v-4h5m2-2h3V4h5M4 20v-6m16-4V4",
            "M2 18l2-4 2 4m12-10 2-4 2 4"
        ),
    );
    use formats::Kind::{Collect, Library, NewStamp, Note, Schedule, Stamp, Table};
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
                RibbonItem::LargeDropdown {
                    id: "SPDS_LEVEL_MENU".into(),
                    label: "Отметка\nуровня",
                    icon: Level.item().2,
                    items: vec![Level.item(), Align.item(), Recalc.item()],
                    default: level::CREATE,
                },
                RibbonItem::Tool(button(Plan.item())),
            ],
        },
        RibbonGroup {
            title: "Обозначения",
            tools: vec![
                RibbonItem::LargeTool(button((
                    "SPDS_NODE",
                    "Обоз.\nузла",
                    glyph!(
                        "M2 12h20M12 5v4M10 15h4l-4 4h4",
                        "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0"
                    ),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_SLOPE",
                    "Обозначение уклона",
                    glyph!("M2 20 22 10M12 15V4h10", "M2 12l7-7v7z"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_END_MARK",
                    "Конечный маркер",
                    glyph!("M4 17 20 7", "M4 17l2-5m-2 5 5 1M20 7l-6-1m6 1-2 5"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_FRAGMENT",
                    "Обозначение фрагмента",
                    glyph!("M2 19v-4h20v4", "M2 13q0-3 4-3h4l2-3 2 3h4q4 0 4 3M9 3h6"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_CHANGE",
                    "Маркер изменения",
                    glyph!("M12 12 4 21M12 6v3m5-3v3", "M9 3h13l-4 9H5zM4 17v4h4"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_MARKER",
                    "Позиционный маркер",
                    glyph!(
                        "M10 10l3-2v8m-3 0h6",
                        "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0"
                    ),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_RANGE",
                    "Диапазон распределения",
                    glyph!(
                        "M2 12h6m8 0h6M2 7v10M22 7v10",
                        "M8 12a4 4 0 1 1 8 0 4 4 0 1 1-8 0M5 10l-3 2 3 2M19 10l3 2-3 2"
                    ),
                ))),
                RibbonItem::Dropdown {
                    id: "SPDS_ROOM_MENU".into(),
                    icon: (
                        "SPDS_ROOM",
                        "Обозначение помещения по точкам контура",
                        glyph!(
                            "M2 2h20v20H2zM6 18h12",
                            "M7 9a4 4 0 1 1 8 0 4 4 0 1 1-8 0M11 8v2"
                        ),
                    )
                        .2,
                    items: vec![
                        (
                            "SPDS_ROOM",
                            "Обозначение помещения по точкам контура",
                            glyph!(
                                "M2 2h20v20H2zM6 18h12",
                                "M7 9a4 4 0 1 1 8 0 4 4 0 1 1-8 0M11 8v2"
                            ),
                        ),
                        (
                            "SPDS_ROOM_POINT",
                            "Обозначение помещения по внутренней точке",
                            glyph!("M2 2h20v20H2z", "M7 6l12 6-5 1 2 4-3 1-2-4-3 3z"),
                        ),
                    ],
                    default: "SPDS_ROOM",
                },
                RibbonItem::Dropdown {
                    id: "SPDS_HOLE_MENU".into(),
                    icon: (
                        "SPDS_HOLE",
                        "Заливка отверстий",
                        glyph!(
                            "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M3 12h18M12 3v18",
                            "M14 5v5h5m-3-3v1M5 14h5v5m-3-3h1"
                        ),
                    )
                        .2,
                    items: vec![
                        (
                            "SPDS_HOLE",
                            "Заливка отверстий",
                            glyph!(
                                "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M3 12h18M12 3v18",
                                "M14 5v5h5m-3-3v1M5 14h5v5m-3-3h1"
                            ),
                        ),
                        (
                            "SPDS_HOLE_CIRCLE",
                            "Заливка отверстий на окружности",
                            glyph!(
                                "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M5 12h14M12 5v14",
                                "M12 5a7 7 0 0 1 7 7M12 19a7 7 0 0 1-7-7M15 8v2h2M7 14h2v2"
                            ),
                        ),
                    ],
                    default: "SPDS_HOLE",
                },
            ],
        },
        RibbonGroup {
            title: "Виды, разрезы",
            tools: vec![
                RibbonItem::LargeDropdown {
                    id: "SPDS_VIEW_MENU".into(),
                    label: "Разрез",
                    icon: cut.2,
                    items: vec![
                        cut,
                        (
                            "SPDS_SLICE",
                            "Сечение",
                            glyph!("M2 6h6m8 0h6M4 18V6m16 12V6", "M2 11l2-5 2 5m12 0 2-5 2 5"),
                        ),
                    ],
                    default: "SPDS_SECTION",
                },
                RibbonItem::Tool(button((
                    "SPDS_VIEW",
                    "Вид",
                    glyph!("M2 9h20M6 20l3-7 3 7m-5-2h4", "M15 6l7 3-7 3z"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_VIEW_TITLE",
                    "Обозначение вида",
                    glyph!("M7 17l5-12 5 12M9 13h6", "M4 20h16"),
                ))),
                RibbonItem::Tool(button((
                    "SPDS_SECTION_TITLE",
                    "Обозначение разреза или сечения",
                    glyph!("M2 9l4-3v11m10-8 4-3v11M10 12h3", "M2 20h20"),
                ))),
            ],
        },
        RibbonGroup {
            title: "Обрывы",
            tools: vec![
                RibbonItem::LargeTool(button(("SPDS_BREAK", "Обрыв", linear))),
                RibbonItem::Dropdown {
                    id: "SPDS_BREAK_MENU".into(),
                    icon: area.2,
                    items: vec![
                        area,
                        (
                            "SPDS_GAP",
                            "Линейный разрыв",
                            glyph!(
                                "M2 7h6m8 0h6M2 17h6m8 0h6",
                                "M8 7l2-4 4 8 2-4M8 17l2-4 4 8 2-4"
                            ),
                        ),
                        ("SPDS_BREAK", "Линейный обрыв", linear),
                    ],
                    default: "SPDS_BREAK_AREA",
                },
                RibbonItem::Dropdown {
                    id: "SPDS_WAVE_MENU".into(),
                    icon: wave_gap.2,
                    items: vec![
                        wave_gap,
                        (
                            "SPDS_WAVE",
                            "Криволинейный обрыв",
                            glyph!("M2 8v8M22 8v8", "M2 12q5-8 10 0t10 0"),
                        ),
                    ],
                    default: "SPDS_WAVE_GAP",
                },
                RibbonItem::Tool(button((
                    "SPDS_CYLINDER",
                    "Цилиндрический обрыв",
                    glyph!(
                        "M2 6v12m20-12v12M2 18q10 6 20 0",
                        "M2 6q5-7 10 0t10 0M12 6q5-7 10 0"
                    ),
                ))),
            ],
        },
        connections(),
        RibbonGroup {
            title: "Граничные формы",
            tools: vec![RibbonItem::LargeDropdown {
                id: "SPDS_BOUNDARY_MENU".into(),
                label: "Граничная\nштриховка",
                icon: hatch.clone(),
                items: vec![
                    ("SPDS_HATCH", "Граничная штриховка", hatch),
                    (
                        "SPDS_WATER",
                        "Гидроизоляция",
                        glyph!(
                            "M2 8H22M2 16H22",
                            "M4 8V16H9V8H4M15 8V16H20V8H15M6 9V15M8 9V15M17 9V15M19 9V15"
                        ),
                    ),
                    (
                        "SPDS_GROUND",
                        "Граница грунта",
                        glyph!("M2 17H22", "M2 17L10 9M5 17L13 9M8 17L16 9M15 17L22 10"),
                    ),
                    (
                        "SPDS_HEAT",
                        "Термоизоляция",
                        glyph!(
                            "M2 6H22M2 18H22",
                            "M2 18C6 18 2 6 6 6S6 18 10 18S10 6 14 6S14 18 18 18S18 6 22 6"
                        ),
                    ),
                    (
                        "SPDS_BAND",
                        "Штриховая полоса",
                        glyph!("M2 6H22M2 18H22", "M4 6V18M9 6V18M14 6V18M19 6V18"),
                    ),
                    (
                        "SPDS_BOUNDARY_POLY",
                        "Из полилинии",
                        glyph!(
                            "M2 5H16A5 5 0 0 1 16 15H4",
                            "M5 2V8M10 2V8M15 2V8M18 10H23M15 12V18M10 12V18M5 12V18"
                        ),
                    ),
                ],
                default: "SPDS_HATCH",
            }],
        },
        RibbonGroup {
            title: "Форматы",
            tools: vec![
                RibbonItem::Dropdown {
                    id: "SPDS_STAMPS_MENU".into(),
                    icon: Stamp.item().2,
                    items: vec![Stamp.item(), NewStamp.item(), Schedule.item()],
                    default: "SPDS_STAMP",
                },
                RibbonItem::Tool(button(Collect.item())),
                RibbonItem::Dropdown {
                    id: "SPDS_NOTES_MENU".into(),
                    icon: Note.item().2,
                    items: vec![Note.item(), Library.item()],
                    default: "SPDS_NOTE",
                },
                RibbonItem::LargeTool(button(("SPDS_TABLE", "Создать\nтаблицу", Table.item().2))),
                RibbonItem::LargeTool(button((
                    "SPDS_FRAME",
                    "Формат",
                    glyph!("M5 2h10l4 4v16H5zM15 2v5h4", "M8 9v10h9v-4h-7v4m3-4v4"),
                ))),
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
        RibbonGroup {
            title: "Общие",
            tools: {
                use general::Kind::*;
                [Select, Find, Export, About].into_iter()
                    .map(|k| RibbonItem::LargeTool(button(k.item()))).collect()
            },
        },
    ];
    native::groups().into_iter().chain(panels).collect()
}

fn connections() -> RibbonGroup {
    let seam = RibbonItem::LargeDropdown {
        id: "SPDS_WELD_MENU".into(),
        label: "Сварной\nшов",
        icon: glyph!("M12 2V22", "M5 5h14M5 10h14M5 15h14M5 20h14"),
        items: vec![
            (
                "SPDS_WELD",
                "Сварной шов",
                glyph!("M12 2V22", "M5 5h14M5 10h14M5 15h14M5 20h14"),
            ),
            (
                "SPDS_WELD_POLY",
                "Из полилинии",
                glyph!("M2 5h10v14h10", "M2 9h6v12M16 3v12h6"),
            ),
        ],
        default: "SPDS_WELD",
    };
    let leg = RibbonItem::Tool(button((
        "SPDS_WELD_LEG",
        "Сварной катет",
        glyph!("M3 3v18h18", "M3 6l15 15M4 10l10 10M4 14l6 6M4 18l2 2"),
    )));
    let assembly = RibbonItem::Dropdown {
        id: "SPDS_ASSEMBLY_MENU".into(),
        icon: glyph!(
            "M12 14a5 5 0 1 1-10 0 5 5 0 0 1 10 0m10 0a5 5 0 1 1-10 0 5 5 0 0 1 10 0",
            "M9 10l3 4 3-4M12 13V4m-3 0h6"
        ),
        items: vec![
            (
                "SPDS_WELD_RODS",
                "Нахлесточное двух стержней",
                glyph!(
                    "M12 14a5 5 0 1 1-10 0 5 5 0 0 1 10 0m10 0a5 5 0 1 1-10 0 5 5 0 0 1 10 0",
                    "M9 10l3 4 3-4M12 13V4m-3 0h6"
                ),
            ),
            (
                "SPDS_WELD_ROD_PLATE",
                "Нахлесточное стержня и пластины",
                glyph!(
                    "M2 14h20v6H2zM17 9a5 5 0 1 1-10 0 5 5 0 1 1 10 0",
                    "M4 14l3-4 3 4m4 0 3-4 3 4"
                ),
            ),
            (
                "SPDS_WELD_LAP",
                "Нахлесточное двух пластин",
                glyph!("M2 5h12v7H2zM10 12h12v7H10z", "M14 7l5 5h-5zM10 17l-5-5h5z"),
            ),
            (
                "SPDS_WELD_BUTT",
                "Стыковое двух пластин одностороннее без скоса кромок",
                glyph!("M2 8h7m6 0h7v9H2zM4 3l4 4", "M12 17V8l7 1z"),
            ),
            (
                "SPDS_WELD_BUTT_DOUBLE",
                "Стыковое двух пластин двустороннее без скоса кромок",
                glyph!("M2 8h7m6 0h7v9H2zM4 3l4 4", "M12 12L8 9h4v8H8z"),
            ),
            (
                "SPDS_WELD_BUTT_V",
                "Стыковое двух пластин одностороннее со скосом кромок",
                glyph!("M2 8h7m6 0h7v9H2zM4 3l4 4", "M12 17L8 8h8z"),
            ),
            (
                "SPDS_WELD_BUTT_X",
                "Стыковое двух пластин двустороннее со скосом кромок",
                glyph!("M2 8h7m6 0h7v9H2zM4 3l4 4", "M9 8h6l-6 9h6z"),
            ),
            (
                "SPDS_WELD_TEE",
                "Тавровое двух пластин",
                glyph!("M2 4h20v6H2zM9 10v11h6V10", "M9 10l-6 6h6zM15 10l6 6h-6z"),
            ),
            (
                "SPDS_WELD_CORNER",
                "Угловое двух пластин без скоса кромок",
                glyph!("M2 4h12v6H2zM14 10h6v11h-6z", "M14 4q6 0 6 6h-6z"),
            ),
            (
                "SPDS_WELD_BEVEL",
                "Угловое двух пластин со скосом кромки",
                glyph!("M2 4h12v6H2zM14 4h6v17h-6z", "M10 2l10 8h-6z"),
            ),
        ],
        default: "SPDS_WELD_RODS",
    };
    let joint = RibbonItem::Dropdown {
        id: "SPDS_JOINT_MENU".into(),
        icon: glyph!("M2 21L15 8h7M3 16l-1 5 5-1", "M11 5v4l4 4V5"),
        items: vec![
            (
                "SPDS_JOINT_WELD",
                "Обозначение сварного соединения",
                glyph!("M2 21L15 8h7M3 16l-1 5 5-1", "M11 5v4l4 4V5"),
            ),
            (
                "SPDS_JOINT_SOLDER",
                "Обозначение соединения пайкой",
                glyph!("M2 21L15 8h7M3 16l-1 5 5-1", "M4 11q6-1 6 6"),
            ),
            (
                "SPDS_JOINT_GLUE",
                "Обозначение клееного соединения",
                glyph!("M2 21L15 8h7M3 16l-1 5 5-1", "M4 11q6-1 6 6M6 9q6-1 6 6"),
            ),
            (
                "SPDS_JOINT_STITCH",
                "Обозначение соединения сшиванием",
                glyph!("M2 21L15 8h7M3 16l-1 5 5-1", "M4 10l2 5 5 2"),
            ),
            (
                "SPDS_JOINT_STAPLE",
                "Обозначение соединения скобами",
                glyph!("M2 21L15 8h7M3 16l-1 5 5-1", "M5 10l5 5-2 2-5-5z"),
            ),
            (
                "SPDS_JOINT_ANGLE",
                "Обозначение соединения уголками",
                glyph!("M2 21L15 8h7M3 16l-1 5 5-1", "M5 9v7h7"),
            ),
        ],
        default: "SPDS_JOINT_WELD",
    };
    RibbonGroup {
        title: "Соединения",
        tools: vec![seam, leg, assembly, joint],
    }
}
