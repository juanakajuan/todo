# Todo iOS verification map

This directory is the maintained source for verifying the user-facing behavior of the todo iOS app. Read this index before you drive the app, then use the matching feature file as the recipe. Every command below uses `V=.agents/skills/verify-ios/scripts/verify-ios.sh` (see `../SKILL.md`).

## Baseline preconditions

- Start with `$V up` (or `$V up --sync` for the sync feature). The app opens on a fresh simulator and an empty store: the Today screen (tap `nav:BackButton` for Lists, which shows `Today` and `Inbox`), and a status pill reading `Local only` (or `Synced just now`).
- Run `$V doctor` and require every line to be `ok`.
- Never drive a simulator that this run did not create. Never point the app at the real server.

## Driving conventions

- Start every recipe from the baseline unless its preconditions say otherwise. For a clean baseline, run `$V down`, then `$V up`.
- Use the queries in `../SKILL.md` (`id:`, `cell:`, `button:`, `field:`, `nav:`, `sb:`). Do not tap coordinates.
- Open swipe actions with `reveal`, not `swipe`: a full trailing swipe on a task row deletes it.
- Seed data only through the UI, or for sync through a `PUT` to the scratch server as a second device.

## Proof and skip reporting

- Capture the action and the result: a `shot` before and after the step that matters. Shrink and read each PNG.
- Pair each screen with a second view of the stored value: `$V tasks`, `$V lists`, `$V remote`, `$V banners` or `$V defaults`.
- Name each artifact with the feature and entry point, for example `$V shot task-add-quickadd`.
- If a precondition cannot be met, report the journey as not verified and name the precondition. Do not report it as passed through a different path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph that describes the user-visible behavior. It then has exactly four H2 sections, in this order: `Sub-features`, `How to get to it (user POV)`, `Driving it with verify-ios.sh`, and `Gotchas`.

## Features

- [Tasks](./tasks.md): add with quick add, complete, edit and delete a task.
- [Lists](./lists.md): create, open, rename and delete lists.
- [Display menu](./display.md): sort, group and show completed, per screen and per device.
- [Due dates](./due-dates.md): set, change and clear a due date from the Due sheet or the edit sheet, and the labels.
- [Reminders](./reminders.md): the permission prompt and a notification for each due task.
- [Sync](./sync.md): push local edits to the server, and pull edits from other devices.
- [Widget](./widget.md): the home-screen widget with its mark-done button. Not yet drivable here.
