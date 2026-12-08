use std::cmp::Ordering;

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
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
    /// Last-write-wins sync compares this; deletions are tombstones so they sync too.
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
}

impl Task {
    pub fn new(list_id: ListId, title: impl Into<String>) -> Self {
        Self {
            id: TaskId(Uuid::new_v4()),
            list_id,
            title: title.into(),
            notes: String::new(),
            due: None,
            due_time: None,
            priority: Priority::None,
            done: false,
            updated_at: Utc::now(),
            deleted: false,
        }
    }

    pub fn due_at(&self) -> Option<Due> {
        self.due.map(|date| Due {
            date,
            time: self.due_time,
        })
    }

    /// Sets both `due` and `due_time`, so a time never outlives its date.
    pub fn set_due(&mut self, due: Option<Due>) {
        self.due = due.map(|d| d.date);
        self.due_time = due.and_then(|d| d.time);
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
        )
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

/// A named list. `INBOX` is not a `List`; see its docs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct List {
    pub id: ListId,
    pub name: String,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
}

impl List {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: ListId(Uuid::new_v4()),
            name: name.into(),
            updated_at: Utc::now(),
            deleted: false,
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
        (self.updated_at, self.deleted, &self.name)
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
    fn json_roundtrip() {
        let t = Task::new(ListId(Uuid::new_v4()), "milk");
        let back: Task = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(t, back);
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
    fn snapshot_json_roundtrip() {
        let snap = Snapshot {
            tasks: vec![Task::new(INBOX, "milk")],
            lists: vec![List::new("Home")],
        };
        let back: Snapshot = serde_json::from_str(&serde_json::to_string(&snap).unwrap()).unwrap();
        assert_eq!(snap, back);
    }
}
