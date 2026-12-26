use super::command::strings;
use super::*;
use crate::{
    axis::editor::{button, choice, colors, heading, index},
    form::Values,
};
use ocs_plugin_api::dialog::{
    ControlWidth, DialogControl as C, DialogDef, DialogValue as V, SketchItem as S,
};
use std::collections::HashSet;
const MSG: &str = "Проверьте параметры стиля выноски.";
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
    let k = KINDS[old.slot - 4];
    if k.catalog(doc)? != *old {
        return Err(STALE.into());
    }
    let busy = used(doc, k)?;
    for s in &old.styles {
        if !new.styles.iter().any(|a| catalog::id(a) == catalog::id(s))
            && busy.contains(catalog::id(s))
        {
            return Err("Стиль выноски используется в чертеже.".into());
        }
    }
    for s in &new.styles {
        if old.styles.contains(s) {
            continue;
        }
        catalog::layer(doc, s)?;
        catalog::color(s)?;
        Leader::fresh(doc, k, s)?;
    }
    Ok(())
}
pub(crate) fn refresh(
    doc: &CadDocument,
    pairs: &[(Catalog, Catalog)],
) -> Result<Vec<(u64, serde_json::Value)>, String> {
    let mut result = vec![];
    for (old, new) in pairs
        .iter()
        .filter(|(a, b)| (4..=10).contains(&a.slot) && a.styles != b.styles)
    {
        for s in &new.styles {
            if !old
                .styles
                .iter()
                .any(|a| catalog::id(a) == catalog::id(s) && a != s)
            {
                continue;
            }
            for e in doc.model_space_entities() {
                if let Some(mut m) = read(doc, e) {
                    if m.kind as usize + 1 == old.slot && catalog::id(&m.style) == catalog::id(s) {
                        if doc
                            .layers
                            .get(&e.common().layer)
                            .is_none_or(|l| l.is_locked())
                        {
                            return Err("Слой выноски заблокирован.".into());
                        }
                        m.style = s.clone();
                        m.check()?;
                        result.push((m.handle.value(), m.graphics(None)))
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
    pages: Vec<Result<Page, String>>,
    current: usize,
    fonts: Vec<String>,
    layers: Vec<String>,
}
fn numbers(k: Kind) -> Vec<(&'static str, &'static str, f64, f64)> {
    let mut v = vec![
        ("oh", "Горизонтальное e1, мм", 0., 1000.),
        ("ov", "Вертикальное e2, мм", 0., 1000.),
        ("th", "Высота текста, мм", 0.01, 1000.),
        ("us", "Масштаб", 0.01, 100000.),
    ];
    if k.arrow() {
        v.push(("as", "Размер стрелки, мм", 0.01, 1000.))
    }
    if k == Position {
        v.push(("t2", "Нижняя строка, мм", 0.01, 1000.))
    }
    if k == Comb {
        v.push(("la", "Наклон, °", -180., 180.))
    }
    if k.node() {
        v.push(("on", "Отступ номера, мм", 0., 1000.))
    }
    if k == Cut {
        v.extend([
            ("ho", "Выступ штриха, мм", 0., 1000.),
            ("hl", "Длина штриха, мм", 0.01, 1000.),
            ("ot", "Зазор, мм", 0., 1000.),
            ("ht", "Толщина штриха, мм", 0.01, 1000.),
        ])
    }
    v
}
fn choices(k: Kind) -> Vec<(&'static str, &'static str, &'static [&'static str])> {
    let mut v: Vec<(&str, &str, &[&str])> = vec![("ta", "Выравнивание текста", &ALIGN)];
    if k.arrow() {
        v.push(("at", "Тип символа", &ARROWS))
    }
    if k == Comb {
        v.push(("ls", "Шаг угла наклона", &STEPS))
    }
    if k == Cut {
        v.push(("hp", "Тип штриха", &["Прерывистый", "Непрерывный"]))
    }
    v
}
fn key(k: &str) -> String {
    format!("lead_{k}")
}
impl Editor {
    pub(crate) fn new(host: &dyn HostApi) -> Self {
        let doc = host.document();
        let mut layers = vec![catalog::CURRENT.to_string()];
        layers.extend(
            doc.layers
                .iter()
                .filter(|l| !l.is_locked() && !l.name.contains('|'))
                .map(|l| l.name.clone()),
        );
        let fonts = Font::for_doc(doc).into_iter().map(|f| f.name).collect();
        let pages = KINDS
            .into_iter()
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
            pages,
            current: 0,
            fonts,
            layers,
        }
    }
    pub(crate) fn controls(&self, d: &mut DialogDef) -> C {
        let k = KINDS[self.current];
        let kind = choice(
            "lead_kind",
            "Вид выноски",
            KINDS.iter().map(|k| k.title().to_string()).collect(),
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
                    button("lead_copy", "Создать копию"),
                    button("lead_delete", "Удалить"),
                ]),
                button("lead_default", "По умолчанию"),
                heading("Образец"),
                C::Sketch {
                    id: key("preview"),
                    width: 228.,
                    height: 142.,
                    items: sketch(k, s),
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
        let mut ids = strings(&["nm", "ln", "ts", "ci", "an"]);
        let mut vs = vec![];
        for (name, label, min, max) in numbers(k) {
            ids.push(name.into());
            vs.push(C::Number {
                id: key(name),
                label: label.into(),
                default: number(s, name).unwrap_or_default(),
                min: Some(min),
                max: Some(max),
                step: None,
            });
        }
        // Геометрические отступы читаются из связанного стиля на каждой отрисовке.
        let mut global: Vec<_> = vs.drain(..2).collect();
        if k.node() {
            global.extend(vs.drain(2..));
        }
        for pair in global.chunks(2) {
            right.push(C::row(pair.to_vec()));
        }
        right.push(heading("По умолчанию для новых объектов"));
        for (name, label, opts) in choices(k) {
            ids.push(name.into());
            vs.push(choice(
                &key(name),
                label,
                strings(opts),
                get(name).parse().unwrap_or_default(),
            ));
        }
        vs.push(C::Checkbox {
            id: key("an"),
            label: "Аннотативный".into(),
            default: get("an") == "1",
        });
        for (name, label, list) in [
            ("ts", "Стиль текста", &self.fonts),
            ("ln", "Слой", &self.layers),
        ] {
            let mut list = list.clone();
            if !list.iter().any(|s| s == get(name)) {
                list.push(get(name).into())
            }
            let i = list.iter().position(|v| v == get(name)).unwrap_or_default();
            vs.push(choice(&key(name), label, list, i))
        }
        vs.push(choice(
            "lead_ci",
            "Цвет",
            colors(),
            if get("cm") == "192" {
                0
            } else {
                get("ci").parse().unwrap_or_default()
            },
        ));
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
        d.searchable.extend(["ts", "ln", "ci"].map(key));
        C::column(vec![
            kind,
            C::row(vec![left, C::column(right)]),
            hint(if p.locked() {
                "Встроенный стиль защищён. Создайте копию для изменения параметров."
            } else {
                "Галочкой отмечен стиль для новых выносок."
            }),
        ])
    }
    pub(crate) fn sync(&mut self, v: &Values) -> Result<(), String> {
        let k = KINDS[self.current];
        let Ok(p) = &mut self.pages[self.current] else {
            return Ok(());
        };
        if p.locked() {
            return Ok(());
        }
        let find = |name| v.get(&key(name));
        let (Some(V::Text(name)), Some(V::Bool(an))) = (find("nm"), find("an")) else {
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
        let ci = index(v, "lead_ci")?;
        let mut changes = vec![
            ("nm", name.into()),
            ("an", usize::from(*an).to_string()),
            ("cm", if ci == 0 { "192" } else { "195" }.into()),
            ("ci", if ci == 0 { 256 } else { ci }.to_string()),
        ];
        for name in ["ts", "ln"] {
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
            changes.push((name, i.to_string()))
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
        if id == "lead_kind" {
            let i = index(v, id)?;
            if i >= KINDS.len() {
                return Err(MSG.into());
            }
            self.current = i;
            return Ok(None);
        }
        let p = self.pages[self.current].as_mut().map_err(|e| e.clone())?;
        match id {
            "lead_copy" => p.selected = p.draft.duplicate(p.selected)?,
            "lead_delete" if p.free() => {
                p.draft.styles.remove(p.selected);
                if p.draft.active > p.selected {
                    p.draft.active -= 1
                }
                p.selected = p.draft.active
            }
            "lead_delete" => {
                return Err("Можно удалить только свободный пользовательский стиль.".into())
            }
            "lead_default" => p.draft.active = p.selected,
            "lead_styles" => {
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
                            V::Sketch(sketch(KINDS[self.current], p.raw())),
                        ),
                    ]
                    .into(),
                ))
            }
        }
        Ok(None)
    }
}
fn sketch(k: Kind, s: &str) -> Vec<S> {
    let blue = Some([41, 144, 226]);
    let mut v = vec![];
    let line = |from, to| S::Line {
        from,
        to,
        color: None,
    };
    let h = (number(s, "th").unwrap_or(3.5) * 5.).clamp(7., 35.) as f32;
    let offset = (number(s, "ov").unwrap_or(0.9) * 4.).clamp(0., 14.) as f32;
    if k == Linear {
        v.push(line([25., 62.], [175., 62.]))
    } else {
        if k == Cut {
            if field(s, "hp") == Ok("1") {
                v.push(line([20., 62.], [97., 62.]))
            } else {
                v.push(line([20., 62.], [49., 62.]));
                v.push(line([68., 62.], [97., 62.]));
            }
        } else {
            v.push(line([39., 106.], [90., 62.]));
            if k == Node {
                v.push(S::Arc {
                    center: [27., 116.],
                    radius: 16.,
                    start: 0.,
                    end: 360.,
                    color: blue,
                })
            } else {
                for i in 0..if matches!(k, Comb | Chain) { 3 } else { 1 } {
                    let x = 39. + i as f32 * 22.;
                    let y = if k == Chain {
                        106. - i as f32 * 19.
                    } else {
                        106.
                    };
                    if k == Comb && i != 0 {
                        v.push(line([x, y], [x + 51., 62.]))
                    }
                    v.push(S::Polyline {
                        points: vec![[x, y], [x + 6., y - 10.], [x + 11., y - 6.], [x, y]],
                        closed: true,
                        color: blue,
                    })
                }
            }
        }
        v.push(line([if k == Cut { 107. } else { 90. }, 62.], [204., 62.]));
        if k == Multi {
            v.push(line([90., 62.], [90., 30.]));
            v.push(line([90., 30.], [204., 30.]));
            v.push(S::Text {
                at: [149., 30. - h.min(20.) - offset.min(8.)],
                text: "А2".into(),
                size: h.min(20.),
                color: blue,
            })
        }
    }
    v.push(S::Text {
        at: [if k == Linear { 60. } else { 149. }, 62. - h - offset],
        text: if k.node() { "1 (2)" } else { "А1" }.into(),
        size: h,
        color: blue,
    });
    v
}
