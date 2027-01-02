use crate::state::State;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const AGENTS: [&str; 5] = ["claude-desktop", "codex", "claude-code", "cursor", "vscode"];
pub const BY: &str = "KLAD_BY";
pub const PERSON: &str = "person";
const SITE: &str = "https://klad.studio";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Person,
    Agent(&'static str),
}

impl By {
    pub fn named(word: Option<&str>) -> Self {
        match word.map(str::trim).filter(|w| !w.is_empty()) {
            None => By::Agent("cli"),
            Some(PERSON) => By::Person,
            Some(word) => By::Agent(AGENTS.into_iter().find(|a| *a == word).unwrap_or("other")),
        }
    }

    pub fn here() -> Self {
        Self::named(std::env::var(BY).ok().as_deref())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Start,
    Help,
    Ended,
}

impl Place {
    fn word(self) -> &'static str {
        match self {
            Place::Start => "start",
            Place::Help => "help",
            Place::Ended => "ended",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Price,
    Quality,
    Setup,
    Missing,
    Looking,
}

impl Reason {
    pub const ALL: [Reason; 5] = [
        Reason::Price,
        Reason::Quality,
        Reason::Setup,
        Reason::Missing,
        Reason::Looking,
    ];

    pub fn words(self) -> &'static str {
        match self {
            Reason::Price => "It costs too much",
            Reason::Quality => "The drawings weren't good enough",
            Reason::Setup => "Setting up my agent was too hard",
            Reason::Missing => "It's missing something I need",
            Reason::Looking => "I was only looking",
        }
    }

