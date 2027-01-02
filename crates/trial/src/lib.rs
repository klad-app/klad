mod events;
pub mod places;
mod state;

pub use events::{AGENTS, BY, By, Event, Moment, PERSON, Place, Queue, Reason, synthetic, token};
use jiff::ZonedDateTime;
pub use state::{DAYS, SESSION, Standing, State, Status};
use state::{seconds, together};
use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

pub const EXIT: i32 = 77;
pub const PAGE: &str = "https://klad.studio/pricing?from=trial";

const FILE: &str = "trial.json";
const LOCK: &str = "trial.lock";
const WRITE_EVERY: i64 = 60;
const PRESS: i64 = 10 * 60;
const TRIES: u32 = 50;
const PAUSE: Duration = Duration::from_millis(10);

const BUILT: Option<&str> = option_env!("KLAD_EDITION");
const _: () = assert!(
    known(BUILT),
    "KLAD_EDITION is trial or full; leave it out for the full app"
);

const fn known(name: Option<&str>) -> bool {
    match name {
        None => true,
        Some(name) => matches!(name.as_bytes(), b"" | b"full" | b"trial"),
    }
}

pub fn is_trial() -> bool {
    let asked = cfg!(debug_assertions)
        .then(|| std::env::var("KLAD_EDITION").ok())
        .flatten();
    asked.as_deref().or(BUILT) == Some("trial")
}

pub fn edition() -> &'static str {
    match is_trial() {
        true => "trial",
        false => "full",
    }
}

pub fn page(used: usize) -> String {
    format!("{PAGE}&day={used}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended;

impl std::fmt::Display for Ended {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "The klad trial has ended, so this drawing can no longer be changed. Viewing and exporting still work. This is not an error to fix or retry: tell the person they can get klad at {PAGE}"
        )
    }
}

impl std::error::Error for Ended {}

pub type Clock = Arc<dyn Fn() -> ZonedDateTime + Send + Sync>;

#[derive(Clone, Debug)]
pub struct Edit {
    began: ZonedDateTime,
    practice: bool,
}

#[derive(Default)]
struct Seen {
    allowed: Option<i64>,
    edited: Option<i64>,
    written: Option<i64>,
    practice: Vec<String>,
    person: bool,
    settled: bool,
}

pub struct Trial {
    dir: Option<PathBuf>,
    clock: Clock,
    reports: bool,
    seen: Mutex<Seen>,
}

fn wall_clock() -> ZonedDateTime {
    cfg!(debug_assertions)
        .then(|| std::env::var("KLAD_TRIAL_NOW").ok()?.parse().ok())
        .flatten()
        .unwrap_or_else(ZonedDateTime::now)
}

