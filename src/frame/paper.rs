//! Имя вкладки само по себе недостаточно. Внутри видового экрана
//! размещаем объекты в модели и не меняем параметры печати листа.
use super::*;
use ocs_plugin_api::host::{
    document::acadrust::objects::{Layout, ObjectType},
    Handle, HostSettingValue, TableOperation,
};

pub(crate) fn layouts(
    doc: &ocs_plugin_api::host::document::acadrust::CadDocument,
) -> impl Iterator<Item = &E> {
    doc.block_records
        .iter()
        .filter(|b| {
            b.name
                .get(..12)
                .is_some_and(|p| p.eq_ignore_ascii_case("*Paper_Space"))
                || b.name.eq_ignore_ascii_case("*Model_Space")
        })
        .flat_map(|b| doc.entities_in_block(&b.name))
}

// AutoCAD обновляет *Paper_Space и заголовок DWG, но может оставить старый
// CTAB редактора (OpenCADStudio #6048). В --serve сеанс начинается в Model.
fn restored_tab<'a>(visible: &str, stored: &str, model: bool, paper: &'a str) -> Option<&'a str> {
    let saved = if model { "Model" } else { paper };
    if stored.is_empty()
        || stored.eq_ignore_ascii_case(saved)
        || visible.eq_ignore_ascii_case(saved)
        || (!visible.eq_ignore_ascii_case(stored) && !visible.eq_ignore_ascii_case("Model"))
    {
        return None;
    }
    Some(saved)
}

