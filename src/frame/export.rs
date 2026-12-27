//! Передача DWG из текущего снимка редактора или из последней версии на диске.
//! Обе команды создают новый файл только после проверочного чтения.
use super::{net, paper, Vector2, Vector3, E};
use super::{
    CommandStep, DialogDef, DialogResponse, Drawing, InteractiveCommand, Pt, Values, C, V,
};
use ocs_plugin_api::host::HostSettingValue;
use ocs_plugin_api::host::{
    document::acadrust::{objects::ObjectType, CadDocument as Document, DwgReader, DwgWriter},
    HostApi,
};
use std::path::PathBuf;
use std::{
    fs::File,
    io::{Cursor, Write},
    path::Path,
};

// При записи активного листа AutoCAD берёт PLIMMIN и PLIMMAX из
// заголовка DWG. В API 106 изменение бумаги обновляет только Layout.
// Ограничиваем обработку листами с совпадающими рамкой и бумагой.
fn sheet_limits(doc: &mut Document) {
    let aligned: Vec<_> = paper::layouts(doc)
        .filter_map(|e| {
            let E::LwPolyline(poly) = e else { return None };
            if net::read(doc, e)?.0 != 19 {
                return None;
            }
            let [a, b, c, d, end] = poly.vertices.as_slice() else {
                return None;
            };
            let (w, h) = (d.location.x, b.location.y);
            let same = [a, b, c, d, end]
                .into_iter()
                .zip([(0., 0.), (0., h), (w, h), (w, 0.), (0., 0.)])
                .all(|(v, (x, y))| (v.location - Vector2::new(x, y)).length() < 1e-6);
            same.then_some((poly.common.owner_handle, w, h))
        })
        .collect();
    let active = doc.block_records.get("*Paper_Space").map(|b| b.handle);
    for o in doc.objects.values_mut() {
        let ObjectType::Layout(l) = o else { continue };
        if l.plot_flags.model_type
            || l.plot_type != 5
            || l.plot_paper_units != 1
            || l.plot_scale_numerator != l.plot_scale_denominator
            || [
                l.plot_margin_left,
                l.plot_margin_bottom,
                l.plot_margin_right,
                l.plot_margin_top,
                l.plot_origin_x,
                l.plot_origin_y,
            ]
            .iter()
            .any(|a| a.abs() > 1e-6)
        {
            continue;
        }
        let (w, h) = if l.plot_rotation % 2 == 1 {
            (l.paper_height, l.paper_width)
        } else {
            (l.paper_width, l.paper_height)
        };
        if !aligned.iter().any(|&(owner, x, y)| {
            owner == l.block_record && (x - w).abs() < 1e-6 && (y - h).abs() < 1e-6
        }) {
            continue;
        }
        l.min_limits = (0., 0.);
        l.max_limits = (w, h);
        if Some(l.block_record) == active {
            doc.header.paper_space_limits_min = Vector2::new(0., 0.);
            doc.header.paper_space_limits_max = Vector2::new(w, h);
        }
        // Встроенная таблица редактора отсутствует в комплекте AutoCAD.
        // Остальные таблицы и именованные параметры печати сохраняем.
        paper::portable_style(l);
    }
}

