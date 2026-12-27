//! Разрешение ссылок и наследования в DWG библиотеки до вставки.
//! В другой документ не переносятся ни ссылки на объекты, ни кэш ячеек.
use super::*;
use ocs_plugin_api::host::document::{
    acadrust::CadDocument as Document,
    entities::table::{BorderPropertyFlags as Border, CellEdgeFlags as Edge},
    objects::ObjectType,
};
pub(super) fn styles(doc: &Document, t: &NativeTable) -> Vec<Vec<CellStyle>> {
    let Some(ObjectType::TableStyle(base)) = t.table_style_handle.and_then(|h| doc.objects.get(&h))
    else {
        return vec![];
    };
    t.rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .enumerate()
                .map(|(i, cell)| {
                    let id = if cell.style_id > 0 {
                        cell.style_id
                    } else {
                        row.style_id
                    };
                    let named = base
                        .cell_style_by_id(id)
                        .map(|a| a.cell_style.to_row_style());
                    let default = named.as_ref().unwrap_or(match id {
                        1 => &base.title_row_style,
                        2 => &base.header_row_style,
                        _ => &base.data_row_style,
                    });
                    let mut s = CellStyle::new();
                    s.alignment = default.alignment as i32;
                    s.text_height = default.text_height;
                    s.text_style_name = default.text_style_name.clone();
                    s.rotation = default.rotation;
                    s.content_color = default.text_color;
                    let mut style_handle = default.text_style_handle;
                    for (dest, src) in [
                        (&mut s.top_border, &default.top_border),
                        (&mut s.right_border, &default.right_border),
                        (&mut s.bottom_border, &default.bottom_border),
                        (&mut s.left_border, &default.left_border),
                    ] {
                        dest.color = src.color;
                        dest.line_weight = src.line_weight;
                        dest.invisible = src.is_invisible;
                    }
                    for a in [&t.base_style, &row.style, &t.columns[i].style, &cell.style]
                        .into_iter()
                        .flatten()
                    {
                        if a.sets(Flags::ALIGNMENT) {
                            s.alignment = a.alignment
                        }
                        if a.sets(Flags::TEXT_HEIGHT) {
                            s.text_height = a.text_height
                        }
                        if a.sets(Flags::TEXT_STYLE) {
                            style_handle = a.text_style_handle;
                            s.text_style_name = a.text_style_name.clone()
                        }
                        if a.sets(Flags::ROTATION) {
                            s.rotation = a.rotation
                        }
                        if a.sets(Flags::CONTENT_COLOR) {
                            s.content_color = a.content_color
                        }
                        for (edge, dest, src) in [
                            (Edge::TOP, &mut s.top_border, &a.top_border),
                            (Edge::RIGHT, &mut s.right_border, &a.right_border),
                            (Edge::BOTTOM, &mut s.bottom_border, &a.bottom_border),
                            (Edge::LEFT, &mut s.left_border, &a.left_border),
                        ] {
                            if a.applied_border_edges.contains(edge) {
                                *dest = src.clone();
                                dest.line_type_handle = None
                            }
                        }
                    }
                    for b in [
                        &mut s.top_border,
                        &mut s.bottom_border,
                        &mut s.left_border,
                        &mut s.right_border,
                    ] {
                        b.override_flags |=
                            Border::LINE_WEIGHT | Border::INVISIBILITY | Border::COLOR;
                    }
                    s.applied_border_edges = Edge::TOP | Edge::RIGHT | Edge::BOTTOM | Edge::LEFT;
                    if let Some(content) = cell.contents.first() {
                        if content.sets(Flags::TEXT_HEIGHT) {
                            s.text_height = content.text_height
                        }
                        if content.sets(Flags::TEXT_STYLE) {
                            style_handle = content.text_style_handle
                        }
                        if content.sets(Flags::ALIGNMENT) {
                            s.alignment = content.alignment
                        }
                    }
                    if let Some(font) = doc
                        .text_styles
                        .iter()
                        .find(|f| Some(f.handle) == style_handle)
                    {
                        s.text_style_name = font.name.clone()
                    }
                    s
                })
                .collect()
        })
        .collect()
}
pub(super) fn apply(
    host: &mut dyn HostApi,
    table: &mut NativeTable,
    g: &Grid,
    scale: f64,
) -> Result<()> {
    let font = "GOST-2.304_Type-B";
    if host.document().text_styles.get(font).is_none() {
        host.table_operation(ocs_plugin_api::host::TableOperation::TextStyleCreate {
            config: ocs_plugin_api::host::TextStyleConfig {
                name: font.into(),
                font_file: Some("GOST Common.ttf".into()),
                true_type_font: Some("GOST Common".into()),
                ..Default::default()
            },
        })?;
    }
    let doc = host.document();
    for (i, row) in table.rows.iter_mut().enumerate() {
        let template = g.layout.get(i).or_else(|| g.layout.last());
        for (j, cell) in row.cells.iter_mut().enumerate() {
            let mut style = template.and_then(|r| r.get(j)).cloned().unwrap_or_else(|| {
                let mut s = CellStyle::new();
                s.alignment = 5;
                s.text_height = if i == 0 && !g.merged.is_empty() {
                    5.
                } else if i == 1 {
                    3.5
                } else {
                    2.5
                };
                s
            });
            let text_style = doc
                .text_styles
                .get(&style.text_style_name)
                .or_else(|| doc.text_styles.get(font))
                .ok_or("Нет стиля ведомости.")?;
            style.text_style_handle = Some(text_style.handle);
            style.text_style_name = text_style.name.clone();
            style.text_height *= scale;
            style.property_flags = Flags::TEXT_HEIGHT
                | Flags::TEXT_STYLE
                | Flags::ALIGNMENT
                | Flags::ROTATION
                | Flags::CONTENT_COLOR;
            style.override_flags = style.property_flags.bits() as i32;
            for v in &mut cell.contents {
                v.text_style_handle = style.text_style_handle;
                v.text_style_name = style.text_style_name.clone();
                v.text_height = style.text_height;
                v.format_override_flags = (Flags::TEXT_STYLE | Flags::TEXT_HEIGHT).bits() as i32;
                v.format_property_flags = v.format_override_flags;
            }
            cell.style = Some(style);
        }
    }
    Ok(())
}

