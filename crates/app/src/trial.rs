use crate::theme::{self, Hint};
use crate::widgets::{card_frame, consent_box, ghost_button, primary_button, privacy_note, secondary_button};
use egui::{Align, Layout, RichText, UiBuilder, vec2};
use klad_trial::{By, Edit, Ended, Moment, Place, Reason, Status, Trial};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_secs(1);
const WINDOW: f32 = 460.0;
const STRIP: f32 = 68.0;
const STRIP_NARROW: f32 = 84.0;
const ANSWER: f32 = 96.0;
pub const SHARE: &str = "Share anonymous trial usage";
const SHARE_ASKED: &str = "Share anonymous trial usage?";
const SUCH_AS: &str = "Such as \u{201C}came back on day 2\u{201D}. Never your drawings, files or prompts.";
const SENT: &str = "days used, whether your agent or you drew, and whether you exported, with klad's version and your system; no ID that follows you";
const LATER: &str = "Settings > Updates changes this at any time";
const WHY: &str = "What stopped you from buying klad?";
const SENDS: &str = "Optional. A click sends your answer with klad's version and your system, and nothing about who you are. It is sent even if you share nothing else.";
const ENDED: &str = "Your free trial has ended. Everything you made is still yours: you can open, view and export it at any time. To keep drawing, get klad.";

#[derive(Clone)]
pub struct Gate {
    trial: Arc<Trial>,
    refused: Arc<AtomicBool>,
    status: Arc<Mutex<Option<(Instant, Status)>>>,
    shares: Arc<Mutex<Option<Option<bool>>>>,
    answered: Arc<Mutex<Option<bool>>>,
    comparing: Arc<AtomicBool>,
}

impl Gate {
    pub fn of(trial: Arc<Trial>) -> Self {
        Self {
            trial,
            refused: Arc::default(),
            status: Arc::default(),
            shares: Arc::default(),
            answered: Arc::default(),
            comparing: Arc::default(),
        }
    }

    fn status(&self) -> Status {
        let mut kept = crate::stats::lock(&self.status);
        match *kept {
            Some((at, status)) if at.elapsed() < FRESH => status,
            _ => {
                let status = self.trial.status();
                *kept = Some((Instant::now(), status));
                status
            }
        }
    }

    fn shares(&self) -> Option<bool> {
        *crate::stats::lock(&self.shares).get_or_insert_with(|| self.trial.shares())
    }

    fn answered(&self) -> bool {
        *crate::stats::lock(&self.answered).get_or_insert_with(|| self.trial.reason_given())
    }

    fn record(&self, moment: Moment) {
        self.trial.record(moment);
        crate::telemetry::wake();
    }

    fn compare(&self, drawing: PathBuf) {
        if !self.trial.asks() || self.trial.settled() || self.comparing.swap(true, Ordering::Relaxed) {
            return;
        }
        let gate = self.clone();
        crate::background().spawn(move || {
            if gate.trial.wants_agent_work() && klad_core::history::reworked(&drawing, "editor", "cli").unwrap_or(false)
            {
                gate.record(Moment::PersonChangedAgentWork);
            }
            gate.comparing.store(false, Ordering::Relaxed);
        });
    }
}

