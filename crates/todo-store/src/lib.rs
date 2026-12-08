use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Serialize, de::DeserializeOwned};
use todo_core::{Due, List, Snapshot, Task, TaskId};

/// A synced row type. Every record lives in its own `(id, updated_at, body)` table.
pub trait Record: Serialize + DeserializeOwned {
    const TABLE: &'static str;
    fn id(&self) -> String;
    fn updated_at(&self) -> DateTime<Utc>;
    fn merge(self, other: Self) -> Self;
}

impl Record for Task {
    const TABLE: &'static str = "tasks";
    fn id(&self) -> String {
        self.id.0.to_string()
    }
    fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }
    fn merge(self, other: Self) -> Self {
        Task::merge(self, other)
    }
}

impl Record for List {
    const TABLE: &'static str = "lists";
    fn id(&self) -> String {
        self.id.0.to_string()
    }
    fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }
    fn merge(self, other: Self) -> Self {
        List::merge(self, other)
    }
}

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
        for table in [Task::TABLE, List::TABLE] {
            conn.execute_batch(&format!(
                "CREATE TABLE IF NOT EXISTS {table} (
                    id TEXT PRIMARY KEY,
                    updated_at TEXT NOT NULL,
                    body TEXT NOT NULL
                );"
            ))?;
        }
        // Local to this device and deliberately not part of `Snapshot`: each device notifies on its own.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS notified (
                task_id TEXT NOT NULL,
                due TEXT NOT NULL,
                PRIMARY KEY (task_id, due)
            );
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )?;
        Ok(Self { conn })
    }

    /// A device-local preference, such as a hidden sidebar. Not part of `Snapshot`.
    pub fn setting(&self, key: &str) -> rusqlite::Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// True only the first time a (task, due) pair is marked, so each pair notifies once.
    /// A date-only due keeps the plain date key that rows written before due times use.
    pub fn mark_notified(&self, task: TaskId, due: Due) -> rusqlite::Result<bool> {
        let key = match due.time {
            None => due.date.to_string(),
            Some(time) => format!("{} {}", due.date, time.format("%H:%M")),
        };
        let inserted = self.conn.execute(
            "INSERT OR IGNORE INTO notified (task_id, due) VALUES (?1, ?2)",
            params![task.0.to_string(), key],
        )?;
        Ok(inserted == 1)
    }

    /// Every row of one kind, tombstones included.
    pub fn all<T: Record>(&self) -> rusqlite::Result<Vec<T>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT body FROM {}", T::TABLE))?;
        let bodies = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut rows = Vec::new();
        for body in bodies {
            rows.push(from_json(&body?)?);
        }
        Ok(rows)
    }

    /// Merges each record into its stored row in one transaction. Idempotent.
    pub fn merge_in<T: Record>(
        &mut self,
        records: impl IntoIterator<Item = T>,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        merge_rows(&tx, records)?;
        tx.commit()
    }

    pub fn snapshot(&self) -> rusqlite::Result<Snapshot> {
        Ok(Snapshot {
            tasks: self.all()?,
            lists: self.all()?,
        })
    }

    /// Merges both tables in one transaction, so a reader never sees tasks without their lists.
    pub fn merge_snapshot(&mut self, snapshot: Snapshot) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        merge_rows(&tx, snapshot.tasks)?;
        merge_rows(&tx, snapshot.lists)?;
        tx.commit()
    }
}

fn merge_rows<T: Record>(
    tx: &Transaction,
    records: impl IntoIterator<Item = T>,
) -> rusqlite::Result<()> {
    let table = T::TABLE;
    for incoming in records {
        let id = incoming.id();
        let existing: Option<String> = tx
            .query_row(
                &format!("SELECT body FROM {table} WHERE id = ?1"),
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        let merged = match existing {
            Some(body) => from_json::<T>(&body)?.merge(incoming),
            None => incoming,
        };
        tx.execute(
            &format!(
                "INSERT INTO {table} (id, updated_at, body) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET updated_at = ?2, body = ?3"
            ),
            params![id, merged.updated_at().to_rfc3339(), to_json(&merged)?],
        )?;
    }
    Ok(())
}

fn from_json<T: Record>(body: &str) -> rusqlite::Result<T> {
    serde_json::from_str(body).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
    })
}

