use super::geometry::{crosses, Scene, Support};
use super::*;
use crate::{axis::editor::index, form};
use ocs_plugin_api::{
    dialog::{DialogActionResponse as Reply, DialogDef, DialogEvent, DialogResponse},
    host::{CommandStep as Step, InteractiveCommand, PreviewWire},
};
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{LazyLock, Mutex},
};
const APPLY: &str = "SPDS_SIGN_APPLY";
struct Pending {
    old: Option<Sign>,
    items: Vec<Sign>,
    support: Option<Support>,
}
static PENDING: LazyLock<Mutex<HashMap<u64, Pending>>> = LazyLock::new(Default::default);
struct Draw {
    tab: u64,
    old: Option<Sign>,
    m: Sign,
    show: Cell<bool>,
    cat: Catalog,
    fonts: Vec<Font>,
    points: Vec<P>,
    scene: Scene,
    inside: bool,
    on_circle: bool,
    from_poly: bool,
    simple_cut: bool,
    closed: bool,
    support: Option<Support>,
    axis: Option<(P, P)>,
    parts: Vec<connections::Pick>,
    error: String,
}
fn start(host: &mut dyn HostApi, k: Kind, old: Option<Sign>, cmd: &str) -> Result<(), String> {
    let doc = host.document();
    let cat = k.catalog(doc)?;
    let mut m = if let Some(o) = &old {
        o.clone()
    } else {
        Sign::fresh(doc, k, cat.current())?
    };
    let from_poly = matches!(cmd, "SPDS_BOUNDARY_POLY" | "SPDS_WELD_POLY");
    if old.is_none() && CONNECTIONS.contains(&k) {
        if crate::frame::paper::active(host).is_some() {
            m.paper = 1.;
        }
        m.connection_type(cmd)?;
    }
    if k == Boundary && old.is_none() {
        if crate::frame::paper::active(host).is_some() {
            m.paper = 1.;
        }
        if from_poly {
            m.set("sd", 1)?;
        }
        m.set(
            "ft",
            match cmd {
                "SPDS_WATER" => 1,
                "SPDS_GROUND" => 2,
                "SPDS_HEAT" => 3,
                "SPDS_BAND" => 4,
                _ => 0,
            },
        )?;
    }
    if k == Break && old.is_none() {
        m.set("ir", source::flag(cmd == "SPDS_BREAK_AREA"))?;
        m.set(
            "fl",
            if matches!(cmd, "SPDS_GAP" | "SPDS_WAVE_GAP") {
                2
            } else {
                0
            },
        )?;
        m.set(
            "ft",
            match cmd {
                "SPDS_CYLINDER" => 2,
                "SPDS_WAVE" | "SPDS_WAVE_GAP" => 1,
                _ => 0,
            },
        )?;
    }
    if cmd == "SPDS_SECTION_TITLE" {
        m.set("v2", 1)?;
    }
    let inside = cmd == "SPDS_ROOM_POINT";
    let on_circle = cmd == "SPDS_HOLE_CIRCLE";

    let mut support = None;
    let scene = if from_poly {
        let scene = Scene::polylines(host);
        if let [h] = host.selection().as_slice() {
            support = scene.by_handle(*h);
        }
        scene
    } else if old.is_none() && matches!(k, Leg | Assembly) {
        Scene::parts(host, k)
    } else if old.is_none() && (inside || on_circle || matches!(k, Slope | End | Range)) {
        Scene::new(doc, k, inside)
    } else {
        Scene::default()
    };
    if let Some(s) = &support {
        m.path = s.path.clone();
    }
    let show = Cell::new(
        old.is_some()
            || k.views()
            || matches!(k, Node | Marker | Change | Fragment)
            || k == Joint
            || matches!(k, Boundary | Weld) && (!from_poly || support.is_some()),
    );
    let draw = Draw {
        tab: host.tab_id(),
        m,
        old,
        show,
        cat,
        fonts: Font::for_doc(doc),
        points: vec![],
        scene,
        inside,
        on_circle,
        from_poly,
        simple_cut: cmd == "SPDS_SLICE",
        closed: support.is_some(),
        support,
        axis: None,
        parts: vec![],
        error: String::new(),
    };
    host.start_interactive(Box::new(draw));
    Ok(())
}
pub(crate) fn edit(host: &mut dyn HostApi, h: Handle) -> bool {
    let Some(m) = load(host, h) else { return false };
    if let Err(e) = start(host, m.kind, Some(m), "") {
        host.push_error(&e)
    }
    true
}
pub(crate) fn dispatch(host: &mut dyn HostApi, cmd: &str) -> bool {
    let name = cmd.to_ascii_uppercase();
    let cmd = name.as_str();
    let result = if cmd == APPLY {
        let Some(mut pending) = PENDING.lock().unwrap().remove(&host.tab_id()) else {
            return true;
        };
        host.begin_undo_group(pending.items[0].kind.title());
        let result = if let Some(old) = pending.old {
            update(host, &[(old, pending.items.remove(0))])
        } else {
            create(host, &mut pending.items, pending.support)
        };
        host.end_undo_group();
        result
    } else if matches!(
        cmd,
        "SPDS_SIGN_EDIT"
            | "SPDS_CONNECTION_EDIT"
            | "SPDS_BOUNDARY_EDIT"
            | "SPDS_BREAK_EDIT"
            | "SPDS_VIEW_EDIT"
            | "SPDS_SECTION_EDIT"
    ) {
        if let [h] = host.selection().as_slice() {
            let compatible = cmd == "SPDS_SIGN_EDIT"
                || load(host, *h).is_some_and(|s| {
                    if cmd == "SPDS_CONNECTION_EDIT" {
                        CONNECTIONS.contains(&s.kind)
                    } else if cmd == "SPDS_BOUNDARY_EDIT" {
                        s.kind == Boundary
                    } else if cmd == "SPDS_BREAK_EDIT" {
                        s.kind == Break
                    } else {
                        s.kind.views()
                    }
                });
            if compatible && edit(host, *h) {
                return true;
            }
        }
        Err("Выберите одно обозначение на разблокированном слое.".into())
    } else if let Some(k) = match cmd {
        "SPDS_BREAK_AREA" | "SPDS_GAP" | "SPDS_WAVE_GAP" | "SPDS_WAVE" | "SPDS_CYLINDER" => {
            Some(Break)
        }
        "SPDS_BOUNDARY_POLY" | "SPDS_WATER" | "SPDS_GROUND" | "SPDS_HEAT" | "SPDS_BAND" => {
            Some(Boundary)
        }
        "SPDS_WELD_POLY" => Some(Weld),
        _ if connections::ASSEMBLIES.contains(&cmd) => Some(Assembly),
        _ if connections::JOINTS.contains(&cmd) => Some(Joint),
        "SPDS_SLICE" => Some(Cut),
        "SPDS_SECTION_TITLE" => Some(Caption),
        "SPDS_ROOM_POINT" => Some(Room),
        "SPDS_HOLE_CIRCLE" => Some(Hole),
        _ => all_kinds().find(|k| k.cmd() == cmd),
    } {
        start(host, k, None, cmd)
    } else {
        return false;
    };
    if let Err(e) = result {
        host.push_error(&e)
    }
    true
}
fn next_value(s: &str, n: usize) -> String {
    let pre = s.trim_end_matches(|c: char| c.is_ascii_digit());
    let suffix = &s[pre.len()..];
    if let Ok(i) = suffix.parse::<u64>() {
        if let Some(new) = i.checked_add(n as u64) {
            return format!("{pre}{new:0width$}", width = suffix.len());
        }
    }
    s.into()
}
impl Draw {
    fn finish(&self, items: Vec<Sign>) -> Step {
        PENDING.lock().unwrap().insert(
            self.tab,
            Pending {
                items,
                old: self.old.clone(),
                support: self.support.clone(),
            },
        );
        Step::Dispatch(APPLY.into())
    }
    fn at(&self, p: P) -> Result<Sign, String> {
        let mut m = self.m.clone();
        let pts = &self.points;
        let path = match m.kind {
            Weld if !pts.is_empty() => {
                let mut path = pts.clone();
                path.push(p);
                Path::new(path, false)
            }
            Joint if pts.len() == 1 => Path::new(vec![pts[0], p], false),
            Assembly if self.parts.len() == 2 => return m.join(&self.parts, p),
            Boundary if self.closed => {
                let path = self
                    .support
                    .as_ref()
                    .map(|s| s.path.clone())
                    .unwrap_or_else(|| Path::new(pts.clone(), false));
                m.set("sd", boundary::side(&path, p)?)?;
                path
            }
            Break => m.break_path(pts, p)?,
            Caption => Path::new(vec![p, p + X * 2.], false),
            View if pts.len() == 1 => {
                let v = p - pts[0];
                if v.len() < EPS {
                    return Err("Укажите направление от точки вставки.".into());
                }
                Path::new(vec![pts[0], pts[0] + v.unit()], false)
            }
            Cut if self.closed => {
                // Указанная сторона задаёт положение хвостов обеих стрелок.
                let side = (pts[1] - pts[0]).n().dot(p - pts[0]);
                m.set("dr", if side > 0. { 6 } else { 5 })?;
                Path::new(pts.clone(), false)
            }
            Cut if !pts.is_empty() => {
                let mut path = pts.clone();
                path.push(p);
                Path::new(path, false)
            }

            Node | Marker | Hole => {
                let c = if self.on_circle {
                    let (obj, c, u) = self
                        .scene
                        .pick(p, Hole, self.tolerance())
                        .ok_or("Выберите окружность.")?;
                    m.set("dm", 2. * u.len() / m.factor())?;
                    m.handle = obj.handle;
                    c
                } else {
                    p
                };
                if m.kind == Marker {
                    m.set("tv", next_value(m.val("tv"), pts.len()))?
                }
                Path::new(vec![c, c + X], false)
            }
            Room if self.closed => Path::new(pts.clone(), true),
            Room if self.inside => self.m.path.clone(),
            Slope | End => self.m.path.clone(),
            Range if pts.len() == 1 => {
                let (c, u) = self.axis.ok_or(BAD)?;
                let v = u.n().unit();
                let a = (pts[0] - c).dot(v);
                let b = (p - c).dot(v);
                if b.abs() < 0.01 || (a - b).abs() < EPS {
                    return Err("Граница совпала с опорой или первой границей.".into());
                }
                m.set("dr", v.ang().rem_euclid(TAU))?;
                Path::new(vec![c + v * a, c, c + v * b], false)
            }
            Fragment if pts.len() == 2 => Path::new(pts.clone(), false),
            Change if pts.len() == 1 => Path::new(vec![pts[0], m.revision_point(pts[0], p)], false),
            _ => return Err(BAD.into()),
        };
        m.path = path;
        if !m.path.valid() {
            return Err(BAD.into());
        }
        m.resize();
        m.place(p)?;
        m.check()?;
        Ok(m)
    }
    fn tolerance(&self) -> f64 {
        (self.m.factor() * 1.5).clamp(0.001, 1e6)
    }
    fn close(&mut self) -> Result<Step, String> {
        if self.points.len() < 3
            || crosses(&self.points, self.points[0], true)
            || geometry::signed_area(&self.points).abs() < EPS
        {
            return Err("Задайте непересекающийся контур ненулевой площади.".into());
        }
        self.closed = true;
        Ok(Step::NeedPoint)
    }
    fn point(&mut self, p: P) -> Result<Step, String> {
        let k = self.m.kind;
        let n = self.points.len();
        if matches!(k, Leg | Assembly) && self.parts.len() < 2 {
            let part = self
                .scene
                .pick(p, k, self.tolerance())
                .ok_or("Выберите кромку детали.")?;
            if k == Assembly
                && part.0.circle
                    != (self.m.val("tp") == "0" || self.parts.is_empty() && self.m.val("tp") == "1")
            {
                return Err("Неверный тип детали.".into());
            }
            self.parts.push(part);
            if self.parts.len() == 2 {
                let result = if k == Leg {
                    self.m.clone().leg(&self.parts)
                } else {
                    self.m.clone().join(&self.parts, p)
                };
                match result {
                    Err(e) => {
                        self.parts.pop();
                        return Err(e);
                    }
                    Ok(m) if !self.m.needs_side() => return Ok(self.finish(vec![m])),
                    _ => (),
                }
            }
            return Ok(Step::NeedPoint);
        }
        if k == Joint && n == 0 {
            self.points.push(p);
            return Ok(Step::NeedPoint);
        }
        if matches!(k, Boundary | Weld) && !self.closed {
            if self.from_poly {
                let (support, _, _) = self
                    .scene
                    .pick(p, k, self.tolerance())
                    .ok_or("Выберите полилинию в текущем пространстве.")?;
                self.m.path = support.path.clone();
                self.support = Some(support);
                self.show.set(true);
            } else {
                if self.points.last().is_some_and(|q| (p - *q).len() < EPS) {
                    return Err("Совпадающие вершины.".into());
                }
                self.points.push(p);
            }
            return Ok(Step::NeedPoint);
        }
        if k == Break && (n == 0 || n == 1 && self.m.val("ir") == "False")
            || k == View && n == 0
            || k == Cut && !self.closed && (!self.simple_cut || n == 0)
        {
            if self.points.last().is_some_and(|q| (p - *q).len() < EPS) {
                return Err("Укажите другую точку.".into());
            }
            if n > 0 && k == Cut {
                self.at(p)?;
            }
            self.points.push(p);
            return Ok(Step::NeedPoint);
        }
        if self.support.is_none() && (matches!(k, Slope | End | Range) || self.on_circle) {
            let (support, c, u) = self
                .scene
                .pick(p, k, self.tolerance())
                .ok_or("Опора не найдена. Повторите выбор.")?;
            if self.on_circle {
                let m = self.at(p)?;
                self.support = Some(support);
                return Ok(self.finish(vec![m]));
            }
            if k == End {
                self.m.path = support.path.clone();
                self.show.set(true)
            }
            if k == Slope {
                self.m.path = Path::new(vec![c, c + u], false)
            }
            self.axis = Some((c, u));
            self.support = Some(support);
            return Ok(Step::NeedPoint);
        }
        if k == Room && self.inside && self.m.path.pts.is_empty() {
            self.m.path = self.scene.room(p).ok_or("Не найден замкнутый контур.")?;
            return Ok(Step::NeedPoint);
        }
        if k == Room && !self.inside && !self.closed {
            if n >= 3 && (p - self.points[0]).len() < EPS {
                return self.close();
            }
            if self.points.contains(&p) || crosses(&self.points, p, false) || n >= 230 {
                return Err("Проверьте контур помещения.".into());
            }
            self.points.push(p);
            return Ok(Step::NeedPoint);
        }
        if k == Marker || k == Fragment && n < 2 || matches!(k, Change | Range) && n == 0 {
            if self.points.contains(&p) {
                return Err("Укажите другую точку.".into());
            }
            if k == Marker && n >= ocs_plugin_api::ops::MAX_OP_ITEMS - 1 {
                return Err("Нажмите Enter и начните следующую серию.".into());
            }
            if k == Range {
                let (c, u) = self.axis.ok_or(BAD)?;
                if (p - c).dot(u.unit().n()).abs() < 0.01 {
                    return Err("Граница совпала с опорой.".into());
                }
            }
            self.points.push(p);
            return Ok(Step::NeedPoint);
        }
        let m = self.at(p)?;
        if k == Room {
            self.m = m;
            self.show.set(true);
            Ok(Step::NeedPoint)
        } else {
            Ok(self.finish(vec![m]))
        }
    }
}
impl InteractiveCommand for Draw {
    fn modal_dialog(&self) -> Option<DialogDef> {
        self.show.replace(false).then(|| {
            let mut d = self.m.dialog(&self.cat, &self.fonts);
            if self.m.kind == Boundary && self.old.is_none() && !self.from_poly {
                d.disabled.push("sd".into());
            }
            if self.m.kind == Cut && self.old.is_none() {
                if self.simple_cut {
                    d.title = "Сечение".into();
                } else {
                    d.title = "Разрез".into();
                    // Направление задаётся курсором после завершения контура.
                    d.disabled.push("dr".into());
                }
            }
            d
        })
    }
    fn on_dialog_action(&mut self, e: DialogEvent) -> Reply {
        if self.m.kind == End {
            if let Some(v) = fields::end_action(&e.control_id) {
                return Reply::UpdateValues(v);
            }
        }
        if self.m.kind == Boundary && e.control_id == "ft"
            || self.m.kind == Joint && e.control_id == "ot"
        {
            // Сохраняем ещё не подтверждённые правки предыдущего вида.
            // Проверку лимита рисунка оставляем до ОК, чтобы можно было изменить шаг.
            if let Ok(m) = self.m.draft(&e.current_values, &self.cat, &self.fonts) {
                self.m = m;
                self.show.set(true);
                if let Some(d) = self.modal_dialog() {
                    return Reply::ReplaceDialog(Box::new(d));
                }
            }
        }
        if e.control_id == "source_style" {
            if let Ok(i) = index(&e.current_values, "source_style") {
                if let Some(s) = self.cat.styles.get(i) {
                    if matches!(self.m.kind, Boundary | Weld) {
                        let mut m = self.m.clone();
                        if m.assign(s, &self.fonts).is_ok() {
                            if let Ok(side) = index(&e.current_values, "sd") {
                                let _ = m.set("sd", side);
                            }
                            if let Ok(mut v) = m.restyle(s, &self.fonts) {
                                v.extend(m.feedback());
                                self.m = m;
                                return Reply::UpdateValues(v);
                            }
                        }
                    }
                    if let Ok(mut v) = self.m.restyle(s, &self.fonts) {
                        if self.m.kind == Break {
                            // Геометрия и видимость принадлежат объекту. При смене
                            // стиля берём их из текущего диалога, в том числе до ОК.
                            v.retain(|key, _| matches!(key.as_str(), "an" | "us"));
                            for (key, value) in &e.current_values {
                                if !matches!(key.as_str(), "break_view" | "spds_hint") {
                                    v.entry(key.clone()).or_insert_with(|| value.clone());
                                }
                            }
                        }
                        v.insert(
                            "source_style".into(),
                            e.current_values["source_style"].clone(),
                        );
                        if let Ok(m) = self.m.parse(&v, &self.cat, &self.fonts) {
                            v.extend(m.feedback())
                        }
                        return Reply::UpdateValues(v);
                    }
                }
            }
        }
        if matches!(e.action.as_str(), "change" | "toggle")
            && matches!(
                self.m.kind,
                Room | Hole | Break | Boundary | Weld | Joint | Assembly | Leg
            )
        {
            if let Ok(m) = self.m.parse(&e.current_values, &self.cat, &self.fonts) {
                return Reply::UpdateValues(m.feedback());
            }
        }
        form::validate(e, |v| self.m.parse(&v, &self.cat, &self.fonts))
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> Step {
        let DialogResponse::Submitted(v) = r else {
            return Step::Cancel;
        };
        let Ok(m) = self.m.parse(&v, &self.cat, &self.fonts) else {
            return Step::Cancel;
        };
        if self.old.is_some() || self.from_poly || matches!(m.kind, Room | End) {
            return self.finish(vec![m]);
        }
        self.m = m;
        Step::NeedPoint
    }
    fn prompt(&self) -> String {
        let n = self.points.len();
        let s = match self.m.kind {
            Leg | Weld | Assembly | Joint if self.old.is_some() => "Измените параметры соединения",
            Weld if self.from_poly => "Выберите полилинию",
            Weld if n == 0 => "Укажите начало шва",
            Weld => "Укажите следующую точку шва или нажмите Enter",
            Joint if n == 0 => "Укажите точку привязки стрелки",
            Joint => "Укажите начало полки",
            Leg | Assembly => self.m.part_prompt(self.parts.len()),
            Boundary if self.old.is_some() => "Измените параметры граничной формы",
            Boundary if self.closed => "Укажите сторону граничной формы",
            Boundary if self.from_poly => "Выберите полилинию",
            Boundary if n == 0 => "Укажите первую точку контура",
            Boundary if n == 1 => "Укажите следующую точку контура",
            Boundary => "Укажите точку или нажмите Enter для выбора стороны",
            Break if self.old.is_some() => "Измените параметры обрыва",
            Break if n == 0 && self.m.area_break() => "Укажите первый угол области",
            Break if n == 0 => "Укажите первую точку линии обрыва",
            Break if n == 1 && self.m.val("ir") == "True" => "Укажите противоположный угол области",
            Break if n == 1 => "Укажите вторую точку линии обрыва",
            Break if self.m.val("ft") == "2" => "Укажите видимую сторону цилиндра и ширину маски",
            Break => "Укажите сторону и ширину маски",
            Caption | Node => "Укажите положение обозначения",
            View if n == 0 => "Укажите точку вставки",
            View => "Укажите направление вида",
            Cut if self.closed => "Укажите сторону",
            Cut if n == 0 => "Укажите первую точку контура",
            Cut if self.simple_cut || n == 1 => "Укажите следующую точку контура",
            Cut => "Укажите следующую точку контура или Enter для выбора стороны",
            Marker => "Укажите точку вставки или Enter для завершения серии",
            Hole if self.on_circle => "Выберите окружность для заливки",
            Hole => "Укажите центр отверстия",
            Slope if self.axis.is_none() => "Выберите линию",
            End => "Выберите незамкнутую полилинию, отрезок или дугу",
            Fragment if n == 0 => "Укажите первую точку",
            Fragment if n == 1 => "Укажите вторую точку",
            Fragment | Slope => "Укажите положение текста",
            Room if self.inside && self.m.path.pts.is_empty() => {
                "Укажите точку внутри контура помещения"
            }
            Room if self.closed || self.inside => "Укажите точку вставки маркера",
            Room if n == 0 => "Укажите первую точку",
            Room => "Укажите следующую точку или Enter для замыкания",
            Change if n == 0 => "Укажите точку вставки",
            Change => "Укажите положение обозначения",
            Range if self.axis.is_none() => "Выберите объект",
            Range if n == 0 => "Укажите первую границу",
            Range => "Укажите вторую границу",
        };
        if self.error.is_empty() {
            s.into()
        } else {
            format!("{} {s}", self.error)
        }
    }
    fn drafting_base(&self) -> Option<[f64; 3]> {
        self.points.last().map(|p| p.pt(0.))
    }
    fn on_cursor_move(&mut self, pt: [f64; 3]) -> Vec<PreviewWire> {
        let p = P(pt[0], pt[1]);
        let mut wires = vec![];
        if self.m.kind == Marker {
            for (i, &q) in self.points.iter().enumerate() {
                if let Ok(mut item) = self.at(q) {
                    let _ = item.set("tv", next_value(self.m.val("tv"), i));
                    wires.extend(item.wires())
                }
            }
        }
        if let Ok(item) = self.at(p) {
            wires.extend(item.wires())
        } else if !self.points.is_empty() {
            let mut v: Vec<_> = self.points.iter().map(|p| p.pt(0.)).collect();
            v.push(pt);
            wires.push(PreviewWire::new(v))
        }
        wires
    }
    fn on_point(&mut self, pt: [f64; 3]) -> Step {
        self.error.clear();
        if pt[2] != 0. || !pt.iter().all(|n| n.is_finite() && n.abs() < 1e14) {
            self.error = "Нужна точка в плоскости XY.".into();
            return Step::NeedPoint;
        }
        self.point(P(pt[0], pt[1])).unwrap_or_else(|e| {
            self.error = e;
            Step::NeedPoint
        })
    }
    fn on_enter(&mut self) -> Step {
        match self.m.kind {
            Weld if self.points.len() >= 2 => {
                let mut m = self.m.clone();
                m.path = Path::new(self.points.clone(), false);
                match m.check() {
                    Ok(()) => self.finish(vec![m]),
                    Err(e) => {
                        self.error = e;
                        Step::NeedPoint
                    }
                }
            }
            Weld | Boundary if !self.closed && !self.from_poly && self.points.len() < 2 => {
                self.error = "Для контура нужны хотя бы две точки.".into();
                Step::NeedPoint
            }
            Cut | Boundary if !self.simple_cut && !self.closed && self.points.len() >= 2 => {
                self.closed = true;
                self.error.clear();
                Step::NeedPoint
            }
            Room if !self.closed && !self.inside && !self.points.is_empty() => {
                self.close().unwrap_or_else(|e| {
                    self.error = e;
                    Step::NeedPoint
                })
            }
            Marker if !self.points.is_empty() => {
                let items = self
                    .points
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| {
                        let mut m = self.at(p)?;
                        m.set("tv", next_value(self.m.val("tv"), i))?;
                        Ok(m)
                    })
                    .collect::<Result<Vec<_>, String>>();
                match items {
                    Ok(v) => self.finish(v),
                    Err(e) => {
                        self.error = e;
                        Step::NeedPoint
                    }
                }
            }
            _ => Step::Cancel,
        }
    }
    fn on_undo_step(&mut self) -> Option<Step> {
        self.error.clear();
        if self.parts.pop().is_some() {
            return Some(Step::NeedPoint);
        }
        if self.closed {
            self.support = None;
            self.closed = false
        } else if self.points.pop().is_none() {
            if self.axis.is_none() && self.m.path.pts.is_empty() {
                return None;
            }
            self.support = None;
            self.axis = None;
            self.m.path = Path::default();
        }
        Some(Step::NeedPoint)
    }
}

