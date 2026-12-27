//! Выноски в DWG. Запись принадлежит живой полилинии, стиль — чертежу.
use crate::{
    axis::{
        catalog::{self, Catalog},
        layout::{angle, delta, dot, norm, normal, offset, radial, unit},
    },
    level::series::{
        net::{field, flag, number, record},
        source::{self, data_record, patch, Written},
    },
    tools::metrics::Font,
};
use ocs_plugin_api::{
    drawing::{DataValue, DrawingChange, DrawingObject, RecordValue, Shape},
    host::{
        document::acadrust::{objects::ObjectType, types::Vector3, CadDocument},
        EntityType as E, Handle, HostApi, XRecordEntry, XRecordValue,
    },
};
mod command;
mod draw;
mod properties;
pub(crate) mod styles;
#[cfg(test)]
mod tests;
pub(crate) use command::{dispatch, edit};
pub(crate) use properties::{edit_property, section};
type Pt = [f64; 3];
const APP: &str = "SPDS.NET";
const BAD: &str = "Проверьте параметры и положение выноски.";
const STALE: &str = "Выноска или стиль изменились. Повторите выбор.";
const ARROWS: [&str; 8] = [
    "Нет",
    "Полустрелка",
    "Точка",
    "Засечка",
    "Угол",
    "Стрелка",
    "Открытая стрелка",
    "Закрытая стрелка",
];
const ALIGN: [&str; 3] = ["По правому краю", "По левому краю", "По центру"];
const STEPS: [&str; 5] = ["Произвольный", "15", "30", "45", "90"];
const STEP: [f64; 5] = [0., 15., 30., 45., 90.];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Kind {
    Position = 3,
    Multi,
    Linear,
    Node,
    Comb,
    Chain,
    Cut,
}
use Kind::*;
pub(crate) const KINDS: [Kind; 7] = [Position, Multi, Linear, Node, Comb, Chain, Cut];
impl Kind {
    fn idx(self) -> usize {
        self as usize - 3
    }
    pub(crate) fn title(self) -> &'static str {
        [
            "Позиционная выноска",
            "Выноска для многослойных конструкций",
            "Маркировка линейных конструкций",
            "Узловая выноска",
            "Гребенчатая выноска",
            "Цепная выноска",
            "Узловая секущая выноска",
        ][self.idx()]
    }
    fn cmd(self) -> &'static str {
        [
            "SPDS_POSITION",
            "SPDS_LEADER",
            "SPDS_LINEAR_MARK",
            "SPDS_DETAIL_LEADER",
            "SPDS_COMB",
            "SPDS_CHAIN",
            "SPDS_CUT_LEADER",
        ][self.idx()]
    }
    pub(crate) fn key(self) -> &'static str {
        [
            "spds.net.posleader",
            "spds.net.mtextleader",
            "spds.net.constrline",
            "spds.net.nodalleader",
            "spds.net.crestedleader",
            "spds.net.chainleader",
            "spds.net.nodalsecantleader",
        ][self.idx()]
    }
    pub(crate) fn style_key(self) -> &'static str {
        match self {
            Position => "spds.net.posleadstyle",
            Multi => "spds.net.mtextstyle",
            Linear => "spds.net.constructionmark",
            _ => self.key(),
        }
    }
    pub(crate) fn catalog(self, doc: &CadDocument) -> Result<Catalog, String> {
        let base=match self{
 Position=>"tp3|id4|nmПозиционная выноска|th3.5|t23.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|ov0.9|oh1.5|ta2|as3|at5|an1|us1|",
 Multi=>"tp4|id5|nmВыноска для многослойных конструкций|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|ov0.9|oh1.5|ta2|as3|at5|an1|us1",
 Linear=>"tp5|id6|nmМаркировка линейных конструкций|th3.5|tsGOST-2.304_Type-B|ta2|ln*Текущий*|lc1|cm192|ci256|ov0.9|oh1.5|an1|us1",
 Node=>"tp6|id7|nmУзловая выноска|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|ov0.9|oh1.5|on1|ta2|st2|an1|us1",
 Comb=>"tp7|id8|nmГребенчатая выноска|th3.5|tsGOST-2.304_Type-B|lc1|ov0.9|oh1.5|ta2|as3|ls0|la45|at5|ln*Текущий*|cm192|ci256|an1|us1",
 Chain=>"tp8|id9|nmЦепная выноска|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|lc1|cm192|ci256|ov0.9|oh1.5|ta2|as3|at5|an1|us1",
 Cut=>"tp9|id10|nmУзловая секущая выноска|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|ov0.9|oh1.5|ho3|hl10|on1|ot2|ht1|ta2|hp0|st2|an1|us1|",
 };
        Catalog::load_slot(doc, self as usize + 1, base)
    }
    fn node(self) -> bool {
        matches!(self, Node | Cut)
    }
    fn arrow(self) -> bool {
        matches!(self, Position | Multi | Comb | Chain)
    }
    fn text_keys(self) -> Vec<&'static str> {
        if self.node() {
            vec!["nn", "sn", "na"]
        } else if self == Multi {
            vec![]
        } else {
            vec!["t1", "t2"]
        }
    }
    fn side(self) -> &'static str {
        if self.node() {
            "to"
        } else {
            "or"
        }
    }
    fn height(self) -> &'static str {
        if self.node() {
            "tph1"
        } else {
            "tph"
        }
    }
    fn font(self) -> &'static str {
        if self.node() {
            "tps1"
        } else {
            "tps"
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Leader {
    kind: Kind,
    handle: Handle,
    pts: Vec<Pt>,
    raw: String,
    style: String,
    font: Font,
    small: Font,
    paper: f64,
}
fn valid(p: Pt) -> bool {
    p[2] == 0. && p.iter().all(|v| v.is_finite() && v.abs() < 1e14)
}
fn repeated<'a>(s: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    s.split('|').filter_map(move |p| p.strip_prefix(key))
}
fn font(doc: &CadDocument, id: &str) -> Option<Font> {
    let id = id.parse::<u64>().ok()?;
    let name = &doc
        .text_styles
        .iter()
        .find(|f| f.handle.value() == id)?
        .name;
    Font::for_doc(doc).into_iter().find(|f| f.name == *name)
}

