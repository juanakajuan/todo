# Lists

The sidebar shows Today and Inbox first, then the user's lists by name. A user creates a list, switches to it, adds tasks there, renames it, and deletes it together with its tasks.

## Sub-features

- `list-create` adds a list from the "New list" input at the bottom of the sidebar. Blank names are ignored.
- `list-switch` makes a sidebar entry current. The heading changes, new tasks go there, and only its tasks show.
- `list-rename` edits the current list's name in place. Inbox cannot be renamed.
- `list-delete` asks first, then deletes the current list and all its tasks, and returns to Inbox. Inbox cannot be deleted. The toolbar's `…` menu offers the same, plus "Sync now" and "Delete completed tasks".

## How to get to it (user POV)

- Press `ctrl+shift+n`, or click the "New list" input.
- Press `ctrl+1`..`ctrl+9` in browsing mode (1 is Today, 2 is Inbox), or click a sidebar entry.
- Press `ctrl+r` in browsing mode, or double-click the list in the sidebar.
- Press `ctrl+shift+backspace` in browsing mode.

## Driving it with verify.sh

Preconditions:

- Baseline state. `$V doctor` is all `ok`.

- **Create.** Run `$V key ctrl+shift+n`, `$V type "Home"`, `$V key enter`, `$V key esc`. `$V sql "select json_extract(body,'$.name'), id from lists"` shows `Home`. The sidebar shows `Today`, `Inbox`, `Home`, and `Home` is already the current list.
- **Switch and add.** Run `$V key ctrl+3`, `$V key ctrl+n`, `$V type "Fix sink"`, `$V key enter`, `$V key esc`. `$V shot list-home` shows the heading `Home` and the row `Fix sink`. `$V tasks` shows the Home list id on `Fix sink`. `$V key ctrl+2` returns to Inbox, and `Fix sink` is not there.
- **Switch with a click.** Run `$V click 200 188` (the 3rd sidebar entry). The heading reads `Home`.
- **Rename.** On Home, run `$V key ctrl+r`, `$V key ctrl+a`, `$V type "House"`, `$V key enter`. The sidebar, the heading, and the `lists` row all read `House`.
- **Rename with a double-click.** Run `$V click 200 188 2`. `$V shot` shows a caret in the sidebar entry. `$V key esc` cancels.
- **Inbox is fixed.** Run `$V key ctrl+2`, `$V key ctrl+r`, and `$V key ctrl+shift+backspace`. Nothing changes, and `$V sql "select count(*) from lists"` does not change.
- **Delete.** Run `$V key ctrl+3` and `$V key ctrl+shift+backspace`. The `…` menu asks "Delete “…”?". Run `$V key enter`. The app shows Inbox. The list row and each of its tasks have `deleted` = 1.

## Gotchas

- `ctrl+N` counts sidebar entries, which sort by name. After a rename, the same list can have a different number.
- After you submit a new list, the input keeps focus. Send `esc` before `ctrl+2`.
- Delete has no confirmation dialog and cannot be undone in the UI. Only use it on lists this run created.
