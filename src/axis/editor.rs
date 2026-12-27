//! Редактор работает с черновиком. Весь каталог записывается только по ОК.
use super::{
    catalog::{self, get, id, name, Catalog},
    *,
};
use crate::form::{self, Values};
use ocs_plugin_api::{
    dialog::{
        ControlWidth, DialogActionResponse as Reply, DialogControl as C, DialogDef, DialogEvent,
        DialogValue as V, SketchItem as S, TextStyle,
    },
    host::document::acadrust::types::Color,
};
use std::collections::HashSet;
const FIELDS: [(&str, &str, f64, f64); 11] = [
    ("rd", "Радиус маркера, мм", 0.01, 1000.),
    ("as", "Стрелка, мм", 0.01, 1000.),
    ("th", "Высота текста, мм", 0.01, 1000.),
    ("us", "Масштаб", 0.01, 100000.),
    ("fb", "Выступ в начале, мм", 0., 10000.),
    ("fe", "В конце, мм", 0., 10000.),
    ("ib", "Излом в начале, мм", 0., 10000.),
    ("ie", "В конце, мм", 0., 10000.),
    ("a1", "Угол в начале, °", -45., 45.),
    ("a2", "В конце, °", -45., 45.),
    ("f0", "Отступ маркера ориентации, мм", 0., 10000.),
];
pub(crate) struct Editor {
    before: Catalog,
    grids: [Result<grid::styles::editor::Editor, String>; 2],
    draft: Catalog,
    selected: usize,
    leaders: crate::leader::styles::Editor,
    signs: crate::sign::styles::Editor,
    views: crate::sign::styles::Editor,
    connections: crate::sign::styles::Editor,
    boundary: crate::sign::styles::Editor,
    breaks: crate::sign::styles::Editor,
    formats: crate::frame::styles::Editor,
    used: HashSet<String>,
    fonts: Vec<String>,
    layers: Vec<String>,
}