pub(crate) fn read(doc: &CadDocument, e: &E) -> Option<Leader> {
    let E::LwPolyline(p) = e else { return None };
    let common = &p.common;
    common.extended_data.get_record(APP)?;
    let dict = common.xdictionary_handle?;
    let ObjectType::Dictionary(d) = doc.objects.get(&dict)? else {
        return None;
    };
    let ObjectType::XRecord(c) = doc.objects.get(&d.get("spds.net.app")?)? else {
        return None;
    };
    let [XRecordEntry {
        code: 90,
        value: XRecordValue::Int32(n),
    }] = c.entries.as_slice()
    else {
        return None;
    };
    let kind = KINDS.into_iter().find(|k| *k as i32 == *n)?;
    let ObjectType::XRecord(obj) = doc.objects.get(&d.get(kind.key())?)? else {
        return None;
    };
    if !c.entries_complete
        || obj.owner != dict
        || c.owner != dict
        || d.owner != common.handle
        || p.is_closed
        || p.normal != Vector3::UNIT_Z
        || p.elevation != 0.
        || p.constant_width != 0.
        || p.vertices
            .iter()
            .any(|v| v.bulge != 0. || v.start_width != 0. || v.end_width != 0.)
    {
        return None;
    }
    let raw = record(obj)?;
    if field(raw, "xd").ok()?.parse::<i32>().ok()? != *n
        || match kind {
            Position | Cut => field(raw, "vr").ok()? != "2",
            _ => repeated(raw, "vr").next().is_some(),
        }
        || p.thickness != 0.
        || !matches!(kind, Position | Comb | Multi) && p.vertices.len() != 2
        || kind == Comb && p.vertices.len() > 3
        || kind != Chain && repeated(raw, "ap").next().is_some()
        || !matches!(kind, Position | Comb) && repeated(raw, "av").next().is_some()
    {
        return None;
    }
    let id = field(raw, "si").ok()?;
    let style = kind
        .catalog(doc)
        .ok()?
        .styles
        .into_iter()
        .find(|s| catalog::id(s) == id)?;
    let main = font(doc, field(raw, kind.font()).ok()?)?;
    let small = if kind.node() {
        font(doc, field(raw, "tps2").ok()?)?
    } else {
        main.clone()
    };
    let pts = p
        .vertices
        .iter()
        .map(|v| [v.location.x, v.location.y, 0.])
        .collect();
    let m = Leader {
        kind,
        handle: common.handle,
        pts,
        raw: raw.into(),
        style,
        font: main,
        small,
        paper: crate::frame::paper::annotation_factor(doc, common.owner_handle),
    };
    m.check().ok()?;
    Some(m)
}
pub(crate) fn load(host: &dyn HostApi, h: Handle) -> Option<Leader> {
    let doc = host.document();
    let e = doc.get_entity(h)?;
    if doc.layers.get(&e.common().layer)?.is_locked() {
        return None;
    }
    read(doc, e)
}

