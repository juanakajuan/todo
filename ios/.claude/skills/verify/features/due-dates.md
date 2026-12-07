# Due dates

A due date is a calendar day. The user sets it from a task's trailing swipe (`Due`, then Today, Tomorrow, Next Week or a picked date) or from the edit sheet's "Due Date" toggle, and clears it with `Clear`. Each row shows a label under the title: overdue in red, today in the accent blue, later dates muted. Undated tasks sort last.

## Sub-features

- Due sheet: `button:Today`, `button:Tomorrow`, `button:Next Week`, `button:Pick Date…` then `button:Set Date`, and `button:Clear` (only shown when a date is set).
- Edit sheet: the `Due Date` toggle and the date picker, then `Save`.
- The label text and its color, and the sort order.

## How to get to it (user POV)

In a task list, swipe a task left and tap the orange `Due` action. Or tap the task and use the edit sheet.

## Driving it with verify-ios.sh

```bash
$V tap cell:Inbox; $V type id:quickAdd 'Water plants\n'
$V reveal 'cell:Water plants' trailing; $V tap button:Due; $V tap button:Today
$V wait sb:Allow 15; $V tap sb:Allow    # the first due date asks for notifications (see reminders.md)
$V shot due-today
$V tasks            # Water plants|0|0|2026-12-07|none|...
$V reveal 'cell:Water plants' trailing; $V tap button:Due; $V tap button:Clear
$V tasks            # the due column is empty again
```

Proven 2026-12-07: Today from the Due sheet, stored as `2026-12-07`. Clear, the edit sheet and the labels are not run yet.

## Gotchas

- The first due date on a live task brings up SpringBoard's notification alert, sometimes seconds later. Handle it before the next tap, or later taps can miss.
- "Today" is the Mac's date. To check overdue labels, seed an earlier date through the scratch server (`sync.md`).
