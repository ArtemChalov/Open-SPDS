//! Форматы листов Open SPDS. Размеры задаются в миллиметрах.
mod blocks;
mod edit;
mod export;
pub(crate) mod links;
pub(crate) mod paper;
mod stamps;
mod style_xml;
pub(crate) mod styles;
mod templates;
pub(crate) use edit::{dispatch, edit};
pub(crate) mod net;
fn size_index(fv: usize, landscape: bool) -> Option<usize> {
    SIZES
        .iter()
        .position(|(name, w, h)| *name == format!("А{fv}") && (*w > *h) == landscape)
}
fn dimensions(size: usize, mt: usize) -> Result<(f64, f64), String> {
    let &(name, w, h) = SIZES.get(size).ok_or("Неизвестный формат.")?;
    if mt == 1 {
        return Ok((w.into(), h.into()));
    }
    let widths: &[u16] = match name {
        "А0" => &[1682, 2523],
        "А1" => &[0, 1783, 2378],
        "А2" => &[0, 1261, 1682, 2102],
        "А3" => &[0, 891, 1189, 1486, 1783, 2080],
        _ => &[0, 630, 841, 1051, 1261, 1471, 1682, 1892],
    };
    let long = widths
        .get(mt.wrapping_sub(2))
        .copied()
        .filter(|x| *x != 0)
        .ok_or("Для этого формата нет такой кратности.")? as f64;
    let short = w.max(h) as f64;
    Ok(if w > h { (long, short) } else { (short, long) })
}
// Для отдельной надписи и надписи в составе рамки используем одну геометрию.
// Подготовка выполняется один раз, до первого перемещения курсора.
pub(crate) struct StampPlacement(Sheet, Vec<Block>);
impl StampPlacement {
    pub(crate) fn prepare(
        sender: &dyn ocs_plugin_api::host::PluginRequestSender,
        id: u8,
        values: Values,
    ) -> Result<Self, String> {
        let s = Sheet {
            name: "",
            w: 0.,
            h: 0.,
            scale: match values.get("scale") {
                Some(V::Number(s)) => *s,
                _ => 1.,
            },
            values,
            stamps: vec![(id, [0.; 3], 0.)],
        };
        let doc = blocks::snapshot(sender)?;
        let list = blocks::prepare(&doc, &s)?;
        Ok(Self(s, list))
    }
    pub(crate) fn preview(&self, p: Pt) -> Vec<PreviewWire> {
        let mut wires = Vec::new();
        for b in &self.1 {
            b.preview(&self.0, p, &mut wires);
        }
        wires
    }
    pub(crate) fn place(self, host: &mut dyn HostApi, p: Pt) -> Result<(), String> {
        blocks::place(host, &self.0, &self.1, p, None)
    }
}
use blocks::{Block, Drawing};
use ocs_plugin_api::dialog::{
    DialogControl as C, DialogDef, DialogResponse, DialogRow, DialogValue as V,
};

use ocs_plugin_api::host::document::{
    entities::LwPolyline,
    types::{Vector2, Vector3},
};
use ocs_plugin_api::host::{
    CommandStep, EntityType as E, HostApi, InteractiveCommand, PreviewWire,
};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};

type Values = HashMap<String, V>;
type Pt = [f64; 3];

// Формат, ширина и высота. Альбомная А4 в конце списка доступна для
// чистого листа и текстовых документов (приложение Ж, схема в).
const SIZES: [(&str, u16, u16); 10] = [
    ("А3", 420, 297),
    ("А4", 210, 297),
    ("А2", 594, 420),
    ("А1", 841, 594),
    ("А0", 1189, 841),
    ("А3", 297, 420),
    ("А2", 420, 594),
    ("А1", 594, 841),
    ("А0", 841, 1189),
    ("А4", 297, 210),
];
const TYPES: [(&str, Option<u8>); 5] = [
    ("Рабочий чертеж СПДС", Some(0)),
    ("Чертежи строительных изделий", Some(7)),
    ("Текстовый документ", Some(1)),
    ("Текстовый документ - продолжение", Some(5)),
    ("Чистый лист", None),
];

