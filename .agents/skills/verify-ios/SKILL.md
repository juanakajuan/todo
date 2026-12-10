---
name: verify-ios
description: Drive the real todo iOS app (SwiftUI + SwiftData) the way a user does, in a private throwaway simulator with real XCUITest taps and typing, screenshots, the SwiftData store, notification banners and a scratch sync server as evidence. Use to prove an iOS change works (tasks, lists, due dates, reminders, sync, widget) before calling it done, or when asked to run, check, or screenshot the iOS app.
---

# verify-ios: drive the todo iOS app

Everything goes through one helper (below: `V`). Run it from anywhere in the repo, on the Mac.

```bash
V=.agents/skills/verify-ios/scripts/verify-ios.sh
```

The desktop app has its own skill at `.agents/skills/verify/` (Linux only).

## How it works

`V up` creates a **new simulator** named `todo-verify-<run>` (an `iPhone 18 Pro` by default; set `TODO_VERIFY_DEVICE` to change it), boots it, builds the `TodoUITests` scheme with `build-for-testing`, and starts `xcodebuild test-without-building -only-testing:TodoUITests/DriverTests/testDrive` in the background.

- **Driver:** `ios/TodoUITests/Driver.swift` is a long-running UI test. It launches the app, then executes one command at a time from `<run>/data/drive/cmd` and answers in `drive/out`. Every tap, swipe and keystroke is real XCUITest input, so it goes through the same accessibility and event path a finger does. Without `TEST_RUNNER_DRIVE_DIR` the test skips, so a plain run of the `TodoUITests` scheme is unaffected.
- **Data:** a fresh simulator, so a fresh on-disk SwiftData store in the App Group (`group.com.juanakajuan.todo`). The driver does **not** set `TODO_IN_MEMORY`. Reminders and widget reloads run as in production.
- **Sync:** the app never sees the real sync server. The script runs xcodebuild with `env -u TODO_SERVER_URL`, and the driver always launches the app with `TODO_SERVER_URL` set: empty (local-only) or, with `up --sync`, a scratch `server` on a free loopback port with its own DB. The env var wins over anything saved in Settings.
- **The user's simulators are never touched.** `down` deletes only the simulator this run created.

## Launch

```bash
$V up            # local-only
$V up --sync     # plus a scratch sync server
```

The first build takes a while. `up` prints the driver's `launched 4` line (4 is "running in foreground") and `ready: run 'main' on simulator ...; evidence in <dir>`. The app starts on the **Today** screen (pushed over Lists); `nav:BackButton` reaches the **Lists** screen, which has `Today` and `Inbox`, and the status pill at the bottom reads `Local only` (or `Synced just now` with `--sync`).

After you add or move Swift files, run `xcodegen` in `ios/` before `up`. `up` warns when `project.yml` is newer than the project file.

Side-by-side runs: set `TODO_VERIFY_RUN=<name>` on every command. Each run has its own simulator, drive dir and server port. `up` refuses to start a run that is already up.

## Doctor

```bash
$V doctor
```

Read-only. It checks that the simulator is this run's and booted, that the driver's xcodebuild is alive and answers `ping`, that the app is in the foreground, and that the app's `TODO_SERVER_URL` is empty or this run's scratch server. It also checks that no Swift file in `ios/` was edited after `up` built it, and that the scratch server answers `/health`. A `FAIL` line means: do not trust the drive. `down`, then `up`.

## Drive

```bash
$V tap Q                  # tap an element
$V type Q 'Buy milk\n'    # tap Q if it lacks focus, then type; \n is Return
$V clear Q                # delete the field's current text
$V longpress Q [SECS]     # default 1.5 s (1 s opens a list instead of its context menu)
$V reveal Q [trailing|leading]   # open a row's swipe actions without a full swipe
$V swipe Q left|right|up|down    # a real swipe; a full trailing swipe on a task row DELETES it
$V wait Q [SECS] | gone Q [SECS] | exists Q | read Q
$V home | activate | relaunch
$V tree | sbtree | banners       # app / SpringBoard accessibility trees; banners on screen now
```

A query `Q` is `KIND:VALUE`, chained with ` > ` to search inside the previous match:

| Kind | Matches | Example |
|---|---|---|
| `id:` | accessibility identifier | `id:quickAdd`, `id:addList`, `id:settings`, `id:serverURL`, `id:editTitle`, `id:syncStatus` |
| `cell:` | a list row holding that text, or the Nth row | `cell:Inbox`, `cell:Buy milk`, `cell:0` |
| `button:` | a button by label | `button:Create`, `button:Due`, `button:Today` |
| `field:` | a text field by placeholder or id | `field:Name` (the New List and Rename alerts) |
| `text:` | static text | `text:Buy milk` |
| `nav:` | navigation bar button | `nav:BackButton` (back to Lists) |
| `switch:` | the knob of a Toggle, by the Toggle's identifier (tapping the row's label does not flip it) | `switch:dueTimeToggle` |
| `sb:` | any SpringBoard element by label or id | `sb:Allow`, `sb:Todo` (home icon) |
| bare | any element whose label is exactly that | `'Mark done'` |

