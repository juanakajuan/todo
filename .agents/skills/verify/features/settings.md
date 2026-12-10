# Settings and zoom

Settings is a view in the main window, opened from the last sidebar row or with `ctrl+,`. It has one setting, the zoom (UI scale): 80%, 90%, 100%, 110%, 125%, 150%, 175% or 200%, with 100% as the default. The zoom scales the whole UI (text, rows, padding, icons, the sidebar, the scrollbar thumb and the text caret), applies to every window at once, and is stored on this device in the local `settings` table (key `zoom`). It is not synced.

## Sub-features

- `settings-open` `ctrl+,` or the Settings sidebar row opens the view. Back (`ctrl+[`) leaves it.
- `zoom-keys` `ctrl+=` zooms in one step, `ctrl+-` zooms out one step, `ctrl+0` resets to 100%. They work in every mode, browsing included, and stop at 80% and 200%.
- `zoom-buttons` the `−`, `+` and `Reset` buttons on the Settings view do the same. A button with nothing to do is dim.
- `zoom-layout` at any step nothing is clipped: titles wrap, and a task's list label wraps under its due label when the row is narrow.
- `zoom-persist` the zoom is read from the store at launch.

## How to get to it (user POV)

- Press `ctrl+,`, or click Settings under the new-list input.

## Driving it with verify.sh

Preconditions:

- Baseline state. `$V doctor` is all `ok`.

- **Layout at a scale other than 100%.** Add `Buy milk` and `Call mom https://example.com` (see `today.md`), then `$V key esc` and `$V shot zoom-100`. Run `$V key ctrl+equal` three times and `$V shot zoom-150`. Every row spans the task column; the long title wraps. Run `$V key ctrl+n`, `$V type "typing"`, `$V shot zoom-150-input`: the caret is scaled and the add row spans the column. `$V sql "select value from settings where key = 'zoom'"` prints `150`.
- **Settings view.** Run `$V key esc`, `$V key ctrl+comma`, `$V shot settings-150`. The Zoom card shows `150%`, and its hint wraps inside the card.
- **Limits.** Run `$V key ctrl+equal` three more times: the value stops at `200%`, and `+` is dim. Run `$V key ctrl+0`: `100%`, and `Reset` is dim.

## Gotchas

- `$V up` starts on a fresh database, so it cannot show the zoom surviving a restart. `the_saved_zoom_applies_at_launch` in `crates/desktop/src/tests.rs` covers that.
- The window does not grow with the zoom. At 200% the 680px window leaves a narrow task pane; hide the sidebar (`ctrl+backslash`) for more room.
- GPUI's test text system does not wrap text, so the wrap layout is only visible here, not in `cargo test`.
