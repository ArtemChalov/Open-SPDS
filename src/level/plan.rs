//! Значение на плане не зависит от Y. Новые отметки — полилинии SPDS.NET.
//! Для ранее созданных INSERT сохраняем их собственные команды и геометрию.
pub(crate) mod net;
use super::{
    series::{valid, Format},
    *,
};
use crate::tools::{drawing::P, metrics::Font};
use ocs_plugin_api::host::{
    document::{
        acadrust::xdata::{ExtendedDataRecord, XDataValue},
        entities::{Text, TextHorizontalAlignment, TextVerticalAlignment},
    },
    CustomGripEvent, PluginGrip, PluginGripBased, PluginGripShape,
};

pub(crate) const PREFIX: &str = "SPDS_LEVEL_PLAN";
const TITLE: &str = "Open SPDS · Отметка уровня на плане";
const FINISH: &str = "SPDS_LEVEL_PLAN_APPLY";
const KEY: &str = "LEVEL_PLAN_TEXT";
const ROTATE: u64 = 14;

#[derive(Clone, PartialEq, Debug)]
struct Settings {
    value: String,
    // Метры до округления. Для текстовой подписи число отсутствует.
    exact: Option<f64>,
    format: Format,
    scale: f64,
}

impl Settings {
    fn input(&self) -> String {
        let visible = input(&self.value);
        match self.exact {
            Some(n) if visible.parse::<f64>() != Ok(n) => n.to_string(),
            _ => visible,
        }
    }

    fn edited(&self, raw: &str, format: Format, scale: f64) -> Result<Self, String> {
        let raw = raw.trim();
        let unchanged = raw == self.input();
        let (value, exact) = if unchanged && self.format.digits == format.digits {
            (self.value.clone(), self.exact)
        } else if unchanged {
            (
                self.exact
                    .map(|v| format.value(v * 1000.))
                    .unwrap_or_else(|| self.value.clone()),
                self.exact,
            )
        } else {
            (
                parse_value(raw, &format)?,
                raw.replace('−', "-").parse::<f64>().ok(),
            )
        };
        Ok(Self {
            value,
            exact,
            scale,
            format,
        })
    }

    fn size(&self) -> (P, f64) {
        let s = self.scale;
        let h = self.format.height * s;
        let ink = self.format.font.measure(&self.value, h);
        // Запятая выступает ниже базовой линии. Оставляем запас снизу.
        (
            P((ink.width + 3. * s).max(13. * s), h + 2. * s.max(0.30 * h)),
            ink.offset,
        )
    }

    fn parts(&self) -> Vec<E> {
        let (P(w, h), offset) = self.size();
        let corners = [[0., 0.], [w, 0.], [w, h], [0., h]];
        let mut parts = Vec::with_capacity(5);
        for k in 0..4 {
            let [x, y] = corners[k];
            let [u, v] = corners[(k + 1) % 4];
            parts.push(E::Line(Line::from_coords(x, y, 0., u, v, 0.)));
        }
        let center = Vector3::new(w / 2. + offset, h / 2., 0.);
        let mut text =
            Text::with_value(&self.value, center).with_height(self.format.height * self.scale);
        text.horizontal_alignment = TextHorizontalAlignment::Center;
        text.vertical_alignment = TextVerticalAlignment::Middle;
        text.alignment_point = Some(center);
        text.style.clone_from(&self.format.font.name);
        text.width_factor = self.format.font.factor;
        text.oblique_angle = self.format.font.slant;
        parts.push(E::Text(text));
        parts
    }
    fn stamp(&self, insert: &mut Insert) {
        let mut rec = ExtendedDataRecord::new(crate::extra::APP);
        rec.add_value(XDataValue::String(PREFIX.into()));
        rec.add_value(XDataValue::Real(self.scale));
        rec.add_value(XDataValue::Integer16(self.format.digits as i16));
        if let Some(n) = self.exact {
            rec.add_value(XDataValue::Real(n));
        }
        super::style::stamp(&mut rec, &self.format);
        insert.common.extended_data.upsert_record(rec);
    }
    fn base(&self, center: Pt) -> Pt {
        (P(center[0], center[1]) - self.size().0 * 0.5).pt(center[2])
    }
}