The handles that matter, from `ios/Todo/Views`:

- **Lists screen:** rows `cell:Inbox` and `cell:<list name>`, toolbar `id:settings` and `id:addList`. Long-press a list row for `button:Rename`. `reveal cell:<name> trailing`, then `button:Delete`, then `button:Delete List and Tasks`.
- **Task list:** `id:addTask` is the "Add task" row after the last task. Tapping it opens `id:quickAdd` in its place (submit with `\n`; the keyboard and field stay up). `id:doneAdding`, the nav-bar Done, closes it. Each row's checkbox is `cell:<title> > button:Mark done` (or `Mark not done` once done). Tapping the row text opens the edit sheet (`id:editTitle`, `button:Save`, `button:Cancel`). `reveal cell:<title> trailing` shows `button:Due` and `button:Delete`. `reveal ... leading` shows `button:Done`/`button:Undo`.
- **Due picker** (the Due sheet, and the Edit sheet below Priority): `button:Today`, `button:Tomorrow`, `button:Next Week`, `button:No Due Date` (only when a date is set), and the calendar `id:dueCalendar`, whose days are buttons like `'button:Monday, December 21'`. Once a date is set, the `Time` row (`switch:dueTimeToggle`) turns a time of day on at the next whole hour, and the time picker `id:dueTime` appears. In the Due sheet a day choice applies and closes the sheet, the time applies and leaves it open, and `button:Done` closes it; in the Edit sheet everything applies on `Save`.

A command exits 1 and prints `err` with the reason (`not found after 5.0s: cell:Nope`) when it fails. The driver keeps running.

### Observe state

```bash
$V shot NAME     # simulator screen -> <evidence>/NAME.png; read the PNG to see it
$V tasks         # title|done|deleted|due|priority|list id, oldest edit first
$V lists         # name|deleted|id
$V sql "select ..."   # any SQL on the SwiftData store (tables ZTASKITEM, ZTASKLIST)
$V defaults      # the app's UserDefaults: serverURL, reminderLedger
$V remote        # GET /sync on the scratch server (only with up --sync)
$V env           # this run's UDID, pids, evidence dir, server URL
```

Inbox's list id is `5f0c8a1e2b7d4c399e61a3d417b0c5e2`. A deleted task or list stays as a row with `deleted` = 1 (a tombstone).

## Evidence

Each `up` makes a new folder `target/verify-ios/<run>/<YYYYmmdd-HHMMSS>/`. `target/verify-ios/<run>/latest` points at it. It holds `build.log`, `driver.log` (every XCUITest step), `driver.xcresult`, `server.log`, and the `shot` PNGs. `down` adds `local.sql` (a dump of the SwiftData store) and `defaults.txt`.

A proof needs all of these:

- **The real user path:** taps and typing through `V`. Do not write to the store, do not set `TODO_IN_MEMORY`, do not call app code. The one exception is the scratch server: a `curl -X PUT $SERVER_URL/sync` stands in for another device (the desktop), because that is a real production boundary.
- **The action and the result:** a `shot` before and after the action that matters.
- **The side effect:** the screen must match `$V tasks` / `$V lists`. For sync, also `$V remote`. For reminders, also `$V banners` and the `reminderLedger` in `$V defaults`.
- **A read of each PNG.** The simulator screenshot is 1206x2622. Shrink it to read it: `sips -Z 700 -s format jpeg <png> --out <scratch>.jpg`.

## Cleanup

```bash
$V down
```

`down` asks the driver to quit, dumps the store and defaults into the evidence folder, kills only the xcodebuild and server it started, then shuts down and **deletes this run's simulator**. It never kills by name. The evidence folders stay. Run `down` after every failed attempt too.

## Gotchas

- **Notification permission:** the app asks the first time a live, undone task has a due date. The alert is SpringBoard's and can appear a few seconds late, even after you leave the app. Use `$V wait sb:Allow 15`, then `$V tap sb:Allow`. A task set due while done asks nothing.
- **The real clock:** labels, "due today" and reminders use the Mac's time. A task due today fires a reminder at once after 09:00, and at 09:00 otherwise.
- **Timing:** sync runs on launch, on foreground, 1 s after an edit, and every 30 s. A change pushed to the server shows in the app within about 30 s (`$V wait cell:<name> 40`), or at once after `home` then `activate`.
- **Long-press:** 1 s on a list row navigates into it. Use the default 1.5 s for context menus.
- **SpringBoard is slow to settle:** a `tap sb:` on a home-screen menu can wait on SpringBoard animations. If a command times out, run `$V doctor` before the next one.
- **Keyboard tip:** a fresh simulator can show the keyboard's "slide to type" tip once, covering the bottom half of the screen. It did not block any command in the proof runs. If it hides an element you need, look for its `Continue` button in `$V tree`.
- **Not reachable here:** the real device, iCloud, and Tailscale. Use `scripts/deploy ios` for the device.

## Feature map

`features/README.md` lists every user-facing feature and how to prove it. Keep it current with `/maintain-verification-skill`.