fn choice(id: &str, label: &str, options: &[&str]) -> C {
    C::Choice {
        id: id.into(),
        label: label.into(),
        options: options.iter().map(|s| s.to_string()).collect(),
        default_index: 0,
    }
}
fn field(id: &str, label: &str) -> C {
    C::Text {
        id: id.into(),
        label: label.into(),
        default: String::new(),
    }
}
fn dialog(style: &str, paper: Option<(usize, usize)>) -> DialogDef {
    // Встроенный шаблон рабочего чертежа открывается на А3. Для
    // пользовательского стиля используем его формат и кратность.
    let mut size = styles::size(style);
    let multiple = crate::level::series::net::number(style, "mt")
        .unwrap_or(1.)
        .clamp(1., 9.) as usize;
    if size == 9 && multiple == 1 && crate::axis::catalog::id(style) == "20" {
        size = 0
    }
    let (size, multiple) = paper.unwrap_or((size, multiple));
    let mut mt = choice(
        "multiple",
        "Кратность",
        &["×1", "×2", "×3", "×4", "×5", "×6", "×7", "×8", "×9"],
    );
    if let C::Choice { default_index, .. } = &mut mt {
        *default_index = multiple - 1
    }
    let mut kind = choice("type", "Шаблон", &TYPES.map(|s| s.0));
    if size == 9 && multiple == 1 {
        if let C::Choice { default_index, .. } = &mut kind {
            *default_index = 2
        }
    }

    DialogDef::new("Open SPDS · Рамка листа")
        .width(780.0)
        .submit_label("Указать точку")
        .cancel_label("Отмена")
        .with_control(kind)
        .with_row(DialogRow::new(vec![
            C::Choice {
                id: "size".into(),
                label: "Формат, мм".into(),
                options: SIZES
                    .iter()
                    .map(|(name, w, h)| {
                        format!(
                            "{name}   {w} × {h}   {}",
                            if w > h {
                                "альбомный"
                            } else {
                                "книжный"
                            }
                        )
                    })
                    .collect(),
                default_index: size,
            },
            C::Number {
                id: "scale".into(),
                label: "Масштаб 1 :".into(),
                default: 1.,
                min: Some(0.01),
                max: Some(100000.),
                step: None,
            },
        ]))
        .with_row(DialogRow::new(vec![
            field("code", "Обозначение документа"),
            field("title", "Наименование"),
        ]))
        .with_row(DialogRow::new(vec![
            field("stage", "Стадия"),
            field("sheet", "Лист"),
            field("total", "Листов"),
        ]))
        .with_row(DialogRow::new(vec![
            mt,
            C::Text {
                id: "copier".into(),
                label: "Копировал".into(),
                default: crate::level::series::net::field(style, "cb")
                    .unwrap_or_default()
                    .into(),
            },
        ]))
        .with_control(C::Fields {
            id: "details".into(),
            title: Some("Сведения о проекте".into()),
            collapsed: true,
            controls: vec![
                field("project", "Объект строительства"),
                field("building", "Здание, сооружение"),
                field("company", "Организация"),
                field("author", "Разработал"),
            ],
        })
        .with_row(DialogRow::new(stamp_controls()))
}
fn stamp_controls() -> Vec<C> {
    vec![
        choice(
            "main",
            "Основная надпись",
            &[
                "По шаблону",
                "Нет",
                "00 · Рабочий чертёж",
                "01 · Текст, первый лист",
                "02 · Разрешение на изменения",
                "03 · Изделия и текст, продолжение",
                "04 · Конструкторские документы",
                "05 · ЕСКД, продолжение",
                "06 · ЕСКД, первый лист",
                "07 · Строительные изделия",
            ],
        ),
        choice(
            "side",
            "Боковая",
            &[
                "По шаблону",
                "Нет",
                "10 · Согласование",
                "11 · Строительные изделия",
                "12 · Согласование СПДС",
                "13 · Согласование, двойное",
                "14 · Инвентарный номер ЕСКД",
                "15 · Графы 24–25",
                "16 · Графа 26",
                "17 · Графы 26–29",
                "18 · Инвентарный номер СПДС",
            ],
        ),
        choice(
            "top",
            "Сверху",
            &["Нет", "08 · Графа 26", "09 · Графы 26–29"],
        ),
        C::Checkbox {
            id: "right".into(),
            label: "19 · Нумерация листов".into(),
            default: false,
        },
    ]
}

fn index(v: &Values, key: &str) -> usize {
    match v.get(key) {
        Some(V::Choice { index, .. }) => *index,
        _ => 0,
    }
}
fn stamp(value: usize, base: Option<u8>, first: u8) -> Option<u8> {
    match value {
        0 => base,
        1 => None,
        n => Some(first + (n - 2) as u8),
    }
}

