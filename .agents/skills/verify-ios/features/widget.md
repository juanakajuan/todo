# Widget

The `TodoWidget` extension shows tasks due today and overdue, in display order, in small and medium sizes. Each row has a checkbox button (`CompleteTaskIntent`) that marks the task done in the shared store without opening the app. The app reads the change from disk the next time it becomes active (`TodoStore.reloadFromDisk`), then syncs it.

## Sub-features

- The list of due and overdue tasks, and its refresh at midnight.
- The mark-done button, which also removes the task's pending reminders.
- The app showing the widget's change on return to the foreground, and syncing it.

## How to get to it (user POV)

Long-press the home screen or the Todo icon, add the Todo widget, then tap a row's circle.

## Driving it with verify-ios.sh

**Not verified by this harness yet.** What was tried on 2026-12-07 (iOS 27.2): after `$V home`, `$V longpress sb:Todo 2` shows a menu with `Small widget` and `Medium-sized widget`. `$V tap 'sb:Medium-sized widget'` returned, but the Todo icon stayed an icon. The tap took about 60 s while SpringBoard settled. The next route to try is `sb:Edit Home Screen`, then the Add Widget gallery, then a search for "Todo".

Until that works, report widget journeys as not verified. `TodoTests/CompleteTaskTests.swift` covers the intent's logic.

## Gotchas

- The Todo icon is on the second home-screen page. `$V home` returns to the first.
- SpringBoard commands can block until its animations end. Raise the wait with `SEND_TIMEOUT=120 $V ...`.