fn normalize(doc: &mut Document) -> Result<usize, String> {
    let inserts = paper::layouts(doc)
        .filter_map(|e| {
            let E::Insert(b) = e else { return None };
            let id = b
                .block_name
                .strip_prefix("ACAD_SPDS_TB_")?
                .parse::<u8>()
                .ok()?;
            (id < 20 && matches!(net::read(doc, e), Some((20, _)))).then_some(b.common.handle)
        })
        .collect::<Vec<_>>();
    if inserts.is_empty()
        && !paper::layouts(doc).any(|e| matches!(net::read(doc, e), Some((19, _))))
    {
        return Err("В чертеже нет рамок или стандартных штампов СПДС.".into());
    }
    sheet_limits(doc);
    let mut count = 0;
    for h in inserts {
        let Some(E::Insert(b)) = doc.get_entity_mut(h) else {
            return Err("Не найдена вставка штампа.".into());
        };
        for a in &mut b.attributes {
            if a.value.is_empty()
                && !a.is_multiline
                && a.embedded_mtext.is_none()
                && a.horizontal_alignment as i32 == 1
                && a.vertical_alignment as i32 == 2
                && a.height > 0.
                && (a.insertion_point - a.alignment_point).length() < 1e-8
            {
                let (sin, cos) = a.rotation.sin_cos();
                a.insertion_point =
                    a.alignment_point + Vector3::new(sin, -cos, 0.) * (0.5 * a.height);
                count += 1;
            }
        }
    }
    Ok(count)
}

fn verify(doc: &Document, other: &Document) -> Result<(), String> {
    let bad = "Повторное чтение DWG не подтвердило сохранность объектов.";
    if doc.header.paper_space_limits_min != other.header.paper_space_limits_min
        || doc.header.paper_space_limits_max != other.header.paper_space_limits_max
    {
        return Err("Не подтверждены пределы активного листа.".into());
    }
    if doc.header.show_model_space != other.header.show_model_space
        || doc.drawing_variable("CTAB") != other.drawing_variable("CTAB")
        || doc.block_records.get("*Paper_Space").map(|b| b.handle)
            != other.block_records.get("*Paper_Space").map(|b| b.handle)
    {
        return Err("Не подтверждена активная вкладка чертежа.".into());
    }
    for (handle, o) in &doc.objects {
        if let ObjectType::Layout(a) = o {
            let Some(ObjectType::Layout(b)) = other.objects.get(handle) else {
                return Err(bad.into());
            };
            if a.block_record != b.block_record
                || a.plot_printer_name != b.plot_printer_name
                || a.plot_paper_units != b.plot_paper_units
                || a.plot_scale_numerator != b.plot_scale_numerator
                || a.plot_scale_denominator != b.plot_scale_denominator
                || a.plot_type != b.plot_type
                || a.paper_size != b.paper_size
                || a.name != b.name
                || a.plot_style_sheet != b.plot_style_sheet
                || a.plot_rotation != b.plot_rotation
                || a.paper_width != b.paper_width
                || a.paper_height != b.paper_height
                || a.max_limits != b.max_limits
                || a.min_limits != b.min_limits
            {
                return Err(format!("Не подтверждены параметры листа «{}».", a.name));
            }
        }
    }
    for e in paper::layouts(doc) {
        let copy = other.get_entity(e.common().handle).ok_or(bad)?;
        if std::mem::discriminant(e) != std::mem::discriminant(copy)
            || e.common().owner_handle != copy.common().owner_handle
            || net::read(doc, e) != net::read(other, copy)
        {
            return Err(bad.into());
        }
        match (e, copy) {
            (E::LwPolyline(a), E::LwPolyline(b)) if net::read(doc, e).is_some() => {
                if a.vertices.len() != b.vertices.len()
                    || a.vertices
                        .iter()
                        .zip(&b.vertices)
                        .any(|(x, y)| (x.location - y.location).length() > 1e-7)
                {
                    return Err("Не подтверждена геометрия рамки.".into());
                }
            }
            (E::Table(a), E::Table(b)) => {
                if a.row_count() != b.row_count()
                    || a.column_count() != b.column_count()
                    || (0..a.row_count()).any(|i| {
                        (0..a.column_count()).any(|j| {
                            a.cell_text(i, j).unwrap_or_default()
                                != b.cell_text(i, j).unwrap_or_default()
                        })
                    })
                {
                    return Err("Не подтверждено содержимое таблицы.".into());
                }
            }
            _ => (),
        }
        if let (E::Insert(a), E::Insert(b)) = (e, copy) {
            if a.block_name != b.block_name
                || (a.insert_point - b.insert_point).length() > 1e-7
                || (a.x_scale() - b.x_scale()).abs() > 1e-8
                || (a.y_scale() - b.y_scale()).abs() > 1e-8
                || (a.rotation - b.rotation).cos() < 1. - 1e-12
                || a.attributes.len() != b.attributes.len()
                || a.attributes.iter().zip(&b.attributes).any(|(x, y)| {
                    x.tag != y.tag
                        || x.value != y.value
                        || (x.insertion_point - y.insertion_point).length() > 1e-7
                        || x.horizontal_alignment != y.horizontal_alignment
                        || x.vertical_alignment != y.vertical_alignment
                        // DWG не использует вторую точку у текста слева на базовой линии.
                        || ((x.horizontal_alignment as i32 != 0 || x.vertical_alignment as i32 != 0)
                         && (x.alignment_point - y.alignment_point).length() > 1e-7)
                })
            {
                return Err(format!("Не подтверждены реквизиты блока {}.", a.block_name));
            }
        }
    }
    Ok(())
}

