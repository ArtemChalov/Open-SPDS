//! Разложение графики только распознанных владельцев в их исходном пространстве.
//! Никаких SAVE, SAVEAS или действий с файловой системой.
use super::*;
use crate::tools::metrics::Font;
use ocs_plugin_api::{
    drawing::{read_drawing, DrawingChange, DrawingObject, DrawingQuery, Shape},
    host::document::acadrust::{
        entities::{
            BoundaryEdge, BoundaryPath, Hatch, HatchPattern, HatchPatternLine, PolylineEdge, Text,
            Wipeout,
        },
        types::{Color, Vector2, Vector3},
    },
};
use serde_json::{json, Value};

const LABEL: &str = "Экспорт СПДС в AutoCAD";
const BAD: &str = "Не удалось преобразовать графику СПДС. Исходные объекты оставлены в чертеже.";
pub(super) type Point = [f64; 3];

#[derive(Default, PartialEq)]
pub(super) struct Summary {
    owners: BTreeSet<Handle>,
    skipped: usize,
    masks: usize,
    spaces: usize,
}

pub(super) fn summary(doc: &Document) -> Summary {
    let mut out = Summary::default();
    let mut spaces = BTreeSet::new();
    for e in paper::layouts(doc) {
        let c = e.common();
        let Some(code) = catalog::class(doc, e) else {
            continue;
        };
        if doc.layers.get(&c.layer).is_some_and(|l| !l.is_locked()) {
            if let Some(g) = display::spds_graphics(&Default::default(), None, doc, e, None) {
                out.owners.insert(c.handle);
                spaces.insert(c.owner_handle);
                if code == 27
                    && crate::sign::read(doc, e)
                        .and_then(|s| s.break_export())
                        .is_some()
                {
                    continue;
                }
                out.masks += g["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|v| v["kind"] == "wipeout")
                    .count();
                continue;
            }
        }
        out.skipped += 1;
    }
    out.spaces = spaces.len();
    out
}

impl Summary {
    pub(super) fn form(&self) -> Form {
        let d = Form::new("Экспорт в AutoCAD")
            .width(540.)
            .with_control(info(
                "Преобразовать объекты СПДС в отдельные примитивы?\n\
                 Обработка охватывает модель и все листы независимо от выделения.",
            ))
            .with_control(info(format!(
                "Объектов {} · пространств {} · масок {}\n\
                 Заблокированных и неподдерживаемых объектов {}",
                self.owners.len(),
                self.spaces,
                self.masks,
                self.skipped
            )))
            .with_control(info(
                "После сохранения восстановить связи СПДС из примитивов нельзя.\n\
                 Чтобы сохранить редактируемый DWG, нажмите «Нет» и используйте Ctrl+S.",
            ))
            .with_control(toggle(
                "confirm",
                "Преобразовать объекты в текущем чертеже при текущем масштабе",
                false,
            ))
            .submit_label("Да")
            .cancel_label("Нет");
        crate::form::checked(
            d,
            if self.owners.is_empty() {
                "Нет объектов для преобразования."
            } else {
                "Рекомендуется работать с копией DWG."
            },
        )
    }
    pub(super) fn check(&self, v: &Values) -> Result<()> {
        if self.owners.is_empty() {
            return Err("Нет объектов для преобразования.".into());
        }
        yes(v, "confirm")
            .then_some(())
            .ok_or_else(|| "Подтвердите преобразование флажком.".into())
    }
    pub(super) fn apply(&self, host: &mut dyn HostApi) -> Result<()> {
        if self.owners.is_empty() || summary(host.document()) != *self {
            return Err(STALE.into());
        }
        let mut grant = None;
        let mut query = DrawingQuery {
            xdata_app: Some("SPDS.NET".into()),
            ..Default::default()
        };
        let mut shapes = HashMap::new();
        loop {
            let page = read_drawing(host, &mut grant, &query)?;
            for obj in page.objects {
                shapes.insert(obj.handle.clone().ok_or(BAD)?, obj);
            }
            if page.next.is_none() {
                break;
            }
            query.after = page.next;
        }
        let doc = host.document();
        let fonts = Font::for_doc(doc);
        let mut native = vec![];
        let mut changes = vec![];
        let mut remove = vec![];
        let mut model = false;
        for &id in &self.owners {
            let h = format!("{:X}", id.value());
            let e = doc.get_entity(id).ok_or(STALE)?;
            let g = display::spds_graphics(&Default::default(), None, doc, e, None).ok_or(BAD)?;
            let mut template = shapes.remove(&h).ok_or(STALE)?;
            model |= template
                .space
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case("Model"));
            template.handle = None;
            template.xdata.clear();
            template.records.clear();
            let mut original = template.shape.take().ok_or(BAD)?;
            let code = catalog::class(doc, e).ok_or(STALE)?;
            let mut scale = paper_scale(doc, e, &g)?;
            let mut parts = g["parts"].as_array().ok_or(BAD)?.clone();
            let axes = matches!(code, 1 | 2 | 33 | 34);
            if axes {
                parts.clear();
                if matches!(code, 1 | 2) {
                    crate::axis::read(doc, e)
                        .ok_or(BAD)?
                        .export_parts(&mut parts);
                } else {
                    crate::axis::grid::read(doc, e).ok_or(BAD)?.export_parts(
                        doc,
                        e.common().owner_handle,
                        &mut parts,
                        &mut native,
                    )?;
                }
            }
            let mut append = !axes && g["mode"] == "append";
            if let Some(sign) = crate::sign::read(doc, e) {
                append = false;
                scale = Scale([0.; 3], 1.);
                parts = sign.export_parts(doc)?;
            } else if code == 10 {
                append = false;
                scale = Scale([0.; 3], 1.);
                let mark = crate::level::series::net::read(doc, e)?.ok_or(BAD)?;
                parts = mark.export_parts(doc)?;
            } else if code == 11 {
                let frame: Vec<_> = parts
                    .iter()
                    .filter(|p| p["kind"] == "line")
                    .map(|p| p["a"].clone())
                    .collect();
                if frame.len() == 4 {
                    parts.retain(|p| p["kind"] != "line");
                    parts.push(json!({"kind":"polyline","points":[frame[0],frame[3],frame[2],frame[1],frame[0]]}));
                } else if frame.len() == 1 {
                    if let Some(p) = parts.iter_mut().find(|p| p["kind"] == "line") {
                        *p = json!({"kind":"polyline","points":[p["a"],p["b"]]});
                    }
                }
                for p in parts.iter_mut().filter(|p| p["kind"] == "text") {
                    p["at"] = json!([0., 0., 0.]);
                    if g.get("paper_anchor").is_none() {
                        let E::LwPolyline(owner) = e else {
                            return Err(BAD.into());
                        };
                        let origin = owner.vertices.first().ok_or(BAD)?.location;
                        p["at"] = json!([origin.x, origin.y, owner.elevation]);
                    }
                    p["anchor"] = json!("baseline_left");
                }
            }
            if code == 6 {
                if let Shape::Polyline {
                    vertices,
                    elevation,
                    ..
                } = &original
                {
                    if let [a, b] = vertices.as_slice() {
                        original = Shape::Line {
                            start: [a[0], a[1], *elevation],
                            end: [b[0], b[1], *elevation],
                        };
                    }
                }
            }
            let start = changes.len() + native.len();
            if append && drawable(&original) {
                changes.push(DrawingChange::Create(DrawingObject {
                    shape: Some(original),
                    ..template.clone()
                }));
            }
            if (3..=9).contains(&code) {
                leader_parts(&mut parts, code, &fonts)?;
            }
            for p in &parts {
                // У обозначения соединения СПДС.NET оставляет TEXT для
                // отсутствующей подписи. drawing.write отклоняет пустую строку.
                if p["kind"] == "text" && p["keep_empty"] == true && p["value"] == "" {
                    let [x, y, z] = scale.point(&p["at"])?;
                    let mut text = Text::with_value("", Vector3::new(x, y, z));
                    text.style = decode(&p["style"])?;
                    text.height = scale.1 * p["height"].as_f64().ok_or(BAD)?;
                    text.rotation = p["rotation_deg"].as_f64().ok_or(BAD)?.to_radians();
                    text.common.layer = e.common().layer.clone();
                    text.common.owner_handle = e.common().owner_handle;
                    text.common.color = e.common().color;
                    text.common.invisible = e.common().invisible;
                    native.push(E::Text(text));
                    continue;
                }
                if p["kind"] == "wipeout" {
                    let points = points(p, scale)?;
                    if points.len() < 3 {
                        return Err(BAD.into());
                    }
                    let ring: Vec<_> = points.iter().map(|p| Vector2::new(p[0], p[1])).collect();
                    let mut mask = Wipeout::polygonal(&ring, points[0][2]);
                    mask.common.layer = e.common().layer.clone();
                    mask.common.owner_handle = e.common().owner_handle;
                    mask.common.invisible = e.common().invisible;
                    native.push(E::Wipeout(mask));
                    continue;
                }
                let Some(shape) = primitive(p, scale)? else {
                    continue;
                };
                if let Shape::Hatch {
                    loops,
                    pattern,
                    scale,
                    angle_deg,
                    elevation,
                    ..
                } = shape
                {
                    native.push(hatch(e, p, loops, &pattern, scale, angle_deg, elevation)?);
                    continue;
                }
                let mut next = template.clone();
                next.shape = Some(shape);
                if let Some(layer) = p["layer"].as_str() {
                    next.layer = Some(layer.to_string())
                }
                if let Some(lt) = p["linetype"].as_str() {
                    next.linetype = Some(lt.into());
                }
                if let Some(c) = p.get("color") {
                    next.color = Some(decode(c)?)
                }
                if let Some(lw) = p.get("lineweight") {
                    next.lineweight = Some(decode(lw)?)
                }
                changes.push(DrawingChange::Create(next));
            }
            if changes.len() + native.len() == start {
                return Err(BAD.into());
            }
            remove.push(DrawingChange::Erase(h));
        }
        let count = changes.len() + native.len();
        changes.extend(remove);
        if changes.len() > ocs_plugin_api::ops::MAX_WRITE_ITEMS {
            return Err("Превышен лимит одной записи API 107. Экспорт не выполнен.".into());
        }
        // В API 107 при активном PSPACE даже явный space="Model" получает
        // текущий лист. Готовим данные до переключения, возвращаем лист
        // как при успехе, так и при отказе записи. В MSPACE переход не нужен.
        use ocs_plugin_api::host::TableOperation::LayoutSetCurrent;
        let sheet = paper::active(host)
            .filter(|_| model)
            .map(|l| l.name.clone());
        // Снимок для Undo должен содержать пространство, из которого вызван экспорт.
        host.begin_undo_group(LABEL);
        let result = (|| {
            if sheet.is_some() {
                host.table_operation(LayoutSetCurrent {
                    name: "Model".into(),
                })?;
            }
            let result = write_parts(host, native, changes);
            if let Some(name) = sheet {
                if let Err(e) = host.table_operation(LayoutSetCurrent { name: name.clone() }) {
                    host.push_error(&format!("Не удалось вернуться на лист «{name}»: {e}"));
                }
            }
            result
        })();
        host.end_undo_group();
        result?;
        let _ = host.set_selection(&[]);
        host.bump_geometry();
        enter_model_viewport(host);
        host.push_output(&format!(
            "Преобразовано объектов СПДС {} · примитивов {count} · пропущено {}.",
            self.owners.len(),
            self.skipped
        ));
        Ok(())
    }
}

