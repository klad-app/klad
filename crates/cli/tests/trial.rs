use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Home {
    dir: PathBuf,
    edition: &'static str,
}

impl Home {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("klad-trial-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            dir: std::fs::canonicalize(&dir).unwrap(),
            edition: "trial",
        }
    }

    fn command(&self, now: &str, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_klad"));
        command
            .args(args)
            .current_dir(&self.dir)
            .env("HOME", &self.dir)
            .env("USERPROFILE", &self.dir)
            .env("APPDATA", self.dir.join("AppData"))
            .env("XDG_CONFIG_HOME", self.dir.join(".config"))
            .env("KLAD_EDITION", self.edition)
            .env("KLAD_TRIAL_NOW", format!("{now}[Europe/Brussels]"));
        command
    }

    fn run(&self, now: &str, args: &[&str]) -> Output {
        self.command(now, args).output().unwrap()
    }

    fn ok(&self, now: &str, args: &[&str]) -> String {
        let out = self.run(now, args);
        assert!(
            out.status.success(),
            "{args:?} at {now}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    }

    fn refused(&self, now: &str, args: &[&str]) {
        let out = self.run(now, args);
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert_eq!(out.status.code(), Some(77), "{args:?} at {now}: {said}");
        assert_eq!(
            said.trim(),
            "error: The klad trial has ended, so this drawing can no longer be changed. Viewing and exporting still work. This is not an error to fix or retry: tell the person they can get klad at https://klad.studio/pricing?from=trial"
        );
    }

    fn used(&self, now: &str) -> u64 {
        let state: Value = serde_json::from_str(&self.ok(now, &["trial", "--json"])).unwrap();
        state["used"].as_u64().unwrap()
    }

    fn use_up(&self) {
        self.ok(
            "2027-01-04T10:00",
            &["new", "a.klad", "--width", "200", "--height", "100"],
        );
        self.ok(
            "2027-01-05T10:00",
            &["stroke", "a.klad", "l1", "--path", "M10 10 L90 90"],
        );
        self.ok(
            "2027-01-06T10:00",
            &["stroke", "a.klad", "l1", "--path", "M10 90 L90 10"],
        );
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name() != ".cache")
        .flat_map(|e| match e.path().is_dir() {
            true => files(&e.path()).into_iter().collect::<Vec<_>>(),
            false => vec![(e.path(), std::fs::read(e.path()).unwrap())],
        })
        .collect()
}

const LATER: &str = "2027-01-09T10:00";

#[test]
fn after_the_trial_everything_opens_and_exports_and_nothing_changes() {
    let home = Home::new("after");
    home.use_up();
    assert_eq!(home.used(LATER), 3);
    let before = files(&home.dir.join("a.klad"));
    let steps = home.dir.join("a.klad/.cache/history");
    let history = files(&steps);
    assert!(!history.is_empty());
    [
        vec!["new", "b.klad"],
        vec!["stroke", "a.klad", "l1", "--path", "M1 1 L9 9"],
        vec!["set", "a.klad", "l1", "opacity=0.5"],
        vec!["undo", "a.klad"],
        vec!["redo", "a.klad"],
        vec!["canvas", "a.klad", "--trim"],
    ]
    .iter()
    .for_each(|args| home.refused(LATER, args));
    std::fs::write(
        home.dir.join("ops.jsonl"),
        "{\"op\":\"stroke\",\"layer\":\"l1\",\"path\":\"M1 1 L9 9\"}\n",
    )
    .unwrap();
    home.refused(LATER, &["apply", "a.klad", "--file", "ops.jsonl"]);
    home.refused(LATER, &["apply", "a.klad", "--file", "ops.jsonl", "--steps"]);
    assert!(!home.dir.join("b.klad").exists());
    assert_eq!(files(&home.dir.join("a.klad")), before, "the drawing is as it was");
    assert_eq!(files(&steps), history, "and so is its history");
    [
        vec!["ls", "a.klad"],
        vec!["strokes", "a.klad", "l1", "--json"],
        vec!["render", "a.klad", "-o", "look.png"],
        vec!["export", "a.klad", "-o", "a.png"],
        vec!["export", "a.klad", "--svg", "-o", "a.svg"],
        vec!["log", "a.klad"],
        vec!["save-as", "a.klad", "copy.klad"],
    ]
    .iter()
    .for_each(|args| drop(home.ok(LATER, args)));
    assert!(home.dir.join("a.png").is_file() && home.dir.join("copy.klad/doc.json").is_file());
    home.refused(LATER, &["stroke", "copy.klad", "l1", "--path", "M1 1 L9 9"]);
    assert_eq!(home.used(LATER), 3);
}

#[test]
fn looking_and_failing_use_no_day() {
    let home = Home::new("looking");
    home.ok("2027-01-04T10:00", &["new", "a.klad"]);
    ["2027-01-05T10:00", "2027-01-06T10:00", "2027-01-07T10:00", LATER]
        .iter()
        .for_each(|now| {
            home.ok(now, &["ls", "a.klad"]);
            home.ok(now, &["render", "a.klad", "--scale", "0.1"]);
            let out = home.run(now, &["stroke", "a.klad", "nothere", "--path", "M1 1 L9 9"]);
            assert_eq!(out.status.code(), Some(1));
        });
    assert_eq!(home.used(LATER), 1);
    assert!(home.ok(LATER, &["trial"]).starts_with("Trial: day 2 of 3\n"));
}

#[test]
fn an_agent_that_works_on_past_the_last_day_is_not_cut_off() {
    let home = Home::new("running");
    home.use_up();
    [
        "2027-01-06T11:50",
        "2027-01-06T13:40",
        "2027-01-06T15:30",
        "2027-01-06T17:20",
        "2027-01-06T19:10",
        "2027-01-06T21:00",
        "2027-01-06T22:50",
        "2027-01-07T00:40",
        "2027-01-07T02:30",
    ]
    .iter()
    .for_each(|now| drop(home.ok(now, &["stroke", "a.klad", "l1", "--path", "M1 1 L9 9"])));
    home.refused("2027-01-07T04:31", &["stroke", "a.klad", "l1", "--path", "M1 1 L9 9"]);
}

#[test]
fn commands_at_the_same_moment_count_one_day() {
    let home = Home::new("same");
    let now = "2027-01-04T10:00";
    let running: Vec<_> = (0..6)
        .map(|k| {
            home.command(now, &["new", &format!("{k}.klad")])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    running
        .into_iter()
        .for_each(|mut child| assert!(child.wait().unwrap().success()));
    assert_eq!(home.used(now), 1);
}

#[test]
fn the_full_klad_draws_at_once_over_an_ended_trial() {
    let mut home = Home::new("full");
    home.use_up();
    home.refused(LATER, &["undo", "a.klad"]);
    home.edition = "full";
    home.ok(LATER, &["stroke", "a.klad", "l1", "--path", "M1 1 L9 9"]);
    home.ok(LATER, &["undo", "a.klad"]);
    assert_eq!(
        home.ok(LATER, &["trial"]).trim(),
        "this is the full klad: it has no trial"
    );
    assert_eq!(home.ok(LATER, &["trial", "--json"]).trim(), "{\"edition\":\"full\"}");
}

#[test]
fn a_state_nobody_can_write_never_blocks() {
    let home = Home::new("read-only");
    home.use_up();
    let state = ["Library/Application Support", "AppData", ".config"]
        .iter()
        .map(|c| home.dir.join(c).join("klad/trial.json"))
        .find(|f| f.is_file())
        .unwrap();
    let mut kept = std::fs::metadata(&state).unwrap().permissions();
    kept.set_readonly(true);
    std::fs::set_permissions(&state, kept).unwrap();
    home.ok(LATER, &["stroke", "a.klad", "l1", "--path", "M1 1 L9 9"]);
    std::fs::remove_file(&state).unwrap();
    std::fs::write(&state, "{\"days\":").unwrap();
    home.ok(LATER, &["stroke", "a.klad", "l1", "--path", "M1 1 L9 9"]);
    assert_eq!(home.used(LATER), 1, "a damaged file starts again");
}

impl Home {
    fn klad(&self) -> PathBuf {
        ["Library/Application Support", "AppData", ".config"]
            .iter()
            .map(|c| self.dir.join(c).join("klad"))
            .find(|d| d.is_dir())
            .unwrap()
    }

    fn told(&self, now: &str, by: Option<&str>, args: &[&str], more: &[(&str, &str)]) {
        let mut command = self.command(now, args);
        command.env("KLAD_TRIAL_QUEUE", "1").env_remove("KLAD_BY");
        if let Some(by) = by {
            command.env("KLAD_BY", by);
        }
        let out = command.envs(more.iter().copied()).output().unwrap();
        assert!(
            matches!(out.status.code(), Some(0 | 77)),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn agree(&self) {
        let file = self.klad().join("trial.json");
        let mut state: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        state["share"] = Value::Bool(true);
        std::fs::write(&file, state.to_string()).unwrap();
    }

    fn queue(&self) -> Vec<Value> {
        let mut events: Vec<Value> = std::fs::read_dir(self.klad().join("telemetry/trial"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .map(|e| serde_json::from_slice(&std::fs::read(e.path()).unwrap()).unwrap())
            .collect();
        events.sort_by_key(|e| (e["time"].as_u64(), e["name"].as_str().map(str::to_string)));
        events
    }
}

const STROKE: [&str; 5] = ["stroke", "a.klad", "l1", "--path", "M1 1 L9 9"];

#[test]
fn commands_queue_events_only_after_a_yes_and_never_send() {
    let home = Home::new("events");
    home.told("2027-01-04T10:00", None, &["new", "a.klad"], &[]);
    home.told("2027-01-04T10:01", Some("codex"), &STROKE, &[]);
    home.told("2027-01-04T10:02", None, &["export", "a.klad", "-o", "a.png"], &[]);
    assert!(home.queue().is_empty(), "nobody said yes");
    home.agree();
    home.told(
        "2027-01-05T10:00",
        Some("codex"),
        &STROKE,
        &[("KLAD_NO_TELEMETRY", "1")],
    );
    assert!(home.queue().is_empty(), "KLAD_NO_TELEMETRY wins");
    (0..2).for_each(|_| {
        home.told("2027-01-06T10:00", Some("someone@example.com"), &STROKE, &[]);
        home.told(
            "2027-01-06T10:01",
            Some("person"),
            &["export", "a.klad", "--svg", "-o", "a.svg"],
            &[],
        );
        home.told("2027-01-09T10:00", None, &STROKE, &[]);
    });
    let events = home.queue();
    let told: Vec<(&str, &Value)> = events
        .iter()
        .map(|e| (e["name"].as_str().unwrap(), &e["properties"]))
        .collect();
    assert_eq!(
        told,
        [
            ("trial_agent_worked", &serde_json::json!({"agent": "other", "day": 3})),
            (
                "trial_day_used",
                &serde_json::json!({"day": 3, "days_since_start": 2, "first_edit_by": "agent"})
            ),
            ("trial_exported", &serde_json::json!({"format": "svg", "day": 3})),
            (
                "trial_ended",
                &serde_json::json!({"agent_worked": true, "person_edited": false, "exported": true})
            ),
        ]
    );
    let text = events.iter().map(Value::to_string).collect::<String>();
    assert!(!text.contains("example.com") && !text.contains("a.klad") && !text.contains(".svg"));
}

#[test]
fn every_agent_app_klad_connects_has_a_name_the_events_know() {
    klad_mcp::App::ALL.into_iter().for_each(|app| {
        assert_eq!(
            klad_trial::By::named(Some(app.word())),
            klad_trial::By::Agent(app.word())
        );
    });
}
