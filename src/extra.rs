//! Панели оформления. До подтверждения данные остаются в команде.
mod formats;
mod general;
mod notes;
pub(crate) mod style;
pub(crate) use crate::ribbon::formats::Kind as Cmd;
use crate::{
    form::Values,
    tools::drawing::{Drawing, P},
};
use ocs_plugin_api::{
    dialog::{
        DialogActionResponse as Reply, DialogControl as C, DialogDef as Form, DialogEvent,
        DialogResponse, DialogRow, DialogValue as V,
    },
    host::{
        document::acadrust::entities::MText, CommandStep as Step, EntityType as E, Handle, HostApi,
        InteractiveCommand, PluginRequestSender, PreviewWire,
    },
    ipc::protocol::PluginRequest,
};
use std::{cell::Cell, collections::HashMap, fs, path::PathBuf, sync::Mutex};
use Cmd::*;
type Result<T> = std::result::Result<T, String>;
pub(crate) const APP: &str = "OPEN_SPDS";
const APPLY: &str = "SPDS_FORMATS_APPLY";
const X: P = P(1., 0.);
const Y: P = P(0., 1.);
const EPS: f64 = 1e-7;
pub(crate) fn template(file: &str) -> Option<PathBuf> {
    [
        ("APPDATA", r"Autodesk\SPDS Extension"),
        (
            "ProgramFiles",
            r"Autodesk\ApplicationPlugins\SPDSExtension2022.bundle\Contents\Template",
        ),
    ]
    .into_iter()
    .filter_map(|(var, dir)| std::env::var_os(var).map(|p| PathBuf::from(p).join(dir).join(file)))
    .find(|p| p.is_file())
}
fn profile(file: &str) -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("APPDATA").ok_or("Недоступен профиль Windows.")?)
            .join("OpenCADStudio")
            .join("OpenSPDS")
            .join(file),
    )
}
pub(crate) fn load<T: serde::de::DeserializeOwned + Default>(name: &str) -> Result<T> {
    let p = profile(name)?;
    match fs::read(&p) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|e| format!("Проверьте {} · {e}", p.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.to_string()),
    }
}
pub(crate) fn store<T: serde::Serialize>(name: &str, obj: &T) -> Result<()> {
    let path = profile(name)?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(
        &temp,
        serde_json::to_vec_pretty(obj).map_err(|e| e.to_string())?,
    )
    .and_then(|_| fs::rename(&temp, &path))
    .map_err(|e| e.to_string())
}
fn txt(id: &str, label: &str, default: &str) -> C {
    C::Text {
        id: id.into(),
        label: label.into(),
        default: default.into(),
    }
}
fn area(id: &str, label: &str, default: &str, lines: usize) -> C {
    C::TextArea {
        id: id.into(),
        label: label.into(),
        default: default.into(),
        lines: lines as _,
    }
}
fn num(id: &str, label: &str, default: f64, min: f64, max: f64) -> C {
    C::Number {
        id: id.into(),
        label: label.into(),
        default,
        min: Some(min),
        max: Some(max),
        step: None,
    }
}
fn scale(n: f64) -> C {
    num("scale", "Масштаб 1 :", n, 0.01, 100000.)
}
fn toggle(id: &str, label: &str, default: bool) -> C {
    C::Checkbox {
        id: id.into(),
        label: label.into(),
        default,
    }
}
fn choice(id: &str, label: &str, items: &[impl AsRef<str>], index: usize) -> C {
    C::Choice {
        id: id.into(),
        label: label.into(),
        options: items.iter().map(|x| x.as_ref().to_owned()).collect(),
        default_index: index,
    }
}
fn button(id: &str, label: &str) -> C {
    C::Button {
        id: id.into(),
        label: label.into(),
        action: None,
        align_h: None,
        width: None,
    }
}
fn info(text: impl Into<String>) -> C {
    C::InfoText {
        text: text.into(),
        align_h: None,
    }
}
fn row(items: Vec<C>) -> DialogRow {
    DialogRow::new(items)
}
fn text<'a>(v: &'a Values, id: &str) -> &'a str {
    match v.get(id) {
        Some(V::Text(s)) => s.trim(),
        _ => "",
    }
}
fn idx(v: &Values, id: &str) -> usize {
    match v.get(id) {
        Some(V::Choice { index, .. }) => *index,
        _ => 0,
    }
}
fn yes(v: &Values, id: &str) -> bool {
    matches!(v.get(id), Some(V::Bool(true)))
}
fn n(v: &Values, id: &str) -> f64 {
    match v.get(id) {
        Some(V::Number(s)) => *s,
        _ => 0.,
    }
}
fn update(items: Vec<(&str, V)>) -> Reply {
    Reply::UpdateValues(items.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
fn hint(s: impl Into<String>) -> Reply {
    update(vec![("spds_hint", V::Text(s.into()))])
}
fn form(c: Cmd, submit: &str) -> Form {
    Form::new(format!("Open SPDS · {}", c.item().1))
        .width(570.)
        .submit_label(submit)
        .cancel_label("Отмена")
}
#[derive(Default)]
struct Data {
    report: formats::report::Data,
    geometry: Vec<E>,
    grids: Vec<(String, formats::Grid)>,
    notes: Vec<notes::Note>,
    imports: Vec<notes::Note>,
}
struct Op {
    cmd: Cmd,
    tab: u64,
    sel: Vec<Handle>,
    data: Data,
    v: Values,
    pts: Vec<P>,
    z: f64,
    grid: Option<formats::Grid>,
}
struct Dialog {
    op: Option<Op>,
    definition: Form,
    shown: Cell<bool>,
    sender: Box<dyn PluginRequestSender>,
}
static PENDING: std::sync::LazyLock<Mutex<HashMap<u64, Op>>> =
    std::sync::LazyLock::new(Default::default);
pub(crate) fn dispatch(host: &mut dyn HostApi, id: &str) -> bool {
    if general::dispatch(host, id) {
        return true;
    }
    if id.eq_ignore_ascii_case(APPLY) {
        let job = PENDING.lock().unwrap().remove(&host.tab_id());
        if let Some(op) = job {
            if let Err(msg) = op.run(host) {
                host.push_error(&msg)
            }
        }
        return true;
    }
    let Some(cmd) = Cmd::lookup(id) else {
        return false;
    };
    if let Err(e) = start(host, cmd) {
        host.push_error(&e)
    }
    true
}
fn start(host: &mut dyn HostApi, cmd: Cmd) -> Result<()> {
    let sender = host
        .plugin_request_sender()
        .ok_or("Нет канала связи с редактором.")?;
    let mut op = Op {
        cmd,
        tab: host.tab_id(),
        sel: host.selection(),
        data: Data::default(),
        v: Values::new(),
        pts: vec![],
        z: 0.,
        grid: None,
    };
    let s = if matches!(cmd, Stamp | NewStamp | Schedule) {
        1.
    } else {
        style::scale(host, cmd.item().0)
    };
    let (d, msg) = match cmd {
        Stamp | NewStamp | Schedule | Table | Collect => formats::setup(&mut op, host, s)?,
        Note | Library => notes::setup(&mut op, s, host.document())?,
    };
    let d = if matches!(cmd, NewStamp | Table | Schedule | Stamp) {
        d.with_control(button(
            "edit_grid",
            if cmd == Stamp {
                "Заполнить ячейки своей формы"
            } else {
                "Заполнить по ячейкам"
            },
        ))
    } else {
        d
    };
    host.start_interactive(Box::new(Dialog {
        op: Some(op),
        definition: crate::form::checked(d, msg),
        shown: Cell::new(false),
        sender,
    }));
    Ok(())
}
impl Op {
    fn run(self, host: &mut dyn HostApi) -> Result<()> {
        match self.cmd {
            Stamp | NewStamp | Schedule | Table | Collect => formats::place(self, host),
            Note | Library => notes::apply(self, host),
        }
    }
    fn validate(&self, v: &Values) -> Result<()> {
        if v.contains_key("scale") && !(0.01..=100000.).contains(&n(v, "scale")) {
            return Err("Укажите положительный масштаб.".into());
        }
        if v.contains_key("matrix") {
            return formats::edited(self, v).map(|_| ());
        }
        match self.cmd {
            Stamp | NewStamp | Schedule | Table | Collect => formats::validate(self, v),
            Note | Library => notes::validate(self, v),
        }
    }
}
impl Dialog {
    fn finish(&mut self) -> Step {
        let Some(op) = self.op.take() else {
            return Step::Cancel;
        };
        PENDING.lock().unwrap().insert(op.tab, op);
        Step::Dispatch(APPLY.into())
    }
    fn error(&self, msg: String) -> Step {
        let _ = self.sender.request(PluginRequest::PushError(msg));
        Step::NeedPoint
    }
}
impl InteractiveCommand for Dialog {
    fn prompt(&self) -> String {
        let Some(o) = &self.op else {
            return String::new();
        };
        if o.v.is_empty() {
            return o.cmd.item().1.into();
        }
        match o.cmd {
            Collect if o.grid.is_none() && o.pts.is_empty() => {
                "Укажите первый угол окна вокруг исходной таблицы"
            }
            Collect if o.grid.is_none() => "Укажите противоположный угол окна",
            Stamp if o.grid.is_none() => "Укажите точку вставки основной надписи",
            Note => "Укажите верхний левый угол надписи",
            _ => "Укажите верхний левый угол таблицы",
        }
        .into()
    }
    fn modal_dialog(&self) -> Option<Form> {
        (!self.shown.replace(true)).then(|| self.definition.clone())
    }
    fn on_dialog_action(&mut self, e: DialogEvent) -> Reply {
        let Some(o) = &self.op else {
            return Reply::None;
        };
        if e.control_id == "edit_grid" {
            return formats::edit_cells(self.op.as_mut().unwrap(), e.current_values)
                .unwrap_or_else(hint);
        }
        if e.action == "submit" && e.control_id == "accept" {
            return crate::form::validate(e, |v| o.validate(&v));
        }
        match o.cmd {
            Table => formats::report::action(o, e).unwrap_or_else(hint),
            Note | Library => notes::action(o, e),
            _ => Reply::None,
        }
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> Step {
        let DialogResponse::Submitted(v) = r else {
            return Step::Cancel;
        };
        let Some(o) = self.op.as_mut() else {
            return Step::Cancel;
        };
        if let Err(e) = o.validate(&v) {
            self.error(e);
            return Step::Cancel;
        }
        if v.contains_key("matrix") {
            match formats::edited(o, &v) {
                Ok(grid) => {
                    o.grid = Some(grid);
                    return Step::NeedPoint;
                }
                Err(msg) => {
                    self.error(msg);
                    return Step::Cancel;
                }
            }
        }
        o.v = v;
        match o.cmd {
            Library => return self.finish(),
            Stamp | NewStamp | Table | Collect | Schedule => match formats::prepare(o) {
                Ok(_) => (),
                Err(msg) => {
                    self.error(msg);
                    return Step::Cancel;
                }
            },
            _ => (),
        }
        Step::NeedPoint
    }
    fn on_point(&mut self, p: [f64; 3]) -> Step {
        if !p.iter().all(|n| n.abs() < 1e12) {
            return Step::NeedPoint;
        }
        let Some(o) = self.op.as_mut() else {
            return Step::Cancel;
        };
        let q = P(p[0], p[1]);
        if o.pts.is_empty() {
            o.z = p[2]
        }
        if o.cmd == Collect && o.grid.is_none() {
            if o.pts.is_empty() {
                o.pts.push(q);
                return Step::NeedPoint;
            }
            match formats::window(o, q) {
                Ok(_) => return Step::NeedPoint,
                Err(msg) => return self.error(msg),
            }
        }
        o.pts.push(q);
        self.finish()
    }
    fn on_undo_step(&mut self) -> Option<Step> {
        let o = self.op.as_mut()?;
        o.pts.pop()?;
        Some(Step::NeedPoint)
    }
    fn on_cursor_move(&mut self, p: [f64; 3]) -> Vec<PreviewWire> {
        let Some(o) = self.op.as_ref() else {
            return vec![];
        };
        let q = P(p[0], p[1]);
        formats::preview(o, q, p[2])
    }
}