    fn keyword(self) -> &'static str {
        match self {
            Reason::Price => "price",
            Reason::Quality => "quality",
            Reason::Setup => "agent_setup",
            Reason::Missing => "missing_feature",
            Reason::Looking => "only_looking",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    Started,
    DayUsed { day: usize, since: i32, by: By },
    AgentWorked(&'static str),
    PersonEdited,
    PersonChangedAgentWork,
    Exported(&'static str),
    BuyClicked(Place),
    Ended,
    ReasonGiven(Reason),
    Converted,
}

impl Moment {
    pub fn name(self) -> &'static str {
        match self {
            Moment::Started => "trial_started",
            Moment::DayUsed { .. } => "trial_day_used",
            Moment::AgentWorked(_) => "trial_agent_worked",
            Moment::PersonEdited => "trial_person_edited",
            Moment::PersonChangedAgentWork => "trial_person_changed_agent_work",
            Moment::Exported(_) => "trial_exported",
            Moment::BuyClicked(_) => "trial_buy_clicked",
            Moment::Ended => "trial_ended",
            Moment::ReasonGiven(_) => "trial_reason_given",
            Moment::Converted => "trial_converted",
        }
    }

    pub fn key(self) -> String {
        match self {
            Moment::DayUsed { day, .. } => format!("{}-{day}", self.name()),
            Moment::BuyClicked(place) => format!("{}-{}", self.name(), place.word()),
            _ => self.name().to_string(),
        }
    }

    fn properties(self, state: &State, day: usize) -> Value {
        match self {
            Moment::Started => json!({}),
            Moment::DayUsed { day, since, by } => json!({
                "day": day,
                "days_since_start": since,
                "first_edit_by": if by == By::Person { "person" } else { "agent" },
            }),
            Moment::AgentWorked(agent) => json!({"agent": agent, "day": day}),
            Moment::PersonEdited | Moment::PersonChangedAgentWork => json!({"day": day}),
            Moment::Exported(format) => json!({"format": format, "day": day}),
            Moment::BuyClicked(place) => json!({"place": place.word(), "day": day}),
            Moment::Ended => json!({
                "agent_worked": state.agent_worked,
                "person_edited": state.person_edited,
                "exported": state.exported,
            }),
            Moment::ReasonGiven(reason) => json!({"reason": reason.keyword()}),
            Moment::Converted => json!({"days_used": state.days.len()}),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: Uuid,
    pub name: String,
    pub time: u64,
    pub version: String,
    pub edition: String,
    pub properties: Map<String, Value>,
}

impl Event {
    pub(crate) fn of(moment: Moment, state: &State, day: usize, time: u64) -> Self {
        let properties = match moment.properties(state, day) {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        Self {
            id: Uuid::new_v4(),
            name: moment.name().to_string(),
            time,
            version: env!("CARGO_PKG_VERSION").to_string(),
            edition: crate::edition().to_string(),
            properties,
        }
    }
}

pub struct Queue(PathBuf);

impl Queue {
    pub fn at(klad: &Path) -> Self {
        Self(klad.join("telemetry/trial"))
    }

    pub fn folder(&self) -> &Path {
        &self.0
    }

    fn files(&self) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        found.sort();
        found
    }

    pub fn waiting(&self) -> Vec<Event> {
        let mut events: Vec<Event> = self
            .files()
            .iter()
            .filter_map(|p| serde_json::from_slice(&std::fs::read(p).ok()?).ok())
            .collect();
        events.sort_by_key(|e| e.time);
        events
    }

    fn file(&self, id: Uuid) -> PathBuf {
        self.0.join(format!("{id}.json"))
    }

    pub(crate) fn add(&self, event: &Event) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        let file = self.file(event.id);
        let draft = file.with_extension("draft");
        std::fs::write(&draft, serde_json::to_vec(event)?)?;
        std::fs::rename(&draft, &file)
    }

    pub fn sent(&self, events: &[Event]) {
        events.iter().for_each(|e| {
            let _ = std::fs::remove_file(self.file(e.id));
        });
    }

    pub(crate) fn clear(&self) {
        self.files().iter().for_each(|p| {
            let _ = std::fs::remove_file(p);
        });
    }
}

fn project_token(token: Option<&str>) -> Option<&str> {
    token.map(str::trim).filter(|s| s.starts_with("phc_") && s.len() > 4)
}

fn silenced() -> bool {
    std::env::var_os("KLAD_NO_TELEMETRY").is_some()
}

pub fn token() -> Option<&'static str> {
    let ours = option_env!("KLAD_SITE").map(|s| s.trim().trim_end_matches('/')) == Some(SITE);
    project_token(option_env!("KLAD_POSTHOG_TOKEN"))
        .filter(|_| ours && !cfg!(any(test, debug_assertions)) && !silenced())
}

pub(crate) fn reporting() -> bool {
    let played = cfg!(debug_assertions) && std::env::var_os("KLAD_TRIAL_QUEUE").is_some() && !silenced();
    played || token().is_some()
}

fn synthetic_for(version: &str, variables: [Option<&str>; 2], klad: Option<&Path>) -> bool {
    version.contains('-')
        || variables.into_iter().flatten().any(|v| !matches!(v.trim(), "" | "0"))
        || klad.is_some_and(|k| k.join("telemetry/synthetic").exists())
}

pub fn synthetic() -> bool {
    synthetic_for(
        env!("CARGO_PKG_VERSION"),
        [
            option_env!("KLAD_SYNTHETIC"),
            std::env::var("KLAD_SYNTHETIC").ok().as_deref(),
        ],
        crate::places::config().map(|c| c.join("klad")).as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_configured_project_token_enables_reporting() {
        for token in [None, Some(""), Some("  "), Some("phc_"), Some("personal_key")] {
            assert!(project_token(token).is_none());
        }
        assert_eq!(project_token(Some(" phc_test ")), Some("phc_test"));
        assert!(token().is_none(), "a test never sends");
    }

    #[test]
    fn only_known_names_of_agents_are_ever_passed_on() {
        assert_eq!(By::named(None), By::Agent("cli"));
        assert_eq!(By::named(Some("")), By::Agent("cli"));
        assert_eq!(By::named(Some("person")), By::Person);
        assert_eq!(By::named(Some("claude-code")), By::Agent("claude-code"));
        assert_eq!(By::named(Some("someone@example.com")), By::Agent("other"));
    }

    #[test]
    fn our_own_builds_and_machines_are_synthetic() {
        let dir = std::env::temp_dir().join(format!("klad-synthetic-{}", std::process::id()));
        assert!(!synthetic_for("1.0.9", [None; 2], Some(&dir)));
        assert!(!synthetic_for("1.0.9", [Some(""), Some("0")], None));
        assert!(synthetic_for("1.0.9", [Some("1"), None], None), "a build for a test");
        assert!(synthetic_for("1.0.9", [None, Some("1")], None));
        assert!(synthetic_for("1.0.9-test", [None; 2], None), "a test version");
        std::fs::create_dir_all(dir.join("telemetry")).unwrap();
        std::fs::write(dir.join("telemetry/synthetic"), "").unwrap();
        assert!(synthetic_for("1.0.9", [None; 2], Some(&dir)), "a marked machine");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
