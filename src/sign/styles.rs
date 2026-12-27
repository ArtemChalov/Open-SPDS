fn strings(opts: &[&str]) -> Vec<String> {
    opts.iter().map(|x| x.to_string()).collect()
}
use super::*;
use crate::{
    axis::editor::{button, choice, colors, heading, index},
    form::Values,
};
use ocs_plugin_api::dialog::{
    ControlWidth, DialogControl as C, DialogDef, DialogValue as V, SketchItem as S,
};
use std::collections::HashSet;
const MSG: &str = "Проверьте параметры стиля обозначения.";
fn used(doc: &CadDocument, k: Kind) -> Result<HashSet<String>, String> {
    let mut ids = HashSet::new();
    for obj in doc.objects.values() {
        if let ObjectType::XRecord(r) = obj {
            if !r.name.eq_ignore_ascii_case(k.key())
                || doc
                    .named_objects_dictionary()
                    .is_some_and(|d| d.handle == r.owner)
            {
                continue;
            }
            ids.insert(field(record(r).ok_or(MSG)?, "si")?.to_owned());
        }
    }
    Ok(ids)
}
pub(crate) fn validate(doc: &CadDocument, old: &Catalog, new: &Catalog) -> Result<(), String> {
    let k = by_slot(old.slot).ok_or(BAD)?;
    if k.catalog(doc)? != *old {
        return Err(STALE.into());
    }
    let busy = used(doc, k)?;
    for s in &old.styles {
        if !new.styles.iter().any(|a| catalog::id(a) == catalog::id(s))
            && busy.contains(catalog::id(s))
        {
            return Err("Стиль обозначения используется в чертеже.".into());
        }
    }
    for s in &new.styles {
        if old.styles.contains(s) {
            continue;
        }
        catalog::layer(doc, s)?;
        catalog::color(s)?;
        Sign::fresh(doc, k, s)?;
    }
    Ok(())
}
pub(crate) fn refresh(
    doc: &CadDocument,
    pairs: &[(Catalog, Catalog)],
) -> Result<Vec<(u64, serde_json::Value)>, String> {
    let mut result = vec![];
    let scales = ViewScales::new(doc);
    for (old, new) in pairs
        .iter()
        .filter(|(a, b)| a.slot > 10 && a.styles != b.styles)
    {
        for s in &new.styles {
            if !old
                .styles
                .iter()
                .any(|a| catalog::id(a) == catalog::id(s) && a != s)
            {
                continue;
            }
            for e in crate::frame::paper::layouts(doc) {
                if let Some(mut m) = read(doc, e) {
                    if m.kind.slot() == old.slot && catalog::id(&m.style) == catalog::id(s) {
                        if doc
                            .layers
                            .get(&e.common().layer)
                            .is_none_or(|l| l.is_locked())
                        {
                            return Err("Слой обозначения заблокирован.".into());
                        }
                        m.style = s.clone();
                        m.check()?;
                        result.push((
                            m.handle.value(),
                            m.for_views(None, scales.for_entity(e)).ok_or(MSG)?,
                        ))
                    }
                }
            }
        }
    }
    Ok(result)
}
struct Page {
    before: Catalog,
    draft: Catalog,
    selected: usize,
    busy: HashSet<String>,
}
impl Page {
    fn raw(&self) -> &str {
        &self.draft.styles[self.selected]
    }
    fn locked(&self) -> bool {
        field(self.raw(), "lc") != Ok("0") || catalog::id(self.raw()) == self.draft.slot.to_string()
    }
    fn free(&self) -> bool {
        !self.locked()
            && self.selected != self.draft.active
            && !self.busy.contains(catalog::id(self.raw()))
    }
}
pub(crate) struct Editor {
    kinds: &'static [Kind],
    prefix: &'static str,
    pages: Vec<Result<Page, String>>,
    current: usize,
    fonts: Vec<String>,
    samples: Vec<Font>,
    layers: Vec<String>,
}
fn numbers(k: Kind) -> Vec<(&'static str, &'static str, f64, f64)> {
    let mut v = vec![("us", "Масштаб", 0.01, 100000.)];
    if !k.font_keys().is_empty() {
        v.push(("th", "Высота текста", 0.01, 1000.))
    }
    if matches!(k, Node | Room | Change | Joint) || k.views() {
        v.push(("sh", "Малый текст", 0.01, 1000.))
    }
    if k == Assembly {
        return vec![];
    }
    if k == Weld {
        v.extend(
            connections::DIMS
                .iter()
                .map(|&(_, key, name)| (key, name, 0.01, 10000.)),
        );
        return v;
    }
    if k == Boundary {
        v.extend(
            boundary::PARAMS
                .iter()
                .map(|&(_, key, name, min, max)| (key, name, min, max)),
        );
        return v;
    }
    let dims: &[(&str, &str)] = match k {
        Cut => &[
            ("oh", "Смещение X"),
            ("ov", "Смещение Y"),
            ("m1", "Крайний штрих"),
            ("m2", "Средний штрих"),
            ("al", "Длина стрелки"),
            ("ao", "Отступ стрелки"),
            ("as", "Наконечник"),
            ("tn", "Толщина штриха"),
        ],
        View => &[
            ("al", "Длина стрелки"),
            ("as", "Наконечник"),
            ("oh", "Смещение X"),
            ("ov", "Смещение Y"),
        ],
        Joint => &[
            ("oh", "Отступ по X"),
            ("ov", "Отступ по Y"),
            ("az", "Размер стрелки"),
        ],
        Leg => &[("cl", "Катет")],
        Caption | Boundary | Weld | Assembly => &[],
        Node => &[("dm", "Диаметр")],
        Slope => &[
            ("as", "Стрелка"),
            ("oh", "Гориз. отступ"),
            ("ov", "Верт. отступ"),
        ],
        Fragment => &[
            ("rd", "Скругление"),
            ("ml", "Отступ"),
            ("oh", "Гориз. отступ"),
            ("ov", "Верт. отступ"),
        ],
        Change => &[("ho", "Гориз. отступ"), ("vo", "Верт. отступ")],
        Marker => &[("ms", "Размер")],
        Room => &[
            ("mr", "Радиус"),
            ("ho", "Гориз. отступ"),
            ("vo", "Верт. отступ"),
        ],
        Range => &[("as", "Стрелка"), ("el", "Засечка"), ("pr", "Радиус")],
        End => &[
            ("a1", "Размер А"),
            ("a2", "Размер Б"),
            ("b1", "Доп. размер А"),
            ("b2", "Доп. размер Б"),
        ],
        Break => &[
            ("oh", "Выступ"),
            ("zl", "Поперечный размер"),
            ("zh", "Продольный размер"),
            ("wa", "Отношение длины к высоте волны"),
        ],
        Hole => &[("oa", "Выступ осей")],
    };
    for &(id, label) in dims {
        v.push((
            id,
            label,
            if id == "wa" {
                1.01
            } else if matches!(id, "oh" | "ov" | "ho" | "vo" | "oa" | "ao") {
                0.
            } else {
                0.01
            },
            10000.,
        ))
    }
    if k == Hole {
        v.push(("tr", "Начало резьбы, °", -360., 360.))
    }
    v
}
const JOINT_TEXT: &[(&str, &str)] = &[
    ("gt", "ГОСТ"),
    ("cc", "Количество"),
    ("jn", "Номер шва"),
    ("jc", "Обозначение"),
    ("sm", "Способ сварки"),
    ("cs", "Размер катета"),
    ("js", "Размер шва"),
    ("jz", "Шаг"),
];
fn choices(k: Kind) -> Vec<(&'static str, &'static str, &'static [&'static str])> {
    let digits = &["0", "1", "2", "3", "4", "5", "6", "7", "8"][..];
    match k {
        Joint => vec![
            ("at", "Тип стрелки", connections::TIPS),
            ("cw", "Замкнутый шов", &["Нет", "Да"]),
            ("mj", "Монтажный шов", &["Нет", "Да"]),
        ],
        Weld => vec![("wt", "Тип шва", connections::TYPES)],
        Cut => vec![(
            "ta",
            "Выравнивание",
            &["По правому краю", "По левому краю", "По центру"],
        )],
        Slope => vec![
            ("vt", "Обозначение угла", fields::UNITS),
            ("pr", "Точность", digits),
        ],
        Change => vec![("as", "Угловой шаг", fields::STEPS)],
        Room => vec![
            ("ds", "Разделитель", &[",", "."]),
            ("rm", "Тип маркера", fields::ROOMS),
            ("sb", "Контур", &["Нет", "Да"]),
            ("pr", "Точность", digits),
        ],
        Marker => vec![("sp", "Форма", fields::SHAPES)],
        Hole => vec![("td", "Резьба", &["Нет", "Да"])],
        _ => vec![],
    }
}
fn first(id: &str) -> usize {
    usize::from(matches!(id, "rm" | "sp"))
}

