use super::*;
use crate::home::Home;
use crate::settings::Settings;
use crate::start::{self, Section, Start};
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use klad_brush::BrushSet;
use klad_core::bundle::{Blank, Bundle};
use klad_core::history::Stack;
use klad_core::ops::parse_lines;
use klad_trial::State;
use std::path::PathBuf;

mod sharing;

const STROKE: &str = r#"{"op":"stroke","layer":"l1","path":"M10 10 L90 60"}"#;

struct Stage {
    dir: PathBuf,
    now: Arc<Mutex<String>>,
    reports: bool,
}

impl Stage {
    fn new(name: &str) -> Self {
        Self::with(name, false)
    }

    fn reporting(name: &str) -> Self {
        Self::with(name, true)
    }

    fn with(name: &str, reports: bool) -> Self {
        let dir = std::env::temp_dir().join(format!("klad-trial-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let stage = Self {
            dir: std::fs::canonicalize(&dir).unwrap(),
            now: Arc::new(Mutex::new("2027-01-04T10:00".to_string())),
            reports,
        };
        stage.start_klad();
        stage
    }

    fn trial(&self) -> Trial {
        let now = self.now.clone();
        let clock = Arc::new(move || format!("{}[Europe/Brussels]", now.lock().unwrap()).parse().unwrap());
        Trial::new(Some(self.dir.join("config")), clock).reporting(self.reports)
    }

    fn start_klad(&self) {
        play(Some(Gate::of(Arc::new(self.trial()))));
    }

    fn queued(&self) -> Vec<String> {
        let waiting = self.trial().queue().unwrap().waiting();
        waiting.into_iter().map(|e| e.name).collect()
    }

    fn at(&self, now: &str) {
        *self.now.lock().unwrap() = now.to_string();
        self.start_klad();
    }

    fn state(&self) -> State {
        std::fs::read(self.dir.join("config/trial.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn use_up(&self) {
        ["2027-01-04T10:00", "2027-01-05T10:00", "2027-01-06T10:00"]
            .iter()
            .for_each(|t| {
                self.at(t);
                begin(None).unwrap().landed();
            });
        self.at("2027-01-09T10:00");
    }

    fn drawing(&self, name: &str) -> PathBuf {
        let path = self.dir.join(name);
        let blank = Blank {
            width: 320,
            height: 200,
            ..Blank::default()
        };
        let mut made = Bundle::blank(&path, &blank, "cli").unwrap();
        made.apply(&parse_lines(STROKE).unwrap()).unwrap();
        path
    }

    fn home(&self, path: Option<&Path>) -> Harness<'static, Home> {
        self.open(path, true)
    }

    fn open(&self, path: Option<&Path>, welcomed: bool) -> Harness<'static, Home> {
        let settings = Settings {
            drawings: Some(self.dir.display().to_string()),
            welcomed,
            ..Settings::default()
        };
        let mut home = Home::with(settings, None, None);
        home.begin(&egui::Context::default(), path);
        let mut h = Harness::builder()
            .with_size(vec2(1280.0, 860.0))
            .build_ui_state(|ui, home: &mut Home| home.frame(ui), home);
        h.run_steps(4);
        h
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        play(None);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn doc(path: &Path) -> Vec<u8> {
    std::fs::read(path.join("doc.json")).unwrap()
}

#[test]
fn the_start_window_and_about_say_which_day_it_is() {
    let stage = Stage::new("day");
    let path = stage.drawing("a.klad");
    let h = stage.home(None);
    assert!(h.query_by_label("Trial: day 1 of 3").is_some());
    assert!(h.query_by_label("Get klad").is_some());
    assert!(h.query_by_label("Trial ended").is_none());
    begin(None).unwrap().landed();
    stage.at("2027-01-08T10:00");
    let mut h = stage.home(Some(&path));
    h.state_mut()
        .editor
        .as_mut()
        .unwrap()
        .run_later(crate::commands::Cmd::About);
    h.run_steps(4);
    assert!(h.query_by_label("Trial: day 2 of 3").is_some());
}

#[test]
fn the_full_klad_says_nothing_about_a_trial() {
    let stage = Stage::new("full");
    stage.use_up();
    play(None);
    let path = stage.drawing("a.klad");
    let h = stage.home(None);
    assert!(h.query_by_label_contains("Trial").is_none() && h.query_by_label("Get klad").is_none());
    assert!(!crate::commands::offered(crate::commands::Cmd::GetKlad, true));
    let mut h = stage.home(Some(&path));
    let scene = &mut h.state_mut().editor.as_mut().unwrap().scene;
    scene
        .apply_with(&parse_lines(STROKE).unwrap(), &BrushSet::presets())
        .unwrap();
}

#[test]
fn the_editor_counts_its_own_edits_and_looking_counts_none() {
    let stage = Stage::new("edits");
    let path = stage.drawing("a.klad");
    let mut h = stage.home(Some(&path));
    h.run_steps(4);
    assert!(stage.state().days.is_empty(), "opening a drawing is free");
    let brushes = BrushSet::presets();
    let scene = &mut h.state_mut().editor.as_mut().unwrap().scene;
    scene.apply_with(&parse_lines(STROKE).unwrap(), &brushes).unwrap();
    assert_eq!(stage.state().days.len(), 1);
    stage.at("2027-01-05T10:00");
    let scene = &mut h.state_mut().editor.as_mut().unwrap().scene;
    assert!(scene.step(Stack::Undo, &brushes).unwrap().is_some());
    assert_eq!(stage.state().days.len(), 2, "undo is a change");
}

#[test]
fn after_the_end_the_window_opens_and_the_drawing_stays_as_it_is() {
    let stage = Stage::new("ended");
    let path = stage.drawing("a.klad");
    stage.use_up();
    let before = doc(&path);
    let mut h = stage.home(Some(&path));
    assert!(h.query_by_label(ENDED).is_some(), "the window is there when klad opens");
    assert!(h.query_by_label("Get klad").is_some());
    h.get_by_label("Keep viewing").click();
    h.run_steps(3);
    assert!(h.query_by_label(ENDED).is_none());
    assert!(h.state().editor.is_some(), "the drawing is open to look at");
    let brushes = BrushSet::presets();
    let scene = &mut h.state_mut().editor.as_mut().unwrap().scene;
    [
        scene.apply_with(&parse_lines(STROKE).unwrap(), &brushes).map(drop),
        scene.step(Stack::Undo, &brushes).map(drop),
        scene.save_active("stroke").map(drop),
    ]
    .into_iter()
    .for_each(|tried| assert!(tried.unwrap_err().downcast_ref::<Ended>().is_some()));
    h.run_steps(3);
    assert!(
        h.query_by_label(ENDED).is_some(),
        "trying to change the drawing brings the window back"
    );
    assert_eq!(doc(&path), before);
}

#[test]
fn a_brush_press_after_the_end_brings_the_window_and_paints_nothing() {
    let stage = Stage::new("press");
    let path = stage.drawing("a.klad");
    stage.use_up();
    let mut h = stage.home(Some(&path));
    h.get_by_label("Keep viewing").click();
    h.run_steps(3);
    let editor = h.state_mut().editor.as_mut().unwrap();
    editor.run_later(crate::commands::Cmd::Brush);
    let at = editor.middle_of_the_canvas();
    h.run_steps(3);
    let before = doc(&path);
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    h.hover_at(at + vec2(40.0, 0.0));
    h.run_steps(1);
    h.drop_at(at + vec2(40.0, 0.0));
    h.run_steps(3);
    assert!(h.query_by_label(ENDED).is_some());
    assert_eq!(doc(&path), before);
    assert!(
        h.query_by_label_contains("not an error to fix").is_none(),
        "the words for an agent stay out of the editor"
    );
}

#[test]
fn no_new_drawing_after_the_end_and_copies_still_work() {
    let stage = Stage::new("create");
    let path = stage.drawing("a.klad");
    stage.use_up();
    let mut h = stage.home(None);
    h.get_by_label("Keep viewing").click();
    h.run_steps(3);
    h.get_by_label("Create").click();
    h.run_steps(3);
    assert!(h.query_by_label(ENDED).is_some());
    assert!(h.state().start.as_ref().unwrap().error.is_none());
    assert!(h.state().editor.is_none());
    let mut settings = Settings {
        drawings: Some(stage.dir.display().to_string()),
        ..Settings::default()
    };
    let start = Start::new(&settings, Section::New);
    assert!(start.create(&mut settings).is_err() && !start.target().exists());
    assert!(start::first_steps(&settings).is_err());
    assert!(klad_core::drawings::copy(&path, &klad_core::drawings::copy_name(&path)).is_ok());
}

#[test]
fn the_first_steps_drawing_uses_no_day() {
    let stage = Stage::new("first-steps");
    let settings = Settings {
        drawings: Some(stage.dir.display().to_string()),
        ..Settings::default()
    };
    let path = start::first_steps(&settings).unwrap();
    let mut h = stage.home(Some(&path));
    let brushes = BrushSet::presets();
    [
        "2027-01-04T10:00",
        "2027-01-05T10:00",
        "2027-01-06T10:00",
        "2027-01-07T10:00",
    ]
    .iter()
    .for_each(|t| {
        stage.at(t);
        let scene = &mut h.state_mut().editor.as_mut().unwrap().scene;
        scene.apply_with(&parse_lines(STROKE).unwrap(), &brushes).unwrap();
    });
    assert!(stage.state().days.is_empty());
}

#[test]
fn get_klad_opens_the_pricing_page_with_the_days_used() {
    let stage = Stage::new("page");
    assert_eq!(page(), "https://klad.studio/pricing?from=trial&day=0");
    stage.use_up();
    assert_eq!(page(), "https://klad.studio/pricing?from=trial&day=3");
    assert!(crate::commands::offered(crate::commands::Cmd::GetKlad, false));
    assert!(crate::updates::downloads().is_none());
}

#[test]
#[ignore = "writes the start window during the trial and the window at its end to scratch/ui/trial"]
fn trial_pictures() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/ui/trial");
    std::fs::create_dir_all(&out).unwrap();
    let stage = Stage::new("pictures");
    let path = stage.drawing("a.klad");
    begin(None).unwrap().landed();
    stage.at("2027-01-08T10:00");
    let shot = |drawing: Option<&Path>, name: &str| {
        let mut home = Home::with(
            Settings {
                drawings: Some(stage.dir.display().to_string()),
                welcomed: true,
                ..Settings::default()
            },
            None,
            None,
        );
        home.begin(&egui::Context::default(), drawing);
        let mut h = Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .wgpu()
            .build_ui_state(|ui, home: &mut Home| home.frame(ui), home);
        h.run_steps(8);
        h.render().unwrap().save(out.join(name)).unwrap();
    };
    shot(None, "1-start-during.png");
    stage.use_up();
    shot(Some(&path), "2-ended-over-the-editor.png");
    shot(None, "3-ended-over-the-start.png");
    let asking = Stage::reporting("pictures-asking");
    let ask = |welcomed: bool, width: f32, name: &str, steps: usize| {
        let settings = Settings {
            drawings: Some(asking.dir.display().to_string()),
            welcomed,
            ..Settings::default()
        };
        let mut home = Home::with(settings, None, None);
        home.begin(&egui::Context::default(), None);
        let mut h = Harness::builder()
            .with_size(vec2(width, 780.0))
            .with_pixels_per_point(2.0)
            .with_step_dt(1.0 / 30.0)
            .wgpu()
            .build_ui_state(|ui, home: &mut Home| home.frame(ui), home);
        h.run_steps(steps);
        h.render().unwrap().save(out.join(name)).unwrap();
    };
    ask(false, 1200.0, "4-onboarding.png", 110);
    ask(true, 1200.0, "5-start-asking.png", 8);
    ask(true, 700.0, "5-start-asking-narrow.png", 8);
    choose(false);
    asking.use_up();
    ask(true, 1200.0, "6-ended-with-the-question.png", 8);
    asking.start_klad();
    let mut h = asking.home(Some(&path));
    let editor = h.state_mut().editor.as_mut().unwrap();
    editor.run_later(crate::commands::Cmd::Settings);
    h.run_steps(4);
    h.get_by_label_contains("Updates").click();
    h.run_steps(8);
    h.render().unwrap().save(out.join("7-settings.png")).unwrap();
}
