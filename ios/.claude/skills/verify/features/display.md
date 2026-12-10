# Display menu

The Display button in a task list's navigation bar (`id:display`) opens a menu that sets how that screen sorts, groups and filters its tasks. Each screen keeps its own options on this device, in UserDefaults under `display:today` or `display:<list id>`. They do not sync.

## Sub-features

- Sort By (a submenu): Smart (the default), Due Date, Title, Date Added.
- Group By (a submenu): a list offers None or Due Date (Overdue, Today, Tomorrow, Later, No Date, Completed). Today offers None or List. Grouped, each group is its own section with a title, and the Add task row has a section of its own.
- Show Completed: on by default in a list and off in Today.

## How to get to it (user POV)

Open a list or Today, tap the Display button at the top right, then a submenu or the toggle.

## Driving it with verify-ios.sh

1. In Inbox, add tasks with `id:addTask`, set a due with `reveal cell:<title> trailing` and `button:Due`, and check one off.
2. `$V tap id:display`, then `$V tap "button:Sort By"` and `$V tap button:Title`.
3. `$V tap id:display`, `$V tap "button:Group By"`, `$V tap "button:Due Date"`. The section titles have `id:sectionHeading`.
4. `$V tap id:display`, `$V tap "button:Show Completed"`.
5. `$V shot` after each step, and `$V defaults | grep display` for the stored value.

## Gotchas

- The menu closes after each pick. Open it again before the next one.
- `button:Due Date` matches only inside the open Group By or Sort By submenu, so open the submenu first.
