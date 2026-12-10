# Tasks

A user adds a task to the current list, selects it, marks it done, renames it, and deletes it, all from the keyboard or with the mouse.

## Sub-features

- `task-add` adds a task from the "Add task" row after the last task. A click or `ctrl+n` turns the row into the new-task input in place. The input clears and keeps focus after `enter`, so the user can add another one, and the new task becomes the selection. Blank titles are ignored and stay in the input. `esc` closes it back into the row.
- `task-select` moves the selection (accent border) with `j`/`k` or `down`/`up`, or with a click on a row.
- `task-toggle` marks a task done or not done. A done task is struck through, muted, and sorts after the undone tasks.
- `task-rename` edits a title in place. `enter` or clicking away saves, `esc` or a blank title keeps the old title.
- `task-delete` removes the task from the list (stored as a tombstone) and selects the next row.

## How to get to it (user POV)

- Press `ctrl+n` from anywhere, or click the "Add task" row at the end of the list.
- In browsing mode: `j`/`k`/`down`/`up` select, `space` toggles, `enter` renames, `backspace`/`delete`/`ctrl+backspace` delete.
- Click a row's checkbox to toggle. Double-click a row to rename.

## Driving it with verify.sh

Preconditions:

- Baseline state (empty Inbox). `$V doctor` is all `ok`.

- **Add with keys.** Run `$V key ctrl+n`, `$V type "Buy milk: 2L"`, `$V key enter`, `$V type "Call mom"`, `$V key enter`. `$V shot task-add-key` shows both rows. The add input still has a blue border and a caret. `$V tasks` lists both, with `done` = 0 and the Inbox list id `5f0c8a1e-2b7d-4c39-9e61-a3d417b0c5e2`.
- **Blank is ignored.** Run `$V type "   "` and `$V key enter`. `$V tasks` still has 2 rows.
- **Select and toggle.** The last added task (`Call mom`, row 1) is selected. Run `$V key esc`, `$V key k`. `$V shot task-select-k` shows `Buy milk: 2L` (row 0) selected. Run `$V key space`. `$V shot task-toggle` shows `Buy milk: 2L` struck through and moved to the bottom. `$V tasks` shows `done` = 1 for it.
- **Toggle with a click.** Click the checkbox of row 0, at the left of its title in a fresh `shot`. The rows moved when #28 removed the add input above the list, so find it in the shot rather than reusing an old coordinate. The row's `done` flips in `$V tasks`.
- **Rename.** Select a row, then run `$V key enter`, `$V key ctrl+a`, `$V type "Buy oat milk"`, `$V key enter`. The row and `$V tasks` show the new title.
- **Delete.** Select a row and run `$V key backspace`. The row leaves the screen. `$V tasks` keeps the row with `deleted` = 1.

## Gotchas

- After `enter` in the add input, focus stays in the input. Browsing keys like `j` and `space` type text there until you send `esc`.
- Sort order is (done, undated last, due, title). The row you selected can move after a toggle. Find it again by title in the next `shot`, not by its position.
- The selection is only visible as the accent border. Prove it with a `shot`.
