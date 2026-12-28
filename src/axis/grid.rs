//! В DWG массив — единичный направляющий отрезок LWPOLYLINE и один XRecord.
//! Внутри записи хранятся обе группы осей, их марки и параметры оформления.
use super::{layout::*, *};
use ocs_plugin_api::host::{
    CustomGripEvent, PluginGrip, PluginGripBased, PluginGripShape, PreviewWire,
};
use serde_json::{json, Value};
use std::f64::consts::{PI, TAU};
mod dialog;
mod draw;
mod export;
pub(crate) mod picture;
mod properties;
pub(crate) mod styles;
pub(super) use dialog::{dispatch, edit};
pub(crate) use properties::{edit_property, section};

const RECT: &str = "spds.net.axislinegrid";
const POLAR: &str = "spds.net.axisarcgrid";
const INVALID_GRID: &str = "Проверьте шаги осей, марки и параметры массива.";
const LIMIT: &str =
    "Оформление массива превышает лимит графики API. Уменьшите число осей или отключите размеры.";
const FAMILIES: [&str; 2] = ["spdsnetalgvg", "spdsnetalghg"];
pub(crate) fn title(polar: bool) -> &'static str {
    if polar {
        "Массив полярных осей"
    } else {
        "Массив координационных осей"
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    offset: f64,
    prefix: String,
    suffix: String,
    axis: Axis,
    raw: String,
}
impl Row {
    fn name(&self) -> String {
        format!("{}{}{}", self.prefix, self.axis.name, self.suffix)
    }
    fn new(axis: &Axis, offset: f64, name: String, arc: bool) -> Self {
        let mut axis = axis.clone();
        axis.name = name;
        axis.bulge = if arc { 1. } else { 0. };
        axis.raw.clear();
        Self {
            offset,
            prefix: String::new(),
            suffix: String::new(),
            axis,
            raw: String::new(),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
struct Dimensions {
    chain: bool,
    total: bool,
    distance: f64,
    step: f64,
}
impl Dimensions {
    fn reach(&self) -> f64 {
        if self.chain || self.total {
            self.distance
                + if self.chain && self.total {
                    self.step
                } else {
                    0.
                }
        } else {
            0.
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Grid {
    pub(super) handle: Handle,
    origin: Pt,
    rotation: f64,
    polar: bool,
    rows: [Vec<Row>; 2],
    dims: [Dimensions; 2],
    header: String,
    style: String,
    assign_style: bool,
    linear: styles::Dim,
    angular: styles::Dim,
    dim_color: usize,
}
pub(super) fn style_key(polar: bool) -> &'static str {
    if polar {
        "spds.net.axisarcgridstyle"
    } else {
        "spds.net.axislinegridstyle"
    }
}
fn initial(host: &dyn HostApi, polar: bool) -> Result<Grid, String> {
    let doc = host.document();
    let list = styles::load(doc, polar)?;
    let s = list.current();
    let a = from_style(
        host,
        catalog::find(doc, catalog::get(s, "as")?).ok_or(INVALID_GRID)?,
        false,
    )?;
    let template = Dimensions {
        chain: true,
        total: true,
        distance: 20.,
        step: 7.,
    };
    let rows = std::array::from_fn(|i| {
        (0..3)
            .map(|j| {
                let offset = if polar && i == 0 {
                    45. * j as f64
                } else {
                    5000. * (j + usize::from(polar && i == 1)) as f64
                };
                Row::new(
                    &a,
                    offset,
                    crate::tools::axes::serial(if i == 0 { "1" } else { "А" }, j),
                    polar && i == 1,
                )
            })
            .collect()
    });
    let mut grid = Grid {
        handle: Handle::NULL,
        origin: [0.; 3],
        rotation: 0.,
        polar,
        rows,
        dims: [template.clone(), template],
        header: String::new(),
        style: String::new(),
        assign_style: false,
        linear: styles::Dim::read(doc, "Standard", false),
        angular: styles::Dim::read(doc, "Standard", true),
        dim_color: 0,
    };
    grid.set_style(host, s)?;
    Ok(grid)
}

pub(crate) fn read(doc: &CadDocument, e: &E) -> Option<Grid> {
    let arc_grid = owner(doc, e, POLAR, 34);
    let polar = arc_grid.is_some();
    let ([origin, b], _, raw) = if polar {
        arc_grid
    } else {
        owner(doc, e, RECT, 33)
    }?;
    decode_grid(doc, e.common().handle, origin, b, raw, polar)
}

fn decode_grid(
    doc: &CadDocument,
    handle: Handle,
    origin: Pt,
    b: Pt,
    raw: &str,
    polar: bool,
) -> Option<Grid> {
    let direction = delta(origin, b);
    if norm(direction) < 1e-8 {
        return None;
    }
    let rotation = angle(if polar { delta(b, origin) } else { direction });
    let mut parts = raw.split_terminator('|');
    let header = parts.next()?.replace('!', "|");
    if !header.starts_with("spdsnetalgcm|")
        || field(&header, "xsd").ok()? != if polar { "34" } else { "33" }
    {
        return None;
    }
    let dim = |[chain, total, distance, step]: [&str; 4]| {
        Some(Dimensions {
            chain: flag(&header, chain).ok()?,
            total: flag(&header, total).ok()?,
            distance: number(&header, distance).ok()?,
            step: number(&header, step).ok()?,
        })
    };
    let dims = [
        dim(["dhc", "dht", "dod", "dsd"])?,
        dim(["dvc", "dvt", "doa", "dsa"])?,
    ];
    let extensions = [number(&header, "eod").ok()?, number(&header, "eoa").ok()?];
    let ann = flag(&header, "ann").ok()?;
    let scale = number(&header, "uss").ok()?;
    let mut rows: [Vec<Row>; 2] = Default::default();
    for part in parts {
        let raw = part.replace('!', "|");
        let i = FAMILIES.iter().position(|k| raw.starts_with(k))?;
        let encoded = field(&raw, "bsl").ok()?.replace('~', "|");
        let prefix = field(&encoded, "tp1").ok()?.to_owned();
        let suffix = field(&encoded, "ts1").ok()?.to_owned();
        let clean = patch(&encoded, &[("tp1", String::new()), ("ts1", String::new())]).ok()?;
        let bulge = if polar && i == 1 { 1. } else { 0. };
        let mut axis = decode(doc, handle, [[0.; 3], [0., -1., 0.]], bulge, &clean)?;
        // В прямоугольной сетке выступ задаёт группа (eod/eoa). У оси
        // с повёрнутой маркой ef может хранить старое положение ручки.
        // В полярной сетке ef/eo иногда уже включает размерную цепь.
        let base = extensions[i];
        if !polar
            || (!axis.annotative && (axis.ends[1].extension - base - dims[i].reach()).abs() < 1e-7)
        {
            axis.ends[1].extension = base;
        }
        axis.annotative = ann;
        axis.scale = scale;
        axis.raw = encoded;
        rows[i].push(Row {
            prefix,
            suffix,
            axis,
            offset: number(&raw, "ofs").ok()?,
            raw,
        });
        if rows[i].len() > ocs_plugin_api::ops::MAX_GRAPHICS_PARTS {
            return None;
        }
    }
    let g = Grid {
        handle,
        origin,
        rotation,
        polar,
        rows,
        dims,
        linear: styles::Dim::read(doc, field(&header, "dst").ok()?, false),
        angular: styles::Dim::read(doc, field(&header, "dsr").unwrap_or("Standard"), true),
        dim_color: styles::dim_color(doc, &header, "dln", "dcm", "dci"),
        style: styles::load(doc, polar)
            .ok()
            .and_then(|c| {
                c.styles
                    .into_iter()
                    .find(|s| Some(catalog::id(s)) == field(&header, "sti").ok())
            })
            .unwrap_or_default(),
        assign_style: false,
        header,
    };
    g.validate().ok()?;
    Some(g)
}
pub(crate) fn load(host: &dyn HostApi, h: Handle) -> Option<Grid> {
    let doc = host.document();
    let e = doc.get_entity(h)?;
    if doc.layers.get(&e.common().layer)?.is_locked() {
        return None;
    }
    read(doc, e)
}
pub(super) fn used(raw: &str) -> Result<Vec<String>, String> {
    raw.split_terminator('|')
        .skip(1)
        .map(|p| {
            let row = p.replace('!', "|");
            Ok(field(&field(&row, "bsl")?.replace('~', "|"), "si")?.to_owned())
        })
        .collect()
}
pub(super) fn is_grid(s: &str) -> bool {
    s.eq_ignore_ascii_case(RECT) || s.eq_ignore_ascii_case(POLAR)
}
impl Grid {
    fn a(&self) -> &Axis {
        &self.rows[0][0].axis
    }
    fn last(&self, i: usize) -> f64 {
        self.rows[i].last().unwrap().offset
    }
    fn step(&self, i: usize, j: usize) -> f64 {
        if j == 0 {
            0.
        } else {
            self.rows[i][j].offset - self.rows[i][j - 1].offset
        }
    }
    fn points(&self) -> [Pt; 2] {
        [
            self.origin,
            offset(
                self.origin,
                radial(self.rotation),
                if self.polar { -1. } else { 1. },
            ),
        ]
    }
    fn validate(&self) -> Result<(), String> {
        if !valid(self.origin) || !self.rotation.is_finite() {
            return Err(INVALID_GRID.into());
        }
        for (i, rows) in self.rows.iter().enumerate() {
            if rows.len() < 2 {
                return Err("Задайте хотя бы две оси на каждой вкладке.".into());
            }
            if rows.len() > ocs_plugin_api::ops::MAX_GRAPHICS_PARTS {
                return Err(LIMIT.into());
            }
            for (j, r) in rows.iter().enumerate() {
                let name = r.name();
                if name.contains(['|', '!', '~'])
                    || name.chars().any(char::is_control)
                    || name.chars().count() > 64
                {
                    return Err("Полное имя оси должно содержать до 64 знаков без |, ! и ~.".into());
                }
                r.axis.validate()?;
                if !(0.0..=1e10).contains(&r.offset)
                    || if j == 0 {
                        if self.polar && i == 1 {
                            r.offset < 1e-6
                        } else {
                            r.offset != 0.
                        }
                    } else {
                        self.step(i, j) < 1e-6
                    }
                {
                    return Err("Задайте положительные шаги и радиусы. Первый отступ прямых осей равен нулю.".into());
                }
            }
            let d = &self.dims[i];
            if !(0.0..=10000.).contains(&d.distance) || !(0.0..=10000.).contains(&d.step) {
                return Err(INVALID_GRID.into());
            }
        }
        if self.polar && self.last(0) >= 360. - 1e-7 {
            return Err("Суммарный угол должен быть меньше 360°.".into());
        }
        Ok(())
    }
    fn fits(item: &Value) -> bool {
        item["parts"].as_array().unwrap().len() <= ocs_plugin_api::ops::MAX_GRAPHICS_PARTS
            && item.to_string().len() + 80 <= ocs_plugin_api::ops::MAX_OP_JSON_BYTES
    }
    pub(in crate::axis) fn check_budget(&self) -> Result<(), String> {
        self.validate()?;
        let item = self.graphics(Some(u64::MAX));
        if !Self::fits(&item) {
            return Err(LIMIT.into());
        }
        Ok(())
    }
    fn encoded(&self, font: u64, layer: u64, dim: &str, angular: &str) -> Result<String, String> {
        let a = self.a();
        let id = catalog::id(&a.style);
        let sti = catalog::id(&self.style);
        let common = if self.polar {
            format!("ver2|xsd34|sti{sti}|asi{id}|annTrue|uss1|dst{dim}|dsr{angular}")
        } else {
            format!("xsd33|sti{sti}|asi{id}|annTrue|uss1|dst{dim}")
        };
        let mut head = if self.header.is_empty() {
            format!("spdsnetalgcm|{common}|dhtTrue|dvtTrue|dhcTrue|dvcTrue|tph3.5|tps{font}|tpr0|bod5|eod10|boa5|eoa10|bid5|eid15|bia5|eia15|doa20|dod20|dsa7|dsd7|dlh{layer}|dln*Текущий*|dcm192|dci256")
        } else {
            self.header.clone()
        };
        let mut changes = vec![
            ("ann", source::flag(a.annotative).to_owned()),
            ("uss", a.scale.to_string()),
            ("tph", a.height.to_string()),
        ];
        for (i, [chain, total, dist, step, bo, eo, bi, ei]) in [
            ["dhc", "dht", "dod", "dsd", "bod", "eod", "bid", "eid"],
            ["dvc", "dvt", "doa", "dsa", "boa", "eoa", "bia", "eia"],
        ]
        .into_iter()
        .enumerate()
        {
            let d = &self.dims[i];
            let ends = &self.rows[i][0].axis.ends;
            changes.extend([
                (chain, source::flag(d.chain).into()),
                (total, source::flag(d.total).into()),
                (dist, d.distance.to_string()),
                (step, d.step.to_string()),
                (bo, ends[0].extension.to_string()),
                (eo, ends[1].extension.to_string()),
                (bi, ends[0].reach.to_string()),
                (ei, ends[1].reach.to_string()),
            ]);
        }
        head = patch(&head, &changes)?;
        let mut text = head.replace('|', "!") + "|";
        for i in if self.polar { [0, 1] } else { [1, 0] } {
            for (j, r) in self.rows[i].iter().enumerate() {
                let axis = &r.axis;
                let base = if axis.raw.is_empty() {
                    axis.encode(font)?
                } else if self.assign_style {
                    patch(
                        &axis.raw,
                        &[
                            ("si", id.into()),
                            ("r0", axis.radius.to_string()),
                            ("as", catalog::get(&axis.style, "as")?.into()),
                            ("tps", font.to_string()),
                            (
                                if axis.bulge == 0. { "f0" } else { "o0" },
                                catalog::get(&axis.style, "f0")?.into(),
                            ),
                        ],
                    )?
                } else {
                    axis.raw.clone()
                };
                let [b, e] = &axis.ends;
                let (start, end) = if axis.bulge == 0. {
                    ("bf", "ef")
                } else {
                    ("so", "eo")
                };
                let encoded = patch(
                    &base,
                    &[
                        ("tn1", axis.name.clone()),
                        ("tp1", r.prefix.clone()),
                        ("ts1", r.suffix.clone()),
                        ("tph", axis.height.to_string()),
                        ("an", source::flag(axis.annotative).into()),
                        ("us", axis.scale.to_string()),
                        (start, b.extension.to_string()),
                        (end, e.extension.to_string()),
                        ("ib", b.reach.to_string()),
                        ("ie", e.reach.to_string()),
                        ("mab", b.angle.to_string()),
                        ("mae", e.angle.to_string()),
                    ],
                )?
                .replace('|', "~");
                let row = if r.raw.is_empty() {
                    format!("{}|aid|ofs|stp|bsl", FAMILIES[i])
                } else {
                    r.raw.clone()
                };
                text += &patch(
                    &row,
                    &[
                        ("aid", j.to_string()),
                        ("ofs", r.offset.to_string()),
                        ("stp", self.step(i, j).to_string()),
                        ("bsl", encoded),
                    ],
                )?
                .replace('|', "!");
                text.push('|');
            }
        }
        Ok(text)
    }
    fn prepare(
        &self,
        host: &mut dyn HostApi,
        old: Option<&Self>,
    ) -> Result<Vec<DrawingChange>, String> {
        self.check_budget()?;
        self.spacing(old)?;
        if self.assign_style {
            let list = styles::load(host.document(), self.polar)?;
            if !list.styles.contains(&self.style) || old.is_none() && list.current() != self.style {
                return Err(STALE.into());
            }
            if catalog::find(host.document(), catalog::id(&self.a().style))
                != Some(self.a().style.as_str())
            {
                return Err(STALE.into());
            }
        }
        let (mut changes, mut obj) = if let Some(before) = old {
            if load(host, before.handle).as_ref() != Some(before) || self.handle != before.handle {
                return Err(STALE.into());
            }
            (
                vec![],
                DrawingObject {
                    handle: Some(format!("{:X}", self.handle.value())),
                    ..Default::default()
                },
            )
        } else {
            self.a().object(host)?
        };
        let doc = host.document();
        let font = self.a().font_id(host)?;
        if self.assign_style {
            let list = styles::load(doc, self.polar)?;
            if !list.stored {
                changes.push(list.record());
            }
            obj.layer = Some(styles::layer(doc, &self.style, "ln")?);
            obj.color = Some(catalog::color(&self.style)?);
        }
        let mut raw = self.encoded(font, 0, &self.linear.name, &self.angular.name)?;
        if self.assign_style {
            let (head, rest) = raw.split_once('|').ok_or(INVALID_GRID)?;
            raw = format!(
                "{}|{rest}",
                self.style_header(doc, &head.replace('!', "|"), font)?
                    .replace('|', "!")
            );
        }
        obj.records = vec![data_record(
            if self.polar { POLAR } else { RECT },
            1,
            RecordValue::Text(raw),
        )];
        if old.is_none() {
            obj.records.push(data_record(
                "spds.net.app",
                90,
                RecordValue::Int32(if self.polar { 34 } else { 33 }),
            ));
        }
        if old.is_none_or(|o| o.points() != self.points()) {
            obj.shape = Some(Shape::Polyline {
                vertices: vertices(self.points(), 0.),
                closed: false,
                elevation: 0.,
                normal: [0., 0., 1.],
            });
        }
        changes.push(if old.is_some() {
            DrawingChange::Update(obj)
        } else {
            DrawingChange::Create(obj)
        });
        Ok(changes)
    }
    fn write(&self, host: &mut dyn HostApi, old: Option<&Self>) -> Result<(), String> {
        let changes = self.prepare(host, old)?;
        source::write(host, title(self.polar), changes, &[Written::Grid(self)])
    }
    pub(crate) fn written(&self, h: &str) -> Option<(u64, Value)> {
        let mut v = self.graphics(None);
        v["owner"] = json!(h);
        Some((u64::from_str_radix(h, 16).ok()?, v))
    }
    pub(super) fn restyle(&mut self, values: &std::collections::HashMap<&str, f64>) -> bool {
        let mut changed = false;
        for r in self.rows.iter_mut().flatten() {
            if let Some(&v) = values.get(catalog::id(&r.axis.style)) {
                r.axis.radius = v;
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Нужен образец DWG с сеткой в SPDS_AXIS_ARRAY"]
    fn rectangular_group_extension_takes_precedence_over_rotated_member() {
        use ocs_plugin_api::host::document::acadrust::DwgReader;
        let doc = DwgReader::from_file(std::env::var("SPDS_AXIS_ARRAY").unwrap())
            .unwrap()
            .read()
            .unwrap();
        let ([a, b], _, raw) = doc
            .model_space_entities()
            .find_map(|e| owner(&doc, e, RECT, 33))
            .unwrap();
        let mut parts: Vec<_> = raw.split('|').map(str::to_owned).collect();
        let row = parts
            .iter_mut()
            .filter(|s| s.starts_with(FAMILIES[0]))
            .nth(1)
            .unwrap();
        *row = row
            .replace("~ef10~", "~ef34.0751123046875~")
            .replace("~mae0~", "~mae0.7853981633974483~");
        assert!(row.contains("~ef34."));
        let g = decode_grid(&doc, Handle::NULL, a, b, &parts.join("|"), false).unwrap();
        let middle = g.member(0, 1).tip(1);
        let first = g.member(0, 0).tip(1);
        let (_, dir) = g.base(0, 1);
        assert!(dot(delta(first.center, middle.center), dir).abs() < 1e-7);
        assert!(dot(delta(middle.bend, middle.center), normal(dir)) > 0.);
        let saved = g.encoded(697, 16, "Standard", "Standard").unwrap();
        assert!(!saved.contains("~ef34."));
        let reopened = decode_grid(&doc, Handle::NULL, a, b, &saved, false).unwrap();
        assert_eq!(reopened.member(0, 1).tip(1).center, middle.center);
    }

    #[test]
    #[ignore = "Нужен образец DWG с двумя дугами и двумя массивами в SPDS_AXIS_ARRAY"]
    fn grid_and_arc_records_roundtrip() {
        use ocs_plugin_api::host::document::acadrust::DwgReader;
        let doc = DwgReader::from_file(std::env::var("SPDS_AXIS_ARRAY").unwrap())
            .unwrap()
            .read()
            .unwrap();
        let mut types = vec![];
        for e in doc.model_space_entities() {
            if let Some(g) = read(&doc, e) {
                let (key, class) = if g.polar { (POLAR, 34) } else { (RECT, 33) };
                types.push(class);
                assert_eq!(g.rows[0].len(), 3);
                assert_eq!(g.rows[1].len(), if g.polar { 3 } else { 4 });
                let (points, _, raw) = owner(&doc, e, key, class).unwrap();
                assert_eq!(g.points(), points);
                assert_eq!(g.encoded(697, 16, "Standard", "Standard").unwrap(), raw);
                assert_eq!(
                    used(raw).unwrap(),
                    vec!["1"; g.rows.iter().map(Vec::len).sum()]
                );
                g.check_budget().unwrap();
            } else if let Some(a) = super::super::read(&doc, e) {
                types.push(2);
                assert_eq!(a.encode(697).unwrap(), a.raw);
                assert!((a.sweep().to_degrees() - 90.).abs() < 1e-6);
            }
        }
        types.sort();
        assert_eq!(types, vec![2, 2, 33, 34]);
    }
}
