---
name: verify
description: Drive the real todo desktop app (Rust + GPUI) the way a user does, in a private headless KWin session with real keyboard and mouse input, screenshots, and SQLite and sync-server state as evidence. Use to prove a desktop change works (tasks, lists, due dates, notifications, sync) before calling it done, or when asked to run, check, or screenshot the app.
---

# verify: drive the todo desktop app

Everything goes through one helper: `.agents/skills/verify/scripts/verify.sh` (below: `V`). Run it from anywhere in the repo.

```bash
V=.agents/skills/verify/scripts/verify.sh
```

## How it works

`V up` starts a **nested, headless** `kwin_wayland --virtual --xwayland` in its own `dbus-run-session`. The app runs inside it on GPUI's X11 backend. Nothing shows on the user's desktop, and the user's own session, notifications, and `kwinrc` are not touched.

- **Input:** real X11 key and button events through XTEST (`scripts/xinput.py`). The events go through GPUI's real key dispatch and keymap. KWin holds XTEST behind a "Remote Control" dialog. `up` gives the nested KWin a private `XDG_CONFIG_HOME` with `[Xwayland] XwaylandEisNoPrompt=true` to skip it.
- **Screenshots:** `spectacle` against the nested KWin (900x700 screen, the 680x560 window is centered).
- **Data:** a fresh local SQLite (`TODO_LOCAL_DB`) per launch.
- **Sync:** the app never sees the real sync server. The user's shell exports `TODO_SERVER_URL`, and `~/.config/todo/server-url` holds it for menu launches. `verify.sh` **always unsets** the variable and gives the app an empty `XDG_CONFIG_HOME`, so the file is never read. `up --sync` starts a scratch `server` on a free loopback port with its own DB, and points the app there.
- **Notifications:** a `dbus-monitor` on the private bus records every `Notify` call to `notifications.log`.

## Launch

```bash
$V up            # local-only
$V up --sync     # plus a scratch sync server
```

`up` builds `desktop` and `server` (`cargo build -p desktop -p server`), then waits until the app window is mapped on the nested X display. It prints `ready: run 'main' ... evidence in <dir>`. The app starts on an empty database: the Today view, no lists, and only the "Add task" row under the heading, closed (browsing mode).

Wide layouts: set `TODO_VERIFY_WIDTH` and `TODO_VERIFY_HEIGHT` on `up` (default 900x700) to size the nested screen, then `$V key super+Prior` maximizes the window to fill it. The fixed click targets below assume the default size.

Side-by-side runs: set `TODO_VERIFY_RUN=<name>` on every command. Each run has its own KWin socket, X display, D-Bus, database, and server port. `up` refuses to start a second instance of a run that is already up. Use that instance, or `down` it first.

## Doctor

```bash
$V doctor
```

Read-only. Run it first when anything looks wrong. It checks that the nested KWin and app processes are alive, that the app PID is this repo's `target/debug/desktop`, that the app's `TODO_SERVER_URL` is empty or the scratch server, and that no `todo/server-url` file exists in the app's config dir. It also checks that no `.rs` file in `desktop`, `todo-core`, or `todo-store` is newer than the binary (a stale build), that the window is mapped, and that the scratch server answers `/health`. A `FAIL` line means: do not trust the drive. `down`, then `up`.

## Drive

The app is keyboard-first. Prefer the key bindings (from `bind_keys` in `crates/desktop/src/main.rs`) to clicks. Keys act on the focused window, and the app has focus after `up`.

```bash
$V key ctrl+n          # one chord: ctrl shift alt enter esc tab backspace delete up down space, or any X keysym
$V type "Buy milk: 2L" # text, one char at a time (letters, digits, space, - + / : . , _ ' ! ?)
$V click 540 221 [2]   # left-click (N times) at a screen pixel from a screenshot
$V windows             # mapped X windows: "id WxH+X+Y"
```

On Linux, `secondary` in a binding is `ctrl`. Two contexts matter:

- **Typing mode** (an input has focus): `enter` submits, `esc` cancels or leaves the input.
- **Browsing mode** (after `esc`): `j`/`k` or `down`/`up` select, `space` toggles done, `enter` edits the title, `d` edits the due date, `backspace`/`delete`/`ctrl+backspace` delete the task, `ctrl+1`..`ctrl+9` select a sidebar entry, `ctrl+r` renames the current list, `ctrl+shift+backspace` deletes it. `ctrl+n` (add task), `ctrl+shift+n` (new list), `ctrl+comma` (Settings) and the zoom keys `ctrl+equal`, `ctrl+minus` and `ctrl+0` work in both modes.