pub(crate) struct Changes(Vec<(Catalog, Catalog)>);
impl Changes {
    pub(crate) fn save(self, host: &mut dyn HostApi) -> Result<(), String> {
        catalog::save(host, &self.0)
    }
}
pub(crate) fn heading(text: &str) -> C {
    C::StyledText {
        text: text.into(),
        style: TextStyle::Strong,
        align_h: None,
    }
}
pub(crate) fn button(id: &str, label: &str) -> C {
    C::Button {
        id: id.into(),
        label: label.into(),
        action: None,
        align_h: None,
        width: None,
    }
}
pub(crate) fn choice(id: &str, label: &str, options: Vec<String>, default_index: usize) -> C {
    C::Choice {
        id: id.into(),
        label: label.into(),
        options,
        default_index,
    }
}
pub(crate) fn colors() -> Vec<String> {
    let mut list = vec!["По слою".into()];
    for i in 1..=255 {
        list.push(match i {
            1 => "1 · Красный".into(),
            2 => "2 · Жёлтый".into(),
            3 => "3 · Зелёный".into(),
            4 => "4 · Голубой".into(),
            5 => "5 · Синий".into(),
            6 => "6 · Пурпурный".into(),
            7 => "7 · Белый / чёрный".into(),
            _ => format!("{i} · ACI"),
        })
    }
    list
}
pub(crate) fn index(values: &Values, k: &str) -> Result<usize, String> {
    match values.get(k) {
        Some(V::Choice { index, .. }) => Ok(*index),
        _ => Err(INVALID.into()),
    }
}
impl Editor {
    pub(crate) fn new(host: &dyn HostApi) -> Result<Self, String> {
        let doc = host.document();
        let before = Catalog::load(doc)?;
        let mut layers = vec![catalog::CURRENT.into()];
        layers.extend(
            doc.layers
                .iter()
                .filter(|l| !l.is_locked() && !l.name.contains('|'))
                .map(|l| l.name.clone()),
        );
        let mut fonts: Vec<_> = Font::choices(host).into_iter().map(|f| f.name).collect();
        for s in &before.styles {
            for (key, label, min, max) in FIELDS {
                if !(min..=max).contains(&number(s, key).map_err(|_| INVALID)?) {
                    return Err(format!(
                        "Стиль «{}» содержит неподдерживаемое значение «{label}».",
                        name(s)
                    ));
                }
            }
            catalog::color(s)?;
            for (key, options) in [("ln", &mut layers), ("ts", &mut fonts)] {
                let value = get(s, key)?.to_string();
                if !options.contains(&value) {
                    options.push(value)
                }
            }
            if !matches!(get(s, "an")?, "0" | "1") {
                return Err(INVALID.into());
            }
        }
        Ok(Self {
            leaders: crate::leader::styles::Editor::new(host),
            signs: crate::sign::styles::Editor::new(host, false),
            views: crate::sign::styles::Editor::new(host, true),
            breaks: crate::sign::styles::Editor::breaks(host),
            connections: crate::sign::styles::Editor::connections(host),
            boundary: crate::sign::styles::Editor::boundary(host),
            formats: crate::frame::styles::Editor::new(doc, layers.clone(), fonts.clone()),
            grids: [false, true]
                .map(|polar| grid::styles::editor::Editor::new(doc, polar, &before)),
            draft: before.clone(),
            selected: before.active,
            before,
            used: catalog::used(doc)?,
            fonts,
            layers,
        })
    }
    fn raw(&self) -> &str {
        &self.draft.styles[self.selected]
    }
    fn locked(&self) -> bool {
        id(self.raw()) == "1" || get(self.raw(), "lc") != Ok("0")
    }
    fn removable(&self) -> bool {
        !self.locked()
            && self.draft.active != self.selected
            && !self.used.contains(id(self.raw()))
            && self.grids.iter().all(|result| {
                result.as_ref().is_ok_and(|g| {
                    g.draft
                        .styles
                        .iter()
                        .all(|s| get(s, "as") != Ok(id(self.raw())))
                })
            })
    }
    pub(crate) fn dialog(&self) -> DialogDef {
        let s = self.raw();
        let options = self
            .draft
            .styles
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if i == self.draft.active {
                    format!("✓  {}", name(s))
                } else {
                    name(s).to_owned()
                }
            })
            .collect();
        let left = C::sized(
            ControlWidth::Fixed(238.),
            vec![
                heading("Отдельная ось"),
                C::ListBox {
                    id: "styles".into(),
                    label: String::new(),
                    options,
                    default_selected: vec![self.selected],
                    multi_select: false,
                    height: Some(152.),
                },
                C::row(vec![
                    button("copy", "Создать копию"),
                    button("delete", "Удалить"),
                ]),
                button("default", "По умолчанию"),
                heading("Образец"),
                C::Sketch {
                    id: "preview".into(),
                    width: 224.,
                    height: 118.,
                    items: sketch(s),
                },
            ],
        );
        let num = |idx: usize| {
            let (key, label, min, max) = FIELDS[idx];
            C::Number {
                id: key.into(),
                label: label.into(),
                default: number(s, key).unwrap(),
                min: Some(min),
                max: Some(max),
                step: None,
            }
        };
        let row = |i| C::row(vec![num(i), num(i + 1)]);
        let table = |key: &str, label: &str, options: &Vec<String>| {
            let value = get(s, key).unwrap();
            choice(
                key,
                label,
                options.clone(),
                options.iter().position(|v| v == value).unwrap(),
            )
        };
        let ci = match catalog::color(s) {
            Ok(ObjectColor::Index(i)) => i as usize,
            _ => 0,
        };
        let right = C::sized(
            ControlWidth::Fill(1),
            vec![
                heading("Глобальные параметры"),
                C::Text {
                    id: "nm".into(),
                    label: "Имя".into(),
                    default: name(s).into(),
                },
                row(0),
                heading("По умолчанию для новых осей"),
                C::row(vec![
                    table("ln", "Слой", &self.layers),
                    choice("ci", "Цвет", colors(), ci),
                ]),
                table("ts", "Стиль текста", &self.fonts),
                row(2),
                C::Checkbox {
                    id: "an".into(),
                    label: "Аннотативный".into(),
                    default: get(s, "an") == Ok("1"),
                },
                row(4),
                row(6),
                row(8),
                num(10),
            ],
        );
        let mut form = DialogDef::new("Редактор стилей")
            .with_control(C::row(vec![left, right]))
            .searchable("ci")
            .searchable("ts")
            .searchable("ln")
            .tooltip("copy", "Новый стиль на основе выбранного")
            .tooltip(
                "default",
                "Использовать при построении новых осей в этом чертеже",
            )
            .tooltip(
                "delete",
                "Можно удалить только свободный пользовательский стиль",
            )
            .tooltip(
                "f0",
                "Сохраняется для СПДС.NET. Одиночная ось без маркера ориентации его не показывает.",
            );
        if self.selected == self.draft.active {
            form = form.disabled("default")
        }
        if !self.removable() {
            form = form.disabled("delete")
        }
        let hint = if self.locked() {
            for k in FIELDS
                .iter()
                .map(|f| f.0)
                .chain(["nm", "ts", "an", "ln", "ci"])
            {
                form = form.disabled(k)
            }
            "Встроенный стиль защищён. Создайте копию для изменения параметров."
        } else {
            "Галочкой отмечен стиль по умолчанию. ОК сохранит изменения в чертеже."
        };
        form::checked(form, hint)
    }
    fn parse(&self, v: &Values) -> Result<String, String> {
        let s = self.raw();
        if self.locked() {
            return Ok(s.into());
        }
        let (Some(V::Text(label)), Some(V::Bool(an))) = (v.get("nm"), v.get("an")) else {
            return Err(INVALID.into());
        };
        let label = label.trim();
        if label.is_empty()
            || label.chars().count() > 64
            || label.contains('|')
            || label.chars().any(char::is_control)
        {
            return Err("Введите имя стиля до 64 знаков без | и переносов строк.".into());
        }
        if self.draft.styles.iter().any(|other| {
            id(other) != id(s) && name(other).trim().to_lowercase() == label.to_lowercase()
        }) {
            return Err("Такое имя стиля уже есть в чертеже.".into());
        }
        let ci = index(v, "ci")?;
        if ci > 255 {
            return Err(INVALID.into());
        }
        let mut changes = vec![
            ("nm", label.into()),
            ("an", u8::from(*an).to_string()),
            (
                "ln",
                self.layers.get(index(v, "ln")?).ok_or(INVALID)?.clone(),
            ),
            (
                "ts",
                self.fonts.get(index(v, "ts")?).ok_or(INVALID)?.clone(),
            ),
            ("cm", if ci == 0 { "192" } else { "195" }.into()),
            ("ci", if ci == 0 { 256 } else { ci }.to_string()),
        ];
        for (k, label, min, max) in FIELDS {
            let Some(V::Number(n)) = v.get(k) else {
                return Err(format!("Введите число в поле «{label}»."));
            };
            if !(min..=max).contains(n) {
                return Err(format!("«{label}» должно быть от {min} до {max}."));
            }
            if *n != number(s, k)? {
                changes.push((k, n.to_string()))
            }
        }
        patch(s, &changes)
    }
    pub(crate) fn grid_page(&self, i: usize, form: &mut DialogDef) -> Result<C, String> {
        let grid = self.grids[i].as_ref().map_err(Clone::clone)?;
        Ok(grid.controls(form, &self.draft))
    }
    fn sync_grids(&mut self, v: &Values) -> Result<(), (usize, String)> {
        self.leaders.sync(v).map_err(|err| (4, err))?;
        self.views.sync(v).map_err(|err| (6, err))?;
        self.connections.sync(v).map_err(|err| (10, err))?;
        self.boundary.sync(v).map_err(|err| (9, err))?;
        self.breaks.sync(v).map_err(|err| (7, err))?;
        self.formats.sync(v).map_err(|err| (8, err))?;
        self.signs.sync(v).map_err(|err| (5, err))?;
        for (i, result) in self.grids.iter_mut().enumerate() {
            if let Ok(grid) = result {
                grid.sync(v, &self.draft).map_err(|e| (i + 2, e))?;
            }
        }
        Ok(())
    }
    pub(crate) fn changes(&mut self, v: &Values) -> Result<Option<Changes>, (usize, String)> {
        self.sync_grids(v)?;
        let mut after = self.draft.clone();
        after.styles[self.selected] = self.parse(v).map_err(|e| (0, e))?;
        let mut pairs = vec![(self.before.clone(), after)];
        for g in self.grids.iter().flatten() {
            pairs.push((g.before.clone(), g.draft.clone()))
        }
        pairs.extend(self.leaders.pairs());
        pairs.extend(self.signs.pairs());
        pairs.extend(self.views.pairs());
        pairs.extend(self.breaks.pairs());
        pairs.extend(self.boundary.pairs());
        pairs.extend(self.connections.pairs());
        pairs.extend(self.formats.pairs());
        Ok(pairs.iter().any(|(a, b)| a != b).then_some(Changes(pairs)))
    }
    pub(crate) fn leader_page(&self, d: &mut DialogDef) -> C {
        self.leaders.controls(d)
    }
    pub(crate) fn leader_action(
        &mut self,
        e: &DialogEvent,
    ) -> Result<Option<Reply>, (usize, String)> {
        let v = &e.current_values;
        self.draft.styles[self.selected] = self.parse(v).map_err(|err| (0, err))?;
        self.sync_grids(v)?;
        self.leaders
            .action(&e.control_id, v)
            .map(|update| update.map(Reply::UpdateValues))
            .map_err(|err| (4, err))
    }
    pub(crate) fn format_page(&self) -> C {
        self.formats.controls()
    }
    pub(crate) fn format_action(&mut self, e: &DialogEvent) -> Result<(), (usize, String)> {
        let v = &e.current_values;
        self.draft.styles[self.selected] = self.parse(v).map_err(|e| (0, e))?;
        self.sync_grids(v)?;
        self.formats.action(&e.control_id, v).map_err(|e| (8, e))
    }
    pub(crate) fn connections_page(&self, d: &mut DialogDef) -> C {
        self.connections.controls(d)
    }
    pub(crate) fn boundary_page(&self, d: &mut DialogDef) -> C {
        self.boundary.controls(d)
    }
    pub(crate) fn break_page(&self, d: &mut DialogDef) -> C {
        self.breaks.controls(d)
    }
    pub(crate) fn view_page(&self, d: &mut DialogDef) -> C {
        self.views.controls(d)
    }
    pub(crate) fn sign_page(&self, d: &mut DialogDef) -> C {
        self.signs.controls(d)
    }
    pub(crate) fn sign_action(
        &mut self,
        e: &DialogEvent,
    ) -> Result<Option<Reply>, (usize, String)> {
        let v = &e.current_values;
        self.draft.styles[self.selected] = self.parse(v).map_err(|err| (0, err))?;
        self.sync_grids(v)?;
        let (tab, editor) = if e.control_id.starts_with("conn_") {
            (10, &mut self.connections)
        } else if e.control_id.starts_with("boundary_") {
            (9, &mut self.boundary)
        } else if e.control_id.starts_with("break_") {
            (7, &mut self.breaks)
        } else if e.control_id.starts_with("view_") {
            (6, &mut self.views)
        } else {
            (5, &mut self.signs)
        };
        editor
            .action(&e.control_id, v)
            .map(|update| update.map(Reply::UpdateValues))
            .map_err(|err| (tab, err))
    }
    pub(crate) fn grid_action(
        &mut self,
        i: usize,
        e: &DialogEvent,
    ) -> Result<Option<Reply>, (usize, String)> {
        let v = &e.current_values;
        self.draft.styles[self.selected] = self.parse(v).map_err(|e| (0, e))?;
        self.sync_grids(v)?;
        let Ok(grid) = &mut self.grids[i] else {
            return Ok(Some(Reply::None));
        };
        let k = e.control_id.strip_prefix(grid.prefix).unwrap_or_default();
        grid.action(k, v)
            .map(|update| update.map(Reply::UpdateValues))
            .map_err(|e| (i + 2, e))
    }
    fn handle(&mut self, e: &DialogEvent) -> Result<Option<Reply>, String> {
        let v = &e.current_values;
        let key = e.control_id.as_str();
        if key == "delete" && self.removable() {
            self.draft.styles.remove(self.selected);
            if self.draft.active > self.selected {
                self.draft.active -= 1;
            }
            self.selected = self.draft.active;
        } else {
            let s = self.parse(v)?;
            if !matches!(key, "copy" | "default" | "styles") {
                return Ok(Some(Reply::UpdateValues(
                    [
                        (form::HINT.into(), V::Text(String::new())),
                        ("preview".into(), V::Sketch(sketch(&s))),
                    ]
                    .into(),
                )));
            }
            self.draft.styles[self.selected] = s;
            match key {
                "copy" => self.selected = self.draft.duplicate(self.selected)?,
                "default" => self.draft.active = self.selected,
                "styles" => {
                    let i = index(v, "styles")?;
                    if i < self.draft.styles.len() {
                        self.selected = i
                    }
                }
                _ => unreachable!(),
            }
        }
        Ok(None)
    }
    // None означает, что после выбора стиля нужно заново собрать вкладки.
    pub(crate) fn action(&mut self, e: &DialogEvent) -> Option<Reply> {
        if let Err((page, message)) = self.sync_grids(&e.current_values) {
            return Some(crate::styles::page_error(page, message));
        }
        match self.handle(e) {
            Ok(reply) => reply,
            Err(error) => Some(Reply::UpdateValues(
                [
                    (form::HINT.into(), V::Text(error)),
                    (
                        "styles".into(),
                        V::Choice {
                            index: self.selected,
                            text: name(self.raw()).to_owned(),
                        },
                    ),
                ]
                .into(),
            )),
        }
    }
}

