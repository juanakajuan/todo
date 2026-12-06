# Tray

On Linux the app puts a StatusNotifierItem in the KDE system tray. Its title and tooltip carry the number of tasks due today or overdue. Its menu has Show Todo, "N due today", and Quit. With a tray, closing the window leaves the app running: sync and notifications go on, and Show Todo opens a new window. Without a tray, closing the last window quits.

## Sub-features

- `tray-count` shows the due count, refreshed after each edit, sync, and notification tick.
- `tray-show` opens a new window on the same data after the window was closed.
- `tray-quit` quits the app.
- `tray-none` makes closing the last window quit when the tray could not be created.

## How to get to it (user POV)

- Look at the system tray in the KDE panel. Click the icon or open its menu.
- Close the window with the title bar button.

## Driving it with verify.sh

Not reachable. The nested KWin has no `plasmashell`, so nothing provides `org.kde.StatusNotifierWatcher`. `app.log` shows `tray: not created, running without it: failed to register to the StatusNotifierWatcher`. Report every `tray-*` sub-feature as not verified, and name that prerequisite.

- **No tray.** `grep '^tray:' target/verify/main/data/app.log` shows the line above. This proves only that the app runs on without a tray.

## Gotchas

- `xinput.py` has no command to close a window, so `tray-none` cannot be driven either.
- On macOS the tray is `tray-icon` in the menu bar. This harness does not cover it.
- The count logic is `notify::due_count`. `cargo test -p desktop` covers it without a tray.