// MSPACE выбирает первый включённый видовой экран текущего листа.
// Вид №1 служит для самой бумаги. Без вида модели редактор выдаёт ошибку.
fn enter_model_viewport(host: &mut dyn HostApi) {
    if paper::active(host).is_none()
        || !paper::current(host).any(|e| matches!(e, E::Viewport(v) if v.id > 1 && v.is_on()))
    {
        return;
    }
    let result = host.run_command(ocs_plugin_api::host::CommandRequest::RunQuiet {
        line: "MSPACE".into(),
    });
    if !matches!(result, Ok(r) if r.error.is_none() && r.blocked_by.is_none()) {
        host.push_output("Экспорт завершён. Для входа в видовой экран выполните MSPACE.");
    }
}

fn write_parts(host: &mut dyn HostApi, native: Vec<E>, changes: Vec<DrawingChange>) -> Result<()> {
    // WIPEOUT и DIMENSION отсутствуют в drawing::Shape. Добавляем их
    // перед контурами в той же группе Undo, с проверкой каждой вставки.
    if native.is_empty() {
        source::write(host, LABEL, changes, &[])?;
    } else {
        let expected = native.len();
        let added = host.add_entities(native);
        let ok = added.len() == expected && added.iter().all(|h| !h.is_null());
        let result = if ok {
            source::write(host, LABEL, changes, &[])
        } else {
            Err(BAD.into())
        };
        if result.is_err() {
            host.remove_entities(added.into_iter().filter(|h| !h.is_null()).collect());
        }
        result?;
    }
    Ok(())
}