// Единые опорные точки для построения, редактирования и сверки после COPY.
fn anchor(id: u8, w: f64, h: f64) -> (Pt, f64) {
    let landscape_a4 = (w, h) == (297., 210.);
    let l = if landscape_a4 { 5. } else { 20. };
    let t = h - if landscape_a4 { 20. } else { 5. };
    match id {
        0..=7 => ([w - 5., 5., 0.], 0.),
        8 | 9 => ([l, t, 0.], if id == 9 { PI } else { 0. }),
        19 => ([w - 5., t - 287., 0.], 0.),
        _ => {
            let offset = match id {
                16 => 70.,
                17 => 137.,
                _ => 0.,
            };
            if landscape_a4 {
                ([l + offset, t, 0.], -FRAC_PI_2)
            } else {
                ([l, if offset > 0. { t - offset } else { 5. }, 0.], 0.)
            }
        }
    }
}

struct Sheet {
    name: &'static str,
    w: f64,
    h: f64,
    scale: f64,
    values: Values,
    stamps: Vec<(u8, Pt, f64)>,
}

impl Sheet {
    fn parse(mut v: Values) -> Result<Self, String> {
        for group in ["custom", "details"] {
            if let Some(V::Fields(fields)) = v.remove(group) {
                v.extend(fields);
            }
        }
        templates::names(&v)?;
        styles::copied(&v, "copier")?;
        let &(_, base) = TYPES.get(index(&v, "type")).ok_or("Неизвестный шаблон.")?;
        let &(name, w, h) = SIZES.get(index(&v, "size")).ok_or("Неизвестный формат.")?;
        if index(&v, "main") > 9 || index(&v, "side") > 10 || index(&v, "top") > 2 {
            return Err("Неизвестный штамп.".into());
        }
        let landscape_a4 = w == 297 && h == 210 && index(&v, "multiple") == 0;
        if landscape_a4 && matches!(base, Some(0 | 7)) {
            return Err("Для рабочего чертежа и строительного изделия выберите книжный А4 или больший формат.".into());
        }
        let scale = if paper::enabled(&v) {
            1.
        } else {
            match v.get("scale") {
                Some(V::Number(s)) if (0.01..=100000.).contains(s) => *s,
                _ => return Err("Укажите положительный масштаб.".into()),
            }
        };
        let (w, h) = dimensions(index(&v, "size"), index(&v, "multiple").saturating_add(1))?;
        let stamps = [
            stamp(index(&v, "main"), base, 0),
            stamp(index(&v, "side"), base.map(|_| 18), 10),
            match index(&v, "top") {
                1 => Some(8),
                2 => Some(9),
                _ => None,
            },
            matches!(v.get("right"), Some(V::Bool(true))).then_some(19),
        ]
        .into_iter()
        .flatten()
        .map(|id| {
            let (origin, angle) = anchor(id, w, h);
            (id, origin, angle)
        })
        .collect();
        Ok(Self {
            name,
            w,
            h,
            scale,
            values: v,
            stamps,
        })
    }

    fn value(&self, tag: &str) -> Option<String> {
        let id = match tag.to_uppercase().as_str() {
            "ОБОЗНАЧЕНИЕ_ДОКУМЕНТА" => "code",
            "НАИМЕНОВАНИЕ_ИЗОБРАЖЕНИЙ" | "НАИМЕНОВАНИЕ_ДОКУМЕНТА" => {
                "title"
            }
            "ЛИСТ" | "НОМЕР_ЛИСТА" => "sheet",
            "ЛИСТОВ" => "total",
            "СТАДИЯ" => "stage",
            "НАИМЕНОВАНИЕ_ОБЪЕКТА_СТРОИТЕЛЬСТВА" => "project",
            "НАИМЕНОВАНИЕ_ЗДАНИЯ_СООРУЖЕНИЯ" => "building",
            "НАИМЕНОВАНИЕ_ПРЕДПРИЯТИЯ" => "company",
            "РАЗРАБ_ФИО" => "author",
            _ => return None,
        };
        match self.values.get(id) {
            Some(V::Text(s)) if !s.trim().is_empty() => Some(s.trim().to_owned()),
            _ => None,
        }
    }

