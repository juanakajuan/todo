# Display menu

The toolbar's Display button, at the right end of the bar, opens a menu that sets how the current view sorts, groups and filters its tasks. A pick applies at once and the menu stays open. A click outside the menu or `esc` closes it. Each view keeps its own options on this device, in the local `settings` table. They do not sync.

## Sub-features

- Sort by: Smart (the default: undone first, then due, undated last, then title), Due date, Title (case ignored), Date added (oldest first; tasks from before `created_at` count as the oldest).
- Group by: a list view offers None or Due date (Overdue, Today, Tomorrow, Later, No date, Completed). Today offers None or List (Inbox, then the lists in sidebar order).
- Show completed: on by default in a list view and off in Today. In Today it adds the done tasks due up to today that were checked off today.

## How to get to it (user POV)

Click the Display button (three lines of falling width) at the top right of the window. Click a row to choose it.

## Driving it with verify.sh

1. In Inbox, add some tasks and give them dues with `d`. Check one off with `space`.
2. `$V click 768 104` opens the menu. `$V shot display-menu`.
3. The rows, in the default 900x700 screen: Smart (640, 173), Due date (640, 203), Title (640, 234), Date added (640, 265), group None (640, 327), group Due date or List (640, 357), Show completed (660, 397).
4. After each pick, `$V shot` and check the store: `$V sql "select key, value from settings"` shows `display:<list id>|sort=...;group=...;completed=...`.

## Gotchas

- The row positions move when the window size changes. Check them against a fresh `shot`.
- The settings rows are local only. `$V remote` never shows them.
