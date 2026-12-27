//! Обозначения. Тип записи, позиция в defstyles и геометрия владельца независимы.
use crate::{
    axis::catalog::{self, Catalog},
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
use std::f64::consts::{PI, TAU};
mod boundary;
pub(crate) mod breaks;
mod command;
mod connections;
mod draw;
mod fields;
mod geometry;
mod scales;
pub(crate) use scales::ViewScales;
pub(crate) mod native;
pub(crate) mod styles;
#[cfg(test)]
mod tests;
pub(crate) use command::{dispatch, edit};
pub(crate) use fields::{edit_property, section};
use geometry::{Path, P, X, Y};
const APP: &str = "SPDS.NET";
const BAD: &str = "Проверьте параметры и геометрию обозначения.";
const STALE: &str = "Изменился объект или стиль. Повторите выбор.";
const EPS: f64 = 1e-8;
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Node,
    Slope,
    End,
    Fragment,
    Change,
    Marker,
    Range,
    Room,
    Hole,
    Cut,
    View,
    Caption,
    Break,
    Boundary,
    Weld,
    Leg,
    Assembly,
    Joint,
}
const CONNECTIONS: [Kind; 4] = [Kind::Weld, Kind::Leg, Kind::Assembly, Kind::Joint];
use Kind::*;
const KINDS: [Kind; 9] = [
    Node, Slope, End, Fragment, Change, Marker, Range, Room, Hole,
];
const VIEWS: [Kind; 3] = [Cut, View, Caption];
fn all_kinds() -> impl Iterator<Item = Kind> {
    KINDS
        .into_iter()
        .chain(VIEWS)
        .chain([Break, Boundary])
        .chain(CONNECTIONS)
}
pub(crate) fn by_slot(slot: usize) -> Option<Kind> {
    all_kinds().find(|k| k.slot() == slot)
}
impl Kind {
    fn views(self) -> bool {
        VIEWS.contains(&self)
    }
    fn slot(self) -> usize {
        [
            13, 14, 33, 28, 32, 30, 31, 29, 15, 16, 17, 18, 27, 19, 23, 24, 25, 26,
        ][self as usize]
    }
    pub(crate) fn code(self) -> &'static str {
        [
            "12", "13", "28", "30", "31", "32", "35", "29", "14", "15", "16", "17", "27", "18",
            "23", "24", "25", "26",
        ][self as usize]
    }
    fn key(self) -> &'static str {
        if self == Caption {
            "spds.net.viewlabel"
        } else if self == Room {
            "spds.net.areamerker"
        } else {
            self.style_key()
        }
    }
    pub(crate) fn style_key(self) -> &'static str {
        [
            "spds.net.nodemark",
            "spds.net.dipkey",
            "spds.net.endmarker",
            "spds.net.fragment",
            "spds.net.revisionmark",
            "spds.net.posmark",
            "spds.net.allocationrange",
            "spds.net.areamarker",
            "spds.net.holefilling",
            "spds.net.section",
            "spds.net.view",
            "spds.net.viewlable", // В каталоге и у владельца написание различается.
            "spds.net.break",
            "spds.net.boundingform",
            "spds.net.weldjoint",
            "spds.net.weldleg",
            "spds.net.weldassembly",
            "spds.net.deadjoint",
        ][self as usize]
    }
    fn title(self) -> &'static str {
        [
            "Обозначение узла",
            "Обозначение уклона",
            "Конечный маркер",
            "Обозначение фрагмента",
            "Маркер изменения",
            "Позиционный маркер",
            "Диапазон распределения",
            "Обозначение помещения",
            "Заливка отверстий",
            "Сечение/Разрез",
            "Вид",
            "Обозначение вида",
            "Обрывы",
            "Граничные формы",
            "Сварной шов",
            "Сварной катет",
            "Сварное соединение",
            "Неразъёмное соединение",
        ][self as usize]
    }
    fn cmd(self) -> &'static str {
        [
            "SPDS_NODE",
            "SPDS_SLOPE",
            "SPDS_END_MARK",
            "SPDS_FRAGMENT",
            "SPDS_CHANGE",
            "SPDS_MARKER",
            "SPDS_RANGE",
            "SPDS_ROOM",
            "SPDS_HOLE",
            "SPDS_SECTION",
            "SPDS_VIEW",
            "SPDS_VIEW_TITLE",
            "SPDS_BREAK",
            "SPDS_HATCH",
            "SPDS_WELD",
            "SPDS_WELD_LEG",
            "SPDS_WELD_RODS",
            "SPDS_JOINT_WELD",
        ][self as usize]
    }
    fn base(self) -> &'static str {
        match self {
 Weld=>"tp23|id23|nmСварной шов|ln*Текущий*|cm192|ci256|lc1|hc2|hr2|gl3|sl4|bs9|as5|sd3|hb2|hg2|wt0|sc4.5|sr2|ss2.5|an1|us1|",
 Leg=>"tp24|id24|nmСварной катет|ln*Текущий*|cm192|ci256|lc1|cl5|us1|",
 Assembly=>"tp25|id25|nmСварное соединение|ln*Текущий*|cm192|ci256|lc1|us0|",
 Joint=>"tp26|id26|nmНеразъемное соединение|ln*Текущий*|cm192|ci256|lc1|tsGOST-2.304_Type-B|th3.5|ov0.9|oh1.5|sh2.5|bf0|bb0|gtГОСТ 2.313-82|cw0|sz0|cc|mj0|jn1|sm|jc|cs|az3|at1|js|jz|wt|an1|us1|",
 Boundary=>"tp18|id19|nmГраничные формы|ln*Текущий*|lc1|cm192|ci256|wg6|wl8|wt2|gh4|ga0|gs4.5|bh4|ba0|bs4.5|th10|tr0.2|ts1.5|dh10|ds5|an1|us1|",
 Break=>"tp27|id27|nmОбрывы|ln*Текущий*|lc1|cm192|ci256|wa10|oh3|zl5|zh10|an1|us1",
 Cut=>"tp15|id16|nmСечение/Разрез|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|oh0.9|ov1.5|m110|m28|al10|ao2|tn0.5|ta1|sh2.5|as5|an1|us1|",
 View=>"tp16|id17|nmВид|th3.5|sh2.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|ov0.9|oh1.5|al10|as5|an1|us1|",
 Caption=>"tp17|id18|nmОбозначение вида|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|sh2.5|an1|us1|",
 Node=>"tp12|id13|nmОбозначение узла|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|sh2.5|dm12|an1|us1|",
 Slope=>"tp13|id14|nmОбозначение уклона|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|vt0|ov0.9|oh1.5|pr2|as3|an1|us1|",
 End=>"tp28|id33|nmКонечный маркер|ln*Текущий*|cm192|ci256|a13|a23|b13.5|b23.5|lc1|an1|us1|",
 Fragment=>"tp30|id28|nmОбозначение фрагмента|th3.5|tsGOST-2.304_Type-B|ln*Текущий*|cm192|ci256|lc1|ov0.9|oh1.5|ml4|rd5|an1|us1",
 Change=>"tp31|id32|nmМаркер изменения|tsGOST-2.304_Type-B|ln*Текущий*|cm192|as0|ci256|vo0.9|ho1.5|th3.5|sh2.5|lc1|an1|us1|",
 Marker=>"tp32|id30|nmПозиционный маркер|ln*Текущий*|cm192|ci256|ms12|sp1|th3.5|tsGOST-2.304_Type-B|lc1|an1|us1",
 Range=>"tp35|id31|nmДиапазон распределений|ln*Текущий*|el4.5|pr0.75|as3|lc1|cm192|ci256|an1|us1|",
 Room=>"tp29|id29|nmМаркер помещения|tsGOST-2.304_Type-B|ln*Текущий*|bl*Текущий*|vo0.9|ho0.9|ds,|mr6|th3.5|sh2.5|lc1|cm192|ci256|pr3|rm1|sb1|an1|us1",
 Hole=>"tp14|id15|nmЗаливка отверстий|ln*Текущий*|cm192|ci256|lc1|oa2|tr45|td0|an1|us1",
 }
    }
    fn catalog(self, doc: &CadDocument) -> Result<Catalog, String> {
        Catalog::load_slot(doc, self.slot(), self.base())
    }
    fn font_keys(self) -> &'static [&'static str] {
        match self {
            Cut | View | Caption => &["ts1", "ts2"],
            Joint | Node => &["tps1", "tps2"],
            Change | Room => &["ps1", "ps2"],
            Slope | Marker | Fragment => &["tps"],
            _ => &[],
        }
    }
    fn height(self) -> &'static str {
        match self {
            Cut | View | Caption => "th1",
            Joint | Node => "tph1",
            Room | Change => "ph1",
            _ => "tph",
        }
    }
    fn circle(self) -> bool {
        matches!(self, Hole | Marker)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sign {
    kind: Kind,
    handle: Handle,
    path: Path,
    raw: String,
    style: String,
    font: Font,
    paper: f64,
}
impl Sign {
    fn val(&self, k: &str) -> &str {
        field(&self.raw, k).unwrap_or_default()
    }
    fn n(&self, k: &str) -> f64 {
        number(&self.raw, k).unwrap_or_default()
    }
    fn st(&self, k: &str) -> f64 {
        number(&self.style, k).unwrap_or_default()
    }
    fn set(&mut self, k: &str, v: impl ToString) -> Result<(), String> {
        self.raw = patch(&self.raw, &[(k, v.to_string())])?;
        Ok(())
    }
    fn factor(&self) -> f64 {
        if self.kind == Assembly {
            return 1.;
        }
        self.n("us")
            * if self.val("an") == "True" {
                self.paper
            } else {
                1.
            }
    }
    fn fresh(doc: &CadDocument, k: Kind, style: &str) -> Result<Self, String> {
        Self::from_style(
            k,
            style,
            &Font::for_doc(doc),
            1. / doc.header.annotation_scale_value,
        )
    }
    fn from_style(k: Kind, style: &str, fonts: &[Font], paper: f64) -> Result<Self, String> {
        let raw=match k{
 Weld=>"xd23|si23|tp0|sh2|ss2|sl3|bl9|al5|st3|ch2|cs2.5|bh2|bs2|bj2|bg4.5|sd1|anTrue|us1",
 Leg=>"xd24|vr2|si24|cl5|us1",
 Assembly=>"xd25|si25|tp0|sl1|sr0|op0|bv0|cr0|c1r10|c2r20|c1x10|c1y10|c2x20|c2y20|p1x20|p1y20|p1x20|p1y20|p2x20|p2y20|p2x20|p2y20|wt0",
 Joint=>"xd26|si26|ot0|exTrue|cn|nm1|ct|clFalse|mnFalse|gsГОСТ 2.313-82|ds|wm|ls|js|jk0|st|se0|sn0|at1|as3|r10|r2|r30|r4|tph13.5|tps10|tpr10|tph22.5|tps20|tpr20|anTrue|us1",
 Boundary=>"xd18|si19|vr1|ft0|sd0|bp0|bh4|bs4.5|bf0|wl8|ws6|ww2|gh4|gs4.5|ga0|th10|ts1.5|tr0.2|hh10|hs5|anTrue|us1",
 Break=>"xd27|si27|ft0|fl0|ln5|ht10|hh0|of3|wr10|irFalse|dh10|dv10|sd0|ha1.5707963267949|hl0|anTrue|us1",
 Cut=>"xd15|si16|pr|sm|sh|th13.5|ts10|tr10|th22.5|ts20|tr20|dr5|x10.9|y11.5|x20.9|y21.5|ssTrue|anTrue|us1",
 View=>"xd16|si17|pr|smA|sh|th13.5|ts10|tr10|th22.5|ts20|tr20|x11.5|y10.9|anTrue|us1",
 Caption=>"xd17|si18|pr|smА|sh|th13.5|ts10|tr10|th22.5|ts20|tr20|v20|anTrue|us1",
 Node=>"xd12|si13|dm12|nn1|sn|tph13.5|tps10|tpr10|tph22.5|tps20|tpr20|anTrue|us1",
 Slope=>"xd13|si14|vr2|as3|pr2|vt0|op0|cv0|tpx0|tpy0|tpz0|tph3.5|tps0|tpr0|dx0|dy0|anTrue|us1",
 End=>"xd28|si33|st0|et0|a13|a23|b13.5|b23.5|anTrue|us1",
 Fragment=>"xd30|vr0|si28|tph3.5|tps0|tpr0|ml4|rd5|fvВведите текст|4x0|4y0|anTrue|us1",
 Change=>"xd31|si32|tsGOST-2.304_Type-B|tv1.1|nt|at0|vi1|ph13.5|ps10|pr10|ph22.5|ps20|pr20|anTrue|us1",
 Marker=>"xd32|si30|tsGOST-2.304_Type-B|tv1|sh1|sz12|tph3.5|tps0|tpr0|anTrue|us1",
 Range=>"xd35|si31|fe1|se1|dr0|anTrue|us1",
 Room=>"xd29|si29|tv|on1|rm1|nnПомещение|tsGOST-2.304_Type-B|th3.5|rt1|et1|ft4|ms1000|sbTrue|ph13.5|ps10|pr10|ph22.5|ps20|pr20|blh0|bln*Текущий*|anTrue|us1|pc3|mv0;0;0|ml0;0|vr2",
 Hole=>"xd14|si15|q10|q21|q30|q41|th0|dm10|rt0|to0.5|anTrue|us1",
 };
        let mut m = Self {
            kind: k,
            handle: Handle::NULL,
            path: Path::default(),
            raw: raw.into(),
            style: String::new(),
            font: fonts[0].clone(),
            paper,
        };
        m.assign(style, fonts)?;
        Ok(m)
    }
    fn assign(&mut self, style: &str, fonts: &[Font]) -> Result<(), String> {
        if self.style == style {
            return Ok(());
        }
        let k = self.kind;
        self.set("si", catalog::id(style))?;
        if !matches!(k, Leg | Assembly) {
            self.set("an", source::flag(field(style, "an")? == "1"))?;
        }
        if k != Assembly {
            self.set("us", number(style, "us")?)?;
        }
        if !k.font_keys().is_empty() {
            let name = field(style, "ts")?;
            self.font = fonts
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case(name))
                .ok_or("Стиль текста недоступен.")?
                .clone();
            if matches!(k, Marker | Room | Change) {
                self.set("ts", name)?
            }
            self.set(k.height(), number(style, "th")?)?;
        }
        let same: &[&str] = match k {
            Node => &["dm"],
            Slope => &["vt", "as", "pr"],
            End => &["a1", "b1", "a2", "b2"],
            Fragment => &["ml", "rd"],
            Room => &["th", "rm"],
            _ => &[],
        };
        for key in same {
            self.set(key, number(style, key)?)?
        }
        match k {
            Cut | View | Caption => {
                self.set("th2", number(style, "sh")?)?;
                for (x, y) in match k {
                    Cut => &[("x1", "y1"), ("x2", "y2")][..],
                    View => &[("x1", "y1")],
                    _ => &[],
                } {
                    self.set(x, number(style, "oh")?)?;
                    self.set(y, number(style, "ov")?)?;
                }
            }
            Weld => {
                for &(key, attr, _) in connections::DIMS {
                    self.set(key, number(style, attr)?)?;
                }
                self.set("bj", number(style, "sr")?)?;
                self.set("tp", number(style, "wt")?)?;
            }
            Leg => self.set("cl", number(style, "cl")?)?,
            Joint => self.joint_style(style)?,
            Node => self.set("tph2", number(style, "sh")?)?,
            Change => {
                self.set("ph2", number(style, "sh")?)?;
                self.set("at", number(style, "as")?)?
            }
            Room => {
                self.set("ph2", number(style, "sh")?)?;
                self.set("pc", number(style, "pr")?)?;
                let name = field(style, "bl")?;
                if self.val("bln") != name {
                    self.set("bln", name)?;
                    self.set("blh", 0)?;
                }
                self.set("sb", source::flag(field(style, "sb")? == "1"))?
            }
            Marker => {
                self.set("sz", number(style, "ms")?)?;
                self.set("sh", number(style, "sp")?)?
            }
            Boundary => {
                for &(key, attr, _, _, _) in boundary::PARAMS {
                    self.set(key, number(style, attr)?)?;
                }
            }
            Break => {
                for (key, attr) in breaks::DIMENSIONS {
                    self.set(key, number(style, attr)?)?;
                }
            }
            Hole => self.set("th", number(style, "td")?)?,
            _ => (),
        }
        self.style = style.to_string();
        self.resize();
        Ok(())
    }
    fn bind(&mut self, host: &mut dyn HostApi) -> Result<(), String> {
        if !self.kind.font_keys().is_empty() {
            self.font.ensure(host)?;
            let id = host
                .document()
                .text_styles
                .get(&self.font.name)
                .ok_or(STALE)?
                .handle
                .value();
            for key in self.kind.font_keys() {
                self.set(key, id)?
            }
        }
        if self.kind == Room && self.val("blh") == "0" {
            let doc = host.document();
            let layer = doc
                .layers
                .get(if self.val("bln") == catalog::CURRENT {
                    &doc.header.current_layer_name
                } else {
                    self.val("bln")
                })
                .filter(|layer| !layer.is_locked())
                .ok_or("Слой контура отсутствует или заблокирован.")?;
            self.set("blh", layer.handle.value())?;
        }
        Ok(())
    }
    fn resize(&mut self) {
        let k = self.kind;
        if k == Leg && self.path.pts.len() == 4 {
            let a = self.path.pts[0];
            let length = self.n("cl") * self.factor();
            for p in &mut self.path.pts[1..3] {
                *p = a + (*p - a).unit() * length;
            }
        }
        if self.path.pts.len() >= 2 && (k.circle() || k == Node) {
            let a = self.path.pts[0];
            let v = self.path.pts[1] - a;
            let u = if v.len() < EPS { X } else { v.unit() };
            self.path.pts[1] = a + u * match k {
                // У позиции радиус владельца равен размеру в модели. Для узла
                // и отверстия геометрия владельца хранится в бумажных единицах.
                Marker => self.n("sz") * self.factor(),
                _ => self.n("dm") * 0.5,
            };
        }
    }
    fn shape(&self) -> Shape {
        if self.kind.circle() {
            return Shape::Circle {
                center: self.path.pts[0].pt(0.),
                radius: (self.path.pts[1] - self.path.pts[0]).len(),
                normal: [0., 0., 1.],
            };
        }
        Shape::Polyline {
            vertices: self
                .path
                .pts
                .iter()
                .enumerate()
                .map(|(i, p)| [p.0, p.1, self.path.bulge(i), 0., 0.])
                .collect(),
            closed: self.path.closed,
            elevation: 0.,
            normal: [0., 0., 1.],
        }
    }
    fn data(&self) -> ocs_plugin_api::drawing::DataRecord {
        data_record(self.kind.key(), 1, RecordValue::Text(self.raw.clone()))
    }
    fn check(&self) -> Result<(), String> {
        self.validate_geometry()?;
        self.budget()
    }
    fn validate_geometry(&self) -> Result<(), String> {
        self.validate_fields()?;
        let pts = &self.path.pts;
        if !self.path.valid()
            || self.marker().is_err()
            || !(1e-8..1e10).contains(&self.factor())
            || !matches!(self.kind, Leg | Assembly) && flag(&self.raw, "an").is_err()
            || match self.kind {
                Room => {
                    !self.path.closed
                        || self.path.area() < EPS
                        || self.marker().is_err()
                        || self.n("ms") <= 0.
                }
                Boundary | Weld => false,
                Leg => pts.len() != 4 || (pts[0] - pts[3]).len() > EPS || self.path.area() < EPS,
                Assembly => !self.valid_assembly(),
                Break => pts.len() != 2 || !self.valid_break(),
                Range => pts.len() != 3,
                End | Cut => self.path.closed,
                _ => pts.len() != 2,
            }
        {
            return Err(BAD.into());
        }
        Ok(())
    }
}
pub(crate) fn read(doc: &CadDocument, e: &E) -> Option<Sign> {
    let common = e.common();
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
    let k = all_kinds().find(|k| k.code() == n.to_string())?;
    if k.circle() != matches!(e, E::Circle(_)) || !matches!(e, E::Circle(_) | E::LwPolyline(_)) {
        return None;
    }
    let ObjectType::XRecord(o) = doc.objects.get(&d.get(k.key())?)? else {
        return None;
    };
    if !c.entries_complete || c.owner != dict || o.owner != dict || d.owner != common.handle {
        return None;
    }
    let raw = record(o)?;
    if field(raw, "xd").ok()? != k.code()
        || match k {
            Leg | Room | Slope => field(raw, "vr").ok()? != "2",
            Boundary => field(raw, "vr").ok()? != "1",
            Fragment => field(raw, "vr").ok()? != "0",
            _ => raw.split('|').any(|p| p.starts_with("vr")),
        }
    {
        return None;
    }
    let id = field(raw, "si").ok()?;
    let style = k
        .catalog(doc)
        .ok()?
        .styles
        .into_iter()
        .find(|s| catalog::id(s) == id)?;
    let fonts = Font::for_doc(doc);
    let font = if let Some(key) = k.font_keys().first() {
        let id = field(raw, key).ok()?.parse::<u64>().ok()?;
        let f = doc.text_styles.iter().find(|f| f.handle.value() == id)?;
        fonts.into_iter().find(|x| x.name == f.name)?
    } else {
        fonts[0].clone()
    };
    let path = Path::from_entity(e)?;
    if !matches!(k, Boundary | Weld) && path.closed != (k == Room)
        || !matches!(k, Room | End | Boundary | Weld | Assembly)
            && path.bulges.iter().any(|b| *b != 0.)
    {
        return None;
    }
    let m = Sign {
        kind: k,
        handle: common.handle,
        path,
        raw: raw.into(),
        style,
        font,
        paper: if matches!(k, Boundary | Weld | Joint)
            && doc.block_records.iter().any(|b| {
                b.handle == common.owner_handle
                    && b.name.to_ascii_lowercase().starts_with("*paper_space")
            }) {
            1.
        } else {
            1. / doc.header.annotation_scale_value
        },
    };
    // Даже для слишком плотного рисунка оставляем доступ к параметрам:
    // можно увеличить шаг, не заменяя владельца и его неизвестные поля.
    if matches!(k, Boundary | Weld) {
        m.validate_geometry().ok()?;
    } else {
        m.check().ok()?;
    }
    Some(m)
}
pub(crate) fn load(host: &dyn HostApi, h: Handle) -> Option<Sign> {
    let doc = host.document();
    let e = doc.get_entity(h)?;
    if doc.layers.get(&e.common().layer)?.is_locked() {
        return None;
    }
    read(doc, e)
}
fn update(host: &mut dyn HostApi, edits: &[(Sign, Sign)]) -> Result<(), String> {
    for (old, m) in edits {
        if load(host, old.handle).as_ref() != Some(old)
            || old.kind != m.kind
            || !m.kind.catalog(host.document())?.styles.contains(&m.style)
        {
            return Err(STALE.into());
        }
        m.check()?;
    }
    let mut changes = vec![];
    let mut owners = vec![];
    for (old, m) in edits {
        if old == m {
            continue;
        }
        let mut next = m.clone();
        if old.font != m.font || (m.kind == Room && m.val("blh") == "0") {
            next.bind(host)?
        }
        let mut obj = DrawingObject {
            handle: Some(format!("{:X}", m.handle.value())),
            shape: (old.path != m.path).then(|| m.shape()),
            records: vec![next.data()],
            ..Default::default()
        };
        if old.style != m.style {
            obj.layer = catalog::layer(host.document(), &m.style)?;
            obj.color = Some(catalog::color(&m.style)?)
        }
        changes.push(DrawingChange::Update(obj));
        owners.push(Written::Sign(m))
    }
    source::write(host, "Обозначения", changes, &owners)
}
// Первое обозначение материализует встроенные стили всей панели и
// общую таблицу выбора стилей. Существующие и неизвестные записи не
// переписываем. Все записи входят в ту же транзакцию, что и владелец.
fn creation_records(doc: &CadDocument, cat: &Catalog, available: usize) -> Vec<DrawingChange> {
    let mut records = vec![];
    if !cat.stored {
        records.push(cat.record());
    }
    if records.len() < available {
        records.extend(cat.missing_defaults());
    }
    if cat.slot == Break.slot() || cat.slot == Boundary.slot() {
        return records;
    }
    // Для предельной серии позиций приоритет имеет используемый стиль.
    for k in if VIEWS.iter().any(|k| k.slot() == cat.slot) {
        &VIEWS[..]
    } else if CONNECTIONS.iter().any(|k| k.slot() == cat.slot) {
        &CONNECTIONS[..]
    } else {
        &KINDS[..]
    } {
        if records.len() >= available {
            break;
        }
        if k.slot() != cat.slot {
            if let Ok(other) = k.catalog(doc) {
                if !other.stored {
                    records.push(other.record());
                }
            }
        }
    }
    records
}
fn create(
    host: &mut dyn HostApi,
    items: &mut [Sign],
    support: Option<geometry::Support>,
) -> Result<(), String> {
    let m = items.first().ok_or(BAD)?;
    let k = m.kind;
    let doc = host.document();
    let cat = k.catalog(doc)?;
    let mut layer =
        catalog::layer(doc, &m.style)?.unwrap_or_else(|| doc.header.current_layer_name.clone());
    let mut changes = vec![];
    let mut reuse = None;
    if let Some(s) = support {
        let h = s.handle;
        let e = doc.get_entity(h).ok_or(STALE)?;
        if geometry::Support::new(e).as_ref() != Some(&s) {
            return Err(STALE.into());
        }
        if matches!(k, Boundary | Weld)
            && (!matches!(e, E::LwPolyline(_))
                || !crate::frame::paper::current(host).any(|e| e.common().handle == h))
        {
            return Err(STALE.into());
        }
        if matches!(k, Hole | End | Boundary | Weld) {
            layer = e.common().layer.clone();
            if e.common().xdictionary_handle.is_some()
                || !e.common().extended_data.records().is_empty()
                || !e.common().reactors.is_empty()
            {
                return Err("У опоры есть связанные данные. Выберите простую геометрию.".into());
            }
            let id = format!("{:X}", h.value());
            if matches!(e, E::LwPolyline(_) | E::Circle(_)) {
                reuse = Some(id)
            } else {
                changes.push(DrawingChange::Erase(id))
            }
        }
    }
    if doc.layers.get(&layer).is_none_or(|l| l.is_locked()) {
        return Err("Слой заблокирован.".into());
    }
    let room = ocs_plugin_api::ops::MAX_OP_ITEMS.saturating_sub(changes.len() + items.len());
    changes.extend(creation_records(doc, &cat, room));
    let color = catalog::color(&m.style)?;
    if changes.len() + items.len() > ocs_plugin_api::ops::MAX_OP_ITEMS {
        return Err("Слишком много марок для одной операции.".into());
    }
    for item in items.iter() {
        if item.kind != k || !cat.styles.contains(&item.style) {
            return Err(STALE.into());
        }
        item.check()?;
    }
    for item in items.iter_mut() {
        item.bind(host)?;
        let obj = DrawingObject {
            handle: reuse.clone(),
            layer: reuse.is_none().then(|| layer.clone()),
            color: reuse.is_none().then(|| color.clone()),
            shape: (reuse.is_none() || k == Hole).then(|| item.shape()),
            xdata: [(APP.into(), vec![DataValue::Text(APP.into())])].into(),
            records: vec![
                data_record(
                    "spds.net.app",
                    90,
                    RecordValue::Int32(k.code().parse().unwrap()),
                ),
                item.data(),
            ],
            ..Default::default()
        };
        changes.push(if reuse.is_some() {
            DrawingChange::Update(obj)
        } else {
            DrawingChange::Create(obj)
        });
    }
    // Сначала создаём замену, затем снимаем исходный отрезок или дугу.
    if matches!(changes.first(), Some(DrawingChange::Erase(_))) {
        changes.rotate_left(1);
    }
    source::write(
        host,
        k.title(),
        changes,
        &items.iter().map(Written::Sign).collect::<Vec<_>>(),
    )
}

