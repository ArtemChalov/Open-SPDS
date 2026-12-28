//! Серия высот на разрезе. Начало знака — первая вершина или база INSERT.
use super::*;
use crate::tools::metrics::Font;
use ocs_plugin_api::host::{
    CustomGripEvent, PluginGrip, PluginGripBased, PluginGripShape, XRecordEntry, XRecordValue,
};
use serde::{Deserialize, Serialize};

pub(crate) const PREFIX: &str = "SPDS_LEVEL_AUTO";
const TITLE: &str = "Open SPDS · Отметка уровня";
const SETTINGS: &str = "SPDS_LEVEL_SETTINGS";
const DEFAULTS: &str = "SPDS_LEVEL_DEFAULTS";
const OPEN_DEFAULTS: &str = "SPDS_LEVEL_OPEN_DEFAULTS";
const NEXT: &str = "SPDS_LEVEL_NEXT";
const META: &str = "SPDS_LEVEL_DATA";
pub(super) const PATH: &[&str] = &["OPEN_SPDS"];
pub(super) const KEY: &str = "LEVEL_TEXT";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Format {
    pub(super) link: Option<uuid::Uuid>,
    pub(super) height: f64,
    pub(super) digits: usize,
    pub(super) font: Font,
}
impl Format {
    fn level_label(&self, delta: f64, net: Option<&net::Net>) -> String {
        let mut value = self.value(delta * (net.map_or(0.001, |n| n.measure) * 1000.));
        if let Some(n) = net {
            if !n.plus
                || value
                    .trim_start_matches('+')
                    .chars()
                    .all(|c| matches!(c, '0' | ','))
            {
                value = value.trim_start_matches('+').to_owned();
            }
            if !n.replacement.is_empty() {
                value = n.replacement.clone();
            }
        }
        value
    }

    pub(super) fn load(host: &dyn HostApi, fonts: &[Font], key: &str) -> Self {
        let mut format = Self::defaults(host, fonts, key);
        super::style::apply_current(host, fonts, &mut format);
        format
    }

    pub(super) fn defaults(host: &dyn HostApi, fonts: &[Font], key: &str) -> Self {
        Self::from_defaults(host.read_xrecord(PATH, key).unwrap_or_default(), fonts)
    }

    pub(super) fn from_defaults(saved: Vec<XRecordEntry>, fonts: &[Font]) -> Self {
        let (height, digits, name) = match saved.as_slice() {
            [XRecordEntry {
                value: XRecordValue::Double(h),
                ..
            }, XRecordEntry {
                value: XRecordValue::Int16(n),
                ..
            }, XRecordEntry {
                value: XRecordValue::String(f),
                ..
            }] if (0.01..=1000.).contains(h) && (1..=4).contains(n) => {
                (*h, *n as usize, f.as_str())
            }
            _ => (5., 3, crate::tools::metrics::gost::BASE),
        };
        let find = |name: &str| fonts.iter().find(|f| f.name.eq_ignore_ascii_case(name));
        let font = find(name).or_else(|| find("Standard")).unwrap().clone();
        Self {
            link: None,
            height,
            digits,
            font,
        }
    }

    pub(super) fn save(&self, host: &mut dyn HostApi, key: &str) -> Result<(), String> {
        self.font.ensure(host)?;
        let entries = vec![
            XRecordEntry::double(40, self.height),
            XRecordEntry::int16(70, self.digits as i16),
            XRecordEntry::string(1, &self.font.name),
        ];
        match host.read_xrecord(PATH, key) {
            Ok(old) if old == entries => return Ok(()),
            Ok(_) => host.update_xrecord(PATH, key, entries)?,
            Err(_) => host.create_xrecord(PATH, key, entries)?,
        };
        host.set_dirty();
        Ok(())
    }

    pub(super) fn value(&self, mm: f64) -> String {
        let n = self.digits;
        let div = 10_f64.powi(n as i32);
        let rounded = (mm * div / 1000.).round() / div;
        let signed = if rounded == 0. { 0. } else { rounded };
        format!("{signed:+.n$}").replace('.', ",")
    }
}

pub(crate) mod display;
pub(crate) mod movement;
pub(crate) mod net;
pub(crate) mod source;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Data {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    net: Option<net::Net>,
    // До назначения стиля высота полки вычисляется по геометрии блока.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    block_rise: Option<f64>,
    zero: f64,
    dx: f64,
    up: bool,
    scale: f64,
    digits: usize,
}

impl Data {
    fn drawing_scale(&self) -> f64 {
        self.scale * self.net.as_ref().map_or(1., |n| n.symbol_scale)
    }

    // A standalone SPDS.NET arrow has no line before the tip.
    fn at_origin(&self) -> bool {
        self.net.is_some() && self.dx == 0.
    }