#[cfg(test)]
#[test]
fn quadrant_toggle_refreshes_preview_before_submit() {
    use ocs_plugin_api::dialog::DialogValue as V;
    let doc = CadDocument::new();
    let cat = Hole.catalog(&doc).unwrap();
    let fonts = Font::for_doc(&doc);
    let mut m = Sign::from_style(Hole, cat.current(), &fonts, 1.).unwrap();
    m.path = Path::new(vec![P(0., 0.), P(5., 0.)], false);
    let initial = m.feedback();
    let mut values = m.restyle(cat.current(), &fonts).unwrap();
    values.insert(
        "source_style".into(),
        V::Choice {
            index: cat.active,
            text: catalog::name(cat.current()).into(),
        },
    );
    values.insert("q1".into(), V::Bool(true));
    let mut draw = Draw {
        tab: 1,
        old: Some(m.clone()),
        m,
        cat,
        fonts,
        show: Cell::new(false),
        points: vec![],
        scene: Scene::default(),
        inside: false,
        on_circle: false,
        from_poly: false,
        simple_cut: false,
        closed: false,
        support: None,
        axis: None,
        parts: vec![],
        error: String::new(),
    };
    let reply = draw.on_dialog_action(DialogEvent {
        control_id: "q1".into(),
        action: "toggle".into(),
        value: Some(V::Bool(true)),
        current_values: values,
    });
    let Reply::UpdateValues(updated) = reply else {
        panic!("Нет обновления образца")
    };
    assert_ne!(initial["hole_view"], updated["hole_view"]);
    assert_eq!(draw.m.val("q1"), "0");
}