// Образец с двумя маркерами в координатах диалога, Y направлена вниз.
fn sketch(s: &str) -> Vec<S> {
    let n = |k| number(s, k).unwrap_or_default() as f32;
    let color = match catalog::color(s) {
        Ok(ObjectColor::Index(i)) => Color::from_index(i as i16).rgb().map(|(r, g, b)| [r, g, b]),
        _ => None,
    };
    let r = n("rd");
    let reach = |k, a| n(k).max(r * n(a).to_radians().cos());
    let left = n("fb") + reach("ib", "a1");
    let right = n("fe") + reach("ie", "a2");
    let scale = (200. / (60. + left + right + 2. * r)).min(50. / (r + n("ib").max(n("ie")).max(r)));
    let mid = 112. + (left - right) * 0.5 * scale;
    let radius = r * scale;
    let size = (n("th") * scale * 1.35).clamp(7., 32.);
    let mut items = vec![];
    for (dx, end, length, angle) in [(-1., "fb", "ib", "a1"), (1., "fe", "ie", "a2")] {
        let d = dx * scale;
        let bend = [mid + d * (30. + n(end)), 59.];
        let center = [
            bend[0] + d * reach(length, angle),
            59. - d * reach(length, angle) * n(angle).to_radians().tan(),
        ];
        let from = [mid + d * 4., 59.];
        let a = n(angle).to_radians();
        let k = radius.min((center[0] - from[0]).abs());
        let tangent = [center[0] - dx * k * a.cos(), center[1] + dx * k * a.sin()];
        let mut points = vec![from];
        if dx * (tangent[0] - bend[0]) > 0. {
            points.push(bend)
        }
        points.push(tangent);
        items.push(S::Polyline {
            points,
            closed: false,
            color,
        });
        items.push(S::Arc {
            center,
            radius,
            start: 0.,
            end: 360.,
            color,
        });
        items.push(S::Text {
            at: [center[0] - size * 0.29, center[1] - size * 0.58],
            text: "1".into(),
            size,
            color,
        });
    }
    items.push(S::Line {
        from: [mid - 2. * scale, 59.],
        to: [mid + 2. * scale, 59.],
        color,
    });
    items
}
