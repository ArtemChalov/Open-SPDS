use super::*;
use ocs_plugin_api::host::{
    document::{entities::EntityCommon, types::Color},
    Document, TableOperation as T,
};
const FILE: &str = "styles.json";
// Индексы существующего профиля Open SPDS.
pub(crate) fn group(code: &str) -> usize {
    match code.trim_start_matches("SPDS_").split('_').next() {
        Some("AXIS" | "ARC" | "GRID" | "POLAR") => 1,
        Some("LEVEL") => 3,
        _ => 0,
    }
}
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Style {
    name: String,
    group: usize,
    scale: f64,
    layer: String,
    color: usize,
    font: usize,
    #[serde(default)]
    dims: usize,
    active: bool,
}
impl Style {
    pub(crate) fn fixed_scale(&self) -> Option<f64> {
        (0.01..=100000.).contains(&self.scale).then_some(self.scale)
    }
    pub(crate) fn color_index(&self) -> Option<u8> {
        (1..=255).contains(&self.color).then_some(self.color as u8)
    }
    pub(crate) fn layer(&self, doc: &Document) -> String {
        if !self.layer.is_empty() && doc.layers.get(&self.layer).is_some() {
            self.layer.clone()
        } else {
            doc.header.current_layer_name.clone()
        }
    }
    pub(crate) fn decorate(&self, c: &mut EntityCommon) {
        if self.color > 0 && self.color <= 255 {
            c.color = Color::from_index(self.color as i16)
        }
    }
    pub(crate) fn font(&self, doc: &Document) -> Option<String> {
        use crate::tools::metrics::gost;
        let f = match self.font {
            1 => gost::BASE,
            2 if doc.text_styles.get("GOST-2.304_Type-B_15").is_some() => "GOST-2.304_Type-B_15",
            2 => gost::ITALIC,
            3 => gost::SHRINK,
            _ => return None,
        };
        Some(f.into())
    }
}
pub(crate) fn current(id: &str) -> Style {
    let list = load::<Vec<Style>>(FILE).unwrap_or_default();
    let g = group(id);
    list.iter()
        .find(|t| t.active && t.group == g)
        .or_else(|| list.iter().find(|t| t.active && t.group == 0))
        .cloned()
        .unwrap_or_default()
}
pub(crate) fn scale(host: &dyn HostApi, id: &str) -> f64 {
    let s = current(id).scale;
    if (0.01..=100000.).contains(&s) {
        return s;
    }
    // Уровни считают координаты модели в мм. В метровом шаблоне OCS
    // хранит стандартный 1:100 как 1 = 0.1, уже с пересчётом в метры.
    if id == crate::level::CREATE {
        if let Some(ocs_plugin_api::host::HostSettingValue::Text(name)) =
            host.system_variable("CANNOSCALE")
        {
            if let Some(ratio) = level_ratio(&name) {
                return ratio;
            }
        }
    }
    let value = 1. / host.document().header.annotation_scale_value;
    if (0.01..=100000.).contains(&value) {
        value
    } else {
        1.
    }
}

fn level_ratio(name: &str) -> Option<f64> {
    use ocs_plugin_api::host::document::acadrust::objects::Scale;
    let (paper, drawing) = name.split_once(':')?;
    let positive = |v: &str| {
        v.trim()
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x > 0.)
    };
    let ratio = Scale::new(name, positive(paper)?, positive(drawing)?).inverse_factor();
    (0.01..=100000.).contains(&ratio).then_some(ratio)
}

#[test]
fn level_annotation_ratios() {
    assert_eq!(level_ratio("1:100"), Some(100.));
    assert_eq!(level_ratio(" 1 : 2.5 "), Some(2.5));
    assert_eq!(level_ratio("2:1"), Some(0.5));
    for custom in [
        "Фасад",
        "1:100 м",
        "0:100",
        "1:0",
        "-1:-5",
        "1:NaN",
        "1:1:2",
    ] {
        assert_eq!(level_ratio(custom), None);
    }
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct LineType {
    name: String,
    description: String,
    pattern: Vec<f64>,
}
fn install_line(host: &mut dyn HostApi, t: &LineType) -> Result<()> {
    if !t.pattern.is_empty() && host.document().line_types.get(&t.name).is_none() {
        host.table_operation(T::LinetypeCreate {
            name: t.name.clone(),
            description: t.description.clone(),
            pattern: t.pattern.clone(),
        })?;
    }
    Ok(())
}
fn preferred() -> Option<LineType> {
    load::<Option<LineType>>("line.json").unwrap_or(None)
}
pub(crate) fn axis_type(host: &mut dyn HostApi) -> Result<String> {
    let t = preferred().unwrap_or_else(|| LineType {
        name: "DASHDOT_axis".into(),
        description: "Штрих-пунктирная ____ _ ____ _ ____ _ ____ _".into(),
        pattern: vec![20., -1.5, 1., -1.5],
    });
    install_line(host, &t)?;
    if t.name.eq_ignore_ascii_case("ByLayer") {
        return Ok(t.name);
    }
    let name = host
        .document()
        .line_types
        .get(&t.name)
        .ok_or("Тип линии оси не найден.")?
        .name
        .clone();
    Ok(name)
}
pub(crate) fn ensure_axis_line(host: &mut dyn HostApi) {
    if let Some(t) = preferred() {
        if let Err(msg) = install_line(host, &t) {
            host.push_error(&msg)
        }
    }
}
pub(crate) fn axis_line(doc: &Document) -> Option<String> {
    let choice = preferred()?;
    if choice.name == "ByLayer" {
        return None;
    }
    doc.line_types.get(&choice.name).map(|l| l.name.clone())
}
