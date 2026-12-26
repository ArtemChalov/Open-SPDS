//! Каталог стилей массива. dt и dma — десятичные дескрипторы DIMSTYLE,
//! тогда как dst и dsr в полилинии — имена в том же чертеже.
use super::*;
use catalog::{get, id, name, Catalog, CURRENT};
use std::collections::HashSet;
pub(in crate::axis) mod editor;
const BAD: &str = "Не удалось прочитать параметры стиля массива. Проверьте ссылки в DWG.";

pub(in crate::axis) fn load(doc: &CadDocument, polar: bool) -> Result<Catalog, String> {
    let std = doc
        .dim_styles
        .get("Standard")
        .or_else(|| doc.dim_styles.iter().next())
        .ok_or("Нет размерного стиля.")?;
    let linear = doc.dim_styles.get("SPDS_mm").unwrap_or(std);
    let slot = if polar { 3 } else { 2 };
    let angle = if polar { "ma3" } else { "mo3" };
    let mut base = format!(
        "tp{}|id{slot}|nm{}|md3|{angle}|da1|dc1|as1|dt{}|ln*Текущий*|lc1|cm192|ci256|an1|us1|",
        slot + 34,
        title(polar),
        linear.handle.value()
    );
    let dist = "dfa20|dfd20|dpa7|dpd7|";
    let props = "dml*Текущий*|dmc192|dmi256|";
    if polar {
        base += &format!("{dist}{props}dma{}|", std.handle.value())
    } else {
        base += props;
        base += dist
    }
    Catalog::load_slot(doc, slot, &base)
}
pub(in crate::axis) fn used(doc: &CadDocument, polar: bool) -> Result<HashSet<String>, String> {
    let mut ids = HashSet::new();
    for obj in doc.objects.values() {
        if let ObjectType::XRecord(r) = obj {
            if r.name
                .eq_ignore_ascii_case(if polar { POLAR } else { RECT })
            {
                let head = record(r)
                    .ok_or(BAD)?
                    .split('|')
                    .next()
                    .ok_or(BAD)?
                    .replace('!', "|");
                ids.insert(get(&head, "sti")?.to_owned());
            }
        }
    }
    Ok(ids)
}
fn dim_name<'a>(doc: &'a CadDocument, s: &str, k: &str) -> Result<&'a str, String> {
    let h = get(s, k)?.parse::<u64>().map_err(|_| BAD)?;
    doc.dim_styles
        .iter()
        .find(|d| d.handle.value() == h && !d.name.contains(['!', '|']))
        .map(|d| d.name.as_str())
        .ok_or_else(|| format!("Размерный стиль {h} не найден."))
}
pub(super) fn layer(doc: &CadDocument, s: &str, k: &str) -> Result<String, String> {
    let v = get(s, k)?;
    let v = if v == CURRENT {
        &doc.header.current_layer_name
    } else {
        v
    };
    if doc.layers.get(v).is_none_or(|l| l.is_locked()) || v.contains(['!', '|']) {
        return Err(format!("Слой «{v}» отсутствует или заблокирован."));
    }
    Ok(v.to_owned())
}
pub(super) fn color(s: &str, method: &str, index: &str) -> Result<usize, String> {
    match (get(s, method)?, get(s, index)?.parse::<usize>()) {
        ("192", Ok(256)) => Ok(0),
        ("195", Ok(i @ 1..=255)) => Ok(i),
        _ => Err(BAD.into()),
    }
}
const NUMBERS: [(&str, &str, f64, f64); 7] = [
    ("md", "Мин. расстояние s2, мм", 0., 10000.),
    ("ma", "Мин. угол, °", 0., 360.),
    ("us", "Масштаб", 0.01, 100000.),
    ("dfa", "Отступ буквенных e, мм", 0., 10000.),
    ("dfd", "Отступ цифровых s, мм", 0., 10000.),
    ("dpa", "Шаг буквенных e1, мм", 0., 10000.),
    ("dpd", "Шаг цифровых s1, мм", 0., 10000.),
];
pub(in crate::axis) fn validate(
    doc: &CadDocument,
    s: &str,
    polar: bool,
    axes: &Catalog,
) -> Result<(), String> {
    if !axes.styles.iter().any(|a| Ok(id(a)) == get(s, "as")) {
        return Err("Нет стиля отдельной оси.".into());
    }
    for (k, _, lo, hi) in NUMBERS {
        if (polar || k != "ma") && !(lo..=hi).contains(&number(s, k)?) {
            return Err(BAD.into());
        }
    }
    for k in ["an", "da", "dc", "lc"] {
        if !matches!(get(s, k)?, "0" | "1") {
            return Err(BAD.into());
        }
    }
    dim_name(doc, s, "dt")?;
    if polar {
        dim_name(doc, s, "dma")?;
    }
    for k in ["ln", "dml"] {
        layer(doc, s, k)?;
    }
    color(s, "cm", "ci")?;
    color(s, "dmc", "dmi")?;
    Ok(())
}