impl Editor {
    pub(crate) fn new(host: &dyn HostApi, views: bool) -> Self {
        let (kinds, prefix) = if views {
            (&VIEWS[..], "view_")
        } else {
            (&KINDS[..], "sign_")
        };
        Self::group(host, kinds, prefix)
    }
    pub(crate) fn connections(host: &dyn HostApi) -> Self {
        Self::group(host, &CONNECTIONS, "conn_")
    }
    pub(crate) fn boundary(host: &dyn HostApi) -> Self {
        Self::group(host, &[Boundary], "boundary_")
    }
    pub(crate) fn breaks(host: &dyn HostApi) -> Self {
        Self::group(host, &[Break], "break_")
    }
    fn group(host: &dyn HostApi, kinds: &'static [Kind], prefix: &'static str) -> Self {
        let doc = host.document();
        let mut layers = vec![catalog::CURRENT.to_string()];
        layers.extend(
            doc.layers
                .iter()
                .filter(|l| !l.is_locked() && !l.name.contains('|'))
                .map(|l| l.name.clone()),
        );
        let samples = Font::for_doc(doc);
        let fonts = samples.iter().map(|f| f.name.clone()).collect();
        let pages = kinds
            .iter()
            .copied()
            .map(|k| {
                let c = k.catalog(doc)?;
                Ok(Page {
                    selected: c.active,
                    before: c.clone(),
                    draft: c,
                    busy: used(doc, k)?,
                })
            })
            .collect();
        Self {
            kinds,
            prefix,
            pages,
            current: 0,
            fonts,
            samples,
            layers,
        }
    }
    pub(crate) fn controls(&self, d: &mut DialogDef) -> C {
        let prefix = self.prefix;
        let key = |key: &str| format!("{prefix}{key}");
        let k = self.kinds[self.current];
        let kind = choice(
            &key("kind"),
            "Вид обозначения",
            self.kinds.iter().map(|k| k.title().to_string()).collect(),
            self.current,
        );
        let hint = |s: &str| C::Label {
            id: key("hint"),
            text: s.into(),
            align_h: None,
        };
        let p = match &self.pages[self.current] {
            Ok(p) => p,
            Err(e) => return C::column(vec![kind, hint(e)]),
        };
        let s = p.raw();
        let get = |key| field(s, key).unwrap_or_default();
        let mut names = p.draft.names();
        names[p.draft.active].insert_str(0, "✓  ");
        let left = C::sized(
            ControlWidth::Fixed(240.),
            vec![
                heading("Стили чертежа"),
                C::ListBox {
                    id: key("styles"),
                    label: String::new(),
                    options: names,
                    default_selected: vec![p.selected],
                    multi_select: false,
                    height: Some(137.),
                },
                C::row(vec![
                    button(&key("copy"), "Создать копию"),
                    button(&key("delete"), "Удалить"),
                ]),
                button(&key("default"), "По умолчанию"),
                heading("Образец"),
                C::Sketch {
                    id: key("preview"),
                    width: 228.,
                    height: 142.,
                    items: sketch(k, s, &self.samples),
                },
            ],
        );
        let mut right = vec![
            heading("Глобальные параметры"),
            C::Text {
                id: key("nm"),
                label: "Имя".into(),
                default: catalog::name(s).into(),
            },
        ];
        let mut ids = strings(&["nm", "ln", "bl", "ts", "ci", "an"]);
        let mut global = vec![];
        let mut vs = vec![];
        for (name, label, min, max) in numbers(k) {
            ids.push(name.into());
            let target = if !matches!(k, Boundary | Weld)
                && matches!(
                    name,
                    "oh" | "ov"
                        | "ho"
                        | "vo"
                        | "mr"
                        | "oa"
                        | "tr"
                        | "ml"
                        | "as"
                        | "el"
                        | "al"
                        | "ao"
                        | "wa"
                        | "zh"
                        | "zl"
                        | "tn"
                        | "m1"
                        | "m2"
                )
                || k == Range
            {
                &mut global
            } else {
                &mut vs
            };
            target.push(C::Number {
                id: key(name),
                label: label.into(),
                default: number(s, name).unwrap_or_default(),
                min: Some(min),
                max: Some(max),
                step: None,
            });
        }
        for (name, label, opts) in choices(k) {
            ids.push(name.into());
            if name == "ds" {
                let i = opts
                    .iter()
                    .position(|v| *v == get(name))
                    .unwrap_or_default();
                global.push(choice(&key(name), label, strings(opts), i));
                continue;
            }
            vs.push(choice(
                &key(name),
                label,
                strings(opts),
                get(name)
                    .parse::<usize>()
                    .unwrap_or_default()
                    .saturating_sub(first(name)),
            ));
        }
        if k == Joint {
            for &(name, label) in JOINT_TEXT {
                ids.push(name.into());
                vs.push(C::Text {
                    id: key(name),
                    label: label.into(),
                    default: get(name).into(),
                });
            }
        }
        if !matches!(k, Leg | Assembly) {
            vs.push(C::Checkbox {
                id: key("an"),
                label: "Аннотативный".into(),
                default: get("an") == "1",
            });
        }
        for (name, label, list) in [
            ("ts", "Стиль текста", &self.fonts),
            ("ln", "Слой", &self.layers),
            ("bl", "Слой контура", &self.layers),
        ] {
            if (k == Boundary && name == "ts") || field(s, name).is_err() {
                continue;
            }
            let mut list = list.clone();
            if !list.iter().any(|s| s == get(name)) {
                list.push(get(name).into())
            }
            let i = list.iter().position(|v| v == get(name)).unwrap_or_default();
            vs.push(choice(&key(name), label, list, i))
        }
        vs.push(choice(
            &key("ci"),
            "Цвет",
            colors(),
            if get("cm") == "192" {
                0
            } else {
                get("ci").parse().unwrap_or_default()
            },
        ));
        for pair in global.chunks(2) {
            right.push(C::row(pair.to_vec()))
        }
        right.push(heading("По умолчанию для новых объектов"));
        for pair in vs.chunks(2) {
            right.push(C::row(pair.to_vec()))
        }
        if p.locked() {
            d.disabled.extend(ids.iter().map(|s| key(s)))
        }
        if !p.free() {
            d.disabled.push(key("delete"))
        }
        if p.selected == p.draft.active {
            d.disabled.push(key("default"))
        }
        d.searchable.extend(
            ["ts", "ln", "bl", "ci"]
                .into_iter()
                .filter(|name| k != Boundary || *name != "ts")
                .map(key),
        );
        C::column(vec![
            kind,
            C::row(vec![left, C::column(right)]),
            hint(if p.locked() {
                "Встроенный стиль защищён. Создайте копию для изменения параметров."
            } else {
                "Галочкой отмечен стиль для новых обозначений."
            }),
        ])
    }
    pub(crate) fn sync(&mut self, v: &Values) -> Result<(), String> {
        let prefix = self.prefix;
        let key = |key: &str| format!("{prefix}{key}");
        let k = self.kinds[self.current];
        let Ok(p) = &mut self.pages[self.current] else {
            return Ok(());
        };
        if p.locked() {
            return Ok(());
        }
        let find = |name| v.get(&key(name));
        let Some(V::Text(name)) = find("nm") else {
            return Err(MSG.into());
        };
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 64
            || p.draft.styles.iter().enumerate().any(|(i, s)| {
                i != p.selected && catalog::name(s).to_lowercase() == name.to_lowercase()
            })
        {
            return Err("Задайте уникальное имя стиля длиной до 64 знаков.".into());
        }
        let ci = index(v, &key("ci"))?;
        let mut changes = vec![
            ("nm", name.into()),
            ("cm", if ci == 0 { "192" } else { "195" }.into()),
            ("ci", if ci == 0 { 256 } else { ci }.to_string()),
        ];
        if !matches!(k, Leg | Assembly) {
            let Some(V::Bool(an)) = find("an") else {
                return Err(MSG.into());
            };
            changes.push(("an", usize::from(*an).to_string()));
        }
        for name in ["ts", "ln", "bl"] {
            if (k == Boundary && name == "ts") || field(p.raw(), name).is_err() {
                continue;
            }
            let Some(V::Choice { text, .. }) = find(name) else {
                return Err(MSG.into());
            };
            changes.push((name, text.clone()))
        }
        for (name, label, min, max) in numbers(k) {
            let Some(V::Number(n)) = find(name) else {
                return Err(MSG.into());
            };
            if !(min..=max).contains(n) {
                return Err(format!("Проверьте поле «{label}»."));
            }
            if number(p.raw(), name)? != *n {
                changes.push((name, n.to_string()))
            }
        }
        for (name, _, opts) in choices(k) {
            let i = index(v, &key(name))?;
            if i >= opts.len() {
                return Err(MSG.into());
            }
            changes.push((
                name,
                if name == "ds" {
                    opts[i].to_owned()
                } else {
                    (i + first(name)).to_string()
                },
            ))
        }
        if k == Joint {
            for &(name, label) in JOINT_TEXT {
                let Some(V::Text(value)) = find(name) else {
                    return Err(MSG.into());
                };
                if value.len() > 4096 || value.contains('|') || value.chars().any(char::is_control)
                {
                    return Err(format!("Проверьте поле «{label}»."));
                }
                changes.push((name, value.clone()));
            }
        }
        p.draft.styles[p.selected] = patch(p.raw(), &changes)?;
        Ok(())
    }
    pub(crate) fn pairs(&self) -> Vec<(Catalog, Catalog)> {
        self.pages
            .iter()
            .flatten()
            .filter(|p| p.before != p.draft)
            .map(|p| (p.before.clone(), p.draft.clone()))
            .collect()
    }
    pub(crate) fn action(&mut self, id: &str, v: &Values) -> Result<Option<Values>, String> {
        let prefix = self.prefix;
        let key = |key: &str| format!("{prefix}{key}");
        let action = id.strip_prefix(prefix).ok_or(MSG)?;
        if action == "kind" {
            let i = index(v, id)?;
            if i >= self.kinds.len() {
                return Err(MSG.into());
            }
            self.current = i;
            return Ok(None);
        }
        let p = self.pages[self.current].as_mut().map_err(|e| e.clone())?;
        match action {
            "copy" => p.selected = p.draft.duplicate(p.selected)?,
            "delete" if p.free() => {
                p.draft.styles.remove(p.selected);
                if p.draft.active > p.selected {
                    p.draft.active -= 1
                }
                p.selected = p.draft.active
            }
            "delete" => return Err("Можно удалить только свободный пользовательский стиль.".into()),
            "default" => p.draft.active = p.selected,
            "styles" => {
                let i = index(v, id)?;
                if i >= p.draft.styles.len() {
                    return Err(MSG.into());
                }
                p.selected = i
            }
            _ => {
                return Ok(Some(
                    [
                        (key("hint"), V::Text(String::new())),
                        (
                            key("preview"),
                            V::Sketch(sketch(self.kinds[self.current], p.raw(), &self.samples)),
                        ),
                    ]
                    .into(),
                ))
            }
        }
        Ok(None)
    }
}