// Через drawing.write каждый контур получает флаг External, включая
// острова. У СПДС.NET контуры полилинейные без флага External (DXF 92=2).
fn hatch(
    e: &E,
    part: &Value,
    loops: Vec<Vec<Point>>,
    pattern: &str,
    scale: f64,
    angle_deg: f64,
    elevation: f64,
) -> Result<E> {
    let mut h = match pattern {
        "SOLID" => Hatch::solid(),
        "ANSI31" if scale > 0. => {
            let mut pat = HatchPattern::new(pattern);
            let angle = angle_deg.to_radians() + std::f64::consts::FRAC_PI_4;
            let step = 3.175 * scale;
            pat.lines.push(HatchPatternLine {
                angle,
                base_point: Vector2::ZERO,
                offset: Vector2::new(-step * angle.sin(), step * angle.cos()),
                dash_lengths: vec![],
            });
            Hatch::with_pattern(pat)
        }
        _ => return Err(BAD.into()),
    };
    h.elevation = elevation;
    h.pattern_scale = scale;
    h.pattern_angle = angle_deg.to_radians();
    let c = e.common();
    h.common.owner_handle = c.owner_handle;
    h.common.layer = c.layer.clone();
    h.common.invisible = c.invisible;
    h.common.line_weight = c.line_weight;
    h.common.transparency = c.transparency;
    h.common.color = if let Some(rgb) = part.get("color") {
        let [r, g, b]: [u8; 3] = decode(rgb)?;
        Color::Rgb { r, g, b }
    } else {
        c.color
    };
    if loops.is_empty() {
        return Err(BAD.into());
    }
    for ring in loops {
        if ring.len() < 2 || (ring.len() == 2 && ring.iter().all(|v| v[2] == 0.)) {
            return Err(BAD.into());
        }
        let mut path = BoundaryPath::new();
        let vertices = ring
            .into_iter()
            .map(|[x, y, b]| Vector3::new(x, y, b))
            .collect();
        path.add_edge(BoundaryEdge::Polyline(PolylineEdge {
            vertices,
            is_closed: h.paths.is_empty() || part["open_inner"] != true,
        }));
        h.paths.push(path);
    }
    Ok(E::Hatch(Box::new(h)))
}

