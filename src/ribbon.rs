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
fn panel(
    id: &'static str,
    title: &'static str,
    label: &'static str,
    kinds: &[Kind],
) -> RibbonGroup {
    let (default, _, icon) = kinds[0].item();
    let menu = RibbonItem::LargeDropdown {
        id,
        label,
        icon,
        items: kinds.iter().map(|k| k.item()).collect(),
        default,
    };
    if kinds[0] == Kind::Level {
        let styles = button((
            level::style::COMMAND,
            "Стиль отметок…",
            glyph!("M3 19h8M7 19 13 4l5 12M10 12h6", "M14 20l5-5 2 2-5 5h-2z"),
        ));
        return RibbonGroup {
            title,
            tools: vec![
                menu,
                RibbonItem::ToolGrid {
                    columns: vec![vec![
                        styles,
                        button(Kind::Level.item()),
                        button(Kind::Plan.item()),
                    ]],
                },
            ],
        };
    }
    let columns: Vec<Vec<ToolDef>> = kinds[1..]
        .chunks(3)
        .map(|col| col.iter().map(|k| button(k.item())).collect())
        .collect();
    RibbonGroup {
        title,
        tools: vec![menu, RibbonItem::ToolGrid { columns }],
    }
}
pub fn groups() -> Vec<RibbonGroup> {
    use Kind::*;
    let panels = [
        panel(
            "SPDS_AXES_MENU",
            "Оси",
            "Ось",
            &[Axis, Grid, Polar, ArcAxis],
        ),
        panel(
            "SPDS_HEIGHT_MENU",
            "Отметки уровня",
            "Отметка\nуровня",
            &[Level, Align, Recalc, Plan],
        ),
    ];
    native::groups().into_iter().chain(panels).collect()
}