fn outline(base: Pt, size: P, angle: f64) -> Vec<PreviewWire> {
    let a = P(base[0], base[1]);
    let dir = P::at(angle);
    let b = a + dir * size.0;
    let rise = dir.n() * size.1;
    vec![PreviewWire::new(
        [a, b, b + rise, a + rise, a]
            .map(|p| p.pt(base[2]))
            .to_vec(),
    )]
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Mark {
    handle: Handle,
    base: Pt,
    angle: f64,
    size: P,
    settings: Settings,
}
impl Mark {
    pub(crate) fn read(host: &dyn HostApi, insert: &Insert) -> Option<Self> {
        Self::read_block(host.document(), insert)
    }
    pub(crate) fn read_block(
        doc: &ocs_plugin_api::host::Document,
        insert: &Insert,
    ) -> Option<Self> {
        if !insert.block_name.starts_with(PREFIX)
            || insert.is_minsert()
            || insert.normal != Vector3::UNIT_Z
            || insert.x_scale() != 1.
            || insert.y_scale() != 1.
            || !insert.rotation.is_finite()
            || !insert.attributes.is_empty()
        {
            return None;
        }
        let b = doc.block_records.get(&insert.block_name)?;
        let locked = |layer: &str| doc.layers.get(layer).is_some_and(|l| l.is_locked());
        let base = P::from(insert.insert_point).pt(insert.insert_point.z);
        if !valid(base)
            || b.flags.is_xref
            || b.base_point != Vector3::ZERO
            || locked(&insert.common.layer)
        {
            return None;
        }
        let record = insert.common.extended_data.get_record(crate::extra::APP)?;
        let [XDataValue::String(id), XDataValue::Real(scale), tail @ ..] = record.values.as_slice()
        else {
            return None;
        };
        let digits = match tail.first() {
            None => 3,
            Some(XDataValue::Integer16(n @ 1..=4)) => *n as usize,
            _ => return None,
        };
        if id != PREFIX || !(0.01..=100000.).contains(scale) {
            return None;
        }
        let mut label = None;
        let mut count = 0;
        let mut size = P::default();
        for e in doc.entities_in_block(&insert.block_name) {
            if locked(&e.common().layer) {
                return None;
            }
            match e {
                E::Text(t) if label.is_none() => label = Some(t),
                E::Line(l) => {
                    count += 1;
                    size.0 = size.0.max(l.start.x).max(l.end.x);
                    size.1 = size.1.max(l.start.y).max(l.end.y);
                }
                _ => return None,
            }
        }
        let t = label?;
        let height = t.height / scale;
        if count != 4 || size.0 <= 0. || size.1 <= 0. || !(0.01..=1000.).contains(&height) {
            return None;
        }
        let font = Font::for_doc(doc)
            .into_iter()
            .find(|f| f.name.eq_ignore_ascii_case(&t.style))?;
        let format = Format {
            link: super::style::link(insert),
            height,
            font,
            digits,
        };
        // Если TEXT изменён самим редактором, не восстанавливаем старое число поверх правки.
        let exact = match tail.get(1) {
            Some(XDataValue::Real(n)) if n.abs() <= 1e9 && format.value(*n * 1000.) == t.value => {
                Some(*n)
            }
            _ => input(&t.value)
                .parse::<f64>()
                .ok()
                .filter(|n| n.abs() <= 1e9),
        };
        Some(Self {
            handle: insert.common.handle,
            base,
            angle: insert.rotation,
            size,
            settings: Settings {
                value: t.value.clone(),
                exact,
                scale: *scale,
                format,
            },
        })
    }

    pub(crate) fn grip_points(&self) -> Vec<PluginGripBased> {
        let p = P(self.base[0], self.base[1]) + P::at(self.angle) * self.size.0;
        let grip = PluginGrip {
            grip_id: ROTATE,
            point: p.pt(self.base[2]),
            anchor: Some(self.handle),
            axis: None,
            xy_plane: true,
            shape: PluginGripShape::Circle,
        };
        vec![PluginGripBased {
            grip,
            drafting_base: Some(self.base),
        }]
    }
    pub(crate) fn accepts(&self, event: &CustomGripEvent) -> bool {
        event.anchor == Some(self.handle) && event.grip_id == ROTATE
    }
    fn angle_to(&self, point: Pt) -> Option<f64> {
        let d = P(point[0] - self.base[0], point[1] - self.base[1]);
        (valid(point) && d.len() > 1e-8).then(|| d.ang())
    }
    pub(crate) fn preview(&self, p: Pt) -> Vec<PreviewWire> {
        self.angle_to(p)
            .map(|a| outline(self.base, self.size, a))
            .unwrap_or_default()
    }

    fn current(&self, host: &dyn HostApi) -> Result<Insert, String> {
        let Some(E::Insert(i)) = host.document().get_entity(self.handle) else {
            return Err("Рамка не найдена.".into());
        };
        if Self::read(host, i).as_ref() != Some(self) {
            return Err("Отметка изменилась. Выберите её заново.".into());
        }
        Ok(i.clone())
    }
    pub(crate) fn commit(&self, host: &mut dyn HostApi, p: Pt) -> Result<(), String> {
        let Some(angle) = self.angle_to(p) else {
            return Ok(());
        };
        if (P::at(angle) - P::at(self.angle)).len() < 1e-10 {
            return Ok(());
        }
        let mut i = self.current(host)?;
        i.rotation = angle;
        host.update_entities_transaction("Повернуть отметку на плане", vec![E::Insert(i)])?;
        host.set_dirty();
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn value(&self) -> &str {
        &self.settings.value
    }
    pub(crate) fn metres(&self) -> Option<f64> {
        self.settings.exact
    }
    pub(crate) fn recalculated(
        &self,
        host: &dyn HostApi,
        metres: f64,
    ) -> Result<super::properties::Update, String> {
        if !metres.is_finite() || metres.abs() > 1e9 {
            return Err("Проверьте значение отметки.".into());
        }
        let mut next = self.settings.clone();
        next.exact = Some(metres);
        next.value = next.format.value(metres * 1000.);
        self.prepare(host, &next)
    }
    pub(crate) fn highlight(&self) -> Vec<PreviewWire> {
        let mut wires = outline(self.base, self.size, self.angle);
        let c = self.center();
        let mut text = self.settings.format.font.preview_text(
            &self.settings.value,
            [0., 0., self.base[2]],
            self.model_height(),
        );
        let d = P::at(self.angle);
        for w in &mut text {
            if let PreviewWire::Polyline { points, .. } = w {
                for p in points {
                    *p = (c + d * p[0] + d.n() * p[1]).pt(self.base[2]);
                }
            }
        }
        wires.append(&mut text);
        wires
    }
    pub(crate) fn center(&self) -> P {
        let d = P::at(self.angle);
        P(self.base[0], self.base[1]) + (d * self.size.0 + d.n() * self.size.1) * 0.5
    }
    pub(crate) fn model_height(&self) -> f64 {
        self.settings.scale * self.settings.format.height
    }
    // Группа отмены открыта вызывающей командой. Для COPY отделяем только
    // изменяемую рамку. При повороте определение всегда остаётся общим.
    fn replace(&self, host: &mut dyn HostApi, next: &Settings) -> Result<(), String> {
        if &self.settings == next {
            return Ok(());
        }
        let update = self.prepare(host, next)?;
        super::properties::apply(host, vec![update])
    }

    pub(super) fn values(&self) -> super::properties::Values {
        super::properties::Values {
            handle: self.handle,
            plan: true,
            net: None,
            value: self.settings.input(),
            scale: self.settings.scale,
            format: self.settings.format.clone(),
        }
    }

    pub(super) fn change(
        &self,
        host: &dyn HostApi,
        values: &super::properties::Values,
    ) -> Result<super::properties::Update, String> {
        let next = self
            .settings
            .edited(&values.value, values.format.clone(), values.scale)?;
        self.prepare(host, &next)
    }

    fn prepare(
        &self,
        host: &dyn HostApi,
        next: &Settings,
    ) -> Result<super::properties::Update, String> {
        let before = self.current(host)?;
        let mut i = before.clone();
        let doc = host.document();
        let mut parts = next.parts();
        let mut originals = doc
            .entities_in_block(&i.block_name)
            .filter(|e| matches!(e, E::Line(_)));
        for e in &mut parts {
            let original = match e {
                E::Line(_) => originals.next(),
                _ => doc
                    .entities_in_block(&i.block_name)
                    .find(|e| matches!(e, E::Text(_))),
            }
            .ok_or("Изменён состав рамки.")?;
            *e.common_mut() = original.common().clone();
        }
        drop(originals);
        next.stamp(&mut i);
        Ok(super::properties::Update {
            before,
            after: i,
            parts,
            prefix: PREFIX,
        })
    }
}

pub(crate) fn validate_text(value: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.chars().count() > 24 || value.chars().any(char::is_control)
    {
        return Err("Введите отметку длиной от 1 до 24 символов.".into());
    }
    Ok(())
}

fn parse_value(raw: &str, format: &Format) -> Result<String, String> {
    let raw = raw.trim();
    validate_text(raw)?;
    let value = match raw.replace('−', "-").parse::<f64>() {
        Ok(n) if n.abs() <= 1e9 => format.value(n * 1000.),
        Ok(_) => return Err("Проверьте значение отметки.".into()),
        Err(_) if raw.contains(',') && raw.replace(',', ".").parse::<f64>().is_ok() => {
            return Err("Введите значение в метрах через точку.".into())
        }
        Err(_) => raw.to_owned(),
    };
    Ok(value)
}
fn input(raw: &str) -> String {
    let numeric = raw.replace(',', ".");
    if numeric.parse::<f64>().is_ok() {
        numeric
    } else {
        raw.to_owned()
    }
}

struct Draw {
    tab: u64,
    old: Option<Mark>,
    initial: Settings,
    fonts: Vec<Font>,
    shown: Cell<bool>,
    settings: Option<Settings>,
}
enum Action {
    Place(Pt),
    Edit(Mark),
}
static PENDING: std::sync::LazyLock<Mutex<HashMap<u64, (Settings, Action)>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn start(host: &mut dyn HostApi, old: Option<Mark>) {
    let fonts = Font::choices(host);
    let initial = old.as_ref().map(|m| m.settings.clone()).unwrap_or_else(|| {
        let format = Format::load(host, &fonts, KEY);
        Settings {
            value: format.value(0.),
            exact: Some(0.),
            scale: crate::extra::style::scale(host, CREATE),
            format,
        }
    });
    host.start_interactive(Box::new(Draw {
        tab: host.tab_id(),
        old,
        initial,
        fonts,
        shown: Cell::new(false),
        settings: None,
    }));
}
pub(crate) fn edit(host: &mut dyn HostApi, h: Handle) -> bool {
    if let Some(m) = net::load(host, h) {
        net::start(host, Some(m));
        return true;
    }
    let Some(E::Insert(i)) = host.document().get_entity(h) else {
        return false;
    };
    let Some(mark) = Mark::read(host, i) else {
        return false;
    };
    start(host, Some(mark));
    true
}
pub(crate) fn dispatch(host: &mut dyn HostApi, cmd: &str) -> bool {
    if net::dispatch(host, cmd) {
        return true;
    }
    if cmd.eq_ignore_ascii_case("SPDS_LEVEL_PLAN_OPEN") {
        start(host, None);
        return true;
    }
    if !cmd.eq_ignore_ascii_case(FINISH) {
        return false;
    }
    let Some((s, action)) = PENDING.lock().unwrap().remove(&host.tab_id()) else {
        return true;
    };
    host.begin_undo_group(TITLE);
    let result = (|| {
        let saved = Format::load(host, &Font::choices(host), KEY);
        let remember = match &action {
            Action::Place(_) => s.format != saved,
            Action::Edit(m) => s.format != m.settings.format,
        };
        s.format.font.ensure(host)?;
        match action {
            Action::Place(base) => {
                if !try_place_block(host, PREFIX, TITLE, |name| {
                    let mut i = Insert::new(name, Vector3::new(base[0], base[1], base[2]));
                    s.stamp(&mut i);
                    (s.parts(), i)
                }) {
                    return Ok(());
                }
            }
            Action::Edit(old) => old.replace(host, &s)?,
        }
        if remember {
            s.format.save(host, KEY)?;
        }
        Ok::<(), String>(())
    })();
    host.end_undo_group();
    if let Err(e) = result {
        host.push_error(&e);
    }
    true
}

impl Draw {
    fn parse(&self, v: &crate::form::Values) -> Result<Settings, String> {
        let Some(V::Text(raw)) = v.get("value") else {
            return Err("Введите отметку.".into());
        };
        let raw = raw.trim();
        let Some(V::Number(scale)) = v
            .get("scale")
            .filter(|v| matches!(v,V::Number(n) if (0.01..=100000.).contains(n)))
        else {
            return Err("Проверьте масштаб.".into());
        };
        let Some(V::Number(height)) = v
            .get("height")
            .filter(|v| matches!(v,V::Number(n) if (0.01..=1000.).contains(n)))
        else {
            return Err("Проверьте высоту текста.".into());
        };
        let Some(V::Choice { index, .. }) = v.get("font") else {
            return Err("Выберите стиль текста.".into());
        };
        let font = self
            .fonts
            .get(*index)
            .ok_or("Выберите стиль текста.")?
            .clone();
        let format = Format {
            link: self.initial.format.link,
            height: *height,
            font,
            digits: super::style::digits(v)?,
        };
        self.initial.edited(raw, format, *scale)
    }
    fn finish(&self, s: Settings, action: Action) -> CommandStep {
        PENDING.lock().unwrap().insert(self.tab, (s, action));
        CommandStep::Dispatch(FINISH.into())
    }
}
impl InteractiveCommand for Draw {
    fn prompt(&self) -> String {
        if self.settings.is_some() {
            "Укажите центр рамки отметки"
        } else {
            "Укажите значение и параметры отметки на плане"
        }
        .into()
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.shown.replace(true) {
            return None;
        }
        let s = &self.initial;
        let value = s.input();
        let form = DialogDef::new(TITLE)
            .width(460.)
            .submit_label(if self.old.is_some() {
                "Применить"
            } else {
                "Указать точку"
            })
            .cancel_label("Отмена")
            .with_control(C::Number {
                id: "scale".into(),
                label: "Масштаб 1 :".into(),
                default: s.scale,
                min: Some(0.01),
                max: Some(100000.),
                step: None,
            })
            .with_control(C::Text {
                id: "value".into(),
                label: "Отметка, м".into(),
                default: value,
            })
            .with_control(C::Number {
                id: "height".into(),
                label: "Высота текста, мм".into(),
                default: s.format.height,
                min: Some(0.01),
                max: Some(1000.),
                step: None,
            })
            .with_control(Font::control(&self.fonts, &s.format.font.name))
            .with_control(super::style::digits_control(s.format.digits));
        Some(crate::form::checked(form, ""))
    }
    fn on_dialog_action(
        &mut self,
        e: ocs_plugin_api::dialog::DialogEvent,
    ) -> ocs_plugin_api::dialog::DialogActionResponse {
        crate::form::validate(e, |v| self.parse(&v))
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> CommandStep {
        let DialogResponse::Submitted(v) = r else {
            return CommandStep::Cancel;
        };
        let Ok(s) = self.parse(&v) else {
            return CommandStep::Cancel;
        };
        if let Some(old) = self.old.take() {
            return self.finish(s, Action::Edit(old));
        }
        self.settings = Some(s);
        CommandStep::NeedPoint
    }
    fn on_point(&mut self, p: Pt) -> CommandStep {
        if !valid(p) {
            return CommandStep::NeedPoint;
        }
        let Some(s) = self.settings.take() else {
            return CommandStep::NeedPoint;
        };
        let base = s.base(p);
        self.finish(s, Action::Place(base))
    }
    fn on_cursor_move(&mut self, p: Pt) -> Vec<PreviewWire> {
        self.settings
            .as_ref()
            .filter(|_| valid(p))
            .map(|s| outline(s.base(p), s.size().0, 0.))
            .unwrap_or_default()
    }
}

#[cfg(test)]
pub(super) fn fixture(name: &str) -> (Vec<E>, Insert) {
    let settings = Settings {
        value: "+3,500".into(),
        exact: Some(3.5),
        format: Format {
            link: None,
            font: Font::standard(),
            height: 4.,
            digits: 3,
        },
        scale: 50.,
    };
    let mut i = Insert::new(name, Vector3::new(3000., 2000., 0.));
    i.rotation = 0.5;
    settings.stamp(&mut i);
    (settings.parts(), i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark() -> Mark {
        let settings = Settings {
            value: "+6,440".into(),
            exact: Some(6.44),
            format: Format {
                link: None,
                height: 5.,
                font: Font::standard(),
                digits: 3,
            },
            scale: 100.,
        };
        Mark {
            handle: Handle::default(),
            base: settings.base([3000., 400., 25.]),
            angle: 0.,
            size: settings.size().0,
            settings,
        }
    }

    #[test]
    fn precision_keeps_unrounded_number_and_text() {
        let mut f = mark().settings.format;
        f.digits = 1;
        let s = mark().settings.edited("-0.0149", f.clone(), 100.).unwrap();
        assert_eq!(s.value, "+0,0");
        f.digits = 4;
        let fine = s.edited(&s.input(), f.clone(), 100.).unwrap();
        assert_eq!(fine.value, "-0,0149");
        let text = fine.edited("Верх плиты", f.clone(), 100.).unwrap();
        f.digits = 2;
        assert_eq!(
            text.edited(&text.input(), f, 100.).unwrap().value,
            "Верх плиты"
        );
    }

    #[test]
    fn preview_uses_lower_left_and_preserves_elevation() {
        let m = mark();
        let [x, y, z] = m.base;
        assert_eq!(z, 25.);
        assert!(m.preview(m.base).is_empty());
        assert!(m.preview([f64::NAN, y, z]).is_empty());
        let target = [x, y - 100., z];
        let angle = m.angle_to(target).unwrap();
        assert!((P::at(angle) - P(0., -1.)).len() < 1e-8);
        assert_eq!(m.preview(target), outline(m.base, m.size, angle));
    }

    #[test]
    fn label_and_frame_share_local_coordinates() {
        let m = mark();
        assert!((m.center() - P(3000., 400.)).len() < 1e-8);
        let parts = m.settings.parts();
        let E::Text(t) = &parts[4] else {
            panic!("Нет текста")
        };
        assert_eq!(t.height, 500.);
        let center = t.alignment_point.unwrap();
        assert_eq!(center.y, m.size.1 * 0.5);
        let ink = m.settings.format.font.measure(&t.value, t.height);
        let left = center.x - ink.offset - ink.width * 0.5;
        assert!(left >= 150. - 1e-8);
        assert!((left * 2. + ink.width - m.size.0).abs() < 1e-8);
    }
}