// Образец использует геометрию, начертание и текстовые метрики команды.
fn sketch(k: Kind, s: &str, fonts: &[Font]) -> Vec<S> {
    let Ok(mut m) = Sign::from_style(k, s, fonts, 1.) else {
        return vec![];
    };
    if CONNECTIONS.contains(&k) {
        return m.connection_preview(228., 142.);
    }
    if k == Boundary {
        return m.boundary_samples();
    }
    let o = P(0., 0.);
    m.path = match k {
        Cut => Path::new(vec![o, X * 20., P(20., 12.), P(44., 12.)], false),
        Room => Path::new(vec![o, P(50., 0.), P(50., 40.), P(0., 40.)], true),
        Range => Path::new(vec![X * (-15.), o, X * 15.], false),
        Fragment | End | Break => Path::new(vec![o, X * 50.], false),
        Change => Path::new(vec![o, m.revision_point(o, P(12., 9.))], false),
        Slope => Path::new(vec![o, P(45., 15.)], false),
        _ => Path::new(vec![o, X], false),
    };
    m.resize();
    let setup = match k {
        Break => m
            .set("hh", 12)
            .and_then(|_| m.set("hl", 50))
            .and_then(|_| m.set("fl", 2)),
        Cut => m.set("sm", "1").and_then(|_| m.set("sh", "2")),
        Caption => m.set("v2", 1).and_then(|_| m.set("sh", "2")),
        View => m.set("sh", "2"),
        Room => m.place(P(14., 8.)),
        Slope => m.place(P(13., 20.)),
        Fragment => m.set("fv", "Фрагмент").and_then(|_| m.place(P(25., 11.))),
        End => m.set("st", 1).and_then(|_| m.set("et", 12)),
        Node => m.set("sn", "2"),
        Change => m.set("nt", "3"),
        _ => Ok(()),
    };
    if setup.is_err() || m.check().is_err() {
        return vec![];
    }
    m.sketch(228., 142.)
}
