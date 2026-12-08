# Notifications

From 09:00 local time, the app announces each live, undone task that is due today or overdue. A task with a due time is announced at that time instead, at any hour. With 1 to 3 such tasks, it sends one notification each (title, then `<list> · due today`, `due 3:42 PM` or `overdue`). With more, it sends one summary (`N tasks due`). Each (task, due) pair is announced once per device, so a new due date or time announces the task again. The `notified` table keys a timed due as `2026-12-08 15:42`.

## Sub-features

- `notify-individual` sends one notification per task for 1 to 3 pending tasks.
- `notify-summary` sends one `N tasks due` notification for 4 or more.
- `notify-once` does not repeat the same (task, due date) pair.
- `notify-rearm` announces again after the due date changes.
- `notify-hour` sends nothing before 09:00.

## How to get to it (user POV)

- There is no control. Give a task a due date of today or earlier, then wait. The app checks at startup and every 60 s.

## Driving it with verify.sh

Preconditions:

- The local time is 09:00 or later. If it is not, report `notify-*` as not verified, because the app reads the real clock.
- Baseline state, then one Inbox task with due `today` (see `due-dates.md`).

- **Individual.** Wait for the call: `timeout 90 bash -c 'until grep -q member=Notify target/verify/main/latest/notifications.log; do sleep 2; done'`. The log shows `member=Notify` with the strings `Buy milk: 2L` and `Inbox · due today`. `$V sql "select * from notified"` has one row: the task id and today's date.
- **Once.** Wait another 70 s. `grep -c member=Notify target/verify/main/latest/notifications.log` is still 1.
- **Re-arm.** Set the due date to `2026-01-01`. Within 70 s, a second `Notify` call shows `Inbox · overdue`, and `notified` has a second row for the new date.
- **Summary.** Add 4 tasks due `today` within one 60 s window. One `Notify` shows `4 tasks due` with the body `4 due today`.

## Gotchas

- The private D-Bus session has no notification daemon. `dbus-monitor` records the `Notify` call, which is the proof. Nothing shows on screen or on the user's desktop.
- The `notified` table is local only and is not synced. A fresh `up` starts with it empty.
- Tasks that arrive in one 60 s window are grouped. Tasks that arrive in separate windows give separate notifications, so the summary journey must add its tasks quickly.
