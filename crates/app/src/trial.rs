use crate::theme::{self, Hint};
use crate::widgets::{card_frame, ghost_button, primary_button, secondary_button};
use egui::RichText;
use klad_trial::{Edit, Ended, Status, Trial};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_secs(1);
const WINDOW: f32 = 460.0;
const ENDED: &str = "Your free trial has ended. Everything you made is still yours: you can open, view and export it at any time. To keep drawing, get klad.";

#[derive(Clone)]
pub struct Gate {
    trial: Arc<Trial>,
    refused: Arc<AtomicBool>,
    status: Arc<Mutex<Option<(Instant, Status)>>>,
}

impl Gate {
    pub fn of(trial: Arc<Trial>) -> Self {
        Self {
            trial,
            refused: Arc::default(),
            status: Arc::default(),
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

pub struct Pass(Option<(Gate, Edit)>);

pub fn begin(drawing: Option<&Path>) -> Result<Pass, Ended> {
    let Some(gate) = here() else {
        return Ok(Pass(None));
    };
    match gate.trial.begin(drawing) {
        Ok(edit) => Ok(Pass(Some((gate, edit)))),
        Err(ended) => {
            gate.refused.store(true, Ordering::Relaxed);
            Err(ended)
        }
    }
}

impl Pass {
    pub fn landed(self) {
        if let Some((gate, edit)) = self.0 {
            gate.trial.finish(&edit);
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

pub fn page() -> String {
    klad_trial::page(status().map_or(0, |s| s.used))
}

fn get_klad(ui: &mut egui::Ui, made: egui::Button<'_>) {
    if ui
        .add(made)
        .hint("the page on klad.studio where you buy klad, in your browser")
        .clicked()
    {
        ui.ctx().open_url(egui::OpenUrl::new_tab(page()));
    }
}

pub fn parts(ui: &mut egui::Ui) {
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
            get_klad(ui, secondary_button("Get klad"));
            words(ui);
        }
        false => {
            words(ui);
            get_klad(ui, secondary_button("Get klad"));
        }
    }
}

pub fn line(ui: &mut egui::Ui) {
    if on() {
        ui.horizontal(parts);
    }
}

pub fn line_at_the_right(ui: &mut egui::Ui) {
    if on() {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), parts);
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
                get_klad(ui, primary_button("Get klad"));
                if ui
                    .add(ghost_button("Keep viewing"))
                    .hint("close this and look around; every drawing still opens and exports (Esc)")
                    .clicked()
                {
                    keep = false;
                }
            });
        });
    keep && !modal.should_close()
}

#[cfg(test)]
mod tests;