    fn direction(&self) -> f64 {
        if self.dx < 0. {
            -1.
        } else {
            1.
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark {
    handle: Handle,
    origin: Pt,
    data: Data,
    format: Format,
}

impl Mark {
    pub(crate) fn metres(&self) -> f64 {
        (self.origin[1] - self.data.zero) / 1000.
    }

    fn factor(&self) -> f64 {
        self.data.net.as_ref().map_or(0.001, |n| n.measure)
    }
    fn input_value(&self) -> String {
        self.format
            .value((self.origin[1] - self.data.zero) * (self.factor() * 1000.))
            .replace(',', ".")
    }

    fn target_y(&self, input: &str) -> Result<f64, String> {
        let invalid = "Введите отметку в метрах через точку, например −0.015.";
        let text = input.trim().replace('−', "-");
        let metres = text.parse::<f64>().map_err(|_| invalid)?;
        if !metres.is_finite() || text.contains(['e', 'E']) {
            return Err(invalid.into());
        }
        // При смене оформления не привязываем геометрию к округлённой подписи.
        if self.input_value().parse::<f64>() == Ok(metres) {
            return Ok(self.origin[1]);
        }
        let y = self.data.zero + metres / self.factor();
        if !valid([self.origin[0], y, self.origin[2]]) {
            return Err("Отметка за пределами допустимых координат.".into());
        }
        Ok(y)
    }

    fn preview_geometry(&self, template: Option<Template>) -> Level {
        match template {
            Some(t) => t.geometry(
                self.origin,
                self.tip(),
                self.data.up,
                &self.format,
                self.data.scale,
                self.format.value(self.origin[1] - self.data.zero),
            ),
            None => self.geometry(),
        }
    }

    fn geometry(&self) -> Level {
        let [x, y, _] = self.origin;
        let Data { dx, up, zero, .. } = self.data;
        let s = self.data.drawing_scale();
        let sign = self.data.direction();
        let u = x + dx;
        let height = self.format.height * s;
        let net = self.data.net.as_ref();
        let value = self.format.level_label(y - zero, net);
        let ink = self.format.font.measure(&value, height);
        // Обе полки читаются слева направо, даже при переходе через начало.
        let note = net.map(|n| self.format.font.measure(&n.note, n.small * s));
        let width = ink.width.max(note.map_or(0., |i| i.width)) + 3. * s;
        // У SPDS.NET край стрелки может касаться цифры у стойки.
        // Сдвигаем текст вместе со свободным концом полки на 1 мм на бумаге.
        let text_origin = if net.is_some() { u + sign * s } else { u };
        let left = text_origin + (sign * width).min(0.);
        // Запятая у Standard выступает ниже базовой линии цифр.
        let gap = s.max(0.30 * height);
        let shelf = if let Some(rise) = net.map(|n| n.rise).or(self.data.block_rise) {
            y + if up { s * rise } else { -s * rise }
        } else if up {
            y + 6. * s
        } else {
            y - 5. * s - gap - height
        };
        let tip = [u, y];
        let wing = net.map_or(2., |n| n.arrow) * s;
        let wing_y = y + if up { wing } else { -wing };
        let extension = net.map_or(2., |n| n.extension) * s;
        let mut result = Level {
            handle: Handle::NULL,
            plan: false,
            auto: true,
            lines: vec![
                [[x, y], [u + sign * extension, y]],
                [tip, [u, shelf]],
                [[u, shelf], [text_origin + sign * width, shelf]],
                [tip, [u - wing, wing_y]],
                [tip, [u + wing, wing_y]],
            ],
            labels: vec![Label {
                value,
                center: [
                    left + s + ink.width * 0.5 + ink.offset,
                    shelf + gap + height * 0.5,
                ],
                height,
            }],
        };
        if let (Some(n), Some(ink)) = (net, note) {
            result.labels.push(Label {
                value: n.note.clone(),
                height: n.small * s,
                center: [
                    left + s + ink.width * 0.5 + ink.offset,
                    shelf - s - n.small * s * 0.5,
                ],
            });
        }
        result
    }

    fn block(&self, name: &str) -> (Vec<E>, Insert) {
        let [x, y, z] = self.origin;
        let (mut parts, mut insert) = self.geometry().block_at(name, z, [x, y]);
        let mut record = ocs_plugin_api::host::ExtendedDataRecord::new(crate::extra::APP);
        record.add_value(
            ocs_plugin_api::host::document::acadrust::xdata::XDataValue::String(CREATE.into()),
        );
        super::style::stamp(&mut record, &self.format);
        insert.common.extended_data.upsert_record(record);
        let font = &self.format.font;
        for entity in &mut parts {
            if let E::AttributeDefinition(def) = entity {
                def.text_style = font.name.clone();
                def.width_factor = font.factor;
                def.oblique_angle = font.slant;
                def.lock_position = true;
            }
        }
        for a in &mut insert.attributes {
            a.text_style = font.name.clone();
            a.width_factor = font.factor;
            a.oblique_angle = font.slant;
            a.lock_position = true;
        }
        let mut d = AttributeDefinition::new(
            META.into(),
            "Данные отметки".into(),
            serde_json::to_string(&self.data).unwrap(),
        )
        .with_height(self.data.scale);
        d.flags.invisible = true;
        d.common.invisible = true;
        d.lock_position = true;
        let mut att = AttributeEntity::from_definition(&d, None);
        att.common.invisible = true;
        att.lock_position = true;
        att.apply_transform(&insert.get_transform());
        insert.attributes.push(att);
        parts.push(E::AttributeDefinition(d));
        (parts, insert)
    }
}

use super::native::Template;

struct Series {
    template: Option<Template>,
    source: Option<net::Net>,
    datum_x: Option<f64>,
    // Начало последней поставленной отметки служит опорой для Орто.
    // База отсчёта всей серии (datum_x, zero) при этом не меняется.
    previous_start: Option<Pt>,
    block_rise: Option<f64>,
    tab: u64,
    format: Format,
    scale: f64,
    zero: Option<f64>,
    start: Option<Pt>,
    dx: Option<f64>,
    fonts: Vec<Font>,
    selected: Option<Mark>,
    dialog: Cell<bool>,
}
enum Pending {
    Configure(
        Format,
        f64,
        Option<(Mark, f64)>,
        Option<Template>,
        Option<net::Net>,
    ),
    Place(Mark, Option<Template>, f64),
}
static PENDING_SERIES: std::sync::LazyLock<Mutex<HashMap<u64, Pending>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

// У импортированных отметок нет UUID Open SPDS. При правке основного
// стиля для них меняем только стандартную высоту полки. Индивидуальное
// значение, отличное от прежней высоты, сохраняем.
pub(super) fn native_updates(
    host: &dyn HostApi,
    previous: &super::style::Style,
    current: &super::style::Style,
) -> Result<Vec<(Mark, Mark)>, String> {
    let mut changes = Vec::new();
    let format = current.format(&Font::choices(host));
    for e in host.document().model_space_entities() {
        if !matches!(e, E::LwPolyline(_))
            || e.common().extended_data.get_record("SPDS.NET").is_none()
        {
            continue;
        }
        let Some(m) = source::load(host, e.common().handle) else {
            continue;
        };
        if m.format.link.unwrap_or(super::style::DEFAULT) != current.id {
            continue;
        }
        let mut next = m.clone();
        let n = next.data.net.as_mut().unwrap();
        if previous.rise != current.rise && (n.rise - previous.rise).abs() < 1e-7 {
            n.rise = current.rise;
        }
        if m.format.link.is_some() {
            if previous.height != current.height {
                next.format.height = current.height;
            }
            if previous.digits != current.digits {
                next.format.digits = current.digits;
                next.data.digits = current.digits;
            }
            if previous.font != current.font {
                next.format.font = format.font.clone();
            }
        }
        if next != m {
            changes.push((m, next))
        }
    }
    Ok(changes)
}

pub(crate) fn start(host: &mut dyn HostApi, settings: bool) {
    let fonts = Font::choices(host);
    let format = Format::load(host, &fonts, KEY);
    let scale = crate::extra::style::scale(host, CREATE);
    let mut series = Series::new(host.tab_id(), format, scale, None);
    if source::enabled(host) {
        let (mut net, h, digits, text_style) = match source::defaults(host) {
            Ok(n) => n,
            Err(e) => {
                host.push_error(&e);
                return;
            }
        };
        if host.read_xrecord(PATH, KEY).is_err()
            && host.read_xrecord(PATH, super::style::KEY).is_err()
        {
            series.format.height = h;
            series.format.digits = digits;
            if let Some(font) = fonts
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case(&text_style))
            {
                series.format.font = font.clone();
            }
        }
        if let Some(rise) = super::style::current_rise(host) {
            net.rise = rise;
        }
        series.scale = if net.annotative {
            1. / host.document().header.annotation_scale_value
        } else {
            1.
        };
        series.source = Some(net);
    } else if let Some((template, format)) = Template::find(host, &fonts) {
        series.template = Some(template);
        series.format = format;
        series.scale = template.scale();
    }
    if settings {
        series.dialog.set(true);
        series.fonts = fonts;
    }
    host.start_interactive(Box::new(series));
}
impl Series {
    fn new(tab: u64, format: Format, scale: f64, zero: Option<f64>) -> Self {
        Self {
            template: None,
            source: None,
            datum_x: None,
            previous_start: None,
            block_rise: None,
            tab,
            format,
            scale,
            zero,
            start: None,
            dx: None,
            dialog: Cell::new(false),
            fonts: vec![],
            selected: None,
        }
    }
}

pub(crate) fn edit(host: &mut dyn HostApi, handle: Handle) -> bool {
    let m = match host.document().get_entity(handle) {
        Some(E::Insert(i)) => Mark::read(host, i),
        Some(E::LwPolyline(_)) => source::load(host, handle),
        _ => None,
    };
    let Some(m) = m else {
        return false;
    };
    let mut series = Series::new(host.tab_id(), m.format.clone(), m.data.scale, None);
    series.dialog.set(true);
    series.fonts = Font::choices(host);
    if matches!(host.document().get_entity(handle), Some(E::LwPolyline(_))) {
        if !source::enabled(host) {
            return false;
        }
        series.source = m.data.net.clone();
    }
    series.selected = Some(m);
    host.start_interactive(Box::new(series));
    true
}

pub(crate) fn dispatch(host: &mut dyn HostApi, cmd: &str) -> bool {
    if cmd.eq_ignore_ascii_case("SPDS_LEVEL_OPEN") || cmd.eq_ignore_ascii_case(OPEN_DEFAULTS) {
        let fonts = Font::choices(host);
        let format = Format::load(host, &fonts, KEY);
        let scale = crate::extra::style::scale(host, CREATE);
        let mut series = Series::new(host.tab_id(), format, scale, None);
        series.block_rise = super::style::current_rise(host);
        if cmd.eq_ignore_ascii_case(OPEN_DEFAULTS) {
            series.fonts = fonts;
            series.dialog.set(true);
        }
        host.start_interactive(Box::new(series));
        return true;
    }
    if cmd.eq_ignore_ascii_case(SETTINGS) || cmd.eq_ignore_ascii_case(DEFAULTS) {
        if cmd.eq_ignore_ascii_case(SETTINGS) {
            if let [id] = host.selection().as_slice() {
                if super::plan::edit(host, *id) || edit(host, *id) {
                    return true;
                }
            }
        }
        start(host, true);
        return true;
    }
    if !cmd.eq_ignore_ascii_case(NEXT) {
        return false;
    }
    let pending = PENDING_SERIES.lock().unwrap().remove(&host.tab_id());
    match pending {
        Some(Pending::Configure(format, scale, selected, template, net)) => {
            host.begin_undo_group("Параметры отметок уровня");
            let result = (|| {
                if template.is_none()
                    && (net.is_none() || selected.is_none())
                    && selected.as_ref().is_none_or(|(m, _)| m.format != format)
                {
                    format.save(host, KEY)?;
                }
                if let Some((m, y)) = &selected {
                    let mut next = m.clone();
                    next.origin[1] = *y;
                    next.format = format.clone();
                    next.data.digits = format.digits;
                    next.data.scale = scale;
                    if net.is_some() {
                        next.format.font.ensure(host)?;
                        source::update(host, &[(m.clone(), next)])?;
                    } else {
                        m.replace(host, &next)?;
                    }
                }
                Ok::<_, String>(())
            })();
            host.end_undo_group();
            if let Err(e) = result {
                host.push_error(&format!("Не удалось сохранить параметры отметки. {e}"));
            } else if selected.is_none() {
                let mut series = Series::new(host.tab_id(), format, scale, None);
                series.template = template;
                if template.is_none() && net.is_none() {
                    series.block_rise = super::style::current_rise(host);
                }
                series.source = net;
                host.start_interactive(Box::new(series));
            }
        }
        Some(Pending::Place(m, template, x)) => {
            let placed = if m.data.net.is_some() {
                host.begin_undo_group(TITLE);
                let result = source::create(host, &m, x);
                host.end_undo_group();
                if let Err(e) = result {
                    host.push_error(&e);
                    false
                } else {
                    true
                }
            } else if let Some(t) = template {
                host.begin_undo_group(TITLE);
                let result = t.place(
                    host,
                    m.preview_geometry(template),
                    m.origin[2],
                    &m.format,
                    m.data.scale,
                );
                host.end_undo_group();
                if let Err(e) = result {
                    host.push_error(&e);
                    false
                } else {
                    true
                }
            } else {
                try_place_block(host, PREFIX, TITLE, |name| m.block(name))
            };
            if placed {
                let mut series =
                    Series::new(host.tab_id(), m.format, m.data.scale, Some(m.data.zero));
                series.template = template;
                series.block_rise = m.data.block_rise;
                series.source = m.data.net;
                series.datum_x = Some(x);
                series.previous_start = Some(m.origin);
                host.start_interactive(Box::new(series));
            }
        }
        None => {}
    }
    true
}

impl Series {
    fn mark(&self, up: bool) -> Option<Mark> {
        let origin = self.start?;
        Some(Mark {
            handle: Handle::NULL,
            origin,
            format: self.format.clone(),
            data: Data {
                net: self.source.clone(),
                block_rise: self.block_rise,
                zero: self.zero.unwrap_or(origin[1]),
                dx: self.dx?,
                up,
                scale: self.scale,
                digits: self.format.digits,
            },
        })
    }
    fn finish(&self, p: Pending) -> CommandStep {
        PENDING_SERIES.lock().unwrap().insert(self.tab, p);
        CommandStep::Dispatch(NEXT.into())
    }
    fn parse(&self, v: &crate::form::Values) -> Result<Pending, String> {
        let selected = if let Some(m) = &self.selected {
            let Some(V::Text(text)) = v.get("value") else {
                return Err("Введите отметку в метрах.".into());
            };
            Some((m.clone(), m.target_y(text)?))
        } else {
            None
        };
        let Some(V::Number(h)) = v
            .get("height")
            .filter(|v| matches!(v,V::Number(n) if (0.01..=1000.).contains(n)))
        else {
            return Err("Проверьте высоту текста.".into());
        };
        let Some(V::Number(s)) = v
            .get("scale")
            .filter(|v| matches!(v,V::Number(n) if (0.01..=100000.).contains(n)))
        else {
            return Err("Проверьте масштаб.".into());
        };
        if self.source.is_some() && (*s - self.scale).abs() > 1e-6 {
            return Err("Для отметок SPDS.NET измените масштаб аннотаций чертежа.".into());
        }
        let Some(V::Choice { index, .. }) = v.get("font") else {
            return Err("Выберите стиль текста.".into());
        };
        let font = self
            .fonts
            .get(*index)
            .ok_or("Выберите стиль текста.")?
            .clone();
        Ok(Pending::Configure(
            Format {
                link: self.format.link,
                font,
                height: *h,
                digits: super::style::digits(v)?,
            },
            *s,
            selected,
            self.template
                .filter(|_| matches!(v.get("native"), Some(V::Bool(true)))),
            self.source.clone(),
        ))
    }
}
impl InteractiveCommand for Series {
    fn prompt(&self) -> String {
        if self.selected.is_some() {
            return "Укажите отметку в метрах и параметры текста".into();
        }
        let Some([_, y, _]) = self.start else {
            return if self.zero.is_none() {
                format!(
                    "Укажите начало нулевого уровня {} или нажмите Enter для настройки",
                    self.format.level_label(0., self.source.as_ref())
                )
            } else {
                "Начало следующей отметки · F8 — Орто, Enter — завершить".into()
            };
        };
        let value = self
            .format
            .level_label(y - self.zero.unwrap_or(y), self.source.as_ref());
        if self.dx.is_none() {
            if self.source.is_some() {
                format!(
                    "Отметка {value} · укажите стрелку или повторите начало для отметки без выноса"
                )
            } else {
                format!("Отметка {value} · укажите стрелку слева или справа от начала")
            }
        } else {
            format!("Отметка {value} · укажите сторону полки выше или ниже линии")
        }
    }
    fn drafting_base(&self) -> Option<Pt> {
        self.start
            .map(|[x, y, z]| [x + self.dx.unwrap_or(0.), y, z])
            .or(self.previous_start)
    }
    fn on_point(&mut self, p: Pt) -> CommandStep {
        if !valid(p) {
            return CommandStep::NeedPoint;
        }
        if let Some([x, y, _]) = self.start {
            if let Some(m) = self.mark(p[1] >= y) {
                return self.finish(Pending::Place(m, self.template, self.datum_x.unwrap_or(x)));
            }
            if (p[0] - x).abs() > 1e-8 || (self.source.is_some() && p[0] == x) {
                self.dx = Some(p[0] - x);
            }
        } else {
            self.start = Some(p);
        }
        CommandStep::NeedPoint
    }
    fn on_cursor_move(&mut self, p: Pt) -> Vec<PreviewWire> {
        if !valid(p) {
            return vec![];
        }
        let Some(start) = self.start else {
            // Показываем только фактически выбранную редактором вертикаль.
            // Не подменяем явные координаты, привязки и свободный ввод.
            if let Some(base) = self.previous_start {
                if (p[0] - base[0]).abs() < 1e-8 && (p[1] - base[1]).abs() > 1e-8 {
                    return vec![PreviewWire::line(base, p, None)];
                }
            }
            return vec![];
        };
        if let Some(m) = self.mark(p[1] >= start[1]) {
            m.preview_geometry(self.template).wires(start[2])
        } else {
            vec![PreviewWire::line(start, [p[0], start[1], start[2]], None)]
        }
    }
    fn on_undo_step(&mut self) -> Option<CommandStep> {
        if self.dx.take().is_some() || self.start.take().is_some() {
            Some(CommandStep::NeedPoint)
        } else {
            None
        }
    }
    fn on_enter(&mut self) -> CommandStep {
        if self.start.is_none() && self.zero.is_none() {
            let cmd = if self.source.is_none() && self.template.is_none() {
                OPEN_DEFAULTS
            } else {
                DEFAULTS
            };
            CommandStep::Dispatch(cmd.into())
        } else {
            CommandStep::Done
        }
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        self.dialog.replace(false).then(|| {
            let mut dialog = DialogDef::new("Open SPDS · Параметры отметок уровня")
                .width(470.)
                .submit_label("Применить")
                .cancel_label("Отмена");
            if self.template.is_some() {
                dialog = dialog.with_control(C::Checkbox {
                    id: "native".into(),
                    label: "Мультивыноска по образцу DWG и отдельная линия".into(),
                    default: true,
                });
            }
            if let Some(m) = &self.selected {
                dialog = dialog.with_control(C::Text {
                    id: "value".into(),
                    label: "Отметка, м".into(),
                    default: m.input_value(),
                });
            }
            crate::form::checked(
                dialog
                    .with_control(Font::control(&self.fonts, &self.format.font.name))
                    .with_row(DialogRow::new(vec![
                        C::Number {
                            id: "height".into(),
                            label: "Высота текста, мм".into(),
                            default: self.format.height,
                            min: Some(0.01),
                            max: Some(1000.),
                            step: None,
                        },
                        super::style::digits_control(self.format.digits),
                    ]))
                    .with_control(C::Number {
                        id: "scale".into(),
                        label: if self.source.is_some(){"Масштаб чертежа 1 :"}else{"Масштаб серии 1 :"}.into(),
                        default: self.scale,
                        min: Some(0.01),
                        max: Some(100000.),
                        step: None,
                    }),
                if self.selected.is_some() {
                    "Изменится выбранная отметка. Высота отсчитывается от нуля серии."
                } else if self.template.is_some(){
                    "Снимите флажок для блока Open SPDS с автопересчётом. У мультивыноски значение обновляет команда «Выровнять отметки»."
                } else {
                    "Для этой серии. Общий стиль новых отметок задаётся на ленте."
                },
            )
        })
    }
    fn on_dialog_action(
        &mut self,
        e: ocs_plugin_api::dialog::DialogEvent,
    ) -> ocs_plugin_api::dialog::DialogActionResponse {
        crate::form::validate(e, |v| self.parse(&v))
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> CommandStep {
        if let DialogResponse::Submitted(v) = r {
            if let Ok(pending) = self.parse(&v) {
                return self.finish(pending);
            }
        }
        CommandStep::Cancel
    }
}
pub(super) fn valid(p: Pt) -> bool {
    p.iter().all(|n| n.is_finite() && n.abs() < 1e12)
}

const BASE: u64 = 11;
const TIP: u64 = 12;
const SHELF: u64 = 13;
const SIDE: u64 = 14;

impl Mark {
    pub(crate) fn read(host: &dyn HostApi, i: &Insert) -> Option<Self> {
        Self::read_block(host.document(), i)
    }
    pub(crate) fn read_block(doc: &ocs_plugin_api::host::Document, i: &Insert) -> Option<Self> {
        if !i.block_name.starts_with(PREFIX)
            || i.column_count > 1
            || i.row_count > 1
            || i.normal != Vector3::UNIT_Z
            || i.rotation != 0.
            || i.x_scale() != 1.
            || i.y_scale() != 1.
            || !matches!(i.attributes.len(), 2 | 3)
        {
            return None;
        }
        let b = doc.block_records.get(&i.block_name)?;
        let locked = |l: &str| doc.layers.get(l).is_some_and(|l| l.is_locked());
        if b.flags.is_xref
            || b.base_point != Vector3::ZERO
            || locked(&i.common.layer)
            || i.attributes.iter().any(|a| locked(&a.common.layer))
        {
            return None;
        }
        let mut lines = 0;
        let mut defs = 0;
        for e in doc.entities_in_block(&i.block_name) {
            if locked(&e.common().layer) {
                return None;
            }
            match e {
                E::Line(_) => lines += 1,
                E::AttributeDefinition(d) if matches!(d.tag.as_str(), META | "LEVEL" | "NOTE") => {
                    defs += 1
                }
                _ => return None,
            }
        }
        if (lines, defs) != (5, i.attributes.len()) {
            return None;
        }
        let field = i
            .attributes
            .iter()
            .find(|a| a.tag == META && a.flags.invisible)?;
        let mut data: Data = serde_json::from_str(&field.value).ok()?;
        if data
            .block_rise
            .is_some_and(|r| !(0.01..=1000.).contains(&r))
        {
            return None;
        }
        if let Some(net) = &mut data.net {
            net.note = i.attributes.iter().find(|a| a.tag == "NOTE")?.value.clone();
            if !net.valid() {
                return None;
            }
        } else if i.attributes.len() != 2 {
            return None;
        }
        let a = i.attributes.iter().find(|a| a.tag == "LEVEL")?;
        let height = a.height / data.drawing_scale();
        let p = i.insert_point;
        let origin = [p.x, p.y, p.z];
        if !valid(origin)
            || !(0.01..=100000.).contains(&data.scale)
            || !(1..=4).contains(&data.digits)
            || (!data.at_origin() && data.dx.abs() <= 1e-8)
            || !valid([p.x + data.dx, data.zero, 0.])
            || !(0.01..=1000.).contains(&height)
        {
            return None;
        }
        let font = Font::for_doc(doc)
            .into_iter()
            .find(|f| f.name.eq_ignore_ascii_case(&a.text_style))?;
        Some(Self {
            handle: i.common.handle,
            origin,
            format: Format {
                link: super::style::link(i),
                font,
                height,
                digits: data.digits,
            },
            data,
        })
    }
    pub(crate) fn grip_points(&self, original: bool) -> Vec<PluginGripBased> {
        let [x, y, z] = self.origin;
        let g = self.geometry();
        let [[u, v], [w, _]] = g.lines[2];
        let tip = [u, y, z];
        let mut list = vec![];
        for (grip_id, point, axis, drafting_base) in [
            (BASE, [x, y, z], None, None),
            (TIP, tip, Some([1., 0., 0.]), Some(self.origin)),
            (
                SHELF,
                [if original { u } else { (u + w) * 0.5 }, v, z],
                Some([0., 1., 0.]),
                Some([if original { u } else { (u + w) * 0.5 }, y, z]),
            ),
        ] {
            // At a shared tip, the square moves the whole mark. The triangle
            // can pull out the leader without an overlapping second square.
            if original && self.data.at_origin() && grip_id == TIP {
                continue;
            }
            let shape = if grip_id == SHELF && !original {
                PluginGripShape::Circle
            } else {
                PluginGripShape::Square
            };
            let grip = PluginGrip {
                grip_id,
                point,
                anchor: Some(self.handle),
                axis,
                xy_plane: true,
                shape,
            };
            list.push(PluginGripBased {
                grip,
                drafting_base,
            });
        }
        if original {
            list.push(PluginGripBased {
                grip: PluginGrip {
                    grip_id: SIDE,
                    point: [
                        u + self.data.direction() * 1.5 * self.data.drawing_scale(),
                        v,
                        z,
                    ],
                    anchor: Some(self.handle),
                    axis: Some([1., 0., 0.]),
                    xy_plane: true,
                    shape: PluginGripShape::Triangle,
                },
                drafting_base: Some([u, v, z]),
            });
        }
        list
    }
    pub(crate) fn accepts(&self, e: &CustomGripEvent) -> bool {
        e.anchor == Some(self.handle) && matches!(e.grip_id, BASE | TIP | SHELF | SIDE)
    }
    pub(crate) fn is_original(&self, host: &dyn HostApi) -> bool {
        self.data.net.is_some()
            && matches!(
                host.document().get_entity(self.handle),
                Some(E::LwPolyline(_))
            )
    }

    fn moved(&self, id: u64, p: Pt) -> Option<Self> {
        if !valid(p) {
            return None;
        }
        let mut next = self.clone();
        let [x, y, z] = self.origin;
        match id {
            BASE => next.origin = [p[0], p[1], z],
            TIP if self.data.net.is_some() || (p[0] - x).abs() > 1e-8 => next.data.dx = p[0] - x,
            // Перетаскивание меняет только сторону. Высота задаётся в мм на бумаге.
            SHELF => next.data.up = p[1] >= y,
            SIDE if self.data.at_origin() => next.data.dx = p[0] - x,
            SIDE => {
                let tip = self.tip()[0];
                if (p[0] - tip) * self.data.dx < 0. {
                    next.origin[0] = tip + self.data.dx;
                    next.data.dx = -self.data.dx;
                }
            }
            _ => return None,
        }
        Some(next)
    }
    pub(crate) fn preview_wires(&self, guide_from: Option<Pt>) -> Vec<PreviewWire> {
        let g = self.geometry();
        let z = self.origin[2];
        let mut wires = g.wires(z);
        if let Some(from) = guide_from.filter(|p| *p != self.origin) {
            // OCS уже учла Орто и привязки. Показываем ту же точку,
            // которую при подтверждении использует moved().
            let [x, y, z] = self.origin;
            let color = Some([1.0, 0.62, 0.12, 1.0]);
            let r = 0.45 * self.data.scale;
            wires.push(PreviewWire::line(from, self.origin, color));
            for dy in [-r, r] {
                wires.push(PreviewWire::line(
                    [x - r, y - dy, z],
                    [x + r, y + dy, z],
                    color,
                ));
            }
        }
        for label in &g.labels {
            let [x, y] = label.center;
            wires.extend(
                self.format
                    .font
                    .preview_text(&label.value, [x, y, z], label.height),
            );
        }
        wires
    }
    pub(crate) fn preview(&self, e: &CustomGripEvent) -> Vec<PreviewWire> {
        self.moved(e.grip_id, e.point)
            .map(|m| m.preview_wires((e.grip_id == BASE).then_some(self.origin)))
            .unwrap_or_default()
    }

    pub(crate) fn commit(&self, host: &mut dyn HostApi, e: &CustomGripEvent) -> Result<(), String> {
        let next = self
            .moved(e.grip_id, e.point)
            .ok_or("Стрелка должна находиться слева или справа от начала.")?;
        if &next == self {
            return Ok(());
        }
        host.begin_undo_group(TITLE);
        let result = if self.is_original(host) {
            source::update(host, &[(self.clone(), next)])
        } else {
            self.replace(host, &next)
        };
        host.end_undo_group();
        result
    }

    pub(crate) fn tip(&self) -> Pt {
        [
            self.origin[0] + self.data.dx,
            self.origin[1],
            self.origin[2],
        ]
    }

    pub(crate) fn aligned(
        &self,
        host: &dyn HostApi,
        base_x: f64,
        native_base: bool,
        zero: Option<f64>,
    ) -> Result<super::properties::Update, String> {
        let mut next = self.clone();
        if let Some(y) = zero {
            next.data.zero = y;
        } else if native_base {
            next.data.dx = base_x - self.origin[0];
        } else {
            // Сдвигается начало линии. Вершина стрелки остаётся на месте.
            next.data.dx = self.tip()[0] - base_x;
            next.origin[0] = base_x;
        }
        if !next.data.at_origin() && next.data.dx.abs() <= 1e-8 {
            return Err(
                "Начало линии совпадает со стрелкой. Выберите другую базовую отметку.".into(),
            );
        }
        self.prepare(host, &next)
    }

    fn replace(&self, host: &mut dyn HostApi, next: &Self) -> Result<(), String> {
        let update = self.prepare(host, next)?;
        super::properties::apply(host, vec![update])
    }

    pub(crate) fn values(&self) -> super::properties::Values {
        super::properties::Values {
            handle: self.handle,
            plan: false,
            net: self.data.net.clone(),
            value: self.input_value(),
            scale: self.data.scale,
            format: self.format.clone(),
        }
    }

    pub(super) fn restyle(
        &self,
        host: &dyn HostApi,
        format: &Format,
        rise: f64,
    ) -> Result<Option<super::properties::Update>, String> {
        let mut next = self.clone();
        next.format = format.clone();
        next.data.digits = format.digits;
        if next.data.net.is_none() {
            next.data.block_rise = Some(rise)
        }
        if next == *self {
            Ok(None)
        } else {
            self.prepare(host, &next).map(Some)
        }
    }

    pub(super) fn change(
        &self,
        host: &dyn HostApi,
        values: &super::properties::Values,
    ) -> Result<super::properties::Update, String> {
        let mut next = self.clone();
        next.origin[1] = self.target_y(&values.value)?;
        if values.format.link != self.format.link && values.net.is_none() {
            if let Some(id) = values.format.link {
                let catalog = super::style::Catalog::load(host, &Font::choices(host))
                    .ok_or("Не удалось прочитать стиль отметки.")?;
                next.data.block_rise = catalog.styles.iter().find(|s| s.id == id).map(|s| s.rise);
            }
        }
        next.data.net = values.net.clone();
        next.data.scale = values.scale;
        next.data.digits = values.format.digits;
        next.format = values.format.clone();
        self.prepare(host, &next)
    }

    fn prepare(
        &self,
        host: &dyn HostApi,
        next: &Self,
    ) -> Result<super::properties::Update, String> {
        let doc = host.document();
        let Some(E::Insert(i)) = doc.get_entity(self.handle) else {
            return Err("Отметка не найдена.".into());
        };
        if Self::read(host, i).as_ref() != Some(self) {
            return Err("Отметка изменилась. Выберите её заново.".into());
        }
        let (mut parts, new) = next.block(&i.block_name);
        let mut copy = i.clone();
        if let Some(record) = new.common.extended_data.get_record(crate::extra::APP) {
            copy.common.extended_data.upsert_record(record.clone());
        }
        copy.insert_point = new.insert_point;
        for a in &mut copy.attributes {
            let updated = new
                .attributes
                .iter()
                .find(|v| v.tag == a.tag)
                .ok_or("Ошибка атрибута отметки.")?;
            a.set_value(&updated.value);
            a.insertion_point = updated.insertion_point;
            a.alignment_point = updated.alignment_point;
            a.text_style = updated.text_style.clone();
            a.height = updated.height;
            a.width_factor = updated.width_factor;
            a.oblique_angle = updated.oblique_angle;
        }
        let old: Vec<_> = doc.entities_in_block(&i.block_name).collect();
        let mut lines = old.iter().copied().filter(|e| matches!(e, E::Line(_)));
        for part in &mut parts {
            let source = match &*part {
                E::Line(_) => lines.next(),
                E::AttributeDefinition(d) => old
                    .iter()
                    .copied()
                    .find(|e| matches!(e,E::AttributeDefinition(a) if a.tag==d.tag)),
                _ => None,
            }
            .ok_or("Изменён состав блока отметки.")?;
            *part.common_mut() = source.common().clone();
        }
        Ok(super::properties::Update {
            before: i.clone(),
            after: copy,
            parts,
            prefix: PREFIX,
        })
    }
}

#[cfg(test)]
pub(super) fn fixture(name: &str, y: f64, zero: f64) -> (Vec<E>, Insert) {
    let mut s = Series::new(
        1,
        Format {
            link: None,
            font: Font::standard(),
            height: 5.,
            digits: 3,
        },
        100.,
        Some(zero),
    );
    s.on_point([10., y, 0.]);
    s.on_point([1510., y, 0.]);
    s.mark(true).unwrap().block(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn series(scale: f64) -> Series {
        Series::new(
            1,
            Format {
                link: None,
                font: Font::standard(),
                height: 5.,
                digits: 3,
            },
            scale,
            Some(100.),
        )
    }

    #[test]
    fn native_model_value_base_and_override_are_independent() {
        let mut m = net::fixture_mark(6542.58682768644);
        m.data.zero = 542.58682768644;
        m.data.net.as_mut().unwrap().base = [2502.492, m.data.zero];
        let mut v = m.source_values();
        assert_eq!(v.value, "6000");
        assert_eq!(m.input_value(), "+6.000");
        v.net.as_mut().unwrap().replacement = "4000".into();
        let other = m.source_change(&v).unwrap();
        assert_eq!(other.geometry().labels[0].value, "4000");
        assert_eq!(other.source_values().value, "6000");
        assert_eq!(other.origin, m.origin);
        v.net.as_mut().unwrap().replacement.clear();
        v.net.as_mut().unwrap().base[0] = -100.;
        let same = other.source_change(&v).unwrap();
        assert_eq!(same.origin, m.origin);
        assert_eq!(same.geometry().labels[0].value, "+6,000");
        v.net.as_mut().unwrap().base[1] += 15.;
        let shifted = same.source_change(&v).unwrap();
        assert_eq!(shifted.origin, m.origin);
        assert_eq!(shifted.geometry().labels[0].value, "+5,985");
        let mut v = shifted.source_values();
        v.value = "-15".to_owned();
        let moved = shifted.source_change(&v).unwrap();
        assert_eq!(moved.input_value(), "-0.015");
        assert_eq!(moved.origin[1], m.data.zero);
        assert_eq!(moved.tip()[0], m.tip()[0]);
    }

    #[test]
    fn symbol_scale_affects_rendering_and_grips_not_the_measured_line() {
        for up in [false, true] {
            for dx in [-750., 0., 750.] {
                let mut m = net::fixture_mark(2811.64);
                m.data.up = up;
                m.data.dx = dx;
                let before = m.geometry();
                let mut v = m.source_values();
                v.net.as_mut().unwrap().symbol_scale = 10.;
                let big = m.source_change(&v).unwrap();
                let after = big.geometry();
                assert_eq!(before.labels[0].value, "+2,812");
                assert_eq!(after.labels[0].value, before.labels[0].value);
                assert_eq!(after.labels[0].height, before.labels[0].height * 10.);
                assert_eq!(big.origin, m.origin);
                assert_eq!(big.tip(), m.tip());
                for (line, enlarged) in before.lines.iter().zip(&after.lines) {
                    for (axis, tip) in m.tip()[..2].iter().enumerate() {
                        assert!(
                            (enlarged[1][axis] - tip - (line[1][axis] - tip) * 10.).abs() < 1e-7
                        );
                    }
                }
                let shelf = big.moved(SHELF, [0., m.origin[1] + 8. * 750., 0.]).unwrap();
                assert_eq!(
                    shelf.data.net.unwrap().rise,
                    big.data.net.as_ref().unwrap().rise
                );
            }
        }
    }

    #[test]
    fn move_guide_uses_the_committed_position_only_for_the_start_grip() {
        let mut mark = net::fixture_mark(3300.);
        mark.origin = [500., 3300., 12.];
        let event = |grip_id, point| CustomGripEvent {
            grip_id,
            phase: ocs_plugin_api::host::CustomGripPhase::Move,
            point,
            anchor: Some(mark.handle),
        };
        let guide = |wire: &PreviewWire| wire.color().is_some();
        for p in [[500., 2200., 0.], [-100., 3300., 0.], [0., 1000., 0.]] {
            let after = mark.moved(BASE, p).unwrap();
            let [x, y, z] = after.origin;
            assert_eq!(z, 12.);
            let preview = mark.preview(&event(BASE, p));
            let hints: Vec<_> = preview
                .iter()
                .filter_map(|w| match w {
                    PreviewWire::Polyline {
                        points,
                        color: Some(_),
                    } => Some(points.as_slice()),
                    _ => None,
                })
                .collect();
            assert_eq!(hints.len(), 3);
            assert_eq!(hints[0], &[mark.origin, after.origin]);
            for tick in &hints[1..] {
                let [a, b] = *tick else {
                    panic!("expected one segment")
                };
                assert_eq!([(a[0] + b[0]) / 2., (a[1] + b[1]) / 2., a[2]], [x, y, z]);
            }
            assert!(!after.geometry().wires(z).iter().any(guide));
        }
        assert!(!mark.preview(&event(BASE, mark.origin)).iter().any(guide));
        for id in [TIP, SIDE, SHELF] {
            assert!(!mark
                .preview(&event(id, [700., 3700., 12.]))
                .iter()
                .any(guide));
        }
    }

    #[test]
    fn retired_text_grip_cannot_resize_a_level() {
        let mark = net::fixture_mark(2819.);
        let event = CustomGripEvent {
            grip_id: 15,
            phase: ocs_plugin_api::host::CustomGripPhase::Move,
            point: [0., mark.origin[1] + 800., 0.],
            anchor: Some(mark.handle),
        };
        assert!(!mark.accepts(&event));
        assert!(mark.preview(&event).is_empty());
        assert!(mark.moved(event.grip_id, event.point).is_none());
    }

    #[test]
    fn grip_preview_uses_the_future_value_without_writes() {
        let mark = net::fixture_mark(2819.);
        let at = |y| CustomGripEvent {
            grip_id: BASE,
            phase: ocs_plugin_api::host::CustomGripPhase::Move,
            point: [0., y, 0.],
            anchor: Some(mark.handle),
        };
        for y in [2804., 0., -15.] {
            let e = at(y);
            let next = mark.moved(BASE, e.point).unwrap();
            let g = next.geometry();
            let label = &g.labels[0];
            let [x, y] = label.center;
            let wires = mark.preview(&e);
            assert!(wires.len() > g.lines.len());
            let text = next
                .format
                .font
                .preview_text(&label.value, [x, y, 0.], label.height);
            assert!(!text.is_empty() && wires.ends_with(&text));
        }
        assert_eq!(mark.geometry().labels[0].value, "+2,819");
    }

    #[test]
    fn signs_precision_and_rounded_zero() {
        let mut f = series(1.).format;
        for (i, want) in ["+1,2", "+1,23", "+1,235", "+1,2346"].iter().enumerate() {
            f.digits = i + 1;
            assert_eq!(f.value(1234.56), *want);
            assert_eq!(f.value(-1234.56), want.replace('+', "-"));
            assert!(f.value(-0.001).starts_with("+0,"));
        }
    }

    #[test]
    fn level_input_uses_series_zero_and_preserves_unedited_precision() {
        let mut s = series(100.);
        s.on_point([250., 6540.25, 4.]);
        s.on_point([1750., 0., 0.]);
        let m = s.mark(true).unwrap();
        assert_eq!(m.input_value(), "+6.440");
        assert_eq!(m.target_y("6.44"), Ok(6540.25));
        assert_eq!(m.target_y("6.425"), Ok(6525.));
        assert_eq!(m.target_y(" −0.015 "), Ok(85.));
        assert_eq!(m.target_y("0"), Ok(100.));
        for bad in ["", "+", "1,23", "NaN", "inf", "1e2", "1000000000", "15 мм"] {
            assert!(m.target_y(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn continuation_uses_the_previous_start_without_changing_the_height_datum() {
        let mut s = series(75.);
        assert_eq!(s.drafting_base(), None);
        s.datum_x = Some(20.);
        let last = [-90., 700., 0.];
        s.previous_start = Some(last);
        assert_eq!(s.drafting_base(), Some(last));
        for y in [1010., -50.] {
            let at = [last[0], y, 0.];
            assert_eq!(
                s.on_cursor_move(at),
                vec![PreviewWire::line(last, at, None)]
            );
        }
        let offset = [-88., 1750., 0.];
        assert!(s.on_cursor_move(offset).is_empty());
        s.on_point(offset);
        assert_eq!(s.drafting_base(), Some(offset));
        s.on_point([112., 1900., 0.]);
        assert_eq!(s.drafting_base(), Some([112., 1750., 0.]));
        let m = s.mark(true).unwrap();
        assert_eq!(m.origin, offset);
        assert_eq!(m.metres(), 1.65);
        s.on_undo_step();
        assert_eq!(s.drafting_base(), Some(offset));
        s.on_undo_step();
        assert_eq!(s.drafting_base(), Some(last));
        assert_eq!(s.datum_x, Some(20.));
        assert_eq!(s.zero, Some(100.));
    }

    #[test]
    fn horizontal_preview_and_drafting_bases() {
        let mut s = series(1.);
        let p = [15., 200., 5.];
        s.on_point(p);
        assert_eq!(s.drafting_base(), Some(p));
        let cursor = [-1., 420., 0.];
        assert_eq!(
            s.on_cursor_move(cursor),
            vec![PreviewWire::line(p, [-1., 200., 5.], None)]
        );
        s.on_point(cursor);
        assert_eq!(s.drafting_base(), Some([-1., 200., 5.]));
        assert_eq!(
            s.on_cursor_move(cursor),
            s.mark(true).unwrap().geometry().wires(5.)
        );
        s.on_undo_step();
        assert_eq!(s.drafting_base(), Some(p));
        s.on_undo_step();
        assert_eq!(s.drafting_base(), None);
        assert_eq!(s.zero, Some(100.));
    }

    #[test]
    fn net_text_moves_away_from_arrow_without_losing_outer_margin() {
        for y in [0., 7454.] {
            let mut mark = net::fixture_mark(y);
            for dx in [-750., 750.] {
                mark.data.dx = dx;
                for scale in [1., 75., 100.] {
                    mark.data.scale = scale;
                    let g = mark.geometry();
                    let [[tip, shelf], [end, _]] = g.lines[2];
                    assert_eq!(tip, dx);
                    assert_eq!(g.lines[1], [[dx, y], [dx, shelf]]);
                    let text = &g.labels[0];
                    let ink = mark.format.font.measure(&text.value, text.height);
                    let center = text.center[0] - ink.offset;
                    let near = (center - tip) * dx.signum() - ink.width / 2.;
                    let outer = (end - center) * dx.signum() - ink.width / 2.;
                    let (before, after) = if dx > 0. { (2., 2.) } else { (3., 1.) };
                    assert!((near - before * scale).abs() < 1e-8);
                    assert!((outer - after * scale).abs() < 1e-8);
                }
            }
        }
    }

    #[test]
    fn ink_margins_both_directions_and_scales() {
        for scale in [0.1, 1., 50., 100.] {
            for dx in [-40., 40.] {
                let mut s = series(scale);
                s.on_point([100., -9200., 0.]);
                s.on_point([100. + dx, 0., 0.]);
                for up in [true, false] {
                    let m = s.mark(up).unwrap();
                    let g = m.geometry();
                    let a = &g.labels[0];
                    assert_eq!(a.value, "-9,300");
                    assert_eq!(a.height, 5. * scale);
                    let width = m.format.font.measure(&a.value, a.height);
                    let [[x, y], [u, _]] = g.lines[2];
                    assert_eq!(x, 100. + dx);
                    assert_eq!(g.lines[0][1], [x + dx.signum() * 2. * scale, -9200.]);
                    assert_eq!(u > x, dx > 0.);
                    assert_eq!(y > -9200., up);
                    assert_eq!(a.center[1] > -9200., up);
                    let mid = a.center[0] - width.offset;
                    assert!((mid - width.width / 2. - x.min(u) - scale).abs() < 1e-8);
                    assert!((x.max(u) - mid - width.width / 2. - 2. * scale).abs() < 1e-8);
                    let moved = m.moved(BASE, [0., 100., 8.]).unwrap();
                    assert_eq!(moved.geometry().labels[0].value, "+0,000");
                    assert_eq!(moved.origin[2], 0.);
                }
            }
        }
    }
}
