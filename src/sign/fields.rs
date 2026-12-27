//! Один набор полей для диалога, палитры и проверки чтения DWG.
use super::*;
use crate::{
    axis::editor::{choice, index},
    form::{self, Values},
    level::properties::row,
};
use ocs_plugin_api::{
    dialog::{DialogControl as C, DialogDef, DialogRow, DialogValue as V},
    host::{EditablePropertySection as Section, PropertyEditor as Editor, PropertyValue as Prop},
};
pub(super) const UNITS: &[&str] = &["Отношение", "Десятичный", "Процент", "Промилле", "Градус"];
pub(super) const SHAPES: &[&str] = &["Круг", "Квадрат", "Ромб"];
pub(super) const CATEGORIES: &[&str] = &["А", "Б", "В1", "В2", "В3", "В4", "Г", "Д"];
pub(super) const ROOMS: &[&str] = &["Тип 1", "Тип 2", "Тип 3", "Тип 4", "Тип 5"];
pub(super) const STEPS: &[&str] = &["Произвольный", "15°", "30°", "45°", "90°"];
const ENDS: &[&str] = &[
    "Нет",
    "Крюк снизу",
    "Крюк сверху",
    "Загиб вниз",
    "Загиб вверх",
    "Отгиб вниз",
    "Отгиб вверх",
    "Кольцо",
    "Точка на оси",
    "Крест",
    "Засечка",
    "Поперечина",
    "Стрелка на оси",
    "Открытый торец",
    "Изгиб",
    "Окружность",
    "Точка",
    "Квадрат",
    "Закрашенный квадрат",
    "Треугольник внутрь",
    "Закрашенный внутрь",
    "Треугольник наружу",
    "Закрашенный наружу",
    "Угол",
    "Открытая стрелка",
    "Нижняя полустрелка",
    "Верхняя полустрелка",
    "Стрелка",
    "Узкая стрелка",
];
const YES: &[&str] = &["Нет", "Да"];
fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}
#[derive(Copy, Clone)]
enum Field {
    Text(bool),
    Num(f64, f64),
    List(&'static [&'static str], usize),
    Bool,
    Bit,
}
use Field::*;
type Spec = (&'static str, &'static str, Field);
fn fields(k: Kind) -> Vec<Spec> {
    let size = Num(0.01, 10000.);
    let bit = Field::Bit;
    let mut f = match k {
        Cut | View | Caption => {
            let mut rows = vec![
                ("pr", "Префикс", Text(false)),
                ("sm", "Обозначение", Text(true)),
                ("sh", "Номер листа", Text(false)),
                ("th2", "Высота малого текста", size),
            ];
            let offset = Num(-1e10, 1e10);
            if k == Cut {
                rows.push((
                    "dr",
                    "Направление сечения",
                    List(&["Слева направо", "Справа налево"], 5),
                ));
                rows.push(("ss", "Префикс и лист у начала", Bool));
            }
            if k == Caption {
                rows.push(("v2", "Разрез", Bit));
            } else {
                rows.push(("x1", "Смещение X", offset));
                rows.push(("y1", "Смещение Y", offset));
            }
            if k == Cut {
                rows.push(("x2", "Смещение X₂", offset));
                rows.push(("y2", "Смещение Y₂", offset));
            }
            rows
        }
        Node => vec![
            ("nn", "Номер узла", Text(true)),
            ("sn", "Номер листа", Text(false)),
            ("dm", "Диаметр", size),
            ("tph2", "Высота малого текста", size),
        ],
        Marker => vec![
            ("sh", "Форма", List(SHAPES, 1)),
            ("tv", "Значение", Text(true)),
            ("sz", "Размер", size),
        ],
        Fragment => vec![
            ("fv", "Фрагмент", Text(true)),
            ("rd", "Радиус скругления", size),
            ("ml", "Отступ", size),
        ],
        Change => vec![
            ("tv", "Текст", Text(true)),
            ("nt", "Примечание", Text(false)),
            ("at", "Угловой шаг", List(STEPS, 0)),
            ("ph2", "Высота примечания", size),
        ],
        Slope => vec![
            ("vt", "Обозначение угла", List(UNITS, 0)),
            ("pr", "Точность", Num(0., 8.)),
            ("op", "На плане", bit),
            ("cv", "Конусность", bit),
            ("as", "Размер стрелки", size),
        ],
        End => vec![
            ("st", "Сторона А", List(ENDS, 0)),
            ("et", "Сторона Б", List(ENDS, 0)),
            ("a1", "Размер А", size),
            ("a2", "Размер Б", size),
            ("b1", "Доп. размер А", size),
            ("b2", "Доп. размер Б", size),
        ],
        Range => vec![
            ("fe", "Первая граница", size),
            ("se", "Вторая граница", size),
        ],
        Room => vec![
            ("on", "Номер объекта", Text(true)),
            ("nn", "Название объекта", Text(false)),
            (
                "rt",
                "Назначение помещения",
                List(&["Жилое", "Бытовое", "Офисное", "Служебное"], 1),
            ),
            ("et", "Категория помещения", List(CATEGORIES, 1)),
            ("ft", "Тип пола", Text(false)),
            ("tv", "Текст", Text(false)),
            ("rm", "Тип маркера помещения", List(ROOMS, 1)),
            ("sb", "Показывать контур", Bool),
            ("pc", "Точность", Num(0., 8.)),
            ("ms", "Масштаб измерений", Num(0.000001, 1e12)),
            ("ph2", "Высота малого текста", size),
        ],
        Weld => {
            let mut rows = vec![
                ("tp", "Тип сварного шва", List(connections::TYPES, 0)),
                ("sd", "Сторона", List(&["Справа", "Слева"], 0)),
            ];
            for &(id, _, label) in connections::DIMS {
                rows.push((id, label, size))
            }
            rows.push(("bj", "Шаг больших засечек", size));
            rows
        }
        Leg => vec![("cl", "Катет", size)],
        Assembly => vec![
            ("sl", "Слева", Bit),
            ("sr", "Справа", Bit),
            ("op", "Также с противоположной стороны", Bit),
            (
                "wt",
                "Профиль стыка",
                List(
                    &[
                        "Односторонний без скоса",
                        "Двусторонний без скоса",
                        "Односторонний со скосом",
                        "Двусторонний со скосом",
                    ],
                    1,
                ),
            ),
        ],
        Joint => vec![
            ("ot", "Вид соединения", List(connections::LABELS, 0)),
            ("ex", "Внешняя сторона", Bool),
            ("cn", "Количество", Text(false)),
            ("nm", "Номер", Text(false)),
            ("ct", "Категория контроля", Text(false)),
            ("cl", "Замкнутый контур", Bool),
            ("mn", "Монтажный шов", Bool),
            ("gs", "Стандарт", Text(false)),
            ("ds", "Обозначение", Text(false)),
            ("wm", "Способ сварки", Text(false)),
            ("ls", "Катет", Text(false)),
            ("js", "Размер шва", Text(false)),
            (
                "jk",
                "Расположение",
                List(&["Нет", "Цепное", "Шахматное"], 0),
            ),
            ("st", "Шаг", Text(false)),
            ("se", "Знак над полкой", List(connections::AUX, 0)),
            ("sn", "Знак под полкой", List(connections::AUX, 0)),
            ("r1", "Шероховатость сверху", List(connections::FINISH, 0)),
            ("r2", "Значение сверху", Text(false)),
            ("r3", "Шероховатость снизу", List(connections::FINISH, 0)),
            ("r4", "Значение снизу", Text(false)),
            ("at", "Наконечник", List(connections::TIPS, 0)),
            ("as", "Размер стрелки", size),
            ("tph2", "Высота малого текста", size),
        ],
        Boundary => {
            let mut rows = vec![
                ("ft", "Граничная форма", List(boundary::TYPES, 0)),
                ("sd", "Сторона", List(&["Вправо", "Влево"], 0)),
            ];
            for &(id, _, label, min, max) in boundary::PARAMS {
                rows.push((id, label, Num(min, max)));
            }
            rows
        }
        Break => vec![
            ("ir", "Область обрыва", Bool),
            (
                "ft",
                "Форма",
                List(&["Линейный", "Криволинейный", "Цилиндрический"], 0),
            ),
            ("fl", "Линия", List(&["Первая", "Вторая", "Обе"], 0)),
            ("sd", "Сторона", List(&["Слева", "Справа"], 0)),
            ("hh", "Расстояние между началами", Num(0., 1e12)),
            ("ha", "Угол смещения, °", Num(0., 180.)),
            ("hl", "Длина второй границы", Num(0., 1e12)),
            ("dh", "Поле по горизонтали", Num(0., 1e12)),
            ("dv", "Поле по вертикали", Num(0., 1e12)),
            ("of", "Выступ", Num(0., 10000.)),
            ("ln", "Поперечный размер", size),
            ("ht", "Продольный размер", size),
            ("wr", "Отношение длины к высоте волны", Num(1.01, 10000.)),
        ],
        Hole => vec![
            ("dm", "Диаметр", Num(0.001, 1e12)),
            ("rt", "Поворот, °", Num(-360., 360.)),
            ("q1", "Квадрант 1", bit),
            ("q2", "Квадрант 2", bit),
            ("q3", "Квадрант 3", bit),
            ("q4", "Квадрант 4", bit),
            ("th", "Резьба", bit),
            ("to", "Смещение резьбы", size),
        ],
    };
    if !k.font_keys().is_empty() {
        f.push((k.height(), "Высота текста", size))
    }
    if !matches!(k, Leg | Assembly) {
        f.push(("an", "Аннотативный", Bool));
    }
    if k != Assembly {
        f.push(("us", "Масштаб", Num(0.01, 100000.)));
    }
    f
}
impl Sign {
    fn editable_field(&self, key: &str) -> bool {
        if (key == "an" && matches!(self.kind, Leg | Assembly))
            || key == "us" && self.kind == Assembly
        {
            return false;
        }
        if self.kind == Assembly {
            return match key {
                "wt" => self.val("tp") == "3",
                "op" => self.val("tp") == "2",
                "sl" | "sr" => matches!(self.val("tp"), "0" | "4"),
                _ => false,
            };
        }
        if self.kind == Joint
            && self.val("ot") != "0"
            && matches!(
                key,
                "mn" | "ds"
                    | "wm"
                    | "ls"
                    | "js"
                    | "jk"
                    | "st"
                    | "se"
                    | "sn"
                    | "r1"
                    | "r2"
                    | "r3"
                    | "r4"
            )
        {
            return false;
        }
        if self.kind == Boundary {
            // В записи остаются все пять наборов, в палитре только активный.
            return boundary::PARAMS
                .iter()
                .position(|p| p.0 == key)
                .is_none_or(|i| i / 3 == self.n("ft") as usize);
        }
        if self.kind != Break {
            return true;
        }
        match key {
            "ir" | "of" | "wr" | "ln" | "ht" => false,
            "dh" | "dv" => self.area_break(),
            "fl" | "ft" | "sd" | "hh" | "ha" | "hl" => !self.area_break(),
            _ => true,
        }
    }
    pub(super) fn validate_fields(&self) -> Result<(), String> {
        for (key, label, t) in fields(self.kind) {
            if self.kind == Assembly && !self.editable_field(key) {
                continue;
            }
            let v = field(&self.raw, key)?;
            let valid = match t {
                Text(required) => {
                    (!required || !v.trim().is_empty())
                        && v.len() <= 4096
                        && !v.chars().any(char::is_control)
                }
                Num(lo, hi) => number(&self.raw, key).is_ok_and(|n| {
                    (lo..=hi).contains(&self.display_number(key, n))
                        && (!(matches!(key, "pr" | "pc")) || n.fract() == 0.)
                }),
                List(opts, i) => v
                    .parse::<usize>()
                    .is_ok_and(|n| (i..i + opts.len()).contains(&n)),
                Bool => flag(&self.raw, key).is_ok(),
                Bit => matches!(v, "0" | "1"),
            };
            if !valid {
                return Err(format!("Проверьте поле «{label}»."));
            }
        }
        if self.kind == Assembly
            && matches!(self.val("tp"), "0" | "4")
            && self.val("sl") == "0"
            && self.val("sr") == "0"
        {
            return Err("Включите хотя бы одну сторону сварки.".into());
        }
        if self.kind == Hole && self.n("th") > 0. && self.n("to") >= self.n("dm") / 2. {
            return Err("Смещение должно быть меньше радиуса отверстия.".into());
        }
        Ok(())
    }
    fn display_number(&self, key: &str, n: f64) -> f64 {
        match (self.kind, key) {
            // В xd27 прямой угол записан как 1.5707963267949.
            // Нормализуем только показ, исходная строка остаётся у владельца.
            (Break, "ha") if (n - PI * 0.5).abs() < 1e-14 => 90.,
            (Hole, "rt") | (Break, "ha") => n.to_degrees(),
            _ => n,
        }
    }
    fn value(&self, key: &str, t: Field) -> V {
        match t {
            Text(_) => V::Text(self.val(key).into()),
            Num(..) => V::Number(self.display_number(key, self.n(key))),
            Bool => V::Bool(self.val(key) == "True"),
            Bit => V::Bool(self.val(key) == "1"),
            List(opts, i) => {
                let index = (self.n(key) as usize).saturating_sub(i).min(opts.len() - 1);
                V::Choice {
                    index,
                    text: opts[index].into(),
                }
            }
        }
    }
    fn change(&mut self, key: &str, t: Field, value: &V) -> Result<(), String> {
        if self.value(key, t) == *value {
            return Ok(());
        }
        match (t, value) {
            (Text(_), V::Text(s)) => self.set(key, s)?,
            (Num(..), V::Number(n)) if self.kind == Break && key != "us" => {
                self.set_break_dimension(key, if key == "ha" { n.to_radians() } else { *n })?
            }
            (Num(..), V::Number(n)) if self.kind == Hole && key == "rt" => {
                self.set(key, n.to_radians())?
            }
            (Num(..), V::Number(n)) => self.set(key, n)?,
            (Bool, V::Bool(b)) => self.set(key, source::flag(*b))?,
            (Bit, V::Bool(b)) => self.set(key, usize::from(*b))?,
            (List(opts, offset), V::Choice { index, .. }) if *index < opts.len() => {
                if self.kind == Assembly && key == "wt" {
                    self.change_butt(index + offset)?
                } else {
                    self.set(key, index + offset)?
                }
            }
            _ => return Err(BAD.into()),
        }
        if self.kind == Room && key == "ph1" {
            self.set("th", self.n("ph1"))?
        }
        if self.kind == Range && self.path.pts.len() == 3 && matches!(key, "fe" | "se") {
            let i = if key == "fe" { 0 } else { 2 };
            let c = self.path.pts[1];
            self.path.pts[i] = c + (self.path.pts[i] - c).unit() * self.n(key)
        }
        if matches!(key, "dm" | "sz" | "an" | "us" | "cl") {
            self.resize()
        }
        Ok(())
    }
    pub(super) fn feedback(&self) -> Values {
        match self.kind {
            Room if self.path.closed => [(
                "area".into(),
                V::Text(format!("Общая площадь  {}", self.area_label())),
            )]
            .into(),
            Weld | Assembly | Leg | Joint => [(
                "connection_view".into(),
                V::Sketch(self.connection_preview(460., 86.)),
            )]
            .into(),
            Boundary => [("boundary_view".into(), V::Sketch(self.boundary_preview()))].into(),
            Break if self.path.valid() => {
                [("break_view".into(), V::Sketch(self.sketch(460., 120.)))].into()
            }
            Hole if self.path.valid() => {
                [("hole_view".into(), V::Sketch(self.sketch(460., 130.)))].into()
            }
            _ => Values::new(),
        }
    }
    pub(super) fn dialog(&self, cat: &Catalog, fonts: &[Font]) -> DialogDef {
        let mut d = DialogDef::new(if self.kind == Caption && self.val("v2") == "1" {
            "Обозначение разреза"
        } else {
            self.kind.title()
        })
        .width(if self.kind == End { 688. } else { 515. })
        .submit_label("ОК")
        .cancel_label("Отмена");
        let ends = if self.kind == End {
            Some(end_grids(&mut d))
        } else {
            None
        };
        let mut add = |c| d.rows.push(DialogRow::single(c));
        add(choice(
            "source_style",
            "Стиль",
            cat.names(),
            cat.styles
                .iter()
                .position(|v| v == &self.style)
                .unwrap_or_default(),
        ));
        if self.kind.views() || self.kind == Joint {
            add(choice(
                "view_font",
                "Стиль текста",
                fonts.iter().map(|f| f.name.clone()).collect(),
                fonts
                    .iter()
                    .position(|f| f == &self.font)
                    .unwrap_or_default(),
            ));
        }
        let mut group = vec![];
        for (key, label, t) in fields(self.kind) {
            if !self.editable_field(key) {
                continue;
            }
            let c = match (t, self.value(key, t)) {
                (Text(_), V::Text(default)) => C::Text {
                    id: key.into(),
                    label: label.into(),
                    default,
                },
                (Num(lo, hi), V::Number(default)) => C::Number {
                    id: key.into(),
                    label: label.into(),
                    default,
                    min: Some(lo),
                    max: Some(hi),
                    step: None,
                },
                (Bool | Bit, V::Bool(default)) => C::Checkbox {
                    id: key.into(),
                    label: label.into(),
                    default,
                },
                (List(opts, _), V::Choice { index, .. }) => choice(key, label, names(opts), index),
                _ => unreachable!(),
            };
            group.push(c);
            if group.len() == 2 || self.kind == Weld && matches!(key, "tp" | "sd") {
                add(C::row(std::mem::take(&mut group)));
                if key == "et" && self.kind == End {
                    if let Some(row) = &ends {
                        add(row.clone())
                    }
                }
            }
        }
        if !group.is_empty() {
            add(C::row(group))
        }
        if self.kind == Room && self.path.closed {
            add(C::Label {
                id: "area".into(),
                text: format!("Общая площадь  {}", self.area_label()),
                align_h: None,
            })
        }
        if CONNECTIONS.contains(&self.kind) {
            add(C::Sketch {
                id: "connection_view".into(),
                width: 460.,
                height: 86.,
                items: self.connection_preview(460., 86.),
            });
        }
        if self.kind == Boundary {
            add(C::Sketch {
                id: "boundary_view".into(),
                width: 460.,
                height: 110.,
                items: self.boundary_preview(),
            })
        }
        if self.kind == Break && self.path.valid() {
            add(C::Sketch {
                id: "break_view".into(),
                width: 460.,
                height: 120.,
                items: self.sketch(460., 120.),
            })
        }
        if self.kind == Hole && self.path.valid() {
            add(C::Sketch {
                id: "hole_view".into(),
                width: 460.,
                height: 130.,
                items: self.sketch(460., 130.),
            })
        }
        form::checked(d, "")
    }
    pub(super) fn restyle(&self, s: &str, fonts: &[Font]) -> Result<Values, String> {
        let mut m = self.clone();
        m.assign(s, fonts)?;
        let mut values: Values = fields(self.kind)
            .into_iter()
            .filter(|(key, _, _)| m.editable_field(key))
            .map(|(key, _, t)| (key.into(), m.value(key, t)))
            .collect();
        if self.kind.views() || self.kind == Joint {
            values.insert(
                "view_font".into(),
                V::Choice {
                    index: fonts.iter().position(|f| f == &m.font).ok_or(STALE)?,
                    text: m.font.name.clone(),
                },
            );
        }
        Ok(values)
    }
    pub(super) fn parse(&self, v: &Values, cat: &Catalog, fonts: &[Font]) -> Result<Self, String> {
        let m = self.draft(v, cat, fonts)?;
        if !m.path.pts.is_empty() {
            m.check()?
        }
        Ok(m)
    }
    pub(super) fn draft(&self, v: &Values, cat: &Catalog, fonts: &[Font]) -> Result<Self, String> {
        let mut m = self.clone();
        m.assign(
            cat.styles.get(index(v, "source_style")?).ok_or(STALE)?,
            fonts,
        )?;
        for (key, _, t) in fields(self.kind) {
            if self.editable_field(key) {
                m.change(key, t, v.get(key).ok_or(BAD)?)?
            }
        }
        if self.kind.views() || self.kind == Joint {
            m.font = fonts.get(index(v, "view_font")?).ok_or(STALE)?.clone();
        }
        m.validate_fields()?;
        Ok(m)
    }
}
pub(crate) fn section(doc: &CadDocument, items: &[Sign]) -> Section {
    let k = items[0].kind;
    let same = items.iter().all(|m| m.kind == k);
    let mut rows = vec![];
    if same {
        rows.push(row(
            "source_style",
            "Стиль",
            k.catalog(doc)
                .map(|c| Editor::Choice(c.names()))
                .unwrap_or(Editor::ReadOnly),
            items
                .iter()
                .map(|m| Prop::Text(catalog::name(&m.style).into())),
        ))
    }
    let views = items.iter().all(|m| m.kind.views()) || same && k == Joint;
    if views {
        rows.push(row(
            "view_font",
            "Стиль текста",
            Editor::Choice(Font::for_doc(doc).into_iter().map(|f| f.name).collect()),
            items.iter().map(|m| Prop::Text(m.font.name.clone())),
        ))
    }
    for (key, label, t) in fields(k) {
        if !items.iter().all(|m| m.editable_field(key)) {
            continue;
        }
        if !same
            && !(views && matches!(key, "pr" | "sm" | "sh" | "th1" | "th2"))
            && !matches!(key, "an" | "us")
        {
            continue;
        }
        let editor = match t {
            Text(_) => Editor::Text,
            Num(a, b) => Editor::Number {
                min: Some(a),
                max: Some(b),
            },
            Bool | Bit => Editor::Choice(names(YES)),
            List(l, _) => Editor::Choice(names(l)),
        };
        rows.push(row(
            key,
            label,
            editor,
            items.iter().map(|m| match m.value(key, t) {
                V::Text(s) | V::Choice { text: s, .. } => Prop::Text(s),
                V::Number(n) => Prop::Number(n),
                V::Bool(b) => Prop::Text(YES[b as usize].into()),
                _ => Prop::Mixed,
            }),
        ));
    }
    if same && k == Room {
        rows.push(row(
            "area",
            "Общая площадь",
            Editor::ReadOnly,
            items.iter().map(|m| Prop::Text(m.area_label())),
        ))
    }
    Section {
        id: "signs".into(),
        title: if same {
            format!("СПДС · {}", k.title())
        } else {
            if views {
                "СПДС · Виды, разрезы".into()
            } else {
                "СПДС · Обозначения".into()
            }
        },
        targets: items.iter().map(|m| m.handle).collect(),
        rows,
    }
}
pub(crate) fn edit_property(
    host: &mut dyn HostApi,
    items: &[Sign],
    key: &str,
    v: &Prop,
) -> Result<(), String> {
    let fonts = Font::choices(host);
    let mut edits = vec![];
    for old in items {
        let mut m = old.clone();
        if key == "view_font" && (m.kind.views() || m.kind == Joint) {
            let Prop::Text(name) = v else {
                return Err(BAD.into());
            };
            m.font = fonts.iter().find(|f| &f.name == name).ok_or(STALE)?.clone();
        } else if key == "source_style" {
            let Prop::Text(name) = v else {
                return Err(BAD.into());
            };
            let cat = m.kind.catalog(host.document())?;
            m.assign(
                cat.styles
                    .iter()
                    .find(|s| catalog::name(s) == name)
                    .ok_or(STALE)?,
                &fonts,
            )?;
        } else {
            if !m.editable_field(key) {
                return Err(BAD.into());
            }
            let (_, _, t) = fields(m.kind).into_iter().find(|f| f.0 == key).ok_or(BAD)?;
            let val = match (t, v) {
                (Text(_), Prop::Text(s)) => V::Text(s.clone()),
                (Num(..), Prop::Number(n)) => V::Number(*n),
                (Bool | Bit, Prop::Text(s)) if YES.contains(&s.as_str()) => V::Bool(s == "Да"),
                (List(opts, _), Prop::Text(s)) => V::Choice {
                    index: opts.iter().position(|a| a == s).ok_or(BAD)?,
                    text: s.clone(),
                },
                _ => return Err(BAD.into()),
            };
            m.change(key, t, &val)?;
        }
        edits.push((old.clone(), m))
    }
    host.begin_undo_group("Свойства обозначений");
    let result = update(host, &edits);
    host.end_undo_group();
    result
}

