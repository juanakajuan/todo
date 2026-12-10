# Todo desktop verification map

This directory is the maintained source for verifying the user-facing behavior of the todo desktop app. Read this index before you drive the app, then use the matching feature file as the recipe. Every command below uses `V=.agents/skills/verify/scripts/verify.sh` (see `../SKILL.md`).

## Baseline preconditions

- Start with `$V up` (or `$V up --sync` for the sync feature). The app opens on an empty local database: sidebar `Today`, `Inbox`, heading `Today`, the closed `Add task` row, browsing mode. Recipes that start in Inbox press `$V key ctrl+2` first (except `today.md`).
- Run `$V doctor` and require every line to be `ok`.
- Never drive an instance that this run did not start. Never set `TODO_SERVER_URL` to the real server.

## Driving conventions

- Start every recipe from the baseline unless its preconditions say otherwise. For a clean baseline, run `$V down`, then `$V up`.
- Prefer key chords (`$V key`) to clicks. Clicks use the screen pixels listed in `../SKILL.md`. Check them against a fresh `shot` first.
- Send `esc` before a browsing key (`j`, `k`, `space`, `d`, `enter`, `backspace`, `ctrl+1`..`9`, `ctrl+r`, `ctrl+shift+backspace`). While an input has focus, those keys type text or do nothing.
- Seed data only through the UI (or, for sync, through a `PUT` to the scratch server as a second device).

## Proof and skip reporting

- Capture the action and the result: a `shot` before and after the step that matters. Read each PNG.
- Pair each screen with a second view of the stored value: `$V tasks`, `$V sql`, `$V remote`, or `notifications.log`.
- Record the feature ID and the entry point (key or click) with each artifact name, for example `$V shot task-add-key`.
- If a precondition cannot be met (for example, it is before 09:00 for notifications), report the journey as not verified and name the precondition. Do not report it as passed through a different path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph that describes the user-visible behavior. It then has exactly four H2 sections, in this order: `Sub-features`, `How to get to it (user POV)`, `Driving it with verify.sh`, and `Gotchas`.

## Features

- [Tasks](./tasks.md): add, select, complete, rename and delete a task.
- [Lists](./lists.md): create, switch, rename and delete lists in the sidebar.
- [Today](./today.md): the built-in view of tasks due today or overdue, with its count.
- [Display menu](./display.md): sort, group and show completed, per view and per device.
- [Due dates](./due-dates.md): set, change and clear a due date, the error state, labels, and sort order.
- [Notifications](./notifications.md): announce due and overdue tasks from 09:00, once per task and due date.
- [Sync](./sync.md): push local edits to the server and pull edits from other devices.
- [Settings and zoom](./settings.md): the Settings view and the UI scale, with its keys and buttons.
- [Tray](./tray.md): the tray icon with the due count, and the app staying alive when its window closes. Not reachable in the nested session.
