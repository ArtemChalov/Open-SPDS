//! Основные и дополнительные надписи. Локальные координаты от точки
//! привязки в миллиметрах. Поворот и масштаб задаёт вставка блока.
use super::{
    blocks::{centered_start, STYLE},
    E,
};
use ocs_plugin_api::host::document::{
    entities::{
        AttachmentPoint, AttributeDefinition, DrawingDirection, HorizontalAlignment, Line, MText,
        MTextFlag, Text, TextHorizontalAlignment, TextVerticalAlignment, VerticalAlignment,
    },
    types::{Color, LineWeight, Vector3},
};
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Stamp {
    id: u8,
    name: String,
    parts: Vec<Part>,
}

// Порядок влияет на сглаживание пересечений и группировку путей при печати.
// Линия задаётся весом в сотых долях мм, постоянной координатой и двумя
// координатами концов по направлению линии.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Part {
    H(i16, f64, f64, f64),
    V(i16, f64, f64, f64),
    // В форме 02 точка на пересечении линий печатается круглым концом
    // нулевого отрезка. Последовательность наложения влияет на цвет угла.
    Dot([f64; 2]),
    Label(Label),
    Field(Field),
    Marker(Marker),
}

// Идентификатор внутри блока исторически может отличаться от sti в записи
// вставки. Номер для редактирования определяется именем блока.
#[derive(Deserialize)]
struct Marker {
    value: String,
    at: [f64; 2],
    height: Option<f64>,
    #[serde(default)]
    standard: bool,
}

#[derive(Deserialize)]
struct Position {
    at: [f64; 2],
    align: Option<[f64; 2]>,
    horizontal: Option<i16>,
    #[serde(default)]
    vertical_align: i16,
    #[serde(default)]
    vertical: bool,
    width: Option<f64>,
}

#[derive(Deserialize)]
struct Label {
    text: String,
    #[serde(flatten)]
    pos: Position,
    #[serde(rename = "box")]
    box_width: Option<f64>,
    #[serde(default)]
    left: bool,
    #[serde(default)]
    extent: [f64; 2],
}

#[derive(Deserialize)]
struct Field {
    tag: String,
    #[serde(flatten)]
    pos: Position,
    height: Option<f64>,
    #[serde(default)]
    center: bool,
    #[serde(default)]
    manual: bool,
    #[serde(default)]
    value: String,
    multiline: Option<f64>,
    #[serde(default)]
    extent: f64,
}

fn point([x, y]: [f64; 2]) -> Vector3 {
    Vector3::new(x, y, 0.)
}

impl Position {
    fn angle(&self) -> f64 {
        if self.vertical {
            std::f64::consts::FRAC_PI_2
        } else {
            0.
        }
    }
    fn horizontal(&self) -> i16 {
        self.horizontal.unwrap_or(i16::from(self.align.is_some()))
    }
}

fn multiline(text: &str, at: Vector3, height: f64, width: f64) -> MText {
    let mut m = MText::with_value(text, at).with_height(height);
    m.style = STYLE.into();
    m.rectangle_width = width;
    m.attachment_point = AttachmentPoint::MiddleCenter;
    m.drawing_direction = DrawingDirection::ByStyle;
    m
}

impl Label {
    fn draw(&self) -> E {
        let p = &self.pos;
        if let Some(width) = self.box_width {
            let mut m = multiline(&self.text, point(p.at), 2.5, width);
            if self.left {
                m.attachment_point = AttachmentPoint::MiddleLeft;
            }
            m.rotation = p.angle();
            m.extents_width = self.extent[0];
            m.extents_height = self.extent[1];
            return E::MText(Box::new(m));
        }
        let mut t = Text::with_value(&self.text, point(p.at)).with_height(2.5);
        t.style = STYLE.into();
        t.rotation = p.angle();
        t.width_factor = p.width.unwrap_or(1.);
        t.alignment_point = p.align.map(point);
        t.horizontal_alignment = match p.horizontal() {
            1 => TextHorizontalAlignment::Center,
            5 => TextHorizontalAlignment::Fit,
            _ => TextHorizontalAlignment::Left,
        };
        if p.vertical_align == 2 {
            t.vertical_alignment = TextVerticalAlignment::Middle;
        }
        E::Text(t)
    }
}

