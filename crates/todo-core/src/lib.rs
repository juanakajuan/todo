use chrono::{DateTime, NaiveDate, Utc};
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
            priority: Priority::None,
            done: false,
            updated_at: Utc::now(),
            deleted: false,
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
        )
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
