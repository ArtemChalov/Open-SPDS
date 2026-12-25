//! Команды штатных панелей Open CAD Studio 2026.52. Имена и подписи
//! совпадают с ключами локализации редактора. Обработчики остаются в OCS.
use super::{button, IconKind, Item, RibbonGroup, RibbonItem};

macro_rules! tool {
    ($id:literal, $label:literal, $icon:literal) => {
        (
            $id,
            $label,
            IconKind::Svg(include_bytes!(concat!("../../assets/ocs/", $icon, ".svg"))),
        )
    };
}

// У каждого меню свой идентификатор, чтобы выбор варианта на этой вкладке
// не менял назначение кнопки на главной вкладке редактора.
fn menu(id: &'static str, label: Option<&'static str>, items: Vec<Item>) -> RibbonItem {
    let (default, _, icon) = items[0];
    match label {
        Some(label) => RibbonItem::LargeDropdown {
            id,
            label,
            icon,
            items,
            default,
        },
        None => RibbonItem::Dropdown {
            id,
            icon,
            items,
            default,
        },
    }
}

pub(super) fn groups() -> [RibbonGroup; 2] {
    [
        RibbonGroup {
            title: "Draw",
            tools: draw(),
        },
        RibbonGroup {
            title: "Modify",
            tools: modify(),
        },
    ]
}

#[rustfmt::skip]
fn draw() -> Vec<RibbonItem> {
    vec![
        RibbonItem::LargeTool(button(tool!("LINE", "Line", "line"))),
        RibbonItem::LargeTool(button(tool!("PLINE", "Polyline", "polyline"))),
        menu("SPDS_CIRCLE_MENU", Some("Circle"), vec![
            tool!("CIRCLE", "Center, Radius", "circle_cr"),
            tool!("CIRCLE_CD", "Center, Diameter", "circle_cd"),
            tool!("CIRCLE_2P", "2-Point", "circle_2p"),
            tool!("CIRCLE_3P", "3-Point", "circle_3p"),
            tool!("CIRCLE_TTR", "Tan, Tan, Radius", "circle_ttr"),
            tool!("CIRCLE_TTT", "Tan, Tan, Tan", "circle_ttt"),
        ]),
        menu("SPDS_ARC_MENU", Some("Arc"), vec![
            tool!("ARC_3P", "3-Point", "arc_3p"),
            tool!("ARC_SCE", "Start, Center, End", "arc_sce"),
            tool!("ARC_SCA", "Start, Center, Angle", "arc_sca"),
            tool!("ARC_SCL", "Start, Center, Length", "arc_scl"),
            tool!("ARC_SEA", "Start, End, Angle", "arc_sea"),
            tool!("ARC_SED", "Start, End, Direction", "arc_sed"),
            tool!("ARC_SER", "Start, End, Radius", "arc_ser"),
            tool!("ARC_CSE", "Center, Start, End", "arc_cse"),
            tool!("ARC_CSA", "Center, Start, Angle", "arc_csa"),
            tool!("ARC_CSL", "Center, Start, Length", "arc_csl"),
            tool!("ARC_CONT", "Continue", "arc_cont"),
        ]),
        menu("SPDS_SHAPES_MENU", None, vec![
            tool!("RECT", "Rectangle - Two Corners", "rect"),
            tool!("RECT_ROT", "Rectangle - Rotated", "rect_rot"),
            tool!("RECT_CEN", "Rectangle - Center", "rect_cen"),
            tool!("POLY", "Polygon - Inscribed", "poly_i"),
            tool!("POLY_C", "Polygon - Circumscribed", "poly_c"),
            tool!("POLY_E", "Polygon - Edge", "poly_e"),
        ]),
        menu("SPDS_ELLIPSE_MENU", None, vec![
            tool!("ELLIPSE_CENTER", "Center, Axes", "ellipse_ctr"),
            tool!("ELLIPSE", "Axis, End", "ellipse_axis"),
            tool!("ELLIPSE_ARC", "Ellipse Arc", "ellipse_arc"),
        ]),
        menu("SPDS_HATCH_MENU", None, vec![
            tool!("HATCH", "Hatch", "hatch_lines"),
            tool!("GRADIENT", "Gradient", "hatch_gradient"),
            tool!("BOUNDARY", "Boundary", "hatch_boundary"),
            tool!("SHRINKWRAP", "Shrink Wrap", "shrink_wrap"),
        ]),
        // Встроенную выдвижную секцию OCS показывает только на draw/Draw.
        menu("SPDS_SPLINE_MENU", None, vec![
            tool!("SPLINE", "Spline Fit", "spline"),
            tool!("SPLINECV", "Spline CV", "spline_cv"),
            tool!("XLINE", "Construction Line", "xline"),
            tool!("RAY", "Ray", "ray"),
        ]),
        menu("SPDS_DIVIDE_MENU", None, vec![
            tool!("DIVIDE", "Divide", "divide"),
            tool!("MEASURE", "Measure", "measure"),
            tool!("REGION", "Region", "region"),
            tool!("BOUNDARY", "Boundary", "boundary"),
            tool!("HELIX", "Helix", "helix"),
            tool!("DONUT", "Donut", "donut"),
        ]),
        menu("SPDS_POINT_MENU", None, vec![
            tool!("MULTIPOINT", "Multiple Points", "multipoint"),
            tool!("POINT", "Single Point", "point"),
            tool!("DDPTYPE", "Point Style", "point"),
        ]),
    ]
}