// При перемещении и повороте редактор изменяет владельца, но не координаты
// в строках XRECORD. Применяем ту же изометрию к точке текста. Для COPY
// соответствие по неизменённой строке должно быть однозначным.
#[derive(Default, Clone)]
pub(crate) struct Anchors(Vec<Sign>);

// Храним только две стороны последнего успешно записанного преобразования.
// Это позволяет узнать как повторную команду, так и объединённую отмену,
// даже если к доставке уведомления уже изменились вершины следующего шага.
pub(crate) struct AnchorHistory {
    old: Anchors,
    new: Anchors,
}
impl AnchorHistory {
    pub(crate) fn capture(
        host: &dyn HostApi,
        before: &Anchors,
        handles: &[Handle],
        edits: &[(Sign, Sign)],
    ) -> Option<Self> {
        if edits.is_empty() {
            return None;
        }
        let mut old = vec![];
        let mut new = vec![];
        for prior in before.0.iter().filter(|m| handles.contains(&m.handle)) {
            let current = load(host, prior.handle)?;
            if current.kind != prior.kind
                || current.raw != prior.raw
                || current.style != prior.style
            {
                return None;
            }
            let next = edits
                .iter()
                .find(|(a, _)| a.handle == prior.handle)
                .map(|(_, m)| m.clone())
                .unwrap_or(current);
            old.push(prior.clone());
            new.push(next);
        }
        old.iter()
            .zip(&new)
            .any(|(a, b)| a.raw != b.raw)
            .then_some(Self {
                old: Anchors(old),
                new: Anchors(new),
            })
    }

