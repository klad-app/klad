use super::*;

#[test]
fn onboarding_shares_only_after_get_started() {
    [(true, true), (false, false)].into_iter().for_each(|(ticked, want)| {
        let stage = Stage::reporting(&format!("onboarding-{ticked}"));
        let mut h = stage.open(None, false);
        assert!(h.query_by_label(SHARE).is_some() && h.query_by_label("Privacy policy").is_some());
        h.state_mut().welcome.as_mut().unwrap().share = ticked;
        h.run_steps(60);
        assert_eq!(
            stage.state(),
            State::default(),
            "nothing is kept while the box is only shown"
        );
        assert!(stage.queued().is_empty());
        h.get_by_label("Get started").click();
        h.run_steps(20);
        assert_eq!(stage.state().share, Some(want));
        assert_eq!(stage.queued().len(), usize::from(want));
        assert!(h.query_by_label(SHARE).is_none(), "onboarding goes on either way");
    });
}

#[test]
fn onboarding_that_is_skipped_shares_nothing_and_does_not_ask_again() {
    let stage = Stage::reporting("skipped");
    let mut h = stage.open(None, false);
    h.state_mut().welcome.as_mut().unwrap().share = true;
    h.run_steps(4);
    h.key_press(egui::Key::Escape);
    h.run_steps(8);
    assert!(h.state().welcome.is_none());
    assert_eq!(stage.state().share, Some(false));
    assert!(stage.queued().is_empty() && h.query_by_label(SHARE).is_none());
}

#[test]
fn someone_with_settings_is_asked_once_in_the_start_window() {
    let stage = Stage::reporting("start-ask");
    let mut h = stage.home(None);
    assert!(h.query_by_label(SHARE).is_some());
    begin(None).unwrap().landed();
    assert!(stage.queued().is_empty(), "a tick that nobody saved is no yes");
    if h.state().sharing != Some(true) {
        h.get_by_label(SHARE).click();
        h.run_steps(2);
    }
    h.get_by_label("Save").click();
    h.run_steps(3);
    assert!(h.query_by_label(SHARE).is_none());
    assert_eq!(stage.queued(), ["trial_started"]);
    stage.start_klad();
    let h = stage.home(None);
    assert!(h.query_by_label(SHARE).is_none(), "asked once");
}

#[test]
fn settings_change_the_choice_and_a_no_clears_the_queue() {
    let stage = Stage::reporting("settings");
    let path = stage.drawing("a.klad");
    choose(true);
    begin(None).unwrap().landed();
    assert_eq!(stage.queued().len(), 3);
    let mut h = stage.home(Some(&path));
    let editor = h.state_mut().editor.as_mut().unwrap();
    editor.run_later(crate::commands::Cmd::Settings);
    h.run_steps(4);
    h.get_by_label_contains("Updates").click();
    h.run_steps(4);
    h.get_by_label(SHARE).click();
    h.run_steps(3);
    assert_eq!(stage.state().share, Some(false));
    assert!(stage.queued().is_empty());
}

#[test]
fn a_build_that_cannot_report_asks_nothing() {
    let stage = Stage::new("quiet");
    let h = stage.open(None, false);
    assert!(h.query_by_label(SHARE).is_none() && h.query_by_label("Get started").is_some());
    stage.use_up();
    let h = stage.home(None);
    assert!(h.query_by_label(ENDED).is_some() && h.query_by_label(WHY).is_none());
}

#[test]
fn one_answer_after_the_trial_is_sent_on_its_own() {
    let stage = Stage::reporting("why");
    choose(false);
    stage.use_up();
    let mut h = stage.home(None);
    assert!(h.query_by_label(WHY).is_some() && h.query_by_label(SENDS).is_some());
    assert!(stage.queued().is_empty());
    h.get_by_label("Setting up my agent was too hard").click();
    h.run_steps(3);
    assert_eq!(stage.queued(), ["trial_reason_given"]);
    assert!(h.query_by_label(WHY).is_none() && h.query_by_label("Thank you, that helps.").is_some());
}

#[test]
fn a_click_on_get_klad_is_told_once_for_each_place() {
    let stage = Stage::reporting("buy");
    choose(true);
    let mut h = stage.home(None);
    (0..2).for_each(|_| {
        h.get_by_label("Get klad").click();
        h.run_steps(2);
    });
    buying(Place::Help);
    let clicks = stage.queued().into_iter().filter(|n| n == "trial_buy_clicked").count();
    assert_eq!(clicks, 2);
}

#[test]
fn changing_what_the_agent_drew_is_told_and_drawing_beside_it_is_not() {
    let stage = Stage::reporting("rework");
    choose(true);
    let path = stage.drawing("a.klad");
    let agent = stage.trial();
    agent.finish(&agent.begin(None).unwrap(), By::Agent("codex"));
    let mut h = stage.home(Some(&path));
    let brushes = BrushSet::presets();
    let told = || stage.queued().contains(&"trial_person_changed_agent_work".to_string());
    let mut run = |line: &str| {
        let scene = &mut h.state_mut().editor.as_mut().unwrap().scene;
        scene.apply_with(&parse_lines(line).unwrap(), &brushes).unwrap();
        std::thread::sleep(Duration::from_millis(400));
    };
    run(r#"{"op":"add","layer":{"id":"l70","kind":"paint","name":"mine"}}"#);
    run(r#"{"op":"stroke","layer":"l70","path":"M10 10 L90 60"}"#);
    assert!(!told(), "{:?}", stage.queued());
    run(STROKE);
    assert!(told(), "{:?}", stage.queued());
}
