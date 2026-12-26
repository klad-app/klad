use super::*;
use jiff::ToSpan;

struct Bench {
    dir: PathBuf,
    now: Arc<Mutex<ZonedDateTime>>,
}

fn at(text: &str) -> ZonedDateTime {
    format!("{text}[Europe/Brussels]").parse().unwrap()
}

impl Bench {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("klad-trial-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self {
            dir,
            now: Arc::new(Mutex::new(at("2027-01-04T10:00"))),
        }
    }

    fn set(&self, text: &str) {
        *self.now.lock().unwrap() = at(text);
    }

    fn on(&self, minutes: i64) {
        let mut now = self.now.lock().unwrap();
        *now = &*now + minutes.minutes();
    }

    fn process(&self) -> Trial {
        let now = self.now.clone();
        Trial::new(
            Some(self.dir.join("klad")),
            Arc::new(move || now.lock().unwrap().clone()),
        )
    }

    fn edit(&self, drawing: Option<&Path>) -> bool {
        let trial = self.process();
        trial.begin(drawing).map(|e| trial.finish(&e)).is_ok()
    }

    fn state(&self) -> State {
        serde_json::from_slice(&std::fs::read(self.file()).unwrap()).unwrap()
    }

    fn file(&self) -> PathBuf {
        self.dir.join("klad").join(FILE)
    }

    fn use_up(&self) {
        ["2027-01-04T10:00", "2027-01-05T10:00", "2027-01-06T10:00"]
            .iter()
            .for_each(|t| {
                self.set(t);
                assert!(self.edit(None));
            });
        self.set("2027-01-07T10:00");
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn hundreds_of_separate_commands_on_the_last_day_are_never_refused() {
    let bench = Bench::new("hundreds");
    ["2027-01-04T10:00", "2027-01-05T10:00", "2027-01-06T15:00"]
        .iter()
        .for_each(|t| {
            bench.set(t);
            assert!(bench.edit(None));
        });
    (0..400).for_each(|k| {
        bench.on(if k % 40 == 0 { 110 } else { 1 });
        assert!(bench.edit(None), "edit {k}");
    });
    assert_eq!(bench.state().days.len(), 3);
    assert!(!bench.process().status().ended);
    bench.on(121);
    assert!(!bench.edit(None));
    assert!(bench.process().status().ended);
    assert!(bench.process().ended());
}

#[test]
fn a_refused_edit_changes_nothing_in_the_state() {
    let bench = Bench::new("refused");
    bench.use_up();
    let before = std::fs::read(bench.file()).unwrap();
    assert!(!bench.edit(None));
    assert_eq!(std::fs::read(bench.file()).unwrap(), before);
    assert_eq!(
        bench.process().status(),
        Status {
            day: 3,
            used: 3,
            ended: true
        }
    );
}

#[test]
fn a_command_that_fails_counts_no_day() {
    let bench = Bench::new("fails");
    assert!(bench.process().begin(None).is_ok());
    assert!(!bench.file().exists());
    assert_eq!(bench.process().status().day, 1);
    assert_eq!(bench.process().status().used, 0);
}

#[test]
fn the_practice_drawing_counts_no_day_and_is_read_only_after_the_end() {
    let bench = Bench::new("practice");
    let drawing = bench.dir.join("first steps.klad");
    let other = bench.dir.join("mine.klad");
    [&drawing, &other]
        .iter()
        .for_each(|d| std::fs::create_dir_all(d).unwrap());
    bench.process().practise(&drawing);
    bench.process().practise(&drawing);
    assert_eq!(bench.state().practice.len(), 1);
    [
        "2027-01-04T10:00",
        "2027-01-05T10:00",
        "2027-01-09T10:00",
        "2027-01-11T10:00",
    ]
    .iter()
    .for_each(|t| {
        bench.set(t);
        assert!(bench.edit(Some(&drawing)));
    });
    assert_eq!(bench.state().days.len(), 0);
    assert_eq!(bench.state().last_edit, None);
    assert!(bench.edit(Some(&other)));
    assert_eq!(bench.state().days.len(), 1);
    ["2027-01-12T10:00", "2027-01-13T10:00"].iter().for_each(|t| {
        bench.set(t);
        assert!(bench.edit(Some(&other)));
    });
    bench.set("2027-01-14T10:00");
    assert!(!bench.edit(Some(&other)));
    assert!(!bench.edit(Some(&drawing)));
}

#[test]
fn processes_that_edit_at_once_count_one_day() {
    let bench = Bench::new("at-once");
    let start = std::sync::Barrier::new(12);
    std::thread::scope(|scope| {
        (0..12).for_each(|_| {
            scope.spawn(|| {
                start.wait();
                assert!(bench.edit(None));
            });
        });
    });
    assert_eq!(bench.state().days.len(), 1);
    bench.set("2027-01-05T10:00");
    std::thread::scope(|scope| {
        (0..12).for_each(|_| {
            scope.spawn(|| {
                start.wait();
                assert!(bench.edit(None));
            });
        });
    });
    assert_eq!(bench.state().days.len(), 2);
    let left: Vec<_> = std::fs::read_dir(bench.dir.join("klad"))
        .unwrap()
        .filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().to_string()))
        .filter(|n| n.contains("tmp-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_state_that_cannot_be_read_or_written_allows_the_edit() {
    let bench = Bench::new("broken");
    assert!(bench.edit(None), "missing");
    bench.use_up();
    let whole = std::fs::read(bench.file()).unwrap();
    std::fs::write(bench.file(), b"{\"days\": [\"20").unwrap();
    assert!(bench.edit(None), "damaged");
    assert_eq!(bench.state().days.len(), 1, "a damaged file starts again");

    std::fs::write(bench.file(), &whole).unwrap();
    assert!(!bench.edit(None));
    let mut lock = std::fs::metadata(bench.file()).unwrap().permissions();
    lock.set_readonly(true);
    std::fs::set_permissions(bench.file(), lock).unwrap();
    assert!(bench.process().begin(None).is_ok(), "read-only");
    assert!(!bench.process().ended());

    std::fs::remove_file(bench.file()).unwrap();
    std::fs::create_dir_all(bench.file()).unwrap();
    assert!(bench.edit(None), "a folder where the file belongs");
    assert!(
        Trial::new(None, Arc::new(ZonedDateTime::now)).begin(None).is_ok(),
        "no settings folder"
    );
}

#[test]
fn a_state_that_stays_locked_allows_the_edit() {
    let bench = Bench::new("locked");
    bench.use_up();
    let held = bench.process().lock().unwrap();
    assert!(bench.edit(None));
    drop(held);
    assert!(!bench.edit(None));
}

#[test]
fn an_open_editor_writes_the_state_once_a_minute_and_keeps_its_session() {
    let bench = Bench::new("editor");
    let editor = bench.process();
    let stroke = || editor.finish(&editor.begin(None).unwrap());
    stroke();
    let written = std::fs::read(bench.file()).unwrap();
    std::fs::remove_file(bench.file()).unwrap();
    stroke();
    assert!(!bench.file().exists(), "a stroke in the same minute touches no file");
    std::fs::write(bench.file(), written).unwrap();
    ["2027-01-05T10:00", "2027-01-06T22:00"].iter().for_each(|t| {
        bench.set(t);
        stroke();
    });
    (0..10).for_each(|_| {
        bench.on(100);
        stroke();
        assert_eq!(bench.state().last_edit, Some(seconds(&bench.now.lock().unwrap())));
    });
    assert_eq!(bench.state().days.len(), 3);
    bench.on(180);
    assert!(editor.begin(None).is_err());
}

#[test]
fn a_stroke_that_was_allowed_to_start_may_land() {
    let bench = Bench::new("landing");
    bench.use_up();
    bench.set("2027-01-07T10:00");
    let mut state = bench.state();
    state.last_edit = Some(seconds(&at("2027-01-07T08:01")));
    std::fs::write(bench.file(), serde_json::to_vec(&state).unwrap()).unwrap();
    let editor = bench.process();
    assert!(editor.begin(None).is_ok());
    bench.on(2);
    let landing = editor.begin(None).unwrap();
    editor.finish(&landing);
    assert_eq!(bench.state().days.len(), 3);
    assert!(bench.edit(None));
}

#[test]
fn the_words_say_what_to_do_and_name_no_price() {
    let text = Ended.to_string();
    assert!(text.contains("not an error to fix or retry"));
    assert!(text.ends_with("https://klad.studio/pricing?from=trial"));
    assert_eq!(page(3), "https://klad.studio/pricing?from=trial&day=3");
    assert!(!text.contains('€') && !text.contains('$'));
}

#[test]
fn a_build_without_the_switch_is_the_full_app() {
    assert!(known(None) && known(Some("")) && known(Some("full")) && known(Some("trial")));
    assert!(!known(Some("trail")));
    assert_eq!(BUILT.unwrap_or("full"), "full", "tests run on the full build");
}
