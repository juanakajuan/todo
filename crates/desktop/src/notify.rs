use chrono::{NaiveDate, NaiveDateTime, Timelike};
use todo_core::{Due, Task, TaskId};

use crate::due::time_label;

/// Local hour from which a date-only task due today (or earlier) is announced.
/// A timed task is announced at its time instead.
pub const NOTIFY_HOUR: u32 = 9;
/// More pending tasks than this collapse into one summary notification.
pub const MAX_INDIVIDUAL: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

/// The bundle id of `Todo.app`, which macOS shows as the sender of each notification.
#[cfg(target_os = "macos")]
const BUNDLE_ID: &str = "com.juanakajuan.todo";

/// Whether `exe` is `<name>.app/Contents/MacOS/<exe>`, the layout `packaging/macos/bundle` builds.
#[cfg(any(target_os = "macos", test))]
fn in_app_bundle(exe: &std::path::Path) -> bool {
    let mut parents = exe.ancestors().skip(1);
    parents
        .next()
        .is_some_and(|dir| dir.ends_with("Contents/MacOS"))
        && parents
            .nth(1)
            .is_some_and(|app| app.extension().is_some_and(|ext| ext == "app"))
}

/// Without this, macOS attributes our notifications to Finder. The id is only known to
/// `LaunchServices` when we run from the bundle, and the call can be made once, so a bare
/// `cargo run` binary skips it.
#[cfg(target_os = "macos")]
pub fn use_bundle_identity() {
    let bundled = std::env::current_exe().is_ok_and(|exe| in_app_bundle(&exe));
    if bundled && let Err(err) = notify_rust::set_application(BUNDLE_ID) {
        eprintln!("notifications: could not claim {BUNDLE_ID}: {err}");
    }
}

impl Notice {
    pub fn send(&self) -> Result<(), notify_rust::error::Error> {
        notify_rust::Notification::new()
            .summary(&self.title)
            .body(&self.body)
            .show()
            .map(|_| ())
    }
}

/// Live, undone and due today or earlier: the tray count, the notifications and the Today view.
pub fn is_due(task: &Task, today: NaiveDate) -> bool {
    !task.done && !task.deleted && task.due.is_some_and(|due| due <= today)
}

/// How many live, undone tasks are due today or overdue. The tray shows it.
pub fn due_count(tasks: &[Task], today: NaiveDate) -> usize {
    tasks.iter().filter(|t| is_due(t, today)).count()
}

/// A timed due is announced once its time comes. A date-only one is announced from
/// `NOTIFY_HOUR` on any day from its date on, so nothing wakes anyone at night.
fn is_announced(due: Due, now: NaiveDateTime) -> bool {
    match due.time {
        Some(time) => due.date.and_time(time) <= now,
        None => due.date <= now.date() && now.hour() >= NOTIFY_HOUR,
    }
}

/// Live, undone tasks whose due `is_announced`, whose (task, due) pair `is_new`
/// accepts. `is_new` is called at most once per candidate and may record the pair, so it
/// only sees tasks that would otherwise be announced.
pub fn notifiable(
    tasks: &[Task],
    now: NaiveDateTime,
    mut is_new: impl FnMut(TaskId, Due) -> bool,
) -> Vec<&Task> {
    tasks
        .iter()
        .filter(|t| !t.done && !t.deleted)
        .filter_map(|t| t.due_at().map(|due| (t, due)))
        .filter(|(_, due)| is_announced(*due, now))
        .filter(|(t, due)| is_new(t.id, *due))
        .map(|(t, _)| t)
        .collect()
}

