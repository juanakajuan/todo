use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TaskId(pub Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ListId(pub Uuid);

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

    /// Keeps whichever version was written last.
    pub fn merge(self, other: Task) -> Task {
        if other.updated_at > self.updated_at { other } else { self }
    }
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
    fn json_roundtrip() {
        let t = Task::new(ListId(Uuid::new_v4()), "milk");
        let back: Task = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(t, back);
    }
}
