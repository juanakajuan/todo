use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use todo_core::Task;

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY,
                updated_at TEXT NOT NULL,
                body TEXT NOT NULL
            );",
        )?;
        Ok(Self { conn })
    }

    /// Every task, tombstones included.
    pub fn all(&self) -> rusqlite::Result<Vec<Task>> {
        let mut stmt = self.conn.prepare("SELECT body FROM tasks")?;
        let bodies = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut tasks = Vec::new();
        for body in bodies {
            tasks.push(from_json(&body?)?);
        }
        Ok(tasks)
    }

    /// Merges each task into its stored row in one transaction. Idempotent.
    pub fn merge_in(&mut self, tasks: impl IntoIterator<Item = Task>) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        for incoming in tasks {
            let id = incoming.id.0.to_string();
            let existing: Option<String> = tx
                .query_row("SELECT body FROM tasks WHERE id = ?1", [&id], |r| r.get(0))
                .optional()?;
            let merged = match existing {
                Some(body) => from_json(&body)?.merge(incoming),
                None => incoming,
            };
            tx.execute(
                "INSERT INTO tasks (id, updated_at, body) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET updated_at = ?2, body = ?3",
                params![id, merged.updated_at.to_rfc3339(), to_json(&merged)?],
            )?;
        }
        tx.commit()
    }
}

fn from_json(body: &str) -> rusqlite::Result<Task> {
    serde_json::from_str(body).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
    })
}

fn to_json(task: &Task) -> rusqlite::Result<String> {
    serde_json::to_string(task).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use todo_core::ListId;
    use uuid::Uuid;

    fn base() -> Task {
        Task::new(ListId(Uuid::new_v4()), "base")
    }

    fn edited(t: &Task, title: &str, secs: i64) -> Task {
        let mut n = t.clone();
        n.title = title.into();
        n.updated_at = t.updated_at + Duration::seconds(secs);
        n
    }

    fn only(store: &Store) -> Task {
        let mut all = store.all().unwrap();
        assert_eq!(all.len(), 1);
        all.remove(0)
    }

    #[test]
    fn newer_edit_wins_in_either_order() {
        let old = base();
        let new = edited(&old, "new", 1);
        for batch in [
            vec![old.clone(), new.clone()],
            vec![new.clone(), old.clone()],
        ] {
            let mut store = Store::open_in_memory().unwrap();
            store.merge_in(batch).unwrap();
            assert_eq!(only(&store).title, "new");
        }
    }

    #[test]
    fn newer_tombstone_replaces_live_task_and_older_edit_does_not_resurrect() {
        let live = base();
        let mut tomb = edited(&live, "base", 2);
        tomb.deleted = true;
        let older_edit = edited(&live, "stale", 1);

        let mut store = Store::open_in_memory().unwrap();
        store.merge_in([live]).unwrap();
        store.merge_in([tomb]).unwrap();
        assert!(only(&store).deleted);
        store.merge_in([older_edit]).unwrap();
        let t = only(&store);
        assert!(t.deleted);
        assert_eq!(t.title, "base");
    }

    #[test]
    fn applying_same_batch_twice_changes_nothing() {
        let a = base();
        let b = edited(&base(), "b", 1);
        let mut store = Store::open_in_memory().unwrap();
        store.merge_in([a.clone(), b.clone()]).unwrap();
        let sorted = |s: &Store| {
            let mut v = s.all().unwrap();
            v.sort_by_key(|t| t.id.0);
            v
        };
        let once = sorted(&store);
        store.merge_in([a, b]).unwrap();
        assert_eq!(sorted(&store), once);
    }
}
