//! Интерактивные команды Open SPDS. При отмене геометрия чертежа не меняется.
mod alignment;
pub(crate) mod axes;
pub(crate) mod drawing;
pub(crate) mod metrics;
mod options;
mod pick;

use crate::ribbon::Kind::{self, *};
use drawing::*;
use ocs_plugin_api::{
    dialog::{DialogDef, DialogResponse, DialogValue as V},
    host::{
        document::acadrust::{entities::Entity, types::Vector3},
        CommandStep, EntityType as E, Handle, HostApi, InteractiveCommand, PluginRequestSender,
        PreviewWire,
    },
    ipc::protocol::PluginRequest,
};
use options::Opt;
use std::{
    cell::Cell,
    collections::HashMap,
    f64::consts::{PI, TAU},
    sync::Mutex,
};
type Result<T> = std::result::Result<T, &'static str>;
const EPS: f64 = 1e-8;

enum Job {
    Place(Drawing),
    Edit(Vec<Handle>),
}
static PENDING: Mutex<Option<(u64, Kind, Job)>> = Mutex::new(None);

pub fn apply(host: &mut dyn HostApi) {
    let job = PENDING.lock().unwrap().take();
    let Some((_, k, job)) = job.filter(|j| j.0 == host.tab_id()) else {
        return;
    };
    match job {
        Job::Edit(ids) => {
            if let Err(msg) = pick::align(host, k, &ids) {
                host.push_error(&msg)
            }
        }
        Job::Place(d) => {
            let doc = host.document();
            let dash = (doc.line_types.get("DASHDOT").is_some()
                || crate::extra::style::axis_line(doc).is_some())
            .then(|| 1. / doc.header.linetype_scale.max(EPS));
            let (id, title, _) = k.item();
            crate::level::place_block(host, id, title, |name| d.block(name, dash));
        }
    }
}

struct Draw {
    tab: u64,
    k: Kind,
    scale: f64,
    shown: Cell<bool>,
    o: Opt,
    points: Vec<P>,
    z: f64,
    sender: Box<dyn PluginRequestSender>,
}
pub fn start(host: &mut dyn HostApi, k: Kind) {
    let Some(sender) = host.plugin_request_sender() else {
        host.push_error("Нет канала связи с редактором.");
        return;
    };
    if matches!(k, Align | Recalc) {
        return alignment::start(host, k, sender);
    }
    let scale = crate::extra::style::scale(host, k.item().0);
    host.start_interactive(Box::new(Draw {
        tab: host.tab_id(),
        k,
        scale,
        shown: Cell::new(false),
        o: Opt::default(),
        points: vec![],
        z: 0.,
        sender,
    }));
}
impl Draw {
    fn error(&self, msg: &str) {
        let _ = self.sender.request(PluginRequest::PushError(msg.into()));
    }
    fn finish(&self, job: Job) -> CommandStep {
        *PENDING.lock().unwrap() = Some((self.tab, self.k, job));
        CommandStep::Dispatch("SPDS_DRAW_APPLY".into())
    }
    fn needed(&self) -> usize {
        if self.k == ArcAxis {
            3
        } else {
            1
        }
    }
    fn build(&self, p: &[P]) -> Result<Drawing> {
        let mut d = Drawing::new(p[0], self.z, self.scale);
        axes::build(&mut d, self.k, &self.o, p)?;
        Ok(d)
    }
}
impl InteractiveCommand for Draw {
    fn prompt(&self) -> String {
        if self.o.0.is_empty() {
            return format!("{} · задайте параметры", self.k.item().1);
        }
        match (self.k, self.points.len()) {
            (Grid, _) => "Укажите пересечение первых осей",
            (ArcAxis, 1) => "Укажите начало дуги",
            (ArcAxis, 2) => "Укажите направление конца дуги",
            _ => "Укажите центр",
        }
        .into()
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.shown.replace(true) {
            return None;
        }
        let mut dialog = DialogDef::new(format!("Open SPDS · {}", self.k.item().1))
            .width(535.)
            .submit_label(if self.k == ArcAxis {
                "Указать точки"
            } else {
                "Указать точку"
            })
            .cancel_label("Отмена");
        for c in options::fields(self.k, self.scale) {
            dialog = dialog.with_control(c)
        }
        let hint = match self.k {
            Grid => "Повторы вводите как 2*6000. Разные шаги разделяйте точкой с запятой.",
            Polar => "Укажите центр массива. Для полного круга задайте 360°.",
            _ => "Укажите центр, начало дуги и направление конца.",
        };
        Some(crate::form::checked(dialog, hint))
    }
    fn on_dialog_action(
        &mut self,
        e: ocs_plugin_api::dialog::DialogEvent,
    ) -> ocs_plugin_api::dialog::DialogActionResponse {
        crate::form::validate(e, |v| Opt(v).check(self.k))
    }
    fn on_dialog_response(&mut self, r: DialogResponse) -> CommandStep {
        let DialogResponse::Submitted(v) = r else {
            return CommandStep::Cancel;
        };
        self.o = Opt(v);
        if let Err(e) = self.o.check(self.k) {
            self.error(e);
            return CommandStep::Cancel;
        }
        self.scale = self.o.n("scale");
        CommandStep::NeedPoint
    }
    fn on_point(&mut self, pt: [f64; 3]) -> CommandStep {
        if !pt.iter().all(|n| n.abs() < 1e12) {
            return CommandStep::NeedPoint;
        }
        let q = P(pt[0], pt[1]);
        if self.points.is_empty() {
            self.z = pt[2];
        }
        if self.points.last().is_some_and(|&a| (q - a).len() < EPS) {
            self.error("Точки совпадают.");
            return CommandStep::NeedPoint;
        }
        let n = self.needed();
        self.points.push(q);
        if self.points.len() < n {
            return CommandStep::NeedPoint;
        }
        match self.build(&self.points) {
            Ok(d) => self.finish(Job::Place(d)),
            Err(e) => {
                self.points.pop();
                self.error(e);
                CommandStep::NeedPoint
            }
        }
    }
    fn on_undo_step(&mut self) -> Option<CommandStep> {
        self.points.pop()?;
        Some(CommandStep::NeedPoint)
    }
    fn on_cursor_move(&mut self, pt: [f64; 3]) -> Vec<PreviewWire> {
        let q = P(pt[0], pt[1]);
        if self.o.0.is_empty() || !pt.iter().all(|n| n.abs() < 1e12) {
            return vec![];
        }
        if self.points.is_empty() {
            self.z = pt[2];
        }
        let mut p = self.points.clone();
        p.push(q);
        if p.len() == self.needed() {
            if let Ok(d) = self.build(&p) {
                return d.preview();
            }
        }
        if p.len() < 2 {
            return vec![];
        }
        vec![PreviewWire::new(
            p.into_iter().map(|a| a.pt(self.z)).collect(),
        )]
    }
}