    fn state(self, current: &Anchors) -> Option<Anchors> {
        let matches = |saved: &Anchors| {
            saved.0.len() == current.0.len()
                && saved.0.iter().all(|m| {
                    current.0.iter().any(|a| {
                        a.handle == m.handle
                            && a.kind == m.kind
                            && a.raw == m.raw
                            && a.style == m.style
                    })
                })
        };
        match (matches(&self.old), matches(&self.new)) {
            (true, false) => Some(self.old),
            (false, true) => Some(self.new),
            _ => None,
        }
    }

    pub(crate) fn recover(self, host: &dyn HostApi) -> Option<Anchors> {
        let current = self
            .old
            .0
            .iter()
            .map(|m| load(host, m.handle))
            .collect::<Option<Vec<_>>>()?;
        self.state(&Anchors(current))
    }
}

impl Sign {
    fn has_world_points(&self) -> bool {
        self.kind == Slope || self.kind == Assembly && self.val("tp") == "1"
    }
    fn transform_record(&mut self, map: impl Fn(P) -> P) -> Result<(), String> {
        if self.kind == Assembly {
            self.transform_rod_plate(map)
        } else {
            self.place(map(self.marker()?))
        }
    }
}

impl Anchors {
    pub(crate) fn restore(&mut self, matrices: &native::Changes) {
        for sign in &mut self.0 {
            if let Some(matrix) = matrices.get(&sign.handle.value()) {
                for p in &mut sign.path.pts {
                    *p = native::original(matrix, *p);
                }
            }
        }
    }

