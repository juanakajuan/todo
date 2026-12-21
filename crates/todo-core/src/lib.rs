use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, NaiveTime, Utc, Weekday, WeekdaySet};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TaskId(pub Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ListId(pub Uuid);

/// The built-in list. It is never stored as a `List` row, so it can't be renamed or deleted,
/// and every replica agrees on its id.
pub const INBOX: ListId = ListId(Uuid::from_u128(0x5f0c_8a1e_2b7d_4c39_9e61_a3d4_17b0_c5e2));

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    #[default]
    None,
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    pub list_id: ListId,
    pub title: String,
    pub notes: String,
    pub due: Option<NaiveDate>,
    /// Time of day on `due`. Meaningless without `due`; read both through `Task::due_at`.
    /// Older clients and rows have no such field, so it defaults to `None`.
    #[serde(default)]
    pub due_time: Option<NaiveTime>,
    pub priority: Priority,
    pub done: bool,
    #[serde(default)]
    pub repeat: Option<Repeat>,
    /// Tags attached to the task, e.g. `errands`. Stored normalized (trimmed, unique, sorted).
    #[serde(default)]
    pub labels: Vec<String>,
    /// When the task was made, for the "date added" sort. Rows from before this field
    /// have none, and sort as the oldest.
    #[serde(default)]
    pub created_at: Option<DateTime<Utc>>,
    /// Last-write-wins sync compares this; deletions are tombstones so they sync too.
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
}

impl Task {
    pub fn new(list_id: ListId, title: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: TaskId(Uuid::new_v4()),
            list_id,
            title: title.into(),
            notes: String::new(),
            due: None,
            due_time: None,
            priority: Priority::None,
            done: false,
            repeat: None,
            labels: Vec::new(),
            created_at: Some(now),
            updated_at: now,
            deleted: false,
        }
    }

    /// Normalizes and stores labels: strips leading `@`, trims whitespace, drops blanks,
    /// deduplicates case-insensitively and sorts by UTF-8 bytes so sync tiebreaks agree.
    pub fn set_labels(&mut self, labels: impl IntoIterator<Item = String>) {
        self.labels = normalize_labels(labels);
    }

    pub fn due_at(&self) -> Option<Due> {
        self.due.map(|date| Due {
            date,
            time: self.due_time,
        })
    }

    /// Sets both `due` and `due_time`, so a time never outlives its date. Clearing the date
    /// clears the repeat too.
    pub fn set_due(&mut self, due: Option<Due>) {
        self.due = due.map(|d| d.date);
        self.due_time = due.and_then(|d| d.time);
        if due.is_none() {
            self.repeat = None;
        }
    }

    pub fn schedule(&self) -> Option<Schedule> {
        self.due_at().map(|due| Schedule {
            due,
            repeat: self.repeat,
        })
    }

    pub fn set_schedule(&mut self, schedule: Option<Schedule>) {
        self.set_due(schedule.map(|s| s.due));
        self.repeat = schedule.and_then(|s| s.repeat);
    }

    /// Checks the task off. A repeating task stays undone and moves its due date to the next
    /// occurrence after both `today` and its old date, keeping its time of day.
    pub fn complete(&mut self, today: NaiveDate) {
        match (self.repeat, self.due) {
            (Some(repeat), Some(due)) => self.due = Some(repeat.next_after(due.max(today))),
            _ => self.done = true,
        }
    }

    /// Keeps whichever version was written last. Equal timestamps fall back to a
    /// total order over the other fields so merge(a, b) == merge(b, a) and replicas converge.
    pub fn merge(self, other: Task) -> Task {
        if self.tiebreak_key() >= other.tiebreak_key() {
            self
        } else {
            other
        }
    }

    fn tiebreak_key(&self) -> impl Ord + '_ {
        (
            self.updated_at,
            self.deleted,
            self.done,
            self.priority,
            &self.title,
            &self.notes,
            self.due,
            self.list_id,
            self.due_time,
            self.repeat.map(|r| r.to_string()),
            self.created_at,
            &self.labels,
        )
    }
}