// Open CAD Studio создаёт блок *T для новой таблицы. В API 106 его линии
// получают вес ByBlock даже при заданных границах ячеек. Восстанавливаем
// лишь однозначные отрезки картинки только что созданной таблицы.
pub(super) fn borders(host: &mut dyn HostApi, id: Handle) {
    use ocs_plugin_api::ipc::protocol::PluginResponse;
    let Some(Ok(PluginResponse::Document(doc))) = host
        .plugin_request_sender()
        .map(|sender| sender.request(PluginRequest::DocumentSnapshot))
    else {
        return;
    };
    let Some(E::Table(t)) = doc.get_entity(id) else {
        return;
    };
    if !t.block_name.starts_with("*T") {
        return;
    }
    let Some(b) = doc.block_records.get(&t.block_name) else {
        return;
    };
    if Some(b.handle) != t.block_record_handle {
        return;
    }
    let mut changes = vec![];
    let coords = |sizes: Vec<f64>| {
        let mut v = vec![0.];
        for s in sizes {
            v.push(v.last().unwrap() + s)
        }
        v
    };
    let x = coords(t.columns.iter().map(|c| c.width).collect());
    let y = coords(t.rows.iter().map(|r| r.height).collect());
    for e in doc.entities_in_block(&t.block_name) {
        let E::Line(l) = e else { continue };
        if l.common.owner_handle != b.handle {
            continue;
        }
        let mut l = l.clone();
        let hor = (l.start.y - l.end.y).abs() < EPS;
        if hor && (l.start.x - l.end.x).abs() < EPS {
            continue;
        }
        let (axis, cross, a, z, pos) = if hor {
            (&x, &y, l.start.x, l.end.x, -l.start.y)
        } else {
            (&y, &x, -l.start.y, -l.end.y, l.start.x)
        };
        let find = |v: &[f64], p: f64| v.iter().position(|u| (u - p).abs() < EPS);
        let (Some(a), Some(z), Some(k)) = (find(axis, a), find(axis, z), find(cross, pos)) else {
            continue;
        };
        if z <= a {
            continue;
        }
        let at = |i: usize, j: usize| {
            let (r, c) = if hor { (j, i) } else { (i, j) };
            t.rows.get(r)?.cells.get(c)?.style.as_ref()
        };
        let mut span = None;
        let mut mixed = false;
        for i in a..z {
            let near = k.checked_sub(1).and_then(|j| at(i, j)).map(|s| {
                if hor {
                    &s.bottom_border
                } else {
                    &s.right_border
                }
            });
            let far = at(i, k).map(|s| if hor { &s.top_border } else { &s.left_border });
            let Some(weight) = [near, far]
                .into_iter()
                .flatten()
                .filter(|b| !b.invisible)
                .map(|b| b.line_weight)
                .max()
            else {
                continue;
            };
            match span {
                Some((start, end, w)) if end == i && w == weight => span = Some((start, i + 1, w)),
                None => span = Some((i, i + 1, weight)),
                _ => {
                    mixed = true;
                    break;
                }
            }
        }
        if mixed {
            continue;
        }
        if let Some((a, z, w)) = span {
            l.common.line_weight = w;
            if hor {
                l.start.x = axis[a];
                l.end.x = axis[z]
            } else {
                l.start.y = -axis[a];
                l.end.y = -axis[z]
            }
        } else {
            l.common.invisible = true;
        }
        if &E::Line(l.clone()) != e {
            changes.push(E::Line(l))
        }
    }
    if !changes.is_empty() && host.update_entities(changes).contains(&false) {
        host.push_info(
            "Не все границы изображения таблицы обновились. Проверьте вес линий перед печатью.",
        );
    }
}
