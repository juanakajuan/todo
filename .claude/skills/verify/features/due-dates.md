# Due dates

A user gives a task a due date, with an optional time of day, with a short typed phrase. Each row shows a label at the right: overdue in red, today in blue, later in grey. A timed task shows its time (`3:42 PM` today, `Fri 1 PM` later) and turns red when the time passes, without a key press. Dated tasks sort before undated ones; within a day, timed tasks come first in time order.

## Sub-features

- `due-set` sets a due date from `today` (`tod`), `tomorrow` (`tmr`, `tom`), a weekday (`fri` or `friday`, always the next one after today), `+3` or `3d`, `2w`, `12/24` (the next such date, today included), or `2026-12-24`.
- `due-time` adds a time after the date: `today 1pm`, `tmr 13:00`, `fri 9:30 am`. A time alone (`1pm`) means today. A bare number is not a time.
- `due-error` keeps the input open with a red hint when the phrase does not parse.
- `due-clear` clears the date when the input is submitted empty.
- `due-label` shows the label with its urgency color.
- `due-repeat` repeats the task with a leading `every` rule: `every day`, `every 2 days`, `every mon,thu`, `every week`, `every month`, `every 15th`, each with an optional date and time after it. The row shows a green repeat icon after the label. `space` on a repeating task keeps it undone and moves `due` to the next occurrence after both today and the old date.
- `due-sort` sorts tasks by (done, undated last, due, title), where a timed due sorts before an untimed one on the same day.

## How to get to it (user POV)

- Select a task in browsing mode and press `d`. An inline input opens at the right of the row. It holds the task's due date in ISO form (`2026-12-08 15:42` with a time, `every 2 days 2026-12-08` with a repeat), or nothing if the task has none. `enter` saves. `esc` or clicking away cancels.

## Driving it with verify.sh

Preconditions:

- One task in Inbox (add it as in `tasks.md`), then `$V key esc` and `$V key j` so it is selected.

- **Error state.** Run `$V key d`, `$V type "nope"`, `$V key enter`. `$V shot due-error` shows `nope` and the red text that starts `Try today, tmr, fri, +3, 2w, 12/24 or 2026-12-24, then 1pm or 13:00`. `$V tasks` shows an empty `due`.
- **Set today.** In the same input, run `$V key ctrl+a`, `$V type "today"`, `$V key enter`. `$V shot due-today` shows a blue `Today` label. `$V tasks` shows today's ISO date (`date +%F`).
- **Later and overdue.** Set `+3` on one task and `2026-01-01` on another. The `+3` label is grey. The past date's label is red. Each `due` in `$V tasks` matches.
- **Time.** Set `today H:MMpm` two minutes from now. The label is blue `H:MM PM`. `$V sql "select json_extract(body,'$.due_time') from tasks"` shows `HH:MM:00`. Within 60 s after the time, the label turns red `Overdue · H:MM PM`. Proven 2026-12-08 with `today 3:42pm`.
- **Repeat.** Set `every day 9am`. The row shows the blue `9 AM` label and a green repeat icon. `$V sql "select json_extract(body,'$.repeat') from tasks"` shows `days:1`. `$V key space`: the task stays undone, the label reads `Tomorrow 9 AM`, and `due` in `$V tasks` is tomorrow. Not yet driven in KWin; `cargo test -p desktop` covers it with simulated keys.
- **Sort.** With a dated and an undated task, the dated one is first in the `shot`, whatever the titles.
- **Clear.** Run `$V key d`, `$V key ctrl+a`, `$V key backspace`, `$V key enter`. The label goes away and `due` is empty.

## Gotchas

- The input opens with the task's current due date in it (empty for an undated task). Typing adds to that text, so send `ctrl+a` first to replace it.
- Losing focus cancels a due edit without saving. A title edit does the opposite: it saves on blur.
- "Today" is the real local date of the machine. A test near midnight can see the label change.
- A done task's label is always grey, whatever the date.