    fn at(&self, p: Pt, x: f64, y: f64) -> Pt {
        [p[0] + x * self.scale, p[1] + y * self.scale, p[2]]
    }
    fn rectangles(&self, p: Pt) -> Vec<(Vec<Pt>, i16)> {
        let mut lines = vec![];
        if self.name.is_empty() {
            return lines;
        }
        let mut rect = |l, b, r, t, weight| {
            lines.push((
                vec![
                    self.at(p, l, b),
                    self.at(p, r, b),
                    self.at(p, r, t),
                    self.at(p, l, t),
                ],
                weight,
            ))
        };
        rect(0., 0., self.w, self.h, 15);
        let (l, t) = if self.w == 297. && self.h == 210. {
            (5., 20.)
        } else {
            (20., 5.)
        };
        rect(l, 5., self.w - 5., self.h - t, 60);
        lines
    }
    fn borders(&self, p: Pt, layer: &str) -> Vec<E> {
        if self.name.is_empty() {
            return vec![];
        }
        let mut poly = LwPolyline::from_points(
            [
                (0., 0.),
                (0., self.h),
                (self.w, self.h),
                (self.w, 0.),
                (0., 0.),
            ]
            .map(|(x, y)| {
                let [x, y, _] = self.at(p, x, y);
                Vector2::new(x, y)
            })
            .to_vec(),
        );
        poly.elevation = p[2];
        poly.common.layer = layer.into();
        vec![E::LwPolyline(poly)]
    }
}

// В процессе выбора точки API 106 допускает чтение чертежа, но для
// создания блоков нужен полноценный HostApi после завершения ввода.
pub const APPLY: &str = "SPDS_FRAME_APPLY";
struct Pending {
    sheet: Sheet,
    blocks: Vec<Block>,
    point: Pt,
    owner: Option<ocs_plugin_api::host::Handle>,
}
static PENDING: std::sync::LazyLock<std::sync::Mutex<HashMap<u64, Pending>>> =
    std::sync::LazyLock::new(Default::default);
pub fn apply(host: &mut dyn HostApi) {
    let job = PENDING.lock().unwrap().remove(&host.tab_id());
    if let Some(job) = job {
        if let Err(message) = blocks::place(host, &job.sheet, &job.blocks, job.point, job.owner) {
            host.push_error(&format!("Open SPDS · {message}"));
        }
    }
}
struct Frame {
    style: String,
    paper: Option<(ocs_plugin_api::host::Handle, C, Option<(usize, usize)>)>,
    tab: u64,
    dialog_shown: std::cell::Cell<bool>,
    drawing: Drawing,
    placement: Option<(Sheet, Vec<Block>)>,
}

pub fn start(host: &mut dyn HostApi) {
    let Some(sender) = host.plugin_request_sender() else {
        host.push_error("Open SPDS требует API обмена с чертежом.");
        return;
    };
    let tab = host.tab_id();
    // СПДС.NET вставляет лист в масштабе 1:1 даже при CANNOSCALE=1:100.
    let style = match net::load(host.document(), 0) {
        Ok(cat) => cat.current().to_string(),
        Err(e) => {
            host.push_error(&e);
            return;
        }
    };
    let paper = paper::active(host).map(|l| (l.block_record, paper::control(l), paper::preset(l)));
    host.start_interactive(Box::new(Frame {
        style,
        paper,
        tab,
        dialog_shown: std::cell::Cell::new(false),
        drawing: Drawing(sender),
        placement: None,
    }));
}

impl InteractiveCommand for Frame {
    fn prompt(&self) -> String {
        match &self.placement {
            None => "Выберите формат листа".into(),
            Some((s, _)) => format!(
                "{}  {} × {} мм  ·  Укажите левый нижний угол листа",
                s.name, s.w, s.h
            ),
        }
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        // API 106 запрашивает следующий диалог до обработки отложенного ответа.
        (!self.dialog_shown.replace(true))
            .then(|| {
                let mut d=dialog(&self.style,self.paper.as_ref().and_then(|p|p.2));
                let hint=if let Some((_,control,_))=&self.paper{
                    d=d.with_control(control.clone()).submit_label("Продолжить");
                    "Снимите флажок для ручной вставки без изменения бумаги. Для кратных форматов нужен соответствующий носитель плоттера."
                }else{"Для обмена со СПДС.NET оставьте 1:1. Увеличенная рамка в AutoCAD отображается в натуральную величину."};
                crate::form::checked(templates::controls(d),hint)
            })
    }