// СПДС.NET экспортирует полки полилиниями, выдаёт отдельный
// контур каждой закраски и соединяет две полуокружности обводки узла.
fn leader_parts(parts: &mut Vec<Value>, code: i32, fonts: &[Font]) -> Result<()> {
    if code == 6 {
        let mut ring = vec![];
        for arc in parts.iter().filter(|p| p["kind"] == "arc") {
            let [x, y, z]: Point = decode(&arc["center"])?;
            let r = arc["radius"].as_f64().ok_or(BAD)?;
            for key in ["end_deg", "start_deg"] {
                let t = arc[key].as_f64().ok_or(BAD)?.to_radians();
                ring.push([x + r * t.cos(), y + r * t.sin(), z]);
            }
        }
        if ring.len() != 4 {
            return Err(BAD.into());
        }
        // При равных радиусах прямолинейных участков нет.
        let z = ring[0][2];
        let mut join = vec![];
        for i in [0, 2] {
            join.push([ring[i][0], ring[i][1], -1.]);
            let p = ring[i + 1];
            let q = ring[(i + 2) % 4];
            if (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-8 {
                join.push([p[0], p[1], 0.]);
            }
        }
        join.push([ring[0][0], ring[0][1], 0.]);
        let end = parts.iter().rposition(|p| p["kind"] == "arc").ok_or(BAD)?;
        parts.splice(
            ..=end,
            [json!({"kind":"polyline","vertices":join,"elevation":z})],
        );
    }
    // Вертикаль многострочной выноски и верхняя полка — одна полилиния.
    if code == 4 && parts.last().is_some_and(|p| p["kind"] == "line") {
        let vertical = parts.last().unwrap();
        let top = vertical["b"].clone();
        if let Some(i) = parts
            .iter()
            .position(|p| p["kind"] == "line" && (p["a"] == top || p["b"] == top))
        {
            if i + 1 < parts.len() {
                let other = if parts[i]["a"] == top {
                    &parts[i]["b"]
                } else {
                    &parts[i]["a"]
                };
                parts[i] = json!({"kind":"polyline","points":[vertical["a"],top,other]});
                parts.pop();
            }
        }
    }
    let mut result = Vec::new();
    let mut second_dash = false;
    for mut p in parts.drain(..) {
        if p["kind"] == "text" && p["anchor"] == "middle_center" {
            // На экране привязка по центру, в DWG оригинала TEXT начинается
            // на базовой линии слева. Перенос делаем вдоль осей строки.
            if let Some(font) = fonts.iter().find(|f| f.name == p["style"]) {
                let [x, y, z]: Point = decode(&p["at"])?;
                let h = p["height"].as_f64().ok_or(BAD)?;
                let w = font.measure(p["value"].as_str().ok_or(BAD)?, h).advance;
                let (s, c) = p["rotation_deg"]
                    .as_f64()
                    .ok_or(BAD)?
                    .to_radians()
                    .sin_cos();
                p["at"] = json!([x - (c * w - s * h) / 2., y - (s * w + c * h) / 2., z]);
                p["anchor"] = json!("baseline_left");
            }
        } else if p["kind"] == "line" {
            p = json!({"kind":"polyline","points":[p["a"],p["b"]]});
        } else if p["kind"] == "fill"
            && (code == 9 || p["points"].as_array().is_some_and(|pts| pts.len() == 3))
        {
            if code == 9 {
                let pts = p["points"].as_array_mut().ok_or(BAD)?;
                // Начало контура каждого штриха находится на его внешней стороне.
                if pts.len() != 4 {
                    return Err(BAD.into());
                }
                if second_dash {
                    pts[0..3].reverse();
                } else {
                    pts.rotate_right(1);
                }
                second_dash = true;
                pts.push(pts[0].clone());
            }
            result.push(json!({"kind":"polyline","points":p["points"],"closed":code!=9}));
        }
        result.push(p);
    }
    *parts = result;
    Ok(())
}

fn decode<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|_| BAD.into())
}