#[rustfmt::skip]
fn modify() -> Vec<RibbonItem> {
    vec![
        button(tool!("MOVE", "Move", "move")).into(),
        button(tool!("COPY", "Copy", "copy")).into(),
        button(tool!("STRETCH", "Stretch", "stretch")).into(),
        button(tool!("ROTATE", "Rotate", "rotate")).into(),
        button(tool!("MIRROR", "Mirror", "mirror")).into(),
        button(tool!("SCALE", "Scale", "scale")).into(),
        menu("SPDS_TRIM_MENU", None, vec![
            tool!("TRIM", "Trim", "trim"),
            tool!("EXTEND", "Extend", "extend"),
        ]),
        menu("SPDS_FILLET_MENU", None, vec![
            tool!("FILLET", "Fillet", "fillet"),
            tool!("CHAMFER", "Chamfer", "chamfer"),
            tool!("BLEND", "Blend Curves", "blend"),
        ]),
        menu("SPDS_ARRAY_MENU", None, vec![
            tool!("ARRAYRECT", "Rectangular Array", "array_rect"),
            tool!("ARRAYPATH", "Path Array", "array_path"),
            tool!("ARRAYPOLAR", "Polar Array", "array_polar"),
        ]),
        button(tool!("ERASE", "Delete", "erase")).into(),
        button(tool!("EXPLODE", "Explode", "explode")).into(),
        button(tool!("OFFSET", "Offset", "offset")).into(),
        // Дополнительные команды draw/Modify в одном столбце.
        menu("SPDS_MODIFY_MENU", None, vec![
            tool!("SETBYLAYER", "Set to ByLayer", "modify_setbylayer"),
            tool!("LENGTHEN", "Lengthen", "modify_lengthen"),
            tool!("PEDIT", "Edit Polyline", "modify_pedit"),
            tool!("SPLINEDIT", "Edit Spline", "modify_splinedit"),
            tool!("HATCHEDIT", "Edit Hatch", "modify_hatchedit"),
            tool!("BREAK", "Break", "modify_break"),
            tool!("BREAKATPOINT", "Break at Point", "modify_breakatpoint"),
            tool!("JOIN", "Join", "modify_join"),
            tool!("REVERSE", "Reverse", "modify_reverse"),
            tool!("NCOPY", "Copy Nested Objects", "modify_ncopy"),
        ]),
        menu("SPDS_ALIGN_MENU", None, vec![
            tool!("ALIGN", "Align", "modify_align"),
            tool!("ALIGNLEFT", "Align Left", "align_left"),
            tool!("ALIGNHCENTER", "Align Horizontal Centers", "align_hcenter"),
            tool!("ALIGNRIGHT", "Align Right", "align_right"),
            tool!("ALIGNTOP", "Align Top", "align_top"),
            tool!("ALIGNVCENTER", "Align Vertical Centers", "align_vcenter"),
            tool!("ALIGNBOTTOM", "Align Bottom", "align_bottom"),
        ]),
        menu("SPDS_ORDER_MENU", None, vec![
            tool!("DRAWORDER_FRONT", "Bring to Front", "modify_draworder"),
            tool!("DRAWORDER_BACK", "Send to Back", "modify_draworder_back"),
            tool!("DRAWORDER_ABOVE", "Bring Above Objects", "modify_draworder_above"),
            tool!("DRAWORDER_UNDER", "Send Under Objects", "modify_draworder_under"),
        ]),
    ]
}