fn end_grids(d: &mut DialogDef) -> C {
    use ocs_plugin_api::dialog::ControlWidth;
    let mut groups = vec![];
    for key in ["st", "et"] {
        let mut rows = vec![];
        for j in (0..ENDS.len()).step_by(5) {
            let mut cells = vec![];
            for (i, &label) in ENDS.iter().enumerate().skip(j).take(5) {
                let id = format!("end_{key}_{i}");
                d.tooltips.insert(id.clone(), label.to_owned());
                cells.push(C::sized(
                    ControlWidth::Fixed(55.),
                    vec![C::ImageButton {
                        id,
                        label: None,
                        svg: draw::end_svg(i, key == "et"),
                        height: Some(25.),
                        action: None,
                    }],
                ));
            }
            rows.push(C::row(cells));
        }
        groups.push(C::column(rows))
    }
    C::row(groups)
}
pub(super) fn end_action(id: &str) -> Option<Values> {
    let (key, n) = id.strip_prefix("end_")?.split_once('_')?;
    if !matches!(key, "st" | "et") {
        return None;
    }
    let i = n.parse::<usize>().ok()?;
    Some(
        [(
            key.to_owned(),
            V::Choice {
                index: i,
                text: ENDS.get(i)?.to_string(),
            },
        )]
        .into(),
    )
}