Browsing keys do nothing while an input has focus. Send `esc` before them.

Fixed click targets (screen pixels, from the 900x700 nested screen): the add input is at (540, 209). Task row N (0-based) is at y = 261 + 52·N, with its checkbox at x = 326. Sidebar entry N is at (200, 152 + 38·N): Today is N = 0, Inbox N = 1. The new-list input is at (200, 613). These move if the window size or the layout in `render_*` changes: check them against a fresh `shot` first. They were shifted down by hand for the 40px toolbar and not yet remeasured. With the sidebar hidden (`ctrl+backslash`), the task column moves left. All of these targets assume 100% zoom; `ctrl+0` resets it.

### Observe state

```bash
$V shot NAME   # full nested screen -> <evidence>/NAME.png; read the PNG to see it
$V tasks       # local tasks: title|done|deleted|due|list_id, oldest edit first
$V sql "select json_extract(body,'$.name'), id from lists"   # any SQL on the local DB
$V remote      # GET /sync on the scratch server (only with up --sync)
```

Tables: `tasks` and `lists` (`id`, `updated_at`, `body` as JSON), and `notified` (`task_id`, `due`). Inbox's list id is `5f0c8a1e-2b7d-4c39-9e61-a3d417b0c5e2`. A deleted task stays as a row with `deleted` = 1 (a tombstone).

## Evidence

Each `up` makes a new folder `target/verify/<run>/<YYYYmmdd-HHMMSS>/`. `target/verify/<run>/latest` points at it. `shot` writes PNGs there. `notifications.log` grows there while the run is up. `down` adds `local.sql` (a full dump of the local DB), `app.log`, `kwin.log`, and `server.log`.

A proof needs all of these:

- **The real user path:** keys or clicks through `V`. Do not call `TodoApp` methods, do not write to SQLite, and do not seed through a test-only path. The one exception is the scratch server: a `curl -X PUT $SERVER_URL/sync` stands in for another device (the phone), because that is a real production boundary.
- **The action and the result:** take a `shot` before and after the action that matters, not only at the end.
- **The side effect:** what the screen shows must match `$V tasks` / `$V sql` (the row exists, `done` flipped, the tombstone is set). For sync, it must also match `$V remote`. For notifications, it must also match `notifications.log` and the `notified` table.
- **A read of each PNG:** a screenshot you did not look at proves nothing.

## Cleanup

```bash
$V down
```

`down` dumps the DB and logs into the evidence folder. It then kills only the process groups it started (nested KWin with everything inside it, and the scratch server), and deletes `target/verify/<run>/data`. It never kills by name. The evidence folders stay. Run `down` after every failed attempt too. Delete old evidence with `rm -rf target/verify` only when nobody needs it.

## Gotchas

- **X11, not Wayland:** the app runs on GPUI's X11 backend here, but the user runs it on Wayland. A bug in GPUI's Wayland backend (IME, clipboard, scaling, decorations) does not reproduce. The light title bar comes from the nested KWin's default theme, not from the app.
- **The real clock:** the app uses the real local time. `today`, labels, and notifications depend on the wall clock. Notifications fire only from 09:00 local time.
- **Timing:** the notifier checks at startup and then every 60 s. Wait for the log line, for example `timeout 90 bash -c 'until grep -q member=Notify target/verify/main/latest/notifications.log; do sleep 2; done'`. Sync runs after each edit and every 30 s, so a change pushed to the server shows in the app within about 30 s.
- **Missing tools:** `kwin_wayland`, `Xwayland`, `spectacle`, `dbus-monitor`, `sqlite3`, `curl`, `python3`, and `libXtst.so.6` must be installed (all present on the CachyOS PC). `wtype` and `ydotool` do not work: KWin has no virtual-keyboard protocol.
- **iOS:** the iOS app has its own driver skill at `.agents/skills/verify-ios/` (a throwaway simulator driven through XCUITest).
- **macOS:** this harness is Linux/KDE only. On the MacBook, use the GPUI tests in `crates/desktop/src/tests.rs` (`cargo test -p desktop`). They drive the real `TodoApp` with simulated keystrokes, but they render nothing.

## Feature map

`features/README.md` lists every user-facing feature and how to prove it. Keep it current with `/maintain-verification-skill`.