impl Leader {
    fn fresh(doc: &CadDocument, k: Kind, style: &str) -> Result<Self, String> {
        let f = field(style, "ts")?;
        let font = Font::for_doc(doc)
            .into_iter()
            .find(|x| x.name.eq_ignore_ascii_case(f))
            .ok_or("Стиль текста не найден")?;
        let mut raw = format!("xd{}", k as usize);
        if matches!(k, Position | Cut) {
            raw.push_str("|vr2")
        }
        raw.push_str(&format!("|si{}", catalog::id(style)));
        let s = |key| field(style, key);
        if k.node() {
            raw.push_str(&format!(
                "|nn1|sn|na|tph1{}|tps10|tpr10|tph22.5|tps20|tpr20|ta{}|to0",
                s("th")?,
                s("ta")?
            ));
            if k == Node {
                raw.push_str("|rh10|rv10")
            } else {
                raw.push_str(&format!("|ht{}|hf20|ll20", s("hp")?))
            }
        } else {
            raw.push_str(if k == Multi {
                "|txВведите текст"
            } else {
                "|t1Введите текст|t2"
            });
            if k.arrow() {
                raw.push_str(&format!("|at{}|as{}", s("at")?, s("as")?))
            }
            if k == Comb {
                raw.push_str(&format!(
                    "|ls{}|la{}",
                    s("ls")?,
                    number(style, "la")?.to_radians()
                ))
            }
            raw.push_str(&format!("|ta{}", s("ta")?));
            raw.push_str(if k == Linear { "|so50" } else { "|or0" });
            if k == Position {
                raw.push_str("|tr0")
            }
            raw.push_str(&format!("|tph{}", s("th")?));
            if k == Position {
                raw.push_str(&format!("|tp2{}", s("t2")?))
            }
            raw.push_str("|tps0|tpr0");
        }
        raw.push_str(&format!(
            "|an{}|us{}",
            source::flag(s("an")? == "1"),
            s("us")?
        ));
        Ok(Self {
            kind: k,
            handle: Handle::NULL,
            pts: vec![],
            raw,
            style: style.into(),
            small: font.clone(),
            font,
            paper: 1. / doc.header.annotation_scale_value,
        })
    }
    fn val(&self, key: &str) -> &str {
        field(&self.raw, key).unwrap_or_default()
    }
    fn n(&self, key: &str) -> f64 {
        number(&self.raw, key).unwrap_or_default()
    }
    fn param(&self, key: &str) -> f64 {
        number(&self.style, key).unwrap_or_default()
    }
    fn set(&mut self, key: &str, v: impl ToString) -> Result<(), String> {
        self.raw = patch(&self.raw, &[(key, v.to_string())])?;
        Ok(())
    }
    fn many(&mut self, key: &str, values: Vec<String>) -> Result<(), String> {
        if values
            .iter()
            .any(|s| s.contains('|') || s.chars().any(char::is_control))
        {
            return Err(BAD.into());
        }
        // Сохраняем положение повторяющихся групп tx, av, ap относительно
        // незнакомых полей. Дополнительные строки продолжают ту же группу.
        let mut remaining = repeated(&self.raw, key).count();
        let mut v = values.into_iter().map(|value| format!("{key}{value}"));
        let mut out = vec![];
        for s in self.raw.split('|') {
            if s.starts_with(key) {
                remaining -= 1;
                if remaining == 0 {
                    out.extend(&mut v)
                } else if let Some(next) = v.next() {
                    out.push(next)
                }
            } else {
                out.push(s.to_string())
            }
        }
        out.extend(v);
        self.raw = out.join("|");
        Ok(())
    }
    fn factor(&self) -> f64 {
        self.n("us")
            * if self.val("an") == "True" {
                self.paper
            } else {
                1.
            }
    }
    fn left(&self) -> bool {
        self.val(self.kind.side()) == "1"
    }
    fn rows(&self) -> Vec<&str> {
        if self.kind == Multi {
            repeated(&self.raw, "tx").collect()
        } else {
            self.kind.text_keys().iter().map(|k| self.val(k)).collect()
        }
    }
    fn vectors(&self) -> Result<Vec<Pt>, String> {
        repeated(&self.raw, "av")
            .map(|s| {
                let (x, y) = s.split_once(';').ok_or(BAD)?;
                let v = [x.parse().map_err(|_| BAD)?, y.parse().map_err(|_| BAD)?, 0.];
                valid(v).then_some(v).ok_or_else(|| BAD.to_string())
            })
            .collect()
    }
    fn distances(&self) -> Result<Vec<f64>, String> {
        repeated(&self.raw, "ap")
            .map(|s| {
                s.parse::<f64>()
                    .ok()
                    .filter(|x| x.abs() < 1e13)
                    .ok_or_else(|| BAD.to_owned())
            })
            .collect()
    }
    fn check(&self) -> Result<(), String> {
        let k = self.kind;
        let r = &self.raw;
        let positive = |key| number(r, key).is_ok_and(|v| (1e-8..1e13).contains(&v));
        let rows = self.rows();
        if !self.pts.iter().all(|p| valid(*p))
            || self.pts.len() < 2
            || self.pts.len() > 256
            || self.pts.windows(2).any(|p| norm(delta(p[0], p[1])) < 1e-8)
            || !positive(k.height())
            || !positive("us")
            || !(1e-8..1e10).contains(&self.factor())
            || flag(r, "an").is_err()
            || rows.is_empty()
            || rows.iter().all(|v| v.trim().is_empty())
            || rows.iter().any(|v| v.len() > 4096)
            || k.text_keys().iter().any(|key| field(r, key).is_err())
            || !matches!(self.val("ta"), "0" | "1" | "2")
            || (k != Linear && !matches!(self.val(k.side()), "0" | "1"))
            || k.arrow()
                && (!positive("as")
                    || self
                        .val("at")
                        .parse::<usize>()
                        .map_or(true, |v| v >= ARROWS.len()))
            || k == Position && (!positive("tp2") || number(r, "tr").is_err())
            || k == Linear && number(r, "so").is_err()
            || k.node() && (!positive("tph2") || self.val("nn").trim().is_empty())
            || k == Node && (!positive("rh") || !positive("rv"))
            || k == Cut
                && (!positive("hf")
                    || number(r, "ll").is_err()
                    || !matches!(self.val("ht"), "0" | "1"))
            || k == Comb
                && (number(r, "la").is_err()
                    || self
                        .val("ls")
                        .parse::<usize>()
                        .map_or(true, |v| v >= STEPS.len()))
            || self.vectors()?.len() > 128
            || self.distances()?.len() > 128
        {
            return Err(BAD.into());
        }
        self.budget()
    }
    fn bind_fonts(&mut self, host: &mut dyn HostApi) -> Result<(), String> {
        let id = |host: &mut dyn HostApi, font: &Font| -> Result<u64, String> {
            font.ensure(host)?;
            host.document()
                .text_styles
                .get(&font.name)
                .map(|s| s.handle.value())
                .ok_or_else(|| STALE.to_string())
        };
        self.set(self.kind.font(), id(host, &self.font)?)?;
        if self.kind.node() {
            self.set("tps2", id(host, &self.small)?)?
        }
        Ok(())
    }
    fn shape(&self) -> Shape {
        Shape::Polyline {
            vertices: self.pts.iter().map(|p| [p[0], p[1], 0., 0., 0.]).collect(),
            closed: false,
            elevation: 0.,
            normal: [0., 0., 1.],
        }
    }
    fn data(&self) -> ocs_plugin_api::drawing::DataRecord {
        data_record(self.kind.key(), 1, RecordValue::Text(self.raw.clone()))
    }
    fn create(&mut self, host: &mut dyn HostApi) -> Result<(), String> {
        self.check()?;
        let doc = host.document();
        let c = self.kind.catalog(doc)?;
        if !c.styles.contains(&self.style) {
            return Err(STALE.into());
        }
        let layer = catalog::layer(doc, &self.style)?
            .unwrap_or_else(|| doc.header.current_layer_name.clone());
        if doc.layers.get(&layer).is_none_or(|l| l.is_locked()) {
            return Err("Слой выноски заблокирован.".into());
        }
        let color = catalog::color(&self.style)?;
        self.bind_fonts(host)?;
        let mut changes = vec![];
        if !c.stored {
            changes.push(c.record())
        }
        changes.push(DrawingChange::Create(DrawingObject {
            layer: Some(layer),
            color: Some(color),
            shape: Some(self.shape()),
            xdata: [(APP.into(), vec![DataValue::Text(APP.into())])].into(),
            records: vec![
                data_record("spds.net.app", 90, RecordValue::Int32(self.kind as i32)),
                self.data(),
            ],
            ..Default::default()
        }));
        source::write(host, self.kind.title(), changes, &[Written::Leader(self)])
    }
    fn assign(&mut self, style: &str, fonts: &[Font]) -> Result<(), String> {
        if self.style == style {
            return Ok(());
        }
        self.set("si", catalog::id(style))?;
        self.set("an", source::flag(field(style, "an")? == "1"))?;
        for (dest, src) in [
            (self.kind.height(), "th"),
            ("ta", "ta"),
            ("us", "us"),
            ("at", "at"),
            ("as", "as"),
            ("tp2", "t2"),
            ("ls", "ls"),
            ("ht", "hp"),
        ] {
            if field(&self.raw, dest).is_ok() {
                self.set(dest, field(style, src)?)?
            }
        }
        let name = field(style, "ts")?;
        self.font = fonts.iter().find(|x| x.name == name).ok_or(BAD)?.clone();
        self.small = self.font.clone();
        self.style = style.into();
        Ok(())
    }
}
fn update(host: &mut dyn HostApi, edits: &[(Leader, Leader)]) -> Result<(), String> {
    for (old, new) in edits {
        if load(host, old.handle).as_ref() != Some(old)
            || old.kind != new.kind
            || !new
                .kind
                .catalog(host.document())?
                .styles
                .contains(&new.style)
        {
            return Err(STALE.into());
        }
        new.check()?;
    }
    let mut changes = vec![];
    let mut owners = vec![];
    for (old, new) in edits {
        if old == new {
            continue;
        }
        let mut next = new.clone();
        let (layer, color) = if old.style != new.style {
            (
                catalog::layer(host.document(), &new.style)?,
                Some(catalog::color(&new.style)?),
            )
        } else {
            (None, None)
        };
        if old.font != new.font || old.small != new.small {
            next.bind_fonts(host)?
        }
        changes.push(DrawingChange::Update(DrawingObject {
            layer,
            color,
            handle: Some(format!("{:X}", old.handle.value())),
            shape: (old.pts != new.pts).then(|| new.shape()),
            records: vec![next.data()],
            ..Default::default()
        }));
        owners.push(Written::Leader(new));
    }
    source::write(host, "Выноски", changes, &owners)
}
