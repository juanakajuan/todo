# Due dates

A due date is a calendar day with an optional time of day. The Due sheet (a task's trailing swipe, `Due`) and the Edit sheet show the same picker (`DuePicker.swift`): Today, Tomorrow, Next Week, No Due Date (only when a date is set), a `Time` toggle with a time picker (only when a date is set), and a graphical calendar that applies a day on tap. Each row shows a label under the title: overdue in red, today in the accent blue, later dates muted. A timed task shows `4 PM` today or `Tomorrow 4 PM` later, and turns red when the time passes. Undated tasks sort last; within a day, timed tasks sort first.

## Sub-features

- Due sheet: `button:Today`, `button:Tomorrow`, `button:Next Week`, `button:No Due Date`, or a day in `id:dueCalendar` (`swipe id:dueCalendar up` first at the medium detent). Each applies at once and closes the sheet. A day keeps the time already set.
- Time: `tap switch:dueTimeToggle` turns a time on at the next whole hour and shows `id:dueTime`. It applies at once and keeps the sheet open; `button:Done` closes it.
- Edit sheet: the same controls below Priority, then `Save`. The chosen preset shows a checkmark.
- The label text and its color, and the sort order.

## How to get to it (user POV)

In a task list, swipe a task left and tap the orange `Due` action. Or tap the task and use the edit sheet.

## Driving it with verify-ios.sh

```bash
$V tap cell:Inbox; $V tap id:addTask; $V type id:quickAdd 'Water plants\n'
$V reveal 'cell:Water plants' trailing; $V tap button:Due; $V tap button:Today
$V wait sb:Allow 15; $V tap sb:Allow    # the first due date asks for notifications (see reminders.md)
$V shot due-today
$V tasks            # Water plants|0|0|2026-12-07|none|...
$V reveal 'cell:Water plants' trailing; $V tap button:Due; $V tap 'button:No Due Date'
$V tasks            # the due column is empty again
```

Proven 2026-12-07: Today from the Due sheet, stored as `2026-12-07`. Also (#7): a calendar tap in the Due sheet stored `2026-12-21` and closed the sheet; Edit sheet Tomorrow then Save stored `2026-12-08`; No Due Date then Save cleared it. The labels are not run yet.

Proven 2026-12-08 (#24): `switch:dueTimeToggle` on a task due today stored `ZDUETIMETEXT` `16:00:00` and the row showed `4 PM`; two tasks due tomorrow at 4 PM sorted before an untimed one. `$V tasks` does not show the time: use `$V sql "select ZTITLE, ZDUETEXT, ZDUETIMETEXT from ZTASKITEM"`.

## Gotchas

- A row under the keyboard can't be revealed. `relaunch`, then `tap cell:Inbox`, to start with the keyboard down.

- The first due date on a live task brings up SpringBoard's notification alert, sometimes seconds later. Handle it before the next tap, or later taps can miss.
- "Today" is the Mac's date. To check overdue labels, seed an earlier date through the scratch server (`sync.md`).