fn export(source: &Path) -> Result<String, String> {
    let Some(stem) = source.file_stem().filter(|_| {
        source
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("dwg"))
    }) else {
        return Err("Сначала сохраните чертёж в формате DWG.".into());
    };
    let mut name = stem.to_owned();
    name.push("-SPDS.dwg");
    let path = source.with_file_name(name);
    let doc = DwgReader::from_file(source)
        .and_then(|mut r| r.read())
        .map_err(|e| e.to_string())?;
    save_copy(doc, &path, "Копия последней сохранённой версии DWG")
}
fn save_copy(mut doc: Document, path: &Path, description: &str) -> Result<String, String> {
    // В API 106 непустая копия CTAB в словаре имеет приоритет над
    // *Paper_Space и TILEMODE. AutoCAD меняет сам лист, но оставляет
    // такое имя прежним. Сохраняем объект словаря и его ссылки, а
    // последнюю вкладку оба редактора прочитают из стандартных полей DWG.
    if doc.drawing_variable("CTAB").is_some() && !doc.set_drawing_variable("CTAB", "") {
        return Err("Не удалось обновить запись активного листа.".into());
    }
    let repaired = super::links::repair(&mut doc)?;
    let count = normalize(&mut doc)?;
    if let Some(issue) = DwgWriter::write_diagnostics(&doc).first() {
        return Err(issue.message.clone());
    }
    let bytes = DwgWriter::write_to_vec(&doc).map_err(|e| e.to_string())?;
    let other = DwgReader::from_stream(Cursor::new(&bytes))
        .read()
        .map_err(|e| e.to_string())?;
    verify(&doc, &other)?;
    let mut file = File::create_new(path)
        .map_err(|e| format!("Не удалось создать новую копию {}. {e}", path.display()))?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("Не удалось дописать {}. {e}", path.display()))?;
    Ok(format!(
        "{description} — {}. Уточнено пустых полей — {count}. Исправлено рамок после COPY — {repaired}.",
        path.display()
    ))
}
pub(super) fn copy(host: &dyn HostApi) -> Result<String, String> {
    let p = host
        .document_path(host.tab_id())
        .ok_or("Сначала сохраните чертёж в формате DWG.")?;
    export(&p)
}

// В AutoCAD активным считается лист с блоком *Paper_Space.
// Имена блоков меняем только в снимке.
fn activate(doc: &mut Document, tab: &str) -> Result<(), String> {
    let bad =
        "Не удалось подтвердить активную вкладку. Сохраните DWG и выполните SPDS_FORMAT_EXPORT.";
    let paper = "*Paper_Space";
    let model = tab.eq_ignore_ascii_case("Model");
    if !model {
        let id = doc
            .objects
            .values()
            .find_map(|o| match o {
                ObjectType::Layout(l) if l.name == tab => Some(l.block_record),
                _ => None,
            })
            .ok_or(bad)?;
        let name = doc
            .block_records
            .iter()
            .find(|r| r.handle == id)
            .ok_or(bad)?
            .name
            .clone();
        if !name.eq_ignore_ascii_case(paper) {
            let tmp = "*Paper_Space?SPDS";
            if doc.block_records.contains(tmp)
                || !name.to_ascii_lowercase().starts_with("*paper_space")
            {
                return Err(bad.into());
            }
            for (a, b) in [(paper, tmp), (name.as_str(), paper), (tmp, name.as_str())] {
                doc.block_records.rename(a, b).map_err(|_| bad)?;
            }
        }
        doc.header.paper_space_block_handle = id;
    }
    doc.header.show_model_space = model;
    Ok(())
}