/// Strips leading `@`, trims, drops empty entries, deduplicates ignoring ASCII/Unicode case
/// (keeping the first spelling), and sorts by UTF-8 bytes.
pub fn normalize_labels(labels: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for raw in labels {
        let trimmed = raw.trim().trim_start_matches('@').trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if !seen.contains(&lower) {
            seen.push(lower);
            out.push(trimmed.to_owned());
        }
    }
    out.sort();
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    pub due: Due,
    pub repeat: Option<Repeat>,
}

/// Non-empty set of days of the month (`1..=31`), stored as a bitmask so `Repeat` stays `Copy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MonthlyDays(u32);

impl MonthlyDays {
    pub fn single(day: u8) -> Option<Self> {
        (1..=31).contains(&day).then_some(Self(1u32 << day))
    }

    pub fn from_days(days: impl IntoIterator<Item = u8>) -> Option<Self> {
        let mut mask = 0u32;
        for day in days {
            if !(1..=31).contains(&day) {
                return None;
            }
            mask |= 1u32 << day;
        }
        (mask != 0).then_some(Self(mask))
    }

    pub fn days(self) -> impl Iterator<Item = u8> {
        (1u8..=31).filter(move |d| (self.0 & (1u32 << d)) != 0)
    }
}

/// How a task repeats. On the wire it is one string (`days:2`, `weekly:mon,thu`,
/// `monthly:31`, `monthly:15,28`), which is also what the merge tiebreak compares,
/// so Swift can match it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Repeat {
    Days(u16),
    Weekly(WeekdaySet),
    Monthly(MonthlyDays),
}

impl Repeat {
    pub fn monthly(day: u8) -> Option<Self> {
        MonthlyDays::single(day).map(Self::Monthly)
    }

    pub fn next_after(self, date: NaiveDate) -> NaiveDate {
        match self {
            Repeat::Days(n) => date + Days::new(n.into()),
            Repeat::Weekly(days) => (1..=7)
                .map(|n| date + Days::new(n))
                .find(|d| days.contains(d.weekday()))
                .unwrap_or(date + Days::new(7)),
            Repeat::Monthly(days) => {
                let first = date - Days::new((date.day() - 1).into());
                if let Some(in_this_month) = days
                    .days()
                    .map(|d| clamped_day_in_month(first, d))
                    .find(|d| *d > date)
                {
                    in_this_month
                } else {
                    let first_day = days.days().next().unwrap_or(1);
                    clamped_day_in_month(first + Months::new(1), first_day)
                }
            }
        }
    }

    pub fn first_on_or_after(self, date: NaiveDate) -> NaiveDate {
        match (self, date.pred_opt()) {
            (Repeat::Days(_), _) | (_, None) => date,
            (_, Some(before)) => self.next_after(before),
        }
    }
}

fn clamped_day_in_month(first: NaiveDate, day: u8) -> NaiveDate {
    (1..=u32::from(day))
        .rev()
        .find_map(|d| first.with_day(d))
        .unwrap_or(first)
}

const WEEKDAYS: [(Weekday, &str); 7] = [
    (Weekday::Mon, "mon"),
    (Weekday::Tue, "tue"),
    (Weekday::Wed, "wed"),
    (Weekday::Thu, "thu"),
    (Weekday::Fri, "fri"),
    (Weekday::Sat, "sat"),
    (Weekday::Sun, "sun"),
];

impl fmt::Display for Repeat {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Repeat::Days(n) => write!(f, "days:{n}"),
            Repeat::Weekly(days) => {
                let names: Vec<&str> = WEEKDAYS
                    .iter()
                    .filter(|(d, _)| days.contains(*d))
                    .map(|(_, name)| *name)
                    .collect();
                write!(f, "weekly:{}", names.join(","))
            }
            Repeat::Monthly(days) => {
                let parts: Vec<String> = days.days().map(|d| d.to_string()).collect();
                write!(f, "monthly:{}", parts.join(","))
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct BadRepeat(String);

impl fmt::Display for BadRepeat {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "bad repeat {:?}", self.0)
    }
}