fn to_json<T: Record>(record: &T) -> rusqlite::Result<String> {
    serde_json::to_string(record).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use chrono::NaiveDate;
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

    fn renamed(l: &List, name: &str, secs: i64) -> List {
        let mut n = l.clone();
        n.name = name.into();
        n.updated_at = l.updated_at + Duration::seconds(secs);
        n
    }

    fn only<T: Record>(store: &Store) -> T {
        let mut all = store.all::<T>().unwrap();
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
            assert_eq!(only::<Task>(&store).title, "new");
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
        assert!(only::<Task>(&store).deleted);
        store.merge_in([older_edit]).unwrap();
        let t = only::<Task>(&store);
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
            let mut v = s.all::<Task>().unwrap();
            v.sort_by_key(|t| t.id.0);
            v
        };
        let once = sorted(&store);
        store.merge_in([a, b]).unwrap();
        assert_eq!(sorted(&store), once);
    }

    #[test]
    fn newer_list_rename_wins_in_either_order() {
        let old = List::new("old");
        let new = renamed(&old, "new", 1);
        for batch in [
            vec![old.clone(), new.clone()],
            vec![new.clone(), old.clone()],
        ] {
            let mut store = Store::open_in_memory().unwrap();
            store.merge_in(batch).unwrap();
            assert_eq!(only::<List>(&store).name, "new");
        }
    }

    #[test]
    fn older_list_rename_does_not_resurrect_a_tombstone() {
        let live = List::new("home");
        let mut tomb = renamed(&live, "home", 2);
        tomb.deleted = true;
        let stale = renamed(&live, "stale", 1);

        let mut store = Store::open_in_memory().unwrap();
        store.merge_in([live, tomb]).unwrap();
        store.merge_in([stale]).unwrap();
        let l = only::<List>(&store);
        assert!(l.deleted);
        assert_eq!(l.name, "home");
    }

    #[test]
    fn merging_a_snapshot_twice_changes_nothing() {
        let list = List::new("home");
        let snap = Snapshot {
            tasks: vec![Task::new(list.id, "milk")],
            lists: vec![list],
        };
        let mut store = Store::open_in_memory().unwrap();
        store.merge_snapshot(snap.clone()).unwrap();
        let once = store.snapshot().unwrap();
        assert_eq!(once, snap);
        store.merge_snapshot(snap).unwrap();
        assert_eq!(store.snapshot().unwrap(), once);
    }

    #[test]
    fn tasks_and_lists_do_not_share_rows() {
        let mut store = Store::open_in_memory().unwrap();
        store.merge_in([List::new("a")]).unwrap();
        assert_eq!(store.all::<Task>().unwrap(), Vec::<Task>::new());
    }

    #[test]
    fn mark_notified_is_true_once_per_task_and_due_date() {
        let store = Store::open_in_memory().unwrap();
        let task = base().id;
        let date = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let day = Due::on(date);
        assert!(store.mark_notified(task, day).unwrap());
        assert!(!store.mark_notified(task, day).unwrap());
        assert!(
            store
                .mark_notified(task, Due::on(date.succ_opt().unwrap()))
                .unwrap()
        );
        assert!(store.mark_notified(base().id, day).unwrap());
    }

    #[test]
    fn a_new_due_time_rearms_the_notification() {
        let store = Store::open_in_memory().unwrap();
        let task = base().id;
        let date = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let at = |h| Due::at(date, chrono::NaiveTime::from_hms_opt(h, 0, 0).unwrap());
        assert!(store.mark_notified(task, Due::on(date)).unwrap());
        assert!(store.mark_notified(task, at(13)).unwrap());
        assert!(!store.mark_notified(task, at(13)).unwrap());
        assert!(store.mark_notified(task, at(14)).unwrap());
    }

    #[test]
    fn notified_survives_reopening_and_stays_out_of_the_snapshot() {
        let dir = std::env::temp_dir().join(format!("todo-notified-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("db.sqlite");
        let task = base().id;
        let day = Due::on(NaiveDate::from_ymd_opt(2026, 12, 5).unwrap());
        assert!(
            Store::open(&path)
                .unwrap()
                .mark_notified(task, day)
                .unwrap()
        );
        let store = Store::open(&path).unwrap();
        assert!(!store.mark_notified(task, day).unwrap());
        assert_eq!(store.snapshot().unwrap(), Snapshot::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn settings_survive_reopening_and_stay_out_of_the_snapshot() {
        let dir = std::env::temp_dir().join(format!("todo-settings-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("db.sqlite");
        {
            let store = Store::open(&path).unwrap();
            assert_eq!(store.setting("k").unwrap(), None);
            store.set_setting("k", "1").unwrap();
            store.set_setting("k", "2").unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.setting("k").unwrap().as_deref(), Some("2"));
        assert_eq!(store.snapshot().unwrap(), Snapshot::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
