//! Выбор по точке без изменения исходных линий, полилиний и окружностей.
use super::*;
use crate::level::{native, plan, series};
pub fn align(host: &mut dyn HostApi, k: Kind, ids: &[Handle]) -> std::result::Result<(), String> {
    let doc = host.document();
    let arrow = native::arrow(host);
    let mut updates = vec![];
    let mut writes = vec![];
    let mut moves = vec![];
    let mut base_x = 0.;
    let mut arrow_x = 0.;
    let mut native_base = false;
    let mut sources = vec![];
    let mut plans = vec![];
    let mut fonts = None;
    let mut zero = None;
    for (j, id) in ids.iter().enumerate() {
        let entity = doc.get_entity(*id).ok_or("Отметка удалена.")?;
        if j > 0
            && doc
                .layers
                .get(&entity.common().layer)
                .is_some_and(|l| l.is_locked())
        {
            return Err("Слой отметки заблокирован.".into());
        }
        let invalid = "Не удалось прочитать отметку. Проверьте блок и его слой.";
        if let Some(mark) = plan::net::read(doc, entity) {
            if j == 0 {
                base_x = mark.base()[0];
                arrow_x = base_x;
                if k == Recalc {
                    zero = Some(mark.datum());
                }
            } else {
                let next = mark.aligned(base_x, zero);
                plans.push((mark, next));
            }
            continue;
        }
        if let Some(mark) = series::net::read(doc, entity)? {
            if j == 0 {
                let g = mark.imported_geometry();
                base_x = g.lines[0][0][0];
                arrow_x = mark.tip()[0];
                if k == Recalc {
                    if let Some(net) = mark.values().net {
                        base_x = net.base[0];
                    }
                    zero = Some(mark.tip()[1] - mark.metres() * 1000.);
                }
            } else {
                let next = mark.source_aligned(base_x, native_base, zero);
                sources.push((mark, next));
            }
            continue;
        }
        if let E::MultiLeader(m) = entity {
            let mark = native::Native::read(m, arrow).ok_or(invalid)?;
            if j == 0 {
                native_base = true;
                base_x = mark.tip.x;
                arrow_x = base_x;
                if k == Recalc {
                    zero = Some(mark.tip.y - mark.metres * 1000.);
                }
            } else {
                let mut next = m.clone();
                let font = zero.and_then(|_| {
                    let handle = m.context.text_style_handle.or(m.text_style_handle)?;
                    let name = &doc
                        .text_styles
                        .iter()
                        .find(|style| style.handle == handle)?
                        .name;
                    fonts
                        .get_or_insert_with(|| metrics::Font::choices(host))
                        .iter()
                        .find(|f| f.name == *name)
                });
                mark.align(&mut next, arrow_x, zero, font);
                writes.push(E::MultiLeader(next));
            }
            continue;
        }
        let E::Insert(i) = entity else {
            return Err(invalid.into());
        };
        let section = series::Mark::read(host, i);
        let plan = plan::Mark::read(host, i);
        if i.block_name.starts_with(series::PREFIX) && section.is_none()
            || i.block_name.starts_with(plan::PREFIX) && plan.is_none() && i.attributes.is_empty()
        {
            return Err(invalid.into());
        }
        let pt = i.insert_point;
        if j == 0 {
            base_x = pt.x;
            arrow_x = section.as_ref().map(|m| m.tip()[0]).unwrap_or(pt.x);
            if k == Recalc {
                let n = section
                    .as_ref()
                    .map(|m| m.metres())
                    .or_else(|| plan.as_ref().and_then(|m| m.metres()))
                    .or_else(|| {
                        i.attributes
                            .iter()
                            .find(|a| a.tag.eq_ignore_ascii_case("LEVEL"))?
                            .value
                            .trim()
                            .replace(',', ".")
                            .replace('−', "-")
                            .trim_start_matches('±')
                            .parse::<f64>()
                            .ok()
                    })
                    .filter(|n| n.is_finite())
                    .ok_or("У базовой отметки должно быть числовое значение.")?;
                zero = Some(pt.y - n * 1000.);
            }
            continue;
        }
        if let Some(mark) = section {
            updates.push(mark.aligned(host, base_x, native_base, zero)?);
        } else if let Some(y) = zero {
            let metres = (pt.y - y) / 1000.;
            if let Some(mark) = plan {
                updates.push(mark.recalculated(host, metres)?);
            } else {
                let mut att = i
                    .attributes
                    .iter()
                    .find(|a| a.tag.eq_ignore_ascii_case("LEVEL"))
                    .ok_or(invalid)?
                    .clone();
                att.set_value(&crate::level::display(metres));
                writes.push(E::AttributeEntity(att));
            }
        } else {
            let mut moved = i.clone();
            moved.insert_point.x = base_x;
            if i.attributes.is_empty() {
                writes.push(E::Insert(moved));
            } else {
                moves.push((i.clone(), moved));
                for mut att in i.attributes.clone() {
                    att.translate(Vector3::new(base_x - pt.x, 0., 0.));
                    writes.push(E::AttributeEntity(att));
                }
            }
        }
    }
    if !sources.is_empty() || !plans.is_empty() {
        if !updates.is_empty() || !writes.is_empty() || !moves.is_empty() {
            return Err("Выравнивайте полилинии SPDS.NET и блоки отдельными группами.".into());
        }
        return series::source::update_group(host, k.item().1, &sources, &plans);
    }
    host.begin_undo_group(k.item().1);
    let result = crate::level::properties::apply_group(host, updates, writes, moves);
    host.end_undo_group();
    result
}