    pub(crate) fn collect(&mut self, doc: &CadDocument, e: &E) {
        if let Some(m) = read(doc, e)
            .filter(|m| m.has_world_points() || matches!(m.kind, Fragment | Room | Range))
        {
            self.0.push(m)
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(crate) fn needs_copy(&self, ids: &[Handle]) -> bool {
        self.0
            .iter()
            .any(|m| m.has_world_points() && ids.contains(&m.handle))
    }
    pub(crate) fn transformed(
        &self,
        host: &mut dyn HostApi,
        handles: &[Handle],
        copy: bool,
        transforms: &native::Changes,
    ) -> Result<Vec<(Sign, Sign)>, String> {
        let mut edits = vec![];
        for &h in handles {
            let Some(now) = load(host, h) else { continue };
            // Уклон и стержень на пластине хранят точки в системе модели.
            // У копии запись ещё от источника, а вершины уже новые.
            if now.has_world_points() {
                if let Some(matrix) = transforms.get(&h.value()) {
                    let mut next = now.clone();
                    next.transform_record(|p| native::apply(matrix, p))?;
                    if now != next {
                        edits.push((now, next));
                    }
                    continue;
                }
            }
            let mut candidates = self.0.iter().filter(|old| {
                let source = if copy {
                    old.has_world_points() && !handles.contains(&old.handle)
                } else {
                    old.handle == h
                };
                source && old.raw == now.raw && old.kind == now.kind
            });
            let Some(old) = candidates.next() else {
                continue;
            };
            if candidates.next().is_some()
                || old.path == now.path
                || old.path.pts.len() != now.path.pts.len()
            {
                continue;
            }
            let a = old.path.pts[0];
            let b = now.path.pts[0];
            let u = (old.path.pts[1] - a).unit();
            let v = (now.path.pts[1] - b).unit();
            let transform = |p: P| b + v * (p - a).dot(u) + v.n() * (p - a).dot(u.n());
            if old
                .path
                .pts
                .iter()
                .zip(&now.path.pts)
                .any(|(&x, &y)| (transform(x) - y).len() > 1e-6)
            {
                continue;
            }
            if !old.has_world_points() && (u - v).len() < EPS {
                continue;
            }
            let mut next = now.clone();
            next.transform_record(transform)?;
            if old.kind == Range {
                next.set("dr", (old.n("dr") + v.ang() - u.ang()).rem_euclid(TAU))?;
            }
            if now != next {
                edits.push((now, next))
            }
        }
        Ok(edits)
    }
}
// До завершения COPY используем рассчитанную подпись только при
// отрисовке. Её положение в DWG фиксируем вместе со всеми размещениями.
#[derive(Clone, Default)]
pub(crate) struct CopyEdits(std::sync::Arc<std::collections::BTreeMap<Handle, (Sign, Sign)>>);
impl CopyEdits {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn extend(&mut self, changes: Vec<(Sign, Sign)>) {
        if !changes.is_empty() {
            std::sync::Arc::make_mut(&mut self.0).extend(
                changes
                    .into_iter()
                    .map(|(old, new)| (old.handle, (old, new))),
            );
        }
    }

    pub(crate) fn preview<'a>(&'a self, current: &Sign) -> Option<&'a Sign> {
        self.0
            .get(&current.handle)
            .filter(|(old, _)| old == current)
            .map(|(_, new)| new)
    }

    pub(crate) fn commit(
        self,
        host: &mut dyn HostApi,
        tab: u64,
        version: u64,
        frames: Vec<ocs_plugin_api::drawing::DrawingChange>,
    ) -> Result<(), String> {
        // Внутренний Undo в COPY мог убрать одно из размещений.
        let edits = std::sync::Arc::unwrap_or_clone(self.0)
            .into_iter()
            .filter_map(|(h, pair)| (load(host, h).as_ref() == Some(&pair.0)).then_some(pair))
            .collect::<Vec<_>>();
        if edits.is_empty() && frames.is_empty() {
            return Ok(());
        }
        host.begin_undo_group_joining(
            if frames.is_empty() {
                "Обозначения"
            } else {
                "Копирование СПДС"
            },
            tab,
            version,
        );
        let result = edits
            .chunks(ocs_plugin_api::ops::MAX_OP_ITEMS)
            .try_for_each(|chunk| update(host, chunk))
            .and_then(|_| crate::level::series::source::write(host, "Форматы", frames, &[]));
        host.end_undo_group();
        result
    }
}

pub(crate) fn apply_anchors(host: &mut dyn HostApi, edits: &[(Sign, Sign)]) -> Result<(), String> {
    update(host, edits)
}