fn suggested(p: &Path) -> Option<PathBuf> {
    let stem = p.file_stem()?;
    (1..=999)
        .map(|i| {
            let mut name = stem.to_owned();
            if i == 1 {
                name.push("-SPDS.dwg")
            } else {
                name.push(format!("-SPDS-{i}.dwg"))
            }
            p.with_file_name(name)
        })
        .find(|p| !p.exists())
}

fn destination(v: Values) -> Result<PathBuf, String> {
    let Some(V::FilePath(name)) = v.get("file") else {
        return Err("Укажите файл.".into());
    };
    let p = PathBuf::from(name.trim());
    if !p.is_absolute()
        || p.extension().is_none_or(|s| !s.eq_ignore_ascii_case("dwg"))
        || !p.parent().is_some_and(Path::is_dir)
    {
        return Err("Укажите полный путь к новому файлу .dwg в существующей папке.".into());
    }
    if p.exists() {
        return Err("Этот файл уже существует. Выберите новое имя.".into());
    }
    Ok(p)
}

struct Save {
    default: String,
    tab: String,
    drawing: Drawing,
}
impl InteractiveCommand for Save {
    fn prompt(&self) -> String {
        "Сохранить копию для СПДС.NET".into()
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        let form = DialogDef::new("Open SPDS · Копия для СПДС.NET")
            .width(680.)
            .submit_label("Создать копию")
            .cancel_label("Отмена")
            .with_control(C::FilePicker {
                id: "file".into(),
                label: "Полный путь к новому DWG".into(),
                default_path: self.default.clone(),
                save: true,
                filter_name: "Чертёж DWG".into(),
                extensions: vec!["dwg".into()],
            });
        Some(crate::form::checked(form,"В копию войдут текущие изменения на всех листах и в модели. Открытый чертёж и его имя сохранятся."))
    }
    fn on_dialog_action(
        &mut self,
        e: ocs_plugin_api::dialog::DialogEvent,
    ) -> ocs_plugin_api::dialog::DialogActionResponse {
        crate::form::validate(e, destination)
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> CommandStep {
        let DialogResponse::Submitted(v) = r else {
            return CommandStep::Cancel;
        };
        match destination(v).and_then(|path| {
            let mut doc = self.drawing.snapshot()?.into_inner();
            activate(&mut doc, &self.tab)?;
            save_copy(doc, &path, "Копия текущего чертежа для СПДС.NET")
        }) {
            Ok(m) => self.drawing.output(m),
            Err(e) => self.drawing.error(e),
        }
        CommandStep::Done
    }
    fn on_point(&mut self, _: Pt) -> CommandStep {
        CommandStep::Cancel
    }
}

pub(super) fn start(host: &mut dyn HostApi) {
    let Some(sender) = host.plugin_request_sender() else {
        return host.push_error("Канал чертежа недоступен.");
    };
    let Some(HostSettingValue::Text(tab)) = host.system_variable("CTAB") else {
        return host.push_error("Не удалось определить активную вкладку.");
    };
    let default = host
        .document_path(host.tab_id())
        .as_deref()
        .and_then(suggested)
        .and_then(|p| p.to_str().map(str::to_owned))
        .unwrap_or_default();
    host.start_interactive(Box::new(Save {
        default,
        tab,
        drawing: Drawing(sender),
    }));
}
