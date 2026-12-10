# Tasks

The user adds tasks to Inbox or a list with the quick-add field at the bottom, marks them done with the round checkbox or a leading swipe, edits the title, notes and priority in a sheet, and deletes them with a trailing swipe. Open tasks sort before done ones, and each list's open count shows on the Lists screen.

## Sub-features

- Quick add: Return adds the task and keeps the keyboard up for the next one.
- Complete and undo: the checkbox (`Mark done` / `Mark not done`) or `reveal ... leading` then `Done` / `Undo`.
- Edit: tap the row text, change `id:editTitle`, then `Save`. An empty title disables `Save`.
- Delete: `reveal ... trailing` then `Delete`. It writes a tombstone, and the row leaves the screen.
- Open count on the Lists screen row.

## How to get to it (user POV)

On the Lists screen (Back from Today), tap `Inbox` (or a list). The last row reads "Add task"; tapping it opens a field that reads "Task name".

## Driving it with verify-ios.sh

```bash
$V tap cell:Inbox
$V tap id:addTask; $V type id:quickAdd 'Buy milk\n'
$V wait 'text:Buy milk' 5
$V shot task-add-quickadd
$V tap 'cell:Buy milk > button:Mark done'
$V wait 'cell:Buy milk > button:Mark not done' 5
$V shot task-done-checkbox
$V tasks            # Buy milk|1|0||none|5f0c8a1e...   (done = 1)
$V tap 'text:Buy milk'; $V clear id:editTitle; $V type id:editTitle 'Buy oat milk'; $V tap button:Save
$V reveal 'cell:Buy oat milk' trailing; $V tap button:Delete
$V gone 'cell:Buy oat milk' 5; $V tasks   # deleted = 1
```

Proven 2026-12-07: add, the checkbox done toggle, edit, and delete, each with the store row and the same state on the scratch server.

## Gotchas

- The checkbox's identifier is its SF Symbol (`circle`, `checkmark.circle.fill`). Query it by label.
- `swipe 'cell:X' left` can be a full swipe, which deletes the task. Use `reveal`.
- The keyboard stays up after quick add and covers the bottom rows. Tap `nav:BackButton` or another element to move on.