#[cfg(test)]
thread_local! {
    static PLAYED: std::cell::RefCell<Option<Gate>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub fn play(gate: Option<Gate>) {
    PLAYED.with(|p| *p.borrow_mut() = gate);
}

fn here() -> Option<Gate> {
    #[cfg(test)]
    if let Some(gate) = PLAYED.with(|p| p.borrow().clone()) {
        return Some(gate);
    }
    static HERE: OnceLock<Option<Gate>> = OnceLock::new();
    HERE.get_or_init(|| Trial::here().map(Gate::of)).clone()
}

pub fn on() -> bool {
    here().is_some()
}

pub fn status() -> Option<Status> {
    here().map(|g| g.status())
}

pub fn ended() -> bool {
    here().is_some_and(|g| g.trial.ended())
}

pub struct Pass(Option<(Gate, Edit, Option<PathBuf>)>);

pub fn begin(drawing: Option<&Path>) -> Result<Pass, Ended> {
    let Some(gate) = here() else {
        return Ok(Pass(None));
    };
    match gate.trial.begin(drawing) {
        Ok(edit) => Ok(Pass(Some((gate, edit, drawing.map(Path::to_path_buf))))),
        Err(ended) => {
            gate.refused.store(true, Ordering::Relaxed);
            Err(ended)
        }
    }
}

impl Pass {
    pub fn landed(self) {
        if let Some((gate, edit, drawing)) = self.0 {
            gate.trial.finish(&edit, By::Person);
            if let Some(drawing) = drawing {
                gate.compare(drawing);
            }
        }
    }
}

pub fn practise(drawing: &Path) {
    if let Some(gate) = here() {
        gate.trial.practise(drawing);
    }
}

pub fn refuse() {
    if let Some(gate) = here() {
        gate.refused.store(true, Ordering::Relaxed);
    }
}

pub fn take_refused() -> bool {
    here().is_some_and(|g| g.refused.swap(false, Ordering::Relaxed))
}

pub fn told_by(text: &str) -> bool {
    text.contains(&Ended.to_string())
}

pub fn asks() -> bool {
    here().is_some_and(|g| g.trial.asks())
}

pub fn unasked() -> bool {
    here().is_some_and(|g| g.trial.asks() && g.shares().is_none())
}

pub fn shares() -> Option<bool> {
    here()?.shares()
}

pub fn choose(share: bool) -> bool {
    let Some(gate) = here() else {
        return true;
    };
    let kept = gate.trial.choose(share);
    *crate::stats::lock(&gate.shares) = Some(gate.trial.shares());
    crate::telemetry::wake();
    kept
}

pub fn skipped() {
    if unasked() {
        choose(false);
    }
}

pub fn ticked() -> bool {
    shares().unwrap_or_else(crate::region::ticked_here)
}

pub fn page() -> String {
    klad_trial::page(status().map_or(0, |s| s.used))
}

pub fn buying(place: Place) -> String {
    if let Some(gate) = here() {
        gate.record(Moment::BuyClicked(place));
    }
    page()
}

pub fn share_box(ui: &mut egui::Ui, on: &mut bool) -> bool {
    consent_box(ui, on, SHARE, SUCH_AS, Some(SENT))
}

pub fn ask(ui: &mut egui::Ui, wide: f32) {
    if !asks() {
        return;
    }
    let asking = unasked();
    let tall = match ui.available_width() < wide {
        true => STRIP_NARROW,
        false => STRIP,
    };
    let answer = egui::Panel::bottom("trial sharing")
        .resizable(false)
        .exact_size(tall)
        .frame(egui::Frame::new().fill(theme::PANEL))
        .show_collapsible(ui, &mut asking.clone(), |ui| strip(ui, wide))
        .and_then(|shown| shown.inner);
    if let Some(share) = answer.filter(|_| asking) {
        choose(share);
    }
}

fn strip(ui: &mut egui::Ui, wide: f32) -> Option<bool> {
    let all = ui.max_rect();
    let margin = ((all.width() - wide) / 2.0).max(theme::space::LG);
    let row = all.shrink2(vec2(margin, theme::space::LG));
    let (mut words, answers) = row.split_left_right_at_x(row.right() - 2.0 * ANSWER - theme::space::SM);
    words.max.x -= theme::space::LG;
    ui.scope_builder(
        UiBuilder::new().max_rect(words).layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.label(RichText::new(SHARE_ASKED).font(theme::semibold(theme::BODY)));
            privacy_note(ui, SUCH_AS).hint(SENT);
        },
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(answers)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            [("Don't share", false), ("Share", true)]
                .into_iter()
                .filter(|(words, _)| {
                    ui.add(secondary_button(*words).min_size(vec2(ANSWER, theme::CONTROL)))
                        .hint(LATER)
                        .clicked()
                })
                .map(|(_, share)| share)
                .last()
        },
    )
    .inner
}

fn get_klad(ui: &mut egui::Ui, made: egui::Button<'_>, place: Place) {
    if ui
        .add(made)
        .hint("the page on klad.studio where you buy klad, in your browser")
        .clicked()
    {
        ui.ctx().open_url(egui::OpenUrl::new_tab(buying(place)));
    }
}

fn why(ui: &mut egui::Ui) {
    let Some(gate) = here().filter(|g| g.trial.asks()) else {
        return;
    };
    ui.add_space(theme::space::LG);
    ui.separator();
    ui.add_space(theme::space::SM);
    if gate.answered() {
        ui.label(RichText::new("Thank you, that helps.").color(theme::WEAK));
        return;
    }
    ui.label(RichText::new(WHY).strong());
    ui.label(RichText::new(SENDS).color(theme::WEAK));
    ui.add_space(theme::space::SM);
    let clicked = Reason::ALL
        .into_iter()
        .filter(|reason| {
            ui.add(secondary_button(reason.words()).min_size(vec2(WINDOW, 0.0)))
                .clicked()
        })
        .last();
    if let Some(reason) = clicked {
        gate.record(Moment::ReasonGiven(reason));
        *crate::stats::lock(&gate.answered) = Some(true);
    }
}

fn parts_at(ui: &mut egui::Ui, place: Place) {
    let Some(status) = status() else {
        return;
    };
    let words = |ui: &mut egui::Ui| {
        ui.label(RichText::new(status.words()).color(theme::WEAK)).hint(
            "a day counts only when something is drawn or changed on it; looking and exporting are free, and stay free",
        );
    };
    match ui.layout().prefer_right_to_left() {
        true => {
            get_klad(ui, secondary_button("Get klad"), place);
            words(ui);
        }
        false => {
            words(ui);
            get_klad(ui, secondary_button("Get klad"), place);
        }
    }
}

pub fn parts(ui: &mut egui::Ui) {
    parts_at(ui, Place::Start);
}

pub fn line(ui: &mut egui::Ui) {
    if on() {
        ui.horizontal(|ui| parts_at(ui, Place::Help));
    }
}

pub fn line_at_the_right(ui: &mut egui::Ui) {
    if on() {
        ui.with_layout(Layout::right_to_left(Align::Center), parts);
    }
}

pub fn window(ctx: &egui::Context) -> bool {
    let mut keep = true;
    let modal = egui::Modal::new(egui::Id::unique("trial ended"))
        .frame(card_frame().inner_margin(theme::space::XL))
        .show(ctx, |ui| {
            ui.set_width(WINDOW);
            ui.heading("Trial ended");
            ui.add_space(theme::space::SM);
            ui.label(ENDED);
            ui.add_space(theme::space::LG);
            ui.horizontal(|ui| {
                get_klad(ui, primary_button("Get klad"), Place::Ended);
                if ui
                    .add(ghost_button("Keep viewing"))
                    .hint("close this and look around; every drawing still opens and exports (Esc)")
                    .clicked()
                {
                    keep = false;
                }
            });
            why(ui);
        });
    keep && !modal.should_close()
}

#[cfg(test)]
mod tests;
