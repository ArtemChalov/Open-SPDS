//! Диалог редактирует исходные вставки и полилинию. При замене штампа меняется только его ссылка.
use super::*;
use crate::{
    axis::catalog,
    level::series::{
        net::field,
        source::{self, data_record, patch},
    },
};
use ocs_plugin_api::{
    drawing::{DrawingChange, RecordValue},
    host::{
        document::acadrust::{entities::Entity, types::Transform},
        Document, Handle,
    },
};
use std::sync::{LazyLock, Mutex};

const APPLY_EDIT: &str = "SPDS_FORMAT_EDIT_APPLY";
const BAD: &str = "Проверьте параметры листа и связанные с ним надписи.";
pub(super) const LINKS: [(&str, &str); 4] =
    [("hb", "sb"), ("ht", "st"), ("hl", "sl"), ("hr", "sr")];
struct Revision {
    raw: String,
    sheet: Sheet,
    origin: Pt,
}
pub(super) fn stamp_id(e: &E) -> Result<u8, String> {
    let E::Insert(b) = e else {
        return Err(BAD.into());
    };
    b.block_name
        .strip_prefix("ACAD_SPDS_TB_")
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|n| *n < 20)
        .ok_or_else(|| BAD.to_owned())
}
impl Revision {
    fn append(
        &mut self,
        host: &mut dyn HostApi,
        old: &[E],
        before: &str,
        changes: &mut Vec<DrawingChange>,
        added: &mut Vec<Handle>,
    ) -> Result<(), String> {
        let mut fields = Vec::new();
        for e in old.iter().skip(1) {
            let id = stamp_id(e)?;
            if self.sheet.stamps.iter().any(|s| s.0 == id) {
                continue;
            }
            let (handle, kind) = LINKS[net::slot(id)];
            if !self
                .sheet
                .stamps
                .iter()
                .any(|s| net::slot(s.0) == net::slot(id))
            {
                fields.extend([(handle, "-1".into()), (kind, "-1".into())]);
            }
            changes.push(DrawingChange::Erase(format!(
                "{:X}",
                e.common().handle.value()
            )));
        }
        self.sheet
            .stamps
            .retain(|s| !old.iter().skip(1).any(|e| stamp_id(e) == Ok(s.0)));
        let notes = self
            .sheet
            .stamps
            .iter()
            .map(|s| net::note(s.0))
            .collect::<Result<Vec<_>, _>>()?;
        if !notes.is_empty() {
            let owner = old[0].common().owner_handle;
            if !paper::current(host).any(|e| e.common().handle == old[0].common().handle) {
                return Err("Для замены штампа перейдите на лист рамки.".into());
            }
            *added = blocks::replace(host, &self.sheet, self.origin, old)?;
            for ((s, h), note) in self.sheet.stamps.iter().zip(added.iter()).zip(notes) {
                if host
                    .document()
                    .get_entity(*h)
                    .is_none_or(|e| e.common().owner_handle != owner)
                {
                    return Err(BAD.into());
                }
                let (handle, kind) = LINKS[net::slot(s.0)];
                fields.extend([(handle, h.value().to_string()), (kind, s.0.to_string())]);
                changes.extend(net::pair(*h, 20, note));
            }
        }
        let raw = patch(&self.raw, &fields)?;
        if raw != before {
            let mut r = data_record(net::KEYS[0], 1, RecordValue::Text(raw));
            r.owner = Some(format!("{:X}", old[0].common().handle.value()));
            changes.push(DrawingChange::Record(r));
        }
        Ok(())
    }
}
pub(super) fn turn(x: f64, y: f64, angle: f64) -> (f64, f64) {
    let (sin, cos) = angle.sin_cos();
    (x * cos - y * sin, x * sin + y * cos)
}
struct Editor {
    tab: u64,
    form: DialogDef,
    original: Vec<E>,
    raw: String,
    repairs: Vec<links::Fix>,
    styles: Vec<String>,
    values: Values,
}
static JOBS: LazyLock<Mutex<HashMap<u64, Editor>>> = LazyLock::new(Default::default);
fn text(v: &Values, key: &str) -> Result<String, String> {
    match v.get(key) {
        Some(V::Text(s)) if s.chars().count() <= 2048 => Ok(s.clone()),
        _ => Err("Проверьте длину текста.".into()),
    }
}
fn attr(i: usize, k: usize) -> String {
    format!("stamp{i}_{k}")
}
fn value(label: &str, id: &str, n: f64, min: f64, max: f64) -> C {
    C::Number {
        id: id.into(),
        label: label.into(),
        default: n,
        min: Some(min),
        max: Some(max),
        step: None,
    }
}
pub(super) fn original_size(raw: &str) -> Result<(usize, usize), String> {
    let id = field(raw, "fv")?.parse().map_err(|_| BAD)?;
    let mt = field(raw, "mt")?.parse().map_err(|_| BAD)?;
    Ok((size_index(id, field(raw, "or")? == "1").ok_or(BAD)?, mt))
}
fn number(v: &Values, k: &str) -> Result<f64, String> {
    match v.get(k) {
        Some(V::Number(n)) if n.is_finite() => Ok(*n),
        _ => Err(BAD.into()),
    }
}
impl Editor {
    fn new(doc: &Document, e: &E, raw: &str, tab: u64) -> Result<Self, String> {
        let mut original = vec![e.clone()];
        let mut form = DialogDef::new("Open SPDS · Изменить оформление")
            .width(780.)
            .submit_label("Применить")
            .cancel_label("Отмена");
        let mut styles = vec![];
        let mut repairs = vec![];
        if let E::LwPolyline(poly) = e {
            let (idx, mt) = original_size(raw)?;
            let (w, h) = dimensions(idx, mt)?;
            let [a, b, _, d, _] = poly.vertices.as_slice() else {
                return Err(BAD.into());
            };
            let u = d.location - a.location;
            let v = b.location - a.location;
            let k = u.length() / w;
            let angle = u.y.atan2(u.x);
            if k <= 0.
                || (v.length() - h * k).abs() > 1e-5 * h * k
                || u.x * v.y - u.y * v.x <= 0.
                || net::graphics(doc, e, None).is_none()
            {
                return Err("Проверьте прямоугольность и ориентацию контура листа.".into());
            }
            for obj in doc.objects.values() {
                if let ocs_plugin_api::host::document::objects::ObjectType::Layout(l) = obj {
                    if l.block_record == poly.common.owner_handle
                        && !l.name.eq_ignore_ascii_case("Model")
                    {
                        form = form.with_control(paper::control(l));
                    }
                }
            }
            let cat = net::load(doc, 0)?;
            styles = cat
                .styles
                .iter()
                .map(|s| catalog::id(s).to_owned())
                .collect();
            let current = field(raw, "si")?;
            form = form
                .with_row(DialogRow::new(vec![
                    C::Choice {
                        id: "size".into(),
                        label: "Формат".into(),
                        options: SIZES
                            .iter()
                            .map(|(n, w, h)| format!("{n} · {w} × {h}"))
                            .collect(),
                        default_index: idx,
                    },
                    value("Кратность", "mt", mt as f64, 1., 9.),
                    value("Масштаб 1 :", "scale", k, 0.01, 100000.),
                    C::Choice {
                        id: "style".into(),
                        label: "Стиль".into(),
                        options: cat.names(),
                        default_index: styles.iter().position(|id| id == current).ok_or(BAD)?,
                    },
                ]))
                .with_row(DialogRow::new(vec![
                    value("Левый угол X", "x", a.location.x, -1e12, 1e12),
                    value("Y", "y", a.location.y, -1e12, 1e12),
                    value("Поворот, °", "angle", angle.to_degrees(), -360., 360.),
                ]));
            form = form.with_control(C::Text {
                id: "copier".into(),
                label: "Копировал".into(),
                default: field(raw, "cb")?.into(),
            });
            let mut controls = stamp_controls();
            for c in &mut controls {
                match c {
                    C::Choice {
                        id,
                        options,
                        default_index,
                        ..
                    } => {
                        let (key, base) = match id.as_str() {
                            "main" => ("sb", 0),
                            "side" => ("sl", 10),
                            _ => ("st", 8),
                        };
                        if key != "st" {
                            options.remove(0);
                        }
                        let n = field(raw, key)?.parse::<i32>().map_err(|_| BAD)?;
                        *default_index = if n == -1 {
                            0
                        } else if (base..=19).contains(&n) {
                            (n - base + 1) as usize
                        } else {
                            return Err(BAD.into());
                        };
                        if *default_index >= options.len() {
                            return Err(BAD.into());
                        }
                    }
                    C::Checkbox { default, .. } => *default = field(raw, "sr")? == "19",
                    _ => (),
                }
            }
            form = form.with_row(DialogRow::new(controls));
            repairs = links::plan(doc, Some(poly.common.handle))?;
            let raw = repairs
                .iter()
                .find(|r| r.frame == poly.common.handle)
                .map_or(raw, |r| r.after.as_str());
            for (key, stamp) in LINKS {
                let link = field(raw, key)?;
                if link == "-1" {
                    if field(raw, stamp)? != "-1" {
                        return Err(BAD.into());
                    }
                    continue;
                }
                let h = Handle::new(link.parse().map_err(|_| BAD)?);
                let child = doc.get_entity(h).ok_or(BAD)?;
                let Some((20, note)) = net::read(doc, child) else {
                    return Err(BAD.into());
                };
                let id = stamp_id(child)?;
                if LINKS[net::slot(id)].0 != key
                    || id.to_string() != field(raw, stamp)?
                    || child.common().owner_handle != poly.common.owner_handle
                    || field(note, "iid")? != field(raw, stamp)?
                    || original.iter().any(|a| a.common().handle == h)
                {
                    return Err(BAD.into());
                }
                original.push(child.clone());
            }
        }
        for (i, e) in original.iter().enumerate() {
            match e {
                E::Insert(b) => {
                    let controls = b
                        .attributes
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| a.tag != "ИДЕНТИФИКАТОР_НАДПИСИ")
                        .map(|(j, a)| C::Text {
                            id: attr(i, j),
                            label: a.tag.replace('_', " "),
                            default: a.value.clone(),
                        })
                        .collect::<Vec<_>>();
                    for (n, items) in controls.chunks(9).enumerate() {
                        form = form.with_control(C::Fields {
                            id: format!("group{i}_{n}"),
                            title: Some(format!(
                                "{} · поля {}–{}",
                                b.block_name,
                                n * 9 + 1,
                                n * 9 + items.len()
                            )),
                            collapsed: n > 0 || i > 1,
                            controls: items.to_vec(),
                        })
                    }
                }
                E::Table(t) => {
                    if t.row_count() * t.column_count() > 1000 {
                        return Err(
                            "Для крупной таблицы используйте редактор ячеек Open CAD Studio."
                                .into(),
                        );
                    }
                    form = form.with_control(C::Table {
                        id: "matrix".into(),
                        label: Some("Содержимое таблицы".into()),
                        headers: (1..=t.column_count()).map(|i| i.to_string()).collect(),
                        rows: t
                            .rows
                            .iter()
                            .map(|r| r.cells.iter().map(|c| c.text_value().to_owned()).collect())
                            .collect(),
                        allow_add: false,
                        allow_delete: false,
                    });
                }
                _ => (),
            }
        }
        Ok(Self {
            tab,
            form: crate::form::checked(
                form,
                "При замене надписи сохраняются одноимённые поля. Остальные поля заменяемого штампа удаляются вместе с ним.",
            ),
            original,
            raw: raw.to_owned(),
            repairs,
            styles,
            values: Values::new(),
        })
    }
    fn changes(&self, mut v: Values) -> Result<(Vec<E>, Option<Revision>), String> {
        for group in v
            .values()
            .filter_map(|x| {
                if let V::Fields(g) = x {
                    Some(g.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
        {
            v.extend(group)
        }
        let mut next = self.original.clone();
        let mut revision = None;
        if let E::LwPolyline(poly) = &mut next[0] {
            let (before, old_mt) = original_size(&self.raw)?;
            let old_w = dimensions(before, old_mt)?.0;
            let old = poly.vertices[0].location;
            let u = poly.vertices[3].location - old;
            let old_k = u.length() / old_w;
            let old_angle = u.y.atan2(u.x);
            let rotation = if paper::enabled(&v) {
                0.
            } else {
                number(&v, "angle")?.to_radians()
            };
            let size = index(&v, "size");
            let mt = number(&v, "mt")?;
            if mt.fract() != 0. {
                return Err("Кратность должна быть целой.".into());
            }
            let mt = mt as usize;
            let (w, h) = dimensions(size, mt)?;
            let (x, y, k) = if paper::enabled(&v) {
                (0., 0., 1.)
            } else {
                (number(&v, "x")?, number(&v, "y")?, number(&v, "scale")?)
            };
            if !(0.01..=100000.).contains(&k) {
                return Err(BAD.into());
            }
            let si = self.styles.get(index(&v, "style")).ok_or(BAD)?;
            let mut fields = vec![
                ("si", si.clone()),
                ("cb", super::styles::copied(&v, "copier")?),
            ];
            if (size, mt) != (before, old_mt) {
                let name = SIZES[size].0;
                // В СПДС.NET nm и ct описывают исходный шаблон, даже
                // после выбора другого формата в палитре свойств.
                fields.extend([
                    ("fv", name.chars().skip(1).collect()),
                    ("or", u8::from(w > h).to_string()),
                    ("mt", mt.to_string()),
                ])
            }
            let resolved = self
                .repairs
                .iter()
                .find(|r| r.frame == poly.common.handle)
                .map_or(self.raw.as_str(), |r| r.after.as_str());
            let raw = patch(resolved, &fields)?;
            let select = |index| V::Choice {
                index,
                text: String::new(),
            };
            let settings = Values::from([
                ("size".into(), select(size)),
                ("multiple".into(), select(mt - 1)),
                ("type".into(), select(4)),
                ("scale".into(), V::Number(k)),
                (
                    "main".into(),
                    select(index(&v, "main").checked_add(1).ok_or(BAD)?),
                ),
                (
                    "side".into(),
                    select(index(&v, "side").checked_add(1).ok_or(BAD)?),
                ),
                ("top".into(), select(index(&v, "top"))),
                (
                    "right".into(),
                    V::Bool(matches!(v.get("right"), Some(V::Bool(true)))),
                ),
            ]);
            let mut sheet = Sheet::parse(settings)?;
            for (_, pos, angle) in &mut sheet.stamps {
                (pos[0], pos[1]) = turn(pos[0], pos[1], rotation);
                *angle += rotation;
            }
            let elevation = poly.elevation;
            if (size, mt) != (before, old_mt)
                || (x, y) != (old.x, old.y)
                || (k - old_k).abs() > 1e-10
                || (rotation - old_angle).abs() > 1e-12
            {
                for (vertex, (dx, dy)) in
                    poly.vertices
                        .iter_mut()
                        .zip([(0., 0.), (0., h), (w, h), (w, 0.), (0., 0.)])
                {
                    let (dx, dy) = turn(dx, dy, rotation);
                    vertex.location = Vector2::new(x + dx * k, y + dy * k)
                }
                for e in next.iter_mut().skip(1) {
                    let id = stamp_id(e)?;
                    let Some((_, pt, angle)) = sheet.stamps.iter().find(|s| s.0 == id) else {
                        continue;
                    };
                    let E::Insert(b) = e else {
                        return Err(BAD.into());
                    };
                    let target = Vector3::new(x + pt[0] * k, y + pt[1] * k, b.insert_point.z);
                    let t = Transform::from_translation(-b.insert_point)
                        .then(&Transform::from_scale(k / old_k))
                        .then(&Transform::from_rotation(
                            Vector3::new(0., 0., 1.),
                            angle - b.rotation,
                        ))
                        .then(&Transform::from_translation(target));
                    b.apply_transform(&t);
                }
            }
            revision = Some(Revision {
                raw,
                sheet,
                origin: [x, y, elevation],
            });
        }
        for (i, e) in next.iter_mut().enumerate() {
            let standard_stamp = stamp_id(e).is_ok();
            match e {
                E::Insert(b) => {
                    for (j, a) in b.attributes.iter_mut().enumerate() {
                        if a.tag == "ИДЕНТИФИКАТОР_НАДПИСИ" {
                            continue;
                        }
                        let s = text(&v, &attr(i, j))?;
                        if s != a.value {
                            a.set_value(s);
                            if standard_stamp {
                                blocks::set_empty_start(a);
                            }
                        }
                    }
                }
                E::Table(t) => {
                    let Some(V::Table(rows)) = v.get("matrix") else {
                        return Err(BAD.into());
                    };
                    if rows.len() != t.row_count()
                        || rows.iter().any(|r| r.len() != t.column_count())
                    {
                        return Err(BAD.into());
                    }
                    for (r, row) in rows.iter().enumerate() {
                        for (c, s) in row.iter().enumerate() {
                            if t.cell_text(r, c).unwrap_or("") != s {
                                if t.merged_ranges
                                    .iter()
                                    .any(|m| m.contains(r, c) && (r, c) != (m.top_row, m.left_col))
                                {
                                    return Err(
                                        "Заполняйте верхнюю левую ячейку объединения.".into()
                                    );
                                }
                                let cell = t.cell(r, c).ok_or(BAD)?;
                                if cell.contents.len() > 1
                                    || cell.contents.iter().any(|c| {
                                        c.block_handle.is_some() || c.field_handle.is_some()
                                    })
                                {
                                    return Err("Для ячейки с блоком, полем или несколькими значениями используйте редактор таблицы.".into());
                                }
                                if !t.set_cell_text(r, c, s) {
                                    return Err(BAD.into());
                                }
                                t.block_record_handle = None;
                            }
                        }
                    }
                }
                _ => (),
            }
        }
        Ok((next, revision))
    }
    fn save(self, host: &mut dyn HostApi) -> Result<(), String> {
        let (next, records) = self.changes(self.values.clone())?;
        if paper::enabled(&self.values) {
            return paper::sync(
                host,
                self.original[0].common().owner_handle,
                index(&self.values, "size"),
                number(&self.values, "mt")? as usize,
                |host| self.commit(host, next, records),
            );
        }
        self.commit(host, next, records)
    }
    fn commit(
        self,
        host: &mut dyn HostApi,
        next: Vec<E>,
        mut revision: Option<Revision>,
    ) -> Result<(), String> {
        let doc = host.document();
        for e in &self.original {
            if doc.get_entity(e.common().handle) != Some(e)
                || doc
                    .layers
                    .get(&e.common().layer)
                    .is_none_or(|l| l.is_locked())
            {
                return Err("Объект изменился или слой заблокирован. Повторите выбор.".into());
            }
        }
        // API 106 валидирует INSERT и его ATTRIB разными операциями.
        let mut writes = vec![];
        let mut records = vec![];
        let mut added = vec![];
        if let Some(rev) = &mut revision {
            let frame = self.original[0].common().handle;
            if net::read(doc, &self.original[0]) != Some((19, self.raw.as_str()))
                || links::plan(doc, Some(frame))? != self.repairs
            {
                return Err("Ссылки на штампы изменились. Повторите выбор.".into());
            }
            for fix in &self.repairs {
                if fix.frame == frame {
                    continue;
                }
                let e = doc.get_entity(fix.frame).ok_or(BAD)?;
                if doc
                    .layers
                    .get(&e.common().layer)
                    .is_none_or(|l| l.is_locked())
                {
                    return Err("Слой копии рамки заблокирован.".into());
                }
                let mut r = data_record(net::KEYS[0], 1, RecordValue::Text(fix.after.clone()));
                r.owner = Some(format!("{:X}", fix.frame.value()));
                records.push(DrawingChange::Record(r));
            }
            if let Err(e) = rev.append(host, &next, &self.raw, &mut records, &mut added) {
                blocks::remove(host, &added);
                return Err(e);
            }
        }
        for (old, mut new) in self.original.iter().zip(next) {
            if let (E::Insert(before), E::Insert(after)) = (old, &mut new) {
                if records.iter().any(|change|matches!(change,DrawingChange::Erase(h) if *h==format!("{:X}",old.common().handle.value()))){continue;}
                for (a, b) in before.attributes.iter().zip(&after.attributes) {
                    if a != b {
                        writes.push((E::AttributeEntity(a.clone()), E::AttributeEntity(b.clone())))
                    }
                }
                after.attributes.clone_from(&before.attributes);
                if old != &new {
                    // Сначала геометрия, затем атрибуты. При откате порядок обратный.
                    writes.insert(0, (old.clone(), new));
                }
            } else if *old != new {
                writes.push((old.clone(), new))
            }
        }
        if writes.is_empty() && records.is_empty() {
            return Ok(());
        }
        let mut done = vec![];
        let result = (|| {
            for (old, new) in writes {
                if !host.update_entity(new) {
                    return Err("Редактор не принял изменение объекта.".into());
                }
                done.push(old);
            }
            source::write(host, "Форматы", records, &[])
        })();
        if result.is_err() {
            blocks::remove(host, &added);
            for e in done.into_iter().rev() {
                host.update_entity(e);
            }
        }
        if result.is_ok() {
            if !self.repairs.is_empty() {
                host.push_output(&format!(
                    "Исправлены ссылки на штампы после копирования. Рамок — {}.",
                    self.repairs.len()
                ));
            }
            host.set_dirty();
            crate::level::series::display::regenerate(host)?;
        }
        result
    }
}
impl InteractiveCommand for Editor {
    fn prompt(&self) -> String {
        "Изменить оформление".into()
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        Some(self.form.clone())
    }
    fn on_dialog_action(
        &mut self,
        e: ocs_plugin_api::dialog::DialogEvent,
    ) -> ocs_plugin_api::dialog::DialogActionResponse {
        crate::form::validate(e, |v| self.changes(v))
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> CommandStep {
        let DialogResponse::Submitted(values) = r else {
            return CommandStep::Cancel;
        };
        JOBS.lock().unwrap().insert(
            self.tab,
            Self {
                tab: self.tab,
                form: self.form.clone(),
                original: std::mem::take(&mut self.original),
                raw: std::mem::take(&mut self.raw),
                repairs: std::mem::take(&mut self.repairs),
                styles: std::mem::take(&mut self.styles),
                values,
            },
        );
        CommandStep::Dispatch(APPLY_EDIT.into())
    }
    fn on_point(&mut self, _: Pt) -> CommandStep {
        CommandStep::Cancel
    }
}
pub(crate) fn edit(host: &mut dyn HostApi, h: Handle, explicit: bool) -> bool {
    let doc = host.document();
    let Some(e) = doc.get_entity(h) else {
        return false;
    };
    let raw = match net::read(doc, e) {
        Some((_, raw)) => raw,
        None if explicit && matches!(e, E::Table(_)) => "",
        None if matches!(e,E::Insert(b) if b.block_name.starts_with("SPDS_STAMP")) => "",
        _ => return false,
    };
    match Editor::new(doc, e, raw, host.tab_id()) {
        Ok(editor) => host.start_interactive(Box::new(editor)),
        Err(e) => host.push_error(&e),
    }
    true
}
pub(crate) fn dispatch(host: &mut dyn HostApi, cmd: &str) -> bool {
    if cmd.eq_ignore_ascii_case("SPDS_FORMAT_SAVE") {
        super::export::start(host);
        true
    } else if cmd.eq_ignore_ascii_case("SPDS_FORMAT_EXPORT") {
        match super::export::copy(host) {
            Ok(msg) => host.push_output(&msg),
            Err(msg) => host.push_error(&msg),
        }
        true
    } else if cmd.eq_ignore_ascii_case(APPLY_EDIT) {
        let job = JOBS.lock().unwrap().remove(&host.tab_id());
        if let Some(editor) = job {
            host.begin_undo_group("Форматы");
            let result = editor.save(host);
            host.end_undo_group();
            if let Err(e) = result {
                host.push_error(&e)
            }
        }
        true
    } else if cmd.eq_ignore_ascii_case("SPDS_FORMAT_EDIT") {
        let sel = host.selection();
        if sel.len() != 1 || !edit(host, sel[0], true) {
            host.push_error("Выберите рамку, штамп или таблицу.")
        }
        true
    } else {
        false
    }
}