impl std::error::Error for BadRepeat {}

impl FromStr for Repeat {
    type Err = BadRepeat;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || BadRepeat(s.to_owned());
        let parsed = match s.split_once(':').ok_or_else(bad)? {
            ("days", n) => n.parse().ok().filter(|n| *n >= 1).map(Repeat::Days),
            ("monthly", parts) => {
                let mut days = Vec::new();
                for part in parts.split(',') {
                    days.push(part.parse::<u8>().map_err(|_| bad())?);
                }
                MonthlyDays::from_days(days).map(Repeat::Monthly)
            }
            ("weekly", names) => {
                let mut days = WeekdaySet::EMPTY;
                for name in names.split(',') {
                    let (day, _) = WEEKDAYS.iter().find(|(_, n)| *n == name).ok_or_else(bad)?;
                    days.insert(*day);
                }
                Some(Repeat::Weekly(days))
            }
            _ => None,
        };
        parsed.filter(|r| r.to_string() == s).ok_or_else(bad)
    }
}

impl TryFrom<String> for Repeat {
    type Error = BadRepeat;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl From<Repeat> for String {
    fn from(r: Repeat) -> Self {
        r.to_string()
    }
}

/// A due date with an optional time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Due {
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
}

impl Due {
    pub fn on(date: NaiveDate) -> Self {
        Self { date, time: None }
    }

    pub fn at(date: NaiveDate, time: NaiveTime) -> Self {
        Self {
            date,
            time: Some(time),
        }
    }
}

/// By date; within a day, timed before untimed, in time order.
impl Ord for Due {
    fn cmp(&self, other: &Self) -> Ordering {
        let key = |d: &Due| (d.date, d.time.is_none(), d.time);
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for Due {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A list's colour, from a fixed palette. The hex values live in each client's theme
/// (`crates/desktop/src/theme.rs`, `ios/Shared/Theme.swift`); the wire carries only the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListColor {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Grey,
}

impl ListColor {
    /// The palette in picker order.
    pub const ALL: [ListColor; 9] = [
        ListColor::Red,
        ListColor::Orange,
        ListColor::Yellow,
        ListColor::Green,
        ListColor::Teal,
        ListColor::Blue,
        ListColor::Purple,
        ListColor::Pink,
        ListColor::Grey,
    ];

    /// The wire name, which the merge tiebreak compares so Swift can match it.
    pub fn name(self) -> &'static str {
        match self {
            ListColor::Red => "red",
            ListColor::Orange => "orange",
            ListColor::Yellow => "yellow",
            ListColor::Green => "green",
            ListColor::Teal => "teal",
            ListColor::Blue => "blue",
            ListColor::Purple => "purple",
            ListColor::Pink => "pink",
            ListColor::Grey => "grey",
        }
    }
}

impl FromStr for ListColor {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        ListColor::ALL.into_iter().find(|c| c.name() == s).ok_or(())
    }
}

/// A named list. `INBOX` is not a `List`; see its docs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct List {
    pub id: ListId,
    pub name: String,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
    /// Shown before the name.
    #[serde(default)]
    pub emoji: Option<String>,
    /// Tints the list's `#` marker.
    #[serde(default)]
    pub color: Option<ListColor>,
    /// Optional parent list for one-level nesting in the sidebar.
    #[serde(default)]
    pub parent_id: Option<ListId>,
    /// Pinned in the sidebar's Favorites section.
    #[serde(default)]
    pub favorite: bool,
    /// Custom sort order among siblings (`0` by default; ties break by name, then id).
    #[serde(default)]
    pub order: i32,
}