impl Field {
    fn definition(&self) -> E {
        let p = &self.pos;
        let mut a = AttributeDefinition::new(self.tag.clone(), String::new(), self.value.clone());
        a.text_style = STYLE.into();
        a.lock_position = true;
        a.flags.preset = !self.manual;
        a.height = self.height.unwrap_or(2.5);
        a.rotation = p.angle();
        a.width_factor = p.width.unwrap_or(1.);
        if self.center {
            a.center();
            a.alignment_point = point(p.at);
            a.insertion_point = centered_start(a.alignment_point, a.height, a.rotation);
        } else {
            a.insertion_point = point(p.at);
            a.alignment_point = p.align.map(point).unwrap_or_default();
            a.horizontal_alignment = HorizontalAlignment::from_value(p.horizontal());
            a.vertical_alignment = VerticalAlignment::from_value(p.vertical_align);
        }
        if let Some(width) = self.multiline {
            let mut m = multiline(&self.value, a.alignment_point, a.height, width);
            m.extents_width = self.extent;
            a.embedded_mtext = Some(Box::new(m));
            a.single_line_value = Some(String::new());
            a.mtext_flag = MTextFlag::ConstantMultiLine;
            a.is_multiline = true;
        }
        E::AttributeDefinition(a)
    }
}

fn stamp(id: u8) -> Result<&'static Stamp, String> {
    static DATA: LazyLock<Result<Vec<Stamp>, String>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("stamps.json"))
            .map_err(|e| format!("Каталог надписей — {e}"))
    });
    DATA.as_ref()
        .map_err(Clone::clone)?
        .get(id as usize)
        .filter(|s| s.id == id)
        .ok_or_else(|| format!("Нет надписи №{id}."))
}

pub(super) fn note(id: u8) -> Result<String, String> {
    let name = &stamp(id)?.name;
    let (cat, side, pt) = match id {
        0..=7 => ("Основные надписи", 1, 14),
        8 | 9 => ("Надписи сверху", 2, 23),
        10..=14 => ("Боковые надписи", 3, 13),
        15..=18 => ("Надписи слева", 3, 13),
        _ => ("Надписи справа", 4, 14),
    };
    // Вся графика уже в DWG. В служебном поле оставляем логическое имя
    // формы без пути к каталогу пользователя или к установке стороннего ПО.
    Ok(format!("iid{id}|cat{cat}|nam{name}|stiSPDS_ТВ_{id:02}|sid{side}|pnt{pt}|flnACAD_SPDS_TB_{id:02}.dwg"))
}

impl Marker {
    fn definition(&self) -> E {
        let mut marker = AttributeDefinition::new(
            "ИДЕНТИФИКАТОР_НАДПИСИ".into(),
            String::new(),
            self.value.clone(),
        );
        marker.text_style = if self.standard { "Standard" } else { STYLE }.into();
        marker.insertion_point = point(self.at);
        marker.height = self.height.unwrap_or(2.5);
        marker.flags.invisible = true;
        marker.lock_position = true;
        E::AttributeDefinition(marker)
    }
}

fn line(weight: i16, a: [f64; 2], b: [f64; 2]) -> E {
    let mut line = Line::from_points(point(a), point(b));
    line.common.line_weight = LineWeight::from_value(weight);
    E::Line(line)
}

pub(super) fn draw(id: u8) -> Result<Vec<E>, String> {
    Ok(stamp(id)?
        .parts
        .iter()
        .map(|part| {
            let mut entity = match *part {
                Part::H(w, y, a, b) => line(w, [a, y], [b, y]),
                Part::V(w, x, a, b) => line(w, [x, a], [x, b]),
                Part::Dot(p) => {
                    let mut dot = line(0, p, p);
                    dot.common_mut().color = Color::from_index(8);
                    dot
                }
                Part::Label(ref label) => label.draw(),
                Part::Field(ref field) => field.definition(),
                Part::Marker(ref marker) => marker.definition(),
            };
            entity.common_mut().linetype = "Continuous".into();
            entity
        })
        .collect())
}

#[test]
fn attributes_and_links() {
    let counts = [
        44, 29, 11, 12, 27, 18, 44, 29, 1, 4, 9, 3, 8, 18, 5, 2, 1, 4, 5, 1,
    ];
    let mut multiline = 0;
    let mut lines = 0;
    for (id, count) in (0u8..).zip(counts) {
        let parts = draw(id).unwrap();
        lines += parts.iter().filter(|e| matches!(e, E::Line(_))).count();
        let defs: Vec<_> = parts
            .iter()
            .filter_map(|e| {
                if let E::AttributeDefinition(a) = e {
                    Some(a)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(defs.len(), count + 1);
        assert_eq!(defs.iter().filter(|a| a.flags.invisible).count(), 1);
        assert!(parts.iter().any(|e| matches!(e, E::Line(_))));
        assert!(defs.iter().all(|d| d.lock_position && !d.tag.is_empty()));
        multiline += defs.iter().filter(|a| a.embedded_mtext.is_some()).count();
        assert!(note(id)
            .unwrap()
            .ends_with(&format!("|flnACAD_SPDS_TB_{id:02}.dwg")));
    }
    assert_eq!(lines, 272);
    assert_eq!(multiline, 15);
    assert!(draw(20).is_err());
}
