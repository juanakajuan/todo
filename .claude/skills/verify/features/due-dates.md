# Due dates

A user gives a task a due date (date only) with a short typed phrase. Each row shows a label at the right: overdue in red, today in blue, later in grey. Dated tasks sort before undated ones.

## Sub-features

- `due-set` sets a due date from `today` (`tod`), `tomorrow` (`tmr`, `tom`), a weekday (`fri` or `friday`, always the next one after today), `+3` or `3d`, `2w`, `12/24` (the next such date, today included), or `2026-12-24`.
- `due-error` keeps the input open with a red hint when the phrase does not parse.
- `due-clear` clears the date when the input is submitted empty.
- `due-label` shows the label with its urgency color.
- `due-sort` sorts tasks by (done, undated last, due, title).

## How to get to it (user POV)

- Select a task in browsing mode and press `d`. An inline input opens at the right of the row. It holds the task's due date in ISO form, or nothing if the task has none. `enter` saves. `esc` or clicking away cancels.

## Driving it with verify.sh

Preconditions:

- One task in Inbox (add it as in `tasks.md`), then `$V key esc` and `$V key j` so it is selected.

- **Error state.** Run `$V key d`, `$V type "nope"`, `$V key enter`. `$V shot due-error` shows `nope` and the red text `Try today, tmr, fri, +3, 2w, 12/24 or 2026-12-24`. `$V tasks` shows an empty `due`.
- **Set today.** In the same input, run `$V key ctrl+a`, `$V type "today"`, `$V key enter`. `$V shot due-today` shows a blue `Today` label. `$V tasks` shows today's ISO date (`date +%F`).
- **Later and overdue.** Set `+3` on one task and `2026-01-01` on another. The `+3` label is grey. The past date's label is red. Each `due` in `$V tasks` matches.
- **Sort.** With a dated and an undated task, the dated one is first in the `shot`, whatever the titles.
- **Clear.** Run `$V key d`, `$V key ctrl+a`, `$V key backspace`, `$V key enter`. The label goes away and `due` is empty.

## Gotchas

- The input opens with the task's current due date in it (empty for an undated task). Typing adds to that text, so send `ctrl+a` first to replace it.
- Losing focus cancels a due edit without saving. A title edit does the opposite: it saves on blur.
- "Today" is the real local date of the machine. A test near midnight can see the label change.
- A done task's label is always grey, whatever the date.