// В графике API 103 цвет задаётся для части, слой — для владельца.
// Отдельный слой размеров сохраняем в DWG и учитываем при выборе ACI.
pub(super) fn dim_color(
    doc: &CadDocument,
    s: &str,
    layer_key: &str,
    method: &str,
    index: &str,
) -> usize {
    let ci = color(s, method, index).unwrap_or_default();
    if ci != 0 {
        return ci;
    }
    get(s, layer_key)
        .ok()
        .filter(|l| *l != CURRENT)
        .and_then(|l| doc.layers.get(l))
        .and_then(|l| l.color.index())
        .filter(|i| (1..=255).contains(i))
        .unwrap_or_default() as usize
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Dim {
    pub name: String,
    pub ticks: bool,
    pub height: f64,
    pub arrow: f64,
    pub digits: usize,
    pub trim: bool,
    pub sep: char,
    pub factor: f64,
    pub font: String,
}
impl Dim {
    pub fn read(doc: &CadDocument, name: &str, angular: bool) -> Self {
        let d = doc.dim_styles.get(name);
        let custom =
            !name.eq_ignore_ascii_case("Standard") && !name.eq_ignore_ascii_case("SPDS_mm");
        let ticks = name == "SPDS_mm"
            || d.is_some_and(|s| {
                s.dimtsz > 0.
                    || matches!(
                        s.dimblk_name.to_ascii_uppercase().as_str(),
                        "_ARCHTICK" | "_OBLIQUE"
                    )
            });
        let mut v = Self {
            name: name.into(),
            ticks,
            height: 2.5,
            arrow: 2.5,
            digits: if angular || ticks { 6 } else { 2 },
            trim: angular || ticks,
            sep: '.',
            factor: 1.,
            font: String::new(),
        };
        if let Some(s) = d.filter(|_| custom) {
            if (0.01..=1000.).contains(&s.dimtxt) {
                v.height = s.dimtxt
            }
            if (0.01..=1000.).contains(&s.dimasz) {
                v.arrow = s.dimasz
            }
            let places = if angular { s.dimadec } else { s.dimdec };
            if places >= 0 {
                v.digits = places.min(8) as usize
            }
            if !angular {
                v.trim = s.dimzin & 8 != 0;
                if s.dimdsep == 44 {
                    v.sep = ','
                }
                if (1e-10..1e10).contains(&s.dimlfac) {
                    v.factor = s.dimlfac
                }
            }
            if let Some(t) = doc
                .text_styles
                .iter()
                .find(|t| t.handle == s.dimtxsty_handle)
            {
                v.font = t.name.clone()
            }
        }
        v
    }
    pub fn label(&self, n: f64) -> String {
        let s = format!("{:.*}", self.digits, n * self.factor);
        if self.trim && s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s
        }
        .replace('.', &self.sep.to_string())
    }
}
impl Grid {
    pub(super) fn set_style(&mut self, host: &dyn HostApi, s: &str) -> Result<(), String> {
        let doc = host.document();
        let axes = Catalog::load(doc)?;
        validate(doc, s, self.polar, &axes)?;
        let axis = catalog::find(doc, get(s, "as")?).ok_or(BAD)?;
        let mut a = from_style(host, axis, false)?;
        a.annotative = get(s, "an")? == "1";
        a.scale = number(s, "us")?;
        for (i, (dist, step)) in [("dfd", "dpd"), ("dfa", "dpa")].into_iter().enumerate() {
            self.dims[i] = Dimensions {
                chain: get(s, "dc")? == "1",
                total: get(s, "da")? == "1",
                distance: number(s, dist)?,
                step: number(s, step)?,
            };
            for r in &mut self.rows[i] {
                let m = &mut r.axis;
                for (end, src) in m.ends.iter_mut().zip(&a.ends) {
                    end.extension = src.extension;
                    end.reach = src.reach;
                    if self.handle == Handle::NULL {
                        end.angle = src.angle
                    }
                }
                m.style = a.style.clone();
                m.radius = a.radius;
                m.font = a.font.clone();
                m.height = a.height;
                m.annotative = a.annotative;
                m.scale = a.scale;
            }
        }
        self.linear = Dim::read(doc, dim_name(doc, s, "dt")?, false);
        if self.polar {
            self.angular = Dim::read(doc, dim_name(doc, s, "dma")?, true)
        }
        self.style = s.into();
        self.dim_color = dim_color(doc, s, "dml", "dmc", "dmi");
        self.assign_style = true;
        Ok(())
    }
    pub(super) fn style_header(
        &self,
        doc: &CadDocument,
        head: &str,
        font: u64,
    ) -> Result<String, String> {
        let s = &self.style;
        let layer = doc.layers.get(&layer(doc, s, "dml")?).ok_or(BAD)?;
        let mut edits = vec![
            ("sti", id(s).into()),
            ("asi", id(&self.a().style).into()),
            ("dst", self.linear.name.clone()),
            ("tps", font.to_string()),
            ("dlh", layer.handle.value().to_string()),
            ("dln", get(s, "dml")?.into()),
            ("dcm", get(s, "dmc")?.into()),
            ("dci", get(s, "dmi")?.into()),
        ];
        if self.polar {
            edits.push(("dsr", self.angular.name.clone()))
        }
        patch(head, &edits)
    }
    pub(super) fn spacing(&self, old: Option<&Self>) -> Result<(), String> {
        if self.style.is_empty() {
            return Ok(());
        }
        for i in 0..2 {
            let degrees = self.polar && i == 0;
            let min = if degrees {
                number(&self.style, "ma")?
            } else {
                number(&self.style, "md")? * self.a().factor()
            };
            for j in 1..self.rows[i].len() {
                if old.is_some_and(|g| g.rows[i].len() > j && self.step(i, j) == g.step(i, j)) {
                    continue;
                }
                if self.step(i, j) + 1e-7 < min {
                    return Err(format!(
                        "Минимальный шаг по стилю «{}» — {min} {}.",
                        name(&self.style),
                        if degrees { "°" } else { "мм" }
                    ));
                }
            }
        }
        Ok(())
    }
}