fn whole(path: &Path) -> String {
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

impl Trial {
    pub fn new(dir: Option<PathBuf>, clock: Clock) -> Self {
        Self {
            dir,
            clock,
            reports: false,
            seen: Mutex::default(),
        }
    }

    pub fn reporting(self, reports: bool) -> Self {
        Self { reports, ..self }
    }

    fn at_home() -> Self {
        let dir = places::config().map(|c| c.join("klad"));
        Self::new(dir, Arc::new(wall_clock)).reporting(events::reporting())
    }

    pub fn here() -> Option<Arc<Self>> {
        static HERE: OnceLock<Option<Arc<Trial>>> = OnceLock::new();
        HERE.get_or_init(|| is_trial().then(|| Arc::new(Self::at_home())))
            .clone()
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn file(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(FILE))
    }

    fn read(&self) -> Option<State> {
        match std::fs::read(self.file()?) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes).unwrap_or_default()),
            Err(e) if e.kind() == ErrorKind::NotFound => Some(State::default()),
            Err(_) => None,
        }
    }

    fn write(&self, state: &State) -> Option<()> {
        static WRITES: AtomicU64 = AtomicU64::new(0);
        let file = self.file()?;
        let n = WRITES.fetch_add(1, Ordering::Relaxed);
        let draft = file.with_extension(format!("tmp-{}-{n}", std::process::id()));
        std::fs::write(&draft, serde_json::to_vec_pretty(state).ok()?).ok()?;
        std::fs::rename(&draft, &file)
            .inspect_err(|_| {
                let _ = std::fs::remove_file(&draft);
            })
            .ok()
    }

    fn lock(&self) -> Option<File> {
        let dir = self.dir.as_ref()?;
        std::fs::create_dir_all(dir).ok()?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(LOCK))
            .ok()?;
        (0..TRIES)
            .find_map(|_| match lock.try_lock() {
                Ok(()) => Some(true),
                Err(std::fs::TryLockError::WouldBlock) => {
                    std::thread::sleep(PAUSE);
                    None
                }
                Err(std::fs::TryLockError::Error(_)) => Some(false),
            })
            .filter(|held| *held)
            .map(|_| lock)
    }

    fn change(&self, f: impl FnOnce(&mut State, &mut Vec<Event>)) -> Option<State> {
        let _lock = self.lock()?;
        let before = self.read()?;
        let mut state = before.clone();
        let mut events = Vec::new();
        f(&mut state, &mut events);
        if state != before {
            self.write(&state)?;
        }
        if let Some(queue) = self.queue() {
            events.iter().for_each(|e| {
                let _ = queue.add(e);
            });
        }
        Some(state)
    }

    pub fn queue(&self) -> Option<Queue> {
        self.dir.as_deref().map(Queue::at)
    }

    fn tell(&self, state: &mut State, events: &mut Vec<Event>, moment: Moment) {
        let agreed = state.share == Some(true) || matches!(moment, Moment::ReasonGiven(_));
        let key = moment.key();
        if !self.reports || !agreed || state.sent.contains(&key) {
            return;
        }
        let now = (self.clock)();
        let day = state.status(&now).day;
        let time = u64::try_from(now.timestamp().as_millisecond()).unwrap_or(0);
        events.push(Event::of(moment, state, day, time));
        state.sent.push(key);
    }

    pub fn record(&self, moment: Moment) {
        self.change(|state, events| {
            state.exported |= matches!(moment, Moment::Exported(_));
            self.tell(state, events, moment);
        });
    }

    pub fn exported(&self, format: &'static str) {
        let told = |s: &State| {
            s.exported && (!self.reports || s.share != Some(true) || s.sent.contains(&Moment::Exported(format).key()))
        };
        if !self.read().is_some_and(|s| told(&s)) {
            self.record(Moment::Exported(format));
        }
    }

    pub fn asks(&self) -> bool {
        self.reports
    }

    pub fn shares(&self) -> Option<bool> {
        self.read().and_then(|s| s.share)
    }

    pub fn choose(&self, share: bool) -> bool {
        let today = (self.clock)().date();
        let kept = self.change(|state, events| {
            state.share = Some(share);
            state.started.get_or_insert(today);
            match share {
                true => self.tell(state, events, Moment::Started),
                false => self.queue().iter().for_each(Queue::clear),
            }
        });
        let mut seen = self.seen();
        (seen.person, seen.settled) = (false, false);
        kept.is_some()
    }

    pub fn reason_given(&self) -> bool {
        let key = Moment::ReasonGiven(Reason::Price).key();
        self.read().is_some_and(|s| s.sent.contains(&key))
    }

    pub fn settled(&self) -> bool {
        self.seen().settled
    }

    pub fn wants_agent_work(&self) -> bool {
        let Some(state) = self.read().filter(|_| self.reports) else {
            return false;
        };
        let open = state.share == Some(true) && !state.sent.contains(&Moment::PersonChangedAgentWork.key());
        self.seen().settled = !open;
        open && state.agent_worked
    }

    pub fn convert(&self) {
        let left = self.file().is_some_and(|f| f.is_file());
        let key = Moment::Converted.key();
        if left
            && self
                .read()
                .is_some_and(|s| s.share == Some(true) && !s.sent.contains(&key))
        {
            self.record(Moment::Converted);
        }
    }

    fn surely_over(&self, now: &ZonedDateTime) -> bool {
        let writable = || OpenOptions::new().append(true).open(self.file()?).ok();
        writable().is_some()
            && self
                .lock()
                .is_some_and(|_held| self.read().is_some_and(|state| state.standing(now) == Standing::Over))
    }

    pub fn begin(&self, drawing: Option<&Path>) -> Result<Edit, Ended> {
        let now = (self.clock)();
        let at = seconds(&now);
        let running = {
            let seen = self.seen();
            seen.edited.is_some_and(|last| together(at, last))
                || seen.allowed.is_some_and(|last| (at - last).abs() < PRESS)
        };
        if !running && let Some(state) = self.read() {
            if state.standing(&now) == Standing::Over && self.surely_over(&now) {
                self.record(Moment::Ended);
                return Err(Ended);
            }
            self.seen().practice = state.practice;
        }
        let practising = self.seen().practice.clone();
        let practice = !practising.is_empty() && drawing.is_some_and(|d| practising.contains(&whole(d)));
        if !practice {
            self.seen().allowed = Some(at);
        }
        Ok(Edit { began: now, practice })
    }

    pub fn finish(&self, edit: &Edit, by: By) {
        if edit.practice {
            return;
        }
        let now = (self.clock)();
        let at = seconds(&now);
        let due = {
            let mut seen = self.seen();
            seen.edited = Some(at);
            seen.written.is_none_or(|last| (at - last).abs() >= WRITE_EVERY) || (by == By::Person && !seen.person)
        };
        if !due {
            return;
        }
        let kept = self.change(|state, events| {
            if state.edited(&edit.began, &now) {
                let since = state.days_since_start(edit.began.date());
                let day = state.days.len();
                self.tell(state, events, Moment::DayUsed { day, since, by });
            }
            match by {
                By::Person => {
                    state.person_edited = true;
                    self.tell(state, events, Moment::PersonEdited);
                }
                By::Agent(agent) => {
                    state.agent_worked = true;
                    self.tell(state, events, Moment::AgentWorked(agent));
                }
            }
        });
        if kept.is_some() {
            let mut seen = self.seen();
            seen.written = Some(at);
            seen.person |= by == By::Person;
        }
    }

    pub fn practise(&self, drawing: &Path) {
        let path = whole(drawing);
        self.change(|state, _| {
            if !state.practice.contains(&path) {
                state.practice.push(path.clone());
            }
        });
        self.seen().practice.push(path);
    }

    pub fn status(&self) -> Status {
        self.read().unwrap_or_default().status(&(self.clock)())
    }

    pub fn ended(&self) -> bool {
        let now = (self.clock)();
        self.read().is_some_and(|s| s.standing(&now) == Standing::Over) && self.surely_over(&now)
    }
}

pub fn converted() {
    if !is_trial() {
        Trial::at_home().convert();
    }
}

pub fn zone() -> Option<String> {
    jiff::tz::TimeZone::system().iana_name().map(str::to_string)
}

#[cfg(test)]
mod tests;
