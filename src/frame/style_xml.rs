//! Обмен стилями рамки в формате StylesNET.xml. Остальные группы из
//! входного сборника не меняют соответствующие словари чертежа.
#[cfg(test)]
use super::net::BASE;
use crate::axis::catalog::{self, id, name, Catalog};
use crate::level::series::net::field;
use crate::level::series::source::patch;
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

const INVALID: &str = "Проверьте параметры стиля Format в StylesNET.xml.";
const LIMIT: u64 = 4 * 1024 * 1024;
const WEIGHTS: &[u16] = &[
    5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211,
];

// В старых чертежах встречаются промежуточные значения. Округление
// касается только изображения, исходный стиль остаётся в словаре DWG.
pub(super) fn display_weight(raw: f64) -> f64 {
    let v = WEIGHTS
        .iter()
        .copied()
        .min_by(|a, b| {
            (raw - f64::from(*a))
                .abs()
                .total_cmp(&(raw - f64::from(*b)).abs())
        })
        .unwrap_or(25);
    f64::from(v) / 100.
}

fn weight(s: &str) -> Result<u16, String> {
    s.parse()
        .ok()
        .filter(|n| WEIGHTS.contains(n))
        .ok_or_else(|| "Выберите стандартный вес линий AutoCAD для обмена XML.".into())
}
fn encode(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn to_xml(cat: &Catalog) -> Result<String, String> {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="utf-8"?>
<StyleXMLCollectionClass xmlns:xsd="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <StylesData>
"#,
    );
    for s in &cat.styles {
        catalog::color(s)?;
        let get = |key: &str| field(s, key);
        let orientation = match get("or")? {
            "0" => "portrait",
            "1" => "landscape",
            _ => return Err(INVALID.into()),
        };
        xml.push_str(&format!(r#"    <Style xsi:type="FormatStyleClass" Anno="true" UserScale="1" Name="{}" LayerName="{}" ColorIndex="{}" ColorMethod="{}" StyleType="Format" ID="{}" Locked="{}" OutLineWeight="LineWeight{:03}" InLineWeight="LineWeight{:03}" CopyBy="{}" Multi="{}" FormatValue="A{}" Orientation="{orientation}" />
"#,encode(name(s)),encode(get("ln")?),get("ci")?,get("cm")?,id(s),get("lc")?=="1",weight(get("ol")?)?,weight(get("il")?)?,encode(get("cb")?),encode(get("mt")?),encode(get("fv")?)));
    }
    xml.push_str(&format!("  </StylesData>\n  <StylesDefaults>\n    <Default StyleType=\"Format\" ID=\"{}\" />\n  </StylesDefaults>\n</StyleXMLCollectionClass>\n",id(cat.current())));
    Ok(xml)
}

fn parse(node: roxmltree::Node<'_, '_>) -> Result<String, String> {
    let get = |key: &str| {
        node.attribute(key)
            .filter(|s| !s.contains(['|', '\r', '\n', '\t']))
            .ok_or(INVALID)
    };
    let nm = get("Name")?.trim();
    let ln = get("LayerName")?;
    let cb = get("CopyBy")?;
    let id = get("ID")?.parse::<u64>().map_err(|_| INVALID)?;
    if id == 0
        || nm.is_empty()
        || nm.chars().count() > 80
        || ln.is_empty()
        || ln.chars().count() > 255
        || cb.chars().count() > 80
    {
        return Err(INVALID.into());
    }
    let fv = get("FormatValue")?
        .strip_prefix('A')
        .ok_or(INVALID)?
        .parse::<usize>()
        .map_err(|_| INVALID)?;
    let landscape = match get("Orientation")? {
        "landscape" => true,
        "portrait" => false,
        _ => return Err(INVALID.into()),
    };
    let mt = get("Multi")?.parse::<usize>().map_err(|_| INVALID)?;
    super::dimensions(super::size_index(fv, landscape).ok_or(INVALID)?, mt)?;
    let lw = |key: &str| weight(get(key)?.strip_prefix("LineWeight").ok_or(INVALID)?);
    let locked = u8::from(id == 20 && get("Locked")? == "true");
    let raw = format!(
        "tp19|id{id}|nm{nm}|ln{ln}|lc{locked}|cm{}|ci{}|ol{}|il{}|cb{cb}|mt{mt}|fv{fv}|or{}|",
        get("ColorMethod")?,
        get("ColorIndex")?,
        lw("OutLineWeight")?,
        lw("InLineWeight")?,
        u8::from(landscape)
    );
    catalog::color(&raw)?;
    Ok(raw)
}

fn import(cat: &mut Catalog, xml: &str, layers: &[String]) -> Result<usize, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("StyleXMLCollectionClass") {
        return Err(INVALID.into());
    }
    let group = |name: &str| root.children().find(|n| n.has_tag_name(name));
    let default = group("StylesDefaults")
        .and_then(|n| {
            n.children()
                .find(|n| n.has_tag_name("Default") && n.attribute("StyleType") == Some("Format"))
        })
        .and_then(|n| n.attribute("ID"));
    let mut next = cat.clone();
    let mut seen = std::collections::HashSet::new();
    let mut last = None;
    let mut active = None;
    for node in group("StylesData")
        .ok_or(INVALID)?
        .children()
        .filter(|n| n.has_tag_name("Style") && n.attribute("StyleType") == Some("Format"))
    {
        let s = parse(node)?;
        if !seen.insert(id(&s).to_string()) || seen.len() > 512 {
            return Err(INVALID.into());
        }
        let layer = field(&s, "ln")?;
        if layer != catalog::CURRENT && !layers.iter().any(|a| a == layer) {
            return Err(format!("Для импорта создайте слой «{layer}» в чертеже."));
        }
        let i = if let Some(i) = next.styles.iter().position(|old| old == &s) {
            i
        } else {
            if next
                .styles
                .iter()
                .any(|old| name(old).to_lowercase() == name(&s).to_lowercase())
            {
                return Err(format!(
                    "Имя «{}» уже занято другим стилем. Переименуйте один из стилей.",
                    name(&s)
                ));
            }
            let mut raw = s.clone();
            if next.styles.iter().any(|old| id(old) == id(&s)) {
                let k = next.duplicate(0)?;
                raw = patch(
                    &s,
                    &[("id", id(&next.styles[k]).to_owned()), ("lc", "0".into())],
                )?;
                next.styles.pop();
            }
            next.styles.push(raw);
            next.styles.len() - 1
        };
        if default == Some(id(&s)) {
            active = Some(i)
        }
        last = Some(i);
    }
    let which = active.or(last).ok_or("В файле нет стилей формата.")?;
    if let Some(i) = active {
        next.active = i
    }
    *cat = next;
    Ok(which)
}
pub(super) fn exchange(
    cat: &mut Catalog,
    layers: &[String],
    path: &str,
    save: bool,
) -> Result<usize, String> {
    let p = Path::new(path.trim());
    if !p.is_absolute() || p.extension().is_none_or(|x| !x.eq_ignore_ascii_case("xml")) {
        return Err("Укажите полный путь к файлу .xml.".into());
    }
    if save {
        let xml = to_xml(cat)?;
        let mut f = File::create_new(p).map_err(|e| format!("Выберите новое имя файла. {e}"))?;
        f.write_all(xml.as_bytes()).map_err(|e| e.to_string())?;
        Ok(cat.active)
    } else {
        let mut xml = String::new();
        File::open(p)
            .and_then(|f| f.take(LIMIT + 1).read_to_string(&mut xml))
            .map_err(|e| e.to_string())?;
        if xml.len() as u64 > LIMIT {
            return Err("Файл стилей больше 4 МБ.".into());
        }
        import(cat, &xml, layers)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn catalog() -> Catalog {
        Catalog::load_slot(&ocs_plugin_api::host::Document::new(), 20, BASE[0]).unwrap()
    }
    #[test]
    fn format_and_default_roundtrip() {
        let mut a = catalog();
        let k = a.duplicate(0).unwrap();
        a.active = k;
        a.styles[k] = patch(
            &a.styles[k],
            &[
                ("nm", "А3 & \"К\"".into()),
                ("cb", "Тест <>".into()),
                ("or", "0".into()),
                ("fv", "3".into()),
            ],
        )
        .unwrap();
        let xml = to_xml(&a).unwrap();
        let mut b = catalog();
        assert_eq!(import(&mut b, &xml, &[]).unwrap(), 1);
        assert_eq!(a, b);
        let bad = xml.replace("A3", "A9");
        let mut clean = catalog();
        assert!(import(&mut clean, &bad, &[]).is_err());
        assert_eq!(clean, catalog());
    }
    #[test]
    fn missing_layer_does_not_change_styles() {
        let mut a = catalog();
        let k = a.duplicate(0).unwrap();
        a.active = k;
        a.styles[k] = patch(&a.styles[k], &[("ln", "Рамки".into())]).unwrap();
        let xml = to_xml(&a).unwrap();
        let mut b = catalog();
        assert!(import(&mut b, &xml, &[]).is_err());
        assert_eq!(b, catalog());
        import(&mut b, &xml, &["Рамки".into()]).unwrap();
        assert_eq!(a, b);
    }
}