#[derive(Clone, Copy)]
pub(super) struct Scale(Point, f64);
pub(super) fn paper_scale(doc: &Document, e: &E, g: &Value) -> Result<Scale> {
    if let Some(p) = g.get("paper_anchor") {
        let k = paper::annotation_factor(doc, e.common().owner_handle);
        if !(1e-8..1e12).contains(&k) {
            return Err(BAD.into());
        }
        Ok(Scale(decode(p)?, k))
    } else {
        Ok(Scale([0.; 3], 1.))
    }
}
impl Scale {
    fn point(self, v: &Value) -> Result<Point> {
        let p: Vec<f64> = decode(v)?;
        let q = match p.as_slice() {
            [x, y] => [*x, *y, 0.],
            [x, y, z] => [*x, *y, *z],
            _ => return Err(BAD.into()),
        };
        Ok(std::array::from_fn(|i| self.0[i] + self.1 * q[i]))
    }
}
fn points(p: &Value, s: Scale) -> Result<Vec<Point>> {
    p["points"]
        .as_array()
        .ok_or(BAD)?
        .iter()
        .map(|v| s.point(v))
        .collect()
}
fn drawable(shape: &Shape) -> bool {
    match shape {
        Shape::Polyline { vertices, .. } => vertices.windows(2).any(|p| p[0][..2] != p[1][..2]),
        Shape::Line { start, end } => start != end,
        _ => true,
    }
}
pub(super) fn primitive(p: &Value, s: Scale) -> Result<Option<Shape>> {
    let mut v = p.clone();
    match p["kind"].as_str() {
        Some("line") => {
            let start = s.point(&p["a"])?;
            let end = s.point(&p["b"])?;
            if start == end {
                return Ok(None);
            }
            return Ok(Some(Shape::Line { start, end }));
        }
        Some("arc" | "circle") => {
            if p["kind"] == "arc" {
                for key in ["start_deg", "end_deg"] {
                    v[key] = json!(p[key].as_f64().ok_or(BAD)?.rem_euclid(360.));
                }
            }
            v["center"] = json!(s.point(&p["center"])?);
            v["radius"] = json!(s.1 * p["radius"].as_f64().ok_or(BAD)?);
        }
        Some("text") => {
            if p["value"] == "" {
                return Ok(None);
            }
            v["at"] = json!(s.point(&p["at"])?);
            v["height"] = json!(s.1 * p["height"].as_f64().ok_or(BAD)?);
        }
        Some("hatch") | Some("polyline")
            if p.get("vertices").is_some() || p.get("loops").is_some() => {}
        Some("polyline" | "fill") => {
            let pts = points(p, s)?;
            let z = pts.first().ok_or(BAD)?[2];
            let xy = pts.iter().map(|a| [a[0], a[1]]).collect::<Vec<_>>();
            v = if p["kind"] == "fill" {
                json!({"kind":"hatch","loops":[xy],"pattern":"SOLID","elevation":z})
            } else {
                json!({"kind":"polyline","vertices":xy,"closed":p["closed"]==true,"elevation":z})
            };
        }
        _ => return Err(BAD.into()),
    }
    decode(&v).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn annotation_scale_applies_once_to_positions_and_text() {
        let text =
            json!({"kind":"text","value":"Ось","at":[3.,-4.,0.],"height":3.5,"rotation_deg":30.});
        let Some(Shape::Text {
            at,
            height,
            rotation_deg,
            ..
        }) = primitive(&text, Scale([1., 2., 0.], 100.)).unwrap()
        else {
            panic!()
        };
        assert_eq!((at, height, rotation_deg), ([301., -398., 0.], 350., 30.));
    }
}