// Только при открытии. Не меняем чужие вкладки, параметры печати и
// видовые экраны. При неоднозначном владельце оставляем выбор редактору.
pub(crate) fn restore_opened(
    host: &dyn ocs_plugin_api::host::PluginRequestSender,
    tab_id: u64,
    doc: &ocs_plugin_api::host::document::acadrust::CadDocument,
) {
    use crate::level::series::display::request;
    use ocs_plugin_api::ipc::protocol::{PluginRequest as Req, PluginResponse as Resp};

    let Some(stored) = doc.drawing_variable("CTAB") else {
        return;
    };
    let Some(block) = doc.block_records.get("*Paper_Space") else {
        return;
    };
    if block.handle.is_null() || doc.header.paper_space_block_handle != block.handle {
        return;
    }
    let mut owners = doc.objects.values().filter_map(|o| match o {
        ObjectType::Layout(l) if l.block_record == block.handle => Some(l),
        _ => None,
    });
    let Some(layout) = owners.next() else { return };
    if owners.next().is_some() || layout.name.is_empty() {
        return;
    }
    let model = doc.header.show_model_space;
    if stored.is_empty() || stored.eq_ignore_ascii_case(if model { "Model" } else { &layout.name })
    {
        return;
    }
    let is_sheet_view = |e: &E| {
        matches!(e, E::Viewport(v) if v.id == 1
        && (layout.viewport.is_null() || layout.viewport == v.common.handle))
    };
    if !model && !doc.entities_in_block(&block.name).any(is_sheet_view) {
        return;
    }
    if !doc
        .entities_in_block(&block.name)
        .any(|e| matches!(e, E::LwPolyline(_)) && matches!(net::read(doc, e), Some((19, _))))
    {
        return;
    }
    let Ok(Resp::DocumentPath(Some(path))) = request(host, || Req::DocumentPath { tab_id }) else {
        return;
    };
    if !std::path::Path::new(&path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dwg"))
    {
        return;
    }
    let setting = |name: &str| {
        request(host, || Req::GetSystemVariable {
            name: name.to_owned(),
        })
    };
    let Ok(Resp::SystemVariable(Some(HostSettingValue::Text(tab)))) = setting("CTAB") else {
        return;
    };
    let Some(target) = restored_tab(&tab, stored, model, &layout.name) else {
        return;
    };
    if !tab.eq_ignore_ascii_case("Model")
        && !matches!(
            setting("CVPORT"),
            Ok(Resp::SystemVariable(Some(HostSettingValue::Number(1.))))
        )
    {
        return;
    }
    // Не повторяем смену вкладки с задержкой, если документ занят.
    let op = TableOperation::LayoutSetCurrent {
        name: target.to_owned(),
    };
    if !matches!(
        host.request(Req::TableOperation { operation: op }),
        Ok(Resp::TableResult(Ok(_)))
    ) {
        let _ = host.request(Req::PushOutput(format!(
            "Open SPDS · В DWG сохранена вкладка «{target}». Не удалось открыть её автоматически."
        )));
    }
}

pub(crate) fn active(host: &dyn HostApi) -> Option<&Layout> {
    if !matches!(
        host.system_variable("CVPORT"),
        Some(HostSettingValue::Number(1.))
    ) {
        return None;
    }
    let Some(HostSettingValue::Text(tab)) = host.system_variable("CTAB") else {
        return None;
    };
    if tab.eq_ignore_ascii_case("Model") {
        return None;
    }
    host.document().objects.values().find_map(|o| match o {
        ObjectType::Layout(l) if l.name == tab => Some(l.as_ref()),
        _ => None,
    })
}

pub(crate) fn current(host: &dyn HostApi) -> impl Iterator<Item = &E> {
    let doc = host.document();
    let name = active(host)
        .and_then(|l| {
            doc.block_records
                .iter()
                .find(|r| r.handle == l.block_record)
        })
        .map_or("*Model_Space", |b| b.name.as_str());
    doc.entities_in_block(name)
}

pub(super) fn preset(l: &Layout) -> Option<(usize, usize)> {
    let (w, h) = if l.plot_rotation % 2 == 1 {
        (l.paper_height, l.paper_width)
    } else {
        (l.paper_width, l.paper_height)
    };
    (1..=9).find_map(|mt| {
        (0..SIZES.len())
            .find(|&i| {
                dimensions(i, mt).is_ok_and(|(x, y)| (w - x).abs() < 0.1 && (h - y).abs() < 0.1)
            })
            .map(|i| (i, mt))
    })
}
pub(super) fn control(l: &Layout) -> C {
    C::Checkbox {
        id: "sync_page".into(),
        label: format!(
            "Лист «{}» · совместить с бумагой от (0, 0), 1:1, DWG To PDF без полей",
            l.name
        ),
        default: true,
    }
}
pub(super) fn enabled(v: &Values) -> bool {
    matches!(v.get("sync_page"), Some(V::Bool(true)))
}

fn settings(l: &Layout) -> TableOperation {
    TableOperation::LayoutSetPlotSettings {
        name: l.name.clone(),
        texts: vec![
            (1, l.plot_page_name.clone()),
            (2, l.plot_printer_name.clone()),
            (4, l.paper_size.clone()),
            (7, l.plot_style_sheet.clone()),
        ],
        reals: vec![
            (40, l.plot_margin_left),
            (41, l.plot_margin_bottom),
            (42, l.plot_margin_right),
            (43, l.plot_margin_top),
            (44, l.paper_width),
            (45, l.paper_height),
            (46, l.plot_origin_x),
            (47, l.plot_origin_y),
            (142, l.plot_scale_numerator),
            (143, l.plot_scale_denominator),
            (147, l.plot_scale_factor),
            (148, l.paper_image_origin_x),
            (149, l.paper_image_origin_y),
        ],
        ints: vec![
            (70, l.plot_flags.to_bits() as i16),
            (72, l.plot_paper_units),
            (73, l.plot_rotation),
            (74, l.plot_type),
            (75, l.plot_scale_type),
        ],
    }
}

// Только при явном совмещении. Не меняем пользовательские таблицы.
pub(super) fn portable_style(l: &mut Layout) {
    if l.plot_page_name.is_empty() && l.plot_style_sheet.eq_ignore_ascii_case("ocad.ctb") {
        l.plot_style_sheet.clear();
        l.plot_flags.plot_plot_styles = false;
        l.plot_flags.show_plot_styles = false;
    }
}

fn matched(l: &Layout, size: usize, mt: usize) -> Result<Layout, String> {
    let (w, h) = dimensions(size, mt)?;
    let (short, long) = (w.min(h), w.max(h));
    let mut page = l.clone();
    // В стандартном DWG To PDF из удлинённых размеров есть 2A0.
    // Для остальных AutoCAD записал User-1 и точные размеры в кодах 44/45.
    // При повторной правке сохраняем имя уже настроенного носителя.
    let iso = SIZES[size].0.replace('А', "A");
    if mt == 1 || (iso == "A0" && mt == 2) {
        let media = if mt == 1 { iso.as_str() } else { "2A0" };
        page.paper_size = format!("ISO_full_bleed_{media}_({short:.2}_x_{long:.2}_MM)");
    } else if (l.paper_width - short).abs() > 1e-6
        || (l.paper_height - long).abs() > 1e-6
        || !l.plot_printer_name.eq_ignore_ascii_case("DWG To PDF.pc3")
        || l.paper_size.is_empty()
        || l.paper_size.starts_with("ISO_full_bleed_")
        || [
            l.plot_margin_left,
            l.plot_margin_bottom,
            l.plot_margin_right,
            l.plot_margin_top,
        ]
        .iter()
        .any(|v| v.abs() > 1e-6)
    {
        page.paper_size = "User-1".into();
    }
    portable_style(&mut page);
    page.plot_page_name.clear();
    page.plot_printer_name = "DWG To PDF.pc3".into();
    page.paper_width = short;
    page.paper_height = long;
    page.plot_rotation = i16::from(w > h);
    page.plot_paper_units = 1;
    page.plot_type = 5;
    page.plot_scale_type = 16;
    page.plot_scale_numerator = 1.;
    page.plot_scale_denominator = 1.;
    page.plot_scale_factor = 1.;
    page.plot_flags.use_standard_scale = true;
    page.plot_flags.plot_centered = false;
    page.plot_flags.print_lineweights = true;
    page.plot_flags.initializing = false;
    page.plot_origin_x = 0.;
    page.plot_origin_y = 0.;
    page.paper_image_origin_x = 0.;
    page.paper_image_origin_y = 0.;
    page.plot_margin_left = 0.;
    page.plot_margin_bottom = 0.;
    page.plot_margin_right = 0.;
    page.plot_margin_top = 0.;
    Ok(page)
}

// Выполняется внутри общей группы отмены. При отказе записи возвращаем
// изменённые параметры страницы, включая устройство и режим масштаба.
pub(super) fn sync(
    host: &mut dyn HostApi,
    owner: Handle,
    size: usize,
    mt: usize,
    write: impl FnOnce(&mut dyn HostApi) -> Result<(), String>,
) -> Result<(), String> {
    let old = active(host)
        .filter(|l| l.block_record == owner)
        .ok_or("Сменился текущий лист. Повторите выбор.")?;
    let new = matched(old, size, mt)?;
    let resize = preset(old) != Some((size, mt));
    let (w, h) = dimensions(size, mt)?;
    let restore = settings(old);
    host.table_operation(settings(&new))?;
    if new.paper_size == "User-1" {
        host.push_output(&format!("Пользовательская бумага {w} × {h} мм. Для печати в AutoCAD нужен этот размер в DWG To PDF.pc3. В Open CAD Studio можно вывести лист в PDF напрямую."));
    }
    let result = (|| {
        // layout_activate в API меняет только вид. В ранее не открывавшемся
        // листе может не быть системного VIEWPORT №1. Без него AutoCAD
        // может создать вид при первом открытии. Задаём его явно.
        if !current(host).any(|e| matches!(e,E::Viewport(v) if v.id==1)) {
            host.table_operation(TableOperation::LayoutSetCurrent {
                name: new.name.clone(),
            })?;
            if !current(host).any(|e| matches!(e,E::Viewport(v) if v.id==1)) {
                return Err("Не удалось инициализировать вид листа.".into());
            }
        }
        // Обновляем только системный вид бумаги. Камера, масштаб и границы
        // видовых экранов модели принадлежат пользователю.
        let prior = current(host).find_map(|e| match e {
            E::Viewport(v) if v.id == 1 && (resize || v.center == Vector3::ZERO) => Some(v.clone()),
            _ => None,
        });
        if let Some(old) = prior {
            let mut vp = old.clone();
            vp.center = Vector3::new(w / 2., h / 2., 0.);
            vp.width = w;
            vp.height = h;
            vp.view_center = vp.center;
            vp.view_target = Vector3::ZERO;
            vp.view_height = 1.10 * h.max(w / 1.6);
            if !host.update_entity(E::Viewport(vp)) {
                return Err("Не удалось обновить вид бумаги.".into());
            }
            let result = write(host);
            if result.is_err() {
                host.update_entity(E::Viewport(old));
            } else {
                // При сохранении активной вкладки редактор заменяет параметры
                // вида №1 данными камеры. Меняем её только при подгонке бумаги.
                let _ = host.run_command(ocs_plugin_api::host::CommandRequest::RunQuiet {
                    line: format!("ZOOM W -10,-10 {},{}", w + 10., h + 10.),
                });
            }
            result
        } else {
            write(host)
        }
    })();
    if result.is_ok() {
        // При смене вкладки редактор переносит PLIMMIN/MAX из заголовка
        // обратно в Layout. Обновляем обе пары в той же группе отмены.
        let head = &host.document().header;
        if head.paper_space_limits_min != Vector2::new(0., 0.)
            || head.paper_space_limits_max != Vector2::new(w, h)
        {
            let result = host.run_command(ocs_plugin_api::host::CommandRequest::RunQuiet {
                line: format!("LIMITS 0,0 {w},{h}"),
            });
            if !matches!(result, Ok(r) if r.error.is_none() && r.blocked_by.is_none()) {
                host.push_output(
                    "Проверьте пределы активного листа командой LIMITS перед сохранением.",
                );
            }
        }
    }
    if let Err(e) = &result {
        if host.table_operation(restore).is_err() {
            return Err(format!("{e} Восстановите параметры листа командой отмены."));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_restore_conflicting_saved_layouts() {
        assert_eq!(restored_tab("А3", "А3", false, "А2"), Some("А2"));
        assert_eq!(restored_tab("А3", "А3", true, "А2"), Some("Model"));
        assert_eq!(restored_tab("Model", "Model", false, "А2"), Some("А2"));
        assert_eq!(restored_tab("Model", "А3", false, "А2"), Some("А2"));
        assert_eq!(restored_tab("Другой", "А3", false, "А2"), None);
        assert_eq!(restored_tab("А2", "А3", false, "А2"), None);
        assert_eq!(restored_tab("Model", "А2", false, "А2"), None);
        assert_eq!(restored_tab("А3", "", false, "А2"), None);
    }

    #[test]
    fn preserve_named_plot_setup() {
        let mut l = Layout::new("План");
        l.plot_style_sheet = "ocad.ctb".into();
        l.plot_flags.plot_plot_styles = true;
        l.plot_page_name = "Параметры".into();
        assert_eq!(matched(&l, 0, 1).unwrap().plot_style_sheet, "ocad.ctb");
        l.plot_page_name.clear();
        let p = matched(&l, 0, 1).unwrap();
        assert!(p.plot_style_sheet.is_empty() && !p.plot_flags.plot_plot_styles);
    }
    #[test]
    fn iso_page_roundtrip() {
        let mut l = Layout::new("План");
        l.plot_margin_bottom = 20.;
        l.plot_flags.plot_centered = true;
        l.plot_style_sheet = "mono.ctb".into();
        for i in 0..SIZES.len() {
            for mt in 1..=9 {
                let Ok((w, h)) = dimensions(i, mt) else {
                    continue;
                };
                let page = matched(&l, i, mt).unwrap();
                let TableOperation::LayoutSetPlotSettings {
                    texts, reals, ints, ..
                } = settings(&page)
                else {
                    unreachable!()
                };
                let mut after = l.clone();
                ocs_plugin_api::host::apply_layout_plot_settings(&mut after, &texts, &reals, &ints)
                    .unwrap();
                assert_eq!(after.max_limits, (w, h));
                assert_eq!(preset(&after), Some((i, mt)));
                assert_eq!(after.plot_margin_bottom, 0.);
                assert_eq!(after.plot_style_sheet, "mono.ctb");
                assert!(!after.plot_flags.plot_centered);
            }
        }
        assert_eq!(
            matched(&l, 4, 2).unwrap().paper_size,
            "ISO_full_bleed_2A0_(1189.00_x_1682.00_MM)"
        );
        let mut custom = matched(&l, 0, 3).unwrap();
        assert_eq!(custom.paper_size, "User-1");
        custom.paper_size = "User-5".into();
        assert_eq!(matched(&custom, 0, 3).unwrap().paper_size, "User-5");
        assert_eq!(
            matched(&l, 0, 1).unwrap().paper_size,
            "ISO_full_bleed_A3_(297.00_x_420.00_MM)"
        );
    }
}
