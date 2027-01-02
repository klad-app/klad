use jiff::ZonedDateTime;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const DAYS: usize = 3;
pub const SESSION: i64 = 2 * 60 * 60;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub days: Vec<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_edit: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub practice: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sent: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub agent_worked: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub person_edited: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub exported: bool,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Going,
    Counted,
    Fresh,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub day: usize,
    pub used: usize,
    pub ended: bool,
}

impl Status {
    pub fn left(&self) -> usize {
        DAYS.saturating_sub(self.used)
    }

    pub fn words(&self) -> String {
        match self.ended {
            true => "Trial ended".to_string(),
            false => format!("Trial: day {} of {DAYS}", self.day),
        }
    }
}

pub fn seconds(at: &ZonedDateTime) -> i64 {
    at.timestamp().as_second()
}

pub fn together(a: i64, b: i64) -> bool {
    (a - b).abs() < SESSION
}

impl State {
    pub fn standing(&self, now: &ZonedDateTime) -> Standing {
        match () {
            () if self.last_edit.is_some_and(|last| together(seconds(now), last)) => Standing::Going,
            () if self.days.contains(&now.date()) => Standing::Counted,
            () if self.days.len() < DAYS => Standing::Fresh,
            () => Standing::Over,
        }
    }

    pub fn edited(&mut self, began: &ZonedDateTime, ended: &ZonedDateTime) -> bool {
        let counts = self.standing(began) == Standing::Fresh;
        if counts {
            self.started.get_or_insert(began.date());
            self.days.push(began.date());
        }
        self.last_edit = Some(seconds(ended));
        counts
    }

    pub fn days_since_start(&self, day: Date) -> i32 {
        self.started
            .and_then(|start| start.until(day).ok())
            .map_or(0, |span| span.get_days())
    }

    pub fn status(&self, now: &ZonedDateTime) -> Status {
        let standing = self.standing(now);
        let used = self.days.len().min(DAYS);
        Status {
            day: match standing {
                Standing::Fresh => used + 1,
                _ => used,
            },
            used,
            ended: standing == Standing::Over,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::ToSpan;

    fn at(text: &str) -> ZonedDateTime {
        format!("{text}[Europe/Brussels]").parse().unwrap()
    }

    fn edit(state: &mut State, now: &ZonedDateTime) -> bool {
        let allowed = state.standing(now) != Standing::Over;
        if allowed {
            state.edited(now, now);
        }
        allowed
    }

    #[test]
    fn three_days_with_weeks_between_them_are_three_days() {
        let mut state = State::default();
        [
            "2027-01-04T10:00",
            "2027-01-04T20:00",
            "2027-01-19T09:00",
            "2027-03-02T23:00",
        ]
        .iter()
        .for_each(|t| assert!(edit(&mut state, &at(t)), "{t}"));
        assert_eq!(state.days.len(), 3);
        assert!(!edit(&mut state, &at("2027-03-03T09:00")));
        assert_eq!(state.days.len(), 3);
    }

    #[test]
    fn a_session_past_midnight_stays_on_the_day_it_started() {
        let mut state = State::default();
        let start = at("2027-01-04T23:30");
        (0..=7).for_each(|k| assert!(edit(&mut state, &(&start + (30 * k).minutes()))));
        assert_eq!(state.days, [start.date()]);
        assert_eq!(state.status(&at("2027-01-05T03:10")).day, 1);
        assert_eq!(state.status(&at("2027-01-05T09:00")).day, 2);
        assert!(edit(&mut state, &at("2027-01-05T09:00")));
        assert_eq!(state.days.len(), 2);
    }

    #[test]
    fn ninety_minutes_keep_a_session_and_three_hours_end_it() {
        let mut state = State::default();
        assert!(edit(&mut state, &at("2027-01-04T22:45")));
        assert_eq!(state.standing(&at("2027-01-05T00:15")), Standing::Going);
        assert_eq!(state.standing(&at("2027-01-05T01:45")), Standing::Fresh);
        assert_eq!(state.standing(&at("2027-01-04T19:45")), Standing::Counted);
    }

    #[test]
    fn a_session_on_the_last_day_runs_on_and_the_next_one_is_refused() {
        let mut state = State::default();
        assert!(edit(&mut state, &at("2027-01-04T10:00")));
        assert!(edit(&mut state, &at("2027-01-05T10:00")));
        let start = at("2027-01-06T18:00");
        (0..600).for_each(|k| assert!(edit(&mut state, &(&start + (2 * k).minutes())), "edit {k}"));
        assert_eq!(state.days.len(), 3);
        let last = &start + 1198.minutes();
        assert_eq!(last.date(), at("2027-01-07T00:00").date());
        assert!(!edit(&mut state, &(&last + 121.minutes())));
        assert!(state.status(&(&last + 121.minutes())).ended);
    }

    #[test]
    fn a_new_session_on_a_counted_date_costs_nothing() {
        let mut state = State::default();
        [
            "2027-01-04T10:00",
            "2027-01-05T10:00",
            "2027-01-06T08:00",
            "2027-01-06T13:00",
            "2027-01-06T21:00",
        ]
        .iter()
        .for_each(|t| assert!(edit(&mut state, &at(t)), "{t}"));
        assert_eq!(state.days.len(), 3);
        assert_eq!(state.status(&at("2027-01-06T23:30")).words(), "Trial: day 3 of 3");
    }

    #[test]
    fn a_long_edit_counts_the_day_it_began_and_keeps_the_session_from_its_end() {
        let mut state = State::default();
        state.edited(&at("2027-01-04T23:50"), &at("2027-01-05T04:00"));
        assert_eq!(state.days, [at("2027-01-04T12:00").date()]);
        assert_eq!(state.standing(&at("2027-01-05T05:30")), Standing::Going);
    }

    #[test]
    fn what_a_newer_klad_wrote_in_the_state_is_kept() {
        let text = r#"{"days":["2027-01-04"],"lastEdit":5,"later":{"x":1}}"#;
        let mut state: State = serde_json::from_str(text).unwrap();
        state.edited(&at("2027-01-05T10:00"), &at("2027-01-05T10:00"));
        let back: Value = serde_json::to_value(&state).unwrap();
        assert_eq!(back["later"]["x"], 1);
        assert_eq!(back["days"].as_array().unwrap().len(), 2);
    }
}
