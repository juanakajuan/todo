# Today

Today is a built-in view, first in the sidebar and current at launch. It shows every live, undone task due today or earlier, from every list (Inbox and tasks whose list is missing included). Its icon is a calendar page with today's day number: red (`danger`) while a task is overdue, else blue (the accent). The heading is the icon, `Today`, and a muted `✓ N tasks` line.

## Sub-features

- `today-filter` shows tasks due today or overdue, not future, undated, done or deleted ones. The count matches the tray count.
- `today-add` puts a task added in Today in Inbox, due today.
- `today-fixed` Today cannot be renamed or deleted.
- `today-rollover` the view recomputes on the 60 s notification tick, so it rolls over at midnight.

## How to get to it (user POV)

- Launch the app, or press `ctrl+1` in browsing mode, or click the first sidebar entry.

## Driving it with verify.sh

Preconditions:

- Baseline state (the app is on Today). `$V doctor` is all `ok`.

- **Add.** Run `$V key ctrl+n`, `$V type "Call mom"`, `$V key enter`, `$V key esc`. `$V shot today-add` shows the row with a blue `Today` label and `✓ 1 task`. `$V tasks` shows the Inbox list id and today's date.
- **Overdue and future.** Run `$V key ctrl+2`, add `Pay rent` with due `2026-12-01` and `Book flights` with due `fri` (see `due-dates.md`), then `$V key ctrl+1`. `$V shot today-overdue` shows `Pay rent` first in red, then `Call mom`, `✓ 2 tasks`, and a red calendar icon. `Book flights` is not shown.
- **Complete.** Run `$V key j`, `$V key space`. The row leaves the view and the count drops by one.
- **Fixed.** Run `$V key ctrl+r` and `$V key ctrl+shift+backspace`. Nothing changes.

## Gotchas

- The day number and "today" come from the wall clock. Midnight rollover is covered by `today_rolls_over_at_midnight_on_the_hub_tick` in `crates/desktop/src/tests.rs`.