pub fn notices<'a>(
    pending: &[&Task],
    today: NaiveDate,
    list_name: impl Fn(&Task) -> &'a str,
) -> Vec<Notice> {
    let overdue = |t: &Task| t.due.is_some_and(|due| due < today);
    if pending.len() > MAX_INDIVIDUAL {
        let overdue_count = pending.iter().filter(|t| overdue(t)).count();
        let due_today = pending.len() - overdue_count;
        let body = [(due_today, "due today"), (overdue_count, "overdue")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, what)| format!("{n} {what}"))
            .collect::<Vec<_>>()
            .join(", ");
        return vec![Notice {
            title: format!("{} tasks due", pending.len()),
            body,
        }];
    }
    pending
        .iter()
        .map(|t| Notice {
            title: t.title.clone(),
            body: format!(
                "{} · {}",
                list_name(t),
                match t.due_time {
                    _ if overdue(t) => "overdue".to_owned(),
                    Some(time) => format!("due {}", time_label(time)),
                    None => "due today".to_owned(),
                }
            ),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use todo_core::INBOX;

    use super::*;

    #[test]
    fn only_executables_inside_an_app_bundle_use_the_bundle_identity() {
        use std::path::Path;
        assert!(in_app_bundle(Path::new(
            "/Users/me/Applications/Todo.app/Contents/MacOS/todo"
        )));
        assert!(!in_app_bundle(Path::new("/repo/target/debug/desktop")));
        assert!(!in_app_bundle(Path::new(
            "/x/Todo.app/Contents/Resources/todo"
        )));
        assert!(!in_app_bundle(Path::new("/x/Todo/Contents/MacOS/todo")));
    }

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
    }

    fn at(day: u32, hour: u32, min: u32) -> NaiveDateTime {
        d(day).and_hms_opt(hour, min, 0).unwrap()
    }

    fn task(title: &str, due: Option<NaiveDate>) -> Task {
        let mut t = Task::new(INBOX, title);
        t.due = due;
        t
    }

    fn titles(pending: &[&Task]) -> Vec<String> {
        pending.iter().map(|t| t.title.clone()).collect()
    }

    fn timed(title: &str, day: u32, hour: u32, min: u32) -> Task {
        let mut t = Task::new(INBOX, title);
        t.set_due(Some(Due::at(d(day), at(day, hour, min).time())));
        t
    }

    fn all_new(_: TaskId, _: Due) -> bool {
        true
    }

    #[test]
    fn nothing_before_nine() {
        let tasks = [task("a", Some(d(5))), task("b", Some(d(1)))];
        assert_eq!(
            notifiable(&tasks, at(5, 8, 59), all_new),
            Vec::<&Task>::new()
        );
        assert_eq!(notifiable(&tasks, at(5, 9, 0), all_new).len(), 2);
        assert_eq!(notifiable(&tasks, at(5, 23, 30), all_new).len(), 2);
    }

    #[test]
    fn a_timed_task_notifies_at_its_time_not_at_nine() {
        let tasks = [timed("early", 5, 7, 30), timed("late", 5, 13, 0)];
        assert_eq!(
            titles(&notifiable(&tasks, at(5, 7, 29), all_new)),
            Vec::<String>::new()
        );
        assert_eq!(
            titles(&notifiable(&tasks, at(5, 7, 30), all_new)),
            ["early"]
        );
        assert_eq!(
            titles(&notifiable(&tasks, at(5, 12, 59), all_new)),
            ["early"]
        );
        assert_eq!(
            titles(&notifiable(&tasks, at(5, 13, 0), all_new)),
            ["early", "late"]
        );
        assert_eq!(
            titles(&notifiable(&tasks, at(4, 23, 0), all_new)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_timed_task_from_an_earlier_day_is_notifiable_at_any_hour() {
        let tasks = [
            timed("yesterday", 4, 22, 0),
            task("undated-time", Some(d(4))),
        ];
        assert_eq!(
            titles(&notifiable(&tasks, at(5, 1, 0), all_new)),
            ["yesterday"]
        );
    }

    #[test]
    fn a_new_due_time_rearms_the_notification() {
        let mut task = timed("a", 5, 10, 0);
        let mut seen = HashSet::new();
        let mut run = |t: &Task| {
            let tasks = [t.clone()];
            notifiable(&tasks, at(5, 20, 0), |id, due| seen.insert((id, due))).len()
        };
        assert_eq!(run(&task), 1);
        assert_eq!(run(&task), 0);
        task.due_time = Some(at(5, 11, 0).time());
        assert_eq!(run(&task), 1);
    }

    #[test]
    fn a_timed_notice_says_its_time() {
        let tasks = [timed("call", 5, 13, 30), timed("late", 4, 13, 0)];
        let pending: Vec<&Task> = tasks.iter().collect();
        let bodies: Vec<String> = notices(&pending, d(5), |_| "Inbox")
            .into_iter()
            .map(|n| n.body)
            .collect();
        assert_eq!(bodies, ["Inbox · due 1:30 PM", "Inbox · overdue"]);
    }

    #[test]
    fn due_today_and_overdue_undone_tasks_are_notifiable() {
        let tasks = [
            task("today", Some(d(5))),
            task("overdue", Some(d(2))),
            task("future", Some(d(6))),
            task("undated", None),
        ];
        assert_eq!(
            titles(&notifiable(&tasks, at(5, 10, 0), all_new)),
            ["today", "overdue"]
        );
    }

    #[test]
    fn due_count_covers_today_and_overdue_but_not_future_undated_done_or_deleted() {
        let mut done = task("done", Some(d(5)));
        done.done = true;
        let mut gone = task("gone", Some(d(5)));
        gone.deleted = true;
        let tasks = [
            task("today", Some(d(5))),
            task("overdue", Some(d(2))),
            task("future", Some(d(6))),
            task("undated", None),
            done,
            gone,
        ];
        assert_eq!(due_count(&tasks, d(5)), 2);
        assert_eq!(due_count(&tasks, d(1)), 0);
        assert_eq!(due_count(&[], d(5)), 0);
    }

    #[test]
    fn done_and_deleted_tasks_are_excluded() {
        let mut done = task("done", Some(d(5)));
        done.done = true;
        let mut gone = task("gone", Some(d(5)));
        gone.deleted = true;
        let tasks = [done, gone, task("live", Some(d(5)))];
        assert_eq!(titles(&notifiable(&tasks, at(5, 10, 0), all_new)), ["live"]);
    }

    #[test]
    fn a_pair_that_was_already_notified_is_excluded_until_the_due_date_changes() {
        let mut task = task("a", Some(d(5)));
        let mut seen = HashSet::new();
        let mut run = |t: &Task| {
            let tasks = [t.clone()];
            notifiable(&tasks, at(6, 10, 0), |id, due| seen.insert((id, due))).len()
        };
        assert_eq!(run(&task), 1);
        assert_eq!(run(&task), 0);
        task.due = Some(d(6));
        assert_eq!(run(&task), 1);
        assert_eq!(run(&task), 0);
    }

    #[test]
    fn is_new_is_not_asked_about_tasks_that_were_filtered_out() {
        let tasks = [task("future", Some(d(6))), task("undated", None)];
        let mut asked = 0;
        notifiable(&tasks, at(5, 10, 0), |_, _| {
            asked += 1;
            true
        });
        assert_eq!(asked, 0);
    }

    #[test]
    fn up_to_three_tasks_get_one_notification_each() {
        let tasks = [
            task("a", Some(d(5))),
            task("b", Some(d(4))),
            task("c", Some(d(5))),
        ];
        let pending: Vec<&Task> = tasks.iter().collect();
        let got = notices(&pending, d(5), |_| "Inbox");
        assert_eq!(
            got,
            [
                Notice {
                    title: "a".into(),
                    body: "Inbox · due today".into()
                },
                Notice {
                    title: "b".into(),
                    body: "Inbox · overdue".into()
                },
                Notice {
                    title: "c".into(),
                    body: "Inbox · due today".into()
                },
            ]
        );
    }

    #[test]
    fn more_than_three_collapse_into_one_summary() {
        let tasks = [
            task("a", Some(d(5))),
            task("b", Some(d(4))),
            task("c", Some(d(5))),
            task("d", Some(d(1))),
            task("e", Some(d(5))),
        ];
        let pending: Vec<&Task> = tasks.iter().collect();
        assert_eq!(
            notices(&pending, d(5), |_| "Inbox"),
            [Notice {
                title: "5 tasks due".into(),
                body: "3 due today, 2 overdue".into()
            }]
        );
        let overdue_only: Vec<&Task> = tasks[1..2].iter().chain(&tasks[3..4]).collect();
        assert_eq!(notices(&overdue_only, d(5), |_| "x").len(), 2);
        assert_eq!(notices(&[], d(5), |_| "x"), Vec::new());
    }
}