    fn on_dialog_action(
        &mut self,
        e: ocs_plugin_api::dialog::DialogEvent,
    ) -> ocs_plugin_api::dialog::DialogActionResponse {
        if matches!(
            e.control_id.as_str(),
            "sheet_save" | "sheet_delete" | "sheet_open"
        ) {
            return templates::action(e);
        }
        crate::form::validate(e, Sheet::parse)
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        let DialogResponse::Submitted(values) = response else {
            return CommandStep::Cancel;
        };
        match Sheet::parse(values).and_then(|s| self.drawing.prepare(&s).map(|blocks| (s, blocks)))
        {
            Ok(placement) => {
                let auto = paper::enabled(&placement.0.values);
                self.placement = Some(placement);
                if auto {
                    return self.on_point([0.; 3]);
                }
                CommandStep::NeedPoint
            }
            Err(msg) => {
                self.drawing.error(msg);
                CommandStep::Cancel
            }
        }
    }
    fn on_cursor_move(&mut self, p: Pt) -> Vec<PreviewWire> {
        let Some((s, blocks)) = &self.placement else {
            return vec![];
        };
        let mut preview = vec![];
        for (mut corners, _) in s.rectangles(p) {
            corners.push(corners[0]);
            preview.push(PreviewWire::new(corners));
        }
        for b in blocks {
            b.preview(s, p, &mut preview);
        }
        preview
    }
    fn on_point(&mut self, p: Pt) -> CommandStep {
        if !p.iter().all(|n| n.is_finite()) {
            return CommandStep::NeedPoint;
        }
        let Some((sheet, blocks)) = self.placement.take() else {
            return CommandStep::NeedPoint;
        };
        PENDING.lock().unwrap().insert(
            self.tab,
            Pending {
                sheet,
                blocks,
                point: p,
                owner: self.paper.as_ref().map(|p| p.0),
            },
        );
        CommandStep::Dispatch(APPLY.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn select(index: usize) -> V {
        V::Choice {
            index,
            text: String::new(),
        }
    }

    fn input(kind: usize, size: usize) -> Values {
        Values::from([
            ("type".into(), select(kind)),
            ("size".into(), select(size)),
            ("scale".into(), V::Number(1.)),
        ])
    }

    #[test]
    fn standard_catalog() {
        for (kind, main) in [0, 7, 1, 5, 255].into_iter().enumerate() {
            for size in 0..10 {
                let result = Sheet::parse(input(kind, size));
                if size == 9 && kind < 2 {
                    assert!(result.is_err());
                    continue;
                }
                let s = result.unwrap();
                let rects = s.rectangles([0.; 3]);
                assert_eq!(rects[0].0[2], [s.w, s.h, 0.]);
                let left = if size == 9 { 5. } else { 20. };
                let top = if size == 9 { 20. } else { 5. };
                assert_eq!(rects[1].0[0], [left, 5., 0.]);
                assert_eq!(rects[1].0[2], [s.w - 5., s.h - top, 0.]);
                if kind == 4 {
                    assert!(s.stamps.is_empty());
                } else {
                    assert_eq!(s.stamps.len(), 2);
                    assert_eq!(s.stamps[0], (main, [s.w - 5., 5., 0.], 0.));
                    let side = if size == 9 {
                        (18, [5., 190., 0.], -FRAC_PI_2)
                    } else {
                        (18, [20., 5., 0.], 0.)
                    };
                    assert_eq!(s.stamps[1], side);
                }
            }
        }
    }

    #[test]
    fn scaled_custom_sheet() {
        let mut v = input(0, 0);
        v.insert("scale".into(), V::Number(100.));
        v.insert(
            "custom".into(),
            V::Fields(Values::from([
                ("main".into(), select(5)),
                ("side".into(), select(1)),
                ("top".into(), select(2)),
                ("right".into(), V::Bool(true)),
            ])),
        );
        v.insert("stage".into(), V::Text(" Р ".into()));
        v.insert(
            "details".into(),
            V::Fields(Values::from([("author".into(), V::Text("Иванов".into()))])),
        );
        let s = Sheet::parse(v).unwrap();
        let r = s.rectangles([7., -4., 8.]);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].0[2], [41507., 29196., 8.]);
        assert_eq!(s.stamps.iter().map(|t| t.0).collect::<Vec<_>>(), [3, 9, 19]);
        assert_eq!(s.value("Стадия").as_deref(), Some("Р"));
        assert_eq!(s.value("РАЗРАБ_ФИО").as_deref(), Some("Иванов"));
        assert_eq!(s.value("ИДЕНТИФИКАТОР_НАДПИСИ"), None);
    }

    #[test]
    fn invalid_options() {
        for field in ["type", "size", "main", "side", "top"] {
            let mut v = input(0, 0);
            v.insert(field.into(), select(usize::MAX));
            assert!(Sheet::parse(v).is_err());
        }
        for scale in [0., -1., f64::NAN, f64::INFINITY] {
            let mut v = input(0, 0);
            v.insert("scale".into(), V::Number(scale));
            assert!(Sheet::parse(v).is_err());
        }
    }
}