impl List {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: ListId(Uuid::new_v4()),
            name: name.into(),
            updated_at: Utc::now(),
            deleted: false,
            emoji: None,
            color: None,
            parent_id: None,
            favorite: false,
            order: 0,
        }
    }

    /// Same rule as `Task::merge`: last write wins, ties broken by a total order.
    pub fn merge(self, other: List) -> List {
        if self.tiebreak_key() >= other.tiebreak_key() {
            self
        } else {
            other
        }
    }

    fn tiebreak_key(&self) -> impl Ord + '_ {
        (
            self.updated_at,
            self.deleted,
            &self.name,
            self.emoji.as_deref(),
            self.color.map(ListColor::name),
            self.parent_id,
            self.favorite,
            self.order,
        )
    }
}

/// The sync payload: everything a replica holds, tombstones included.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub tasks: Vec<Task>,
    pub lists: Vec<List>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_newer_edit() {
        let list = ListId(Uuid::new_v4());
        let old = Task::new(list, "old");
        let mut newer = old.clone();
        newer.title = "new".into();
        newer.updated_at = old.updated_at + chrono::Duration::seconds(1);
        assert_eq!(old.clone().merge(newer.clone()).title, "new");
        assert_eq!(newer.merge(old).title, "new");
    }

    #[test]
    fn merge_is_commutative_on_equal_timestamps() {
        let a = Task::new(ListId(Uuid::new_v4()), "a");
        let mut b = a.clone();
        b.title = "b".into();
        b.done = true;
        assert_eq!(a.updated_at, b.updated_at);
        assert_eq!(a.clone().merge(b.clone()), b.merge(a));
    }

    #[test]
    fn list_merge_is_commutative_when_only_emoji_or_colour_differs() {
        let a = List::new("Chores");
        let mut b = a.clone();
        b.emoji = Some("🧺".into());
        assert_eq!(a.clone().merge(b.clone()), b.clone().merge(a.clone()));
        let mut c = a.clone();
        c.color = Some(ListColor::Blue);
        let mut d = a.clone();
        d.color = Some(ListColor::Orange);
        assert_eq!(c.clone().merge(d.clone()), d.merge(c));
    }

    #[test]
    fn list_emoji_and_colour_default_to_none_and_round_trip() {
        let mut json = serde_json::to_value(List::new("Chores")).unwrap();
        let obj = json.as_object_mut().unwrap();
        obj.remove("emoji");
        obj.remove("color");
        let old: List = serde_json::from_value(json).unwrap();
        assert_eq!((old.emoji, old.color), (None, None));

        let mut list = List::new("Habits");
        list.emoji = Some("🔁".into());
        list.color = Some(ListColor::Orange);
        let json = serde_json::to_value(&list).unwrap();
        assert_eq!(json["color"], "orange");
        assert_eq!(serde_json::from_value::<List>(json).unwrap(), list);
    }

    #[test]
    fn list_colour_names_parse_back() {
        for c in ListColor::ALL {
            assert_eq!(c.name().parse(), Ok(c));
            assert_eq!(serde_json::to_value(c).unwrap(), c.name());
        }
        assert!("navy".parse::<ListColor>().is_err());
    }

    #[test]
    fn json_roundtrip() {
        let t = Task::new(ListId(Uuid::new_v4()), "milk");
        let back: Task = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(t, back);
    }

    #[test]
    fn created_at_defaults_to_none_and_breaks_merge_ties() {
        let t = Task::new(INBOX, "milk");
        assert_eq!(t.created_at, Some(t.updated_at));
        let mut json = serde_json::to_value(&t).unwrap();
        json.as_object_mut().unwrap().remove("created_at");
        let old: Task = serde_json::from_value(json).unwrap();
        assert_eq!(old.created_at, None);
        assert_eq!(old.clone().merge(t.clone()), t.clone().merge(old));
    }

    #[test]
    fn merge_is_commutative_when_only_the_due_time_differs() {
        let mut a = Task::new(ListId(Uuid::new_v4()), "a");
        a.due = Some(NaiveDate::from_ymd_opt(2026, 12, 5).unwrap());
        let mut b = a.clone();
        b.due_time = NaiveTime::from_hms_opt(13, 0, 0);
        assert_eq!(a.clone().merge(b.clone()), b.merge(a));
    }

    #[test]
    fn due_time_defaults_to_none_and_round_trips() {
        let t = Task::new(INBOX, "milk");
        let mut json = serde_json::to_value(&t).unwrap();
        json.as_object_mut().unwrap().remove("due_time");
        let old: Task = serde_json::from_value(json).unwrap();
        assert_eq!(old.due_time, None);

        let mut timed = t.clone();
        timed.set_due(Some(Due::at(
            NaiveDate::from_ymd_opt(2026, 12, 5).unwrap(),
            NaiveTime::from_hms_opt(13, 30, 0).unwrap(),
        )));
        let json = serde_json::to_value(&timed).unwrap();
        assert_eq!(json["due"], "2026-12-05");
        assert_eq!(json["due_time"], "13:30:00");
        let back: Task = serde_json::from_value(json).unwrap();
        assert_eq!(back, timed);
    }

    #[test]
    fn clearing_the_due_date_clears_its_time() {
        let mut t = Task::new(INBOX, "milk");
        let date = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        t.set_due(Some(Due::at(
            date,
            NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
        )));
        t.set_due(None);
        assert_eq!((t.due, t.due_time), (None, None));
        t.set_due(Some(Due::on(date)));
        assert_eq!(t.due_at(), Some(Due::on(date)));
    }

    #[test]
    fn timed_dues_sort_before_untimed_on_the_same_day() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let time = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap();
        let mut dues = vec![
            Due::on(day(6)),
            Due::on(day(5)),
            Due::at(day(6), time(8)),
            Due::at(day(5), time(13)),
            Due::at(day(5), time(9)),
        ];
        dues.sort();
        assert_eq!(
            dues,
            [
                Due::at(day(5), time(9)),
                Due::at(day(5), time(13)),
                Due::on(day(5)),
                Due::at(day(6), time(8)),
                Due::on(day(6)),
            ]
        );
    }

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    fn weekly(days: &[Weekday]) -> Repeat {
        let mut set = WeekdaySet::EMPTY;
        for d in days {
            set.insert(*d);
        }
        Repeat::Weekly(set)
    }

    fn monthly(days: &[u8]) -> Repeat {
        Repeat::Monthly(MonthlyDays::from_days(days.iter().copied()).unwrap())
    }

    #[test]
    fn repeat_wire_strings_round_trip_and_reject_non_canonical_forms() {
        for (repeat, text) in [
            (Repeat::Days(1), "days:1"),
            (Repeat::Days(14), "days:14"),
            (weekly(&[Weekday::Thu, Weekday::Mon]), "weekly:mon,thu"),
            (weekly(&[Weekday::Sun]), "weekly:sun"),
            (monthly(&[31]), "monthly:31"),
            (monthly(&[28, 15]), "monthly:15,28"),
        ] {
            assert_eq!(repeat.to_string(), text);
            assert_eq!(text.parse(), Ok(repeat));
        }
        for bad in [
            "",
            "days",
            "days:0",
            "days:01",
            "days:-1",
            "weekly:",
            "weekly:thu,mon",
            "weekly:mon,mon",
            "weekly:Mon",
            "monthly:",
            "monthly:0",
            "monthly:32",
            "monthly:28,15",
            "monthly:15,15",
            "monthly:05",
            "yearly:1",
        ] {
            assert!(bad.parse::<Repeat>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn next_occurrence_is_strictly_after_the_date() {
        assert_eq!(day(12, 5).weekday(), Weekday::Sat);
        assert_eq!(Repeat::Days(1).next_after(day(12, 5)), day(12, 6));
        assert_eq!(
            Repeat::Days(3).next_after(day(12, 30)),
            NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
        );
        let mon_thu = weekly(&[Weekday::Mon, Weekday::Thu]);
        assert_eq!(mon_thu.next_after(day(12, 5)), day(12, 7));
        assert_eq!(mon_thu.next_after(day(12, 7)), day(12, 10));
        assert_eq!(weekly(&[Weekday::Sat]).next_after(day(12, 5)), day(12, 12));
        assert_eq!(monthly(&[15]).next_after(day(12, 5)), day(12, 15));
        assert_eq!(
            monthly(&[15]).next_after(day(12, 15)),
            NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()
        );
        assert_eq!(monthly(&[31]).next_after(day(1, 31)), day(2, 28));
        assert_eq!(monthly(&[31]).next_after(day(2, 28)), day(3, 31));
        assert_eq!(monthly(&[30]).next_after(day(4, 30)), day(5, 30));
        assert_eq!(monthly(&[15, 28]).next_after(day(12, 5)), day(12, 15));
        assert_eq!(monthly(&[15, 28]).next_after(day(12, 15)), day(12, 28));
        assert_eq!(
            monthly(&[15, 28]).next_after(day(12, 28)),
            NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()
        );
        assert_eq!(monthly(&[30, 31]).next_after(day(1, 31)), day(2, 28));
        assert_eq!(monthly(&[30, 31]).next_after(day(2, 28)), day(3, 30));
    }

    #[test]
    fn first_occurrence_may_be_the_date_itself() {
        assert_eq!(Repeat::Days(2).first_on_or_after(day(12, 5)), day(12, 5));
        assert_eq!(
            weekly(&[Weekday::Sat]).first_on_or_after(day(12, 5)),
            day(12, 5)
        );
        assert_eq!(
            weekly(&[Weekday::Mon]).first_on_or_after(day(12, 5)),
            day(12, 7)
        );
        assert_eq!(monthly(&[5]).first_on_or_after(day(12, 5)), day(12, 5));
        assert_eq!(
            monthly(&[4]).first_on_or_after(day(12, 5)),
            NaiveDate::from_ymd_opt(2027, 1, 4).unwrap()
        );
        assert_eq!(
            monthly(&[15, 28]).first_on_or_after(day(12, 15)),
            day(12, 15)
        );
        assert_eq!(
            monthly(&[15, 28]).first_on_or_after(day(12, 16)),
            day(12, 28)
        );
    }

    #[test]
    fn completing_a_repeating_task_moves_it_after_today_and_after_its_old_date() {
        let mut t = Task::new(INBOX, "vacuum");
        t.set_schedule(Some(Schedule {
            due: Due::at(day(12, 1), NaiveTime::from_hms_opt(9, 0, 0).unwrap()),
            repeat: Some(Repeat::Days(2)),
        }));
        t.complete(day(12, 5));
        assert!(!t.done);
        assert_eq!(t.due, Some(day(12, 7)), "overdue: counts from today");
        assert_eq!(
            t.due_time,
            NaiveTime::from_hms_opt(9, 0, 0),
            "keeps its time"
        );
        t.complete(day(12, 5));
        assert_eq!(t.due, Some(day(12, 9)), "early: counts from the old date");

        let mut once = Task::new(INBOX, "milk");
        once.set_due(Some(Due::on(day(12, 5))));
        once.complete(day(12, 5));
        assert!(once.done);
        assert_eq!(once.due, Some(day(12, 5)));
    }

    #[test]
    fn clearing_the_due_date_clears_the_repeat() {
        let mut t = Task::new(INBOX, "vacuum");
        let schedule = Schedule {
            due: Due::on(day(12, 5)),
            repeat: Some(Repeat::Days(1)),
        };
        t.set_schedule(Some(schedule));
        assert_eq!(t.schedule(), Some(schedule));
        t.set_due(None);
        assert_eq!(t.repeat, None);
    }

    #[test]
    fn repeat_defaults_to_none_and_serializes_as_one_string() {
        let mut t = Task::new(INBOX, "vacuum");
        let mut json = serde_json::to_value(&t).unwrap();
        json.as_object_mut().unwrap().remove("repeat");
        let old: Task = serde_json::from_value(json).unwrap();
        assert_eq!(old.repeat, None);

        t.set_schedule(Some(Schedule {
            due: Due::on(day(12, 5)),
            repeat: Some(weekly(&[Weekday::Mon, Weekday::Fri])),
        }));
        let json = serde_json::to_value(&t).unwrap();
        assert_eq!(json["repeat"], "weekly:mon,fri");
        assert_eq!(serde_json::from_value::<Task>(json).unwrap(), t);

        let mut bad = serde_json::to_value(&t).unwrap();
        bad["repeat"] = "weekly:".into();
        assert!(serde_json::from_value::<Task>(bad).is_err());
    }

    #[test]
    fn merge_is_commutative_when_only_the_repeat_differs() {
        let mut a = Task::new(INBOX, "a");
        a.set_due(Some(Due::on(day(12, 5))));
        let mut b = a.clone();
        b.repeat = Some(Repeat::Days(2));
        let mut c = a.clone();
        c.repeat = Some(monthly(&[5]));
        for (x, y) in [(&a, &b), (&a, &c), (&b, &c)] {
            assert_eq!(x.clone().merge(y.clone()), y.clone().merge(x.clone()));
        }
        assert_eq!(
            b.merge(c.clone()),
            c,
            "\"monthly:5\" > \"days:2\" by UTF-8 bytes"
        );
    }

    #[test]
    fn list_merge_keeps_newer_rename() {
        let old = List::new("old");
        let mut newer = old.clone();
        newer.name = "new".into();
        newer.updated_at = old.updated_at + chrono::Duration::seconds(1);
        assert_eq!(old.clone().merge(newer.clone()).name, "new");
        assert_eq!(newer.merge(old).name, "new");
    }

    #[test]
    fn list_merge_is_commutative_on_equal_timestamps() {
        let a = List::new("a");
        let mut b = a.clone();
        b.name = "b".into();
        let mut c = a.clone();
        c.deleted = true;
        for (x, y) in [(&a, &b), (&a, &c), (&b, &c)] {
            assert_eq!(x.clone().merge(y.clone()), y.clone().merge(x.clone()));
        }
    }

    #[test]
    fn labels_default_empty_normalize_and_break_merge_ties() {
        let mut a = Task::new(INBOX, "bill");
        let mut json = serde_json::to_value(&a).unwrap();
        json.as_object_mut().unwrap().remove("labels");
        let old: Task = serde_json::from_value(json).unwrap();
        assert!(old.labels.is_empty());

        a.set_labels([
            "@Finance".into(),
            "urgent".into(),
            "finance".into(),
            " ".into(),
        ]);
        assert_eq!(a.labels, ["Finance", "urgent"]);
        let back: Task = serde_json::from_value(serde_json::to_value(&a).unwrap()).unwrap();
        assert_eq!(back, a);

        let mut b = a.clone();
        b.labels = vec!["work".into()];
        assert_eq!(a.clone().merge(b.clone()), b.merge(a));
    }

    #[test]
    fn list_parent_and_favorite_default_and_break_merge_ties() {
        let parent = List::new("Personal");
        let mut child = List::new("Bills");
        let mut json = serde_json::to_value(&child).unwrap();
        let obj = json.as_object_mut().unwrap();
        obj.remove("parent_id");
        obj.remove("favorite");
        obj.remove("order");
        let old: List = serde_json::from_value(json).unwrap();
        assert_eq!((old.parent_id, old.favorite, old.order), (None, false, 0));

        child.parent_id = Some(parent.id);
        child.favorite = true;
        child.order = 20;
        let back: List = serde_json::from_value(serde_json::to_value(&child).unwrap()).unwrap();
        assert_eq!(back, child);

        let mut other = child.clone();
        other.favorite = false;
        assert_eq!(
            child.clone().merge(other.clone()),
            other.merge(child.clone())
        );

        let mut reordered = child.clone();
        reordered.order = 10;
        assert_eq!(
            child.clone().merge(reordered.clone()),
            reordered.merge(child)
        );
    }

    #[test]
    fn snapshot_json_roundtrip() {
        let snap = Snapshot {
            tasks: vec![Task::new(INBOX, "milk")],
            lists: vec![List::new("Home")],
        };
        let back: Snapshot = serde_json::from_str(&serde_json::to_string(&snap).unwrap()).unwrap();
        assert_eq!(snap, back);
    }
}
