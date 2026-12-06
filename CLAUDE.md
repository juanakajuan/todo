# todo

A personal todo app: a Rust desktop app (GPUI), a native SwiftUI iOS app, and a small self-hosted sync server.

## Decisions

- **Desktop:** Rust + GPUI (gpui 0.2.2, pinned). Native look on Linux is not a goal. It is developed on macOS and run on CachyOS (KDE).
- **iOS:** SwiftUI + SwiftData. It must feel fully native.
- **Sync:** a server we host ourselves, in Rust (Axum + SQLite). It runs on the CachyOS PC as a systemd user service (`packaging/systemd/todo-server.service`, lingering enabled so it starts at boot), listening on `127.0.0.1:8787`. `tailscale serve --bg --tcp 8787 tcp://127.0.0.1:8787` exposes it to the tailnet. The PC is off at night, so other devices sync when it's back; every client keeps a full local copy. Sync is last-write-wins on `updated_at`, and deletions are tombstones (`deleted: true`).
- **Shared code:** `todo-core` is shared between the server and the desktop app. iOS writes its own models against the same JSON shape.
- **Theme:** neutral dark. Semantic tokens live in `crates/desktop/src/theme.rs`. The accent is `#0A84FF`, which is iOS's own blue in dark mode. iOS mirrors the same token names.

## Layout

- `crates/todo-core`: `Task`, `List`, `TaskId`, `ListId`, `Priority`, `Snapshot` (the sync payload: `{tasks, lists}`), and the `merge` of each. `INBOX` is a built-in virtual list: never stored as a `List`, never renamed or deleted.
- `crates/todo-store`: `Store`, shared by the server and desktop. The `Record` trait (implemented by `Task` and `List`) names a table of `(id, updated_at, body)` rows, and `all::<T>()` and `merge_in::<T>()` are generic over it. `merge_in` applies the record's `merge` per row in one transaction and is idempotent. `snapshot()` and `merge_snapshot()` cover both tables in one transaction.
- `crates/server`: Axum on `TODO_ADDR` (default `127.0.0.1:8787`; set it to the Tailscale IP to serve the phone), with SQLite at `TODO_DB`. There is no auth: Tailscale is the access control, so the server refuses any address that is not loopback or Tailscale. It has `GET /health`, `GET /sync` (the full `Snapshot`), and `PUT /sync`, which merges the posted `Snapshot` and returns the full merged one, tombstones included.
- `crates/desktop`: the GPUI app. Tasks and lists live in local SQLite at `TODO_LOCAL_DB` (default `<data dir>/todo/todo.sqlite`). If `TODO_SERVER_URL` is set (for example `http://host:8787`), it syncs with `PUT /sync` every 30s and after each edit. Otherwise it runs local-only. Never commit a server address. Every local edit goes through `TodoApp::save_all` (stamp `updated_at`, `merge_snapshot`, refresh, sync). A left sidebar lists Inbox, then live lists by name. The current list (`TodoApp::current`) decides where new tasks go. A live task whose list is missing shows in Inbox. `Mode` has `AddingList` and `RenamingList` for the sidebar inputs. List keys: `secondary-1`..`9` select the Nth sidebar entry, `secondary-shift-n` focuses the new-list input, `secondary-r` renames the current list (or double-click it), and `secondary-shift-backspace` deletes it with its tasks. Tasks have an optional due date (date only). `d` on the selected task opens an inline input (`due.rs` parses `today`, `tmr`, weekdays, `+3`, `2w`, `12/24`, `2026-12-24`; empty clears; an invalid entry stays open with the error in `danger`). Each row shows a label at the right: overdue in `danger`, today in the accent, later muted. Tasks sort by (done, undated last, due, title). `TodoApp::now` is the injectable clock. Notifications (`notify.rs`, `notify-rust`): a live, undone task due today or earlier is announced once local time reaches 09:00 (`NOTIFY_HOUR`), checked at startup and every 60s. One notification per task for 1 to 3 pending, else one summary. Each (task id, due date) pair notifies once per device, recorded in the local-only `notified` table (`Store::mark_notified`, not part of `Snapshot`), so changing the due date re-arms it. The sync loop, the notification loop and the store live in `hub.rs` (`Hub`, a GPUI entity), not in the window, so they keep running when the window is closed. `TodoApp` is only the view: it is built from the hub's `Arc<Mutex<Store>>`, reloads on `HubEvent::Synced`, and calls `Hub::edited` after each save. Tray (`tray.rs`): macOS uses `tray-icon` (template icon, due count as the status item title), Linux uses `ksni` (StatusNotifierItem on its own thread, count in the title and tooltip). Both are drawn in code, with the same menu (Show Todo, "N due today", Quit). The hub polls the tray every 150ms. Closing the window leaves the app running when a tray exists, and Show opens a new `TodoApp` on the same hub; with no tray (unsupported platform, or creation failed), closing the last window quits. The tray count is `notify::due_count`, refreshed after each save, sync and notification tick. `input.rs` is the text input, ported from GPUI's example. Keys are GPUI actions: `Browsing` bindings only fire in browsing mode, and `src/tests.rs` drives the real app with simulated keystrokes.

## Build

- `cargo build`, `cargo test`, `cargo run -p desktop`, `cargo run -p server`
- Before each commit: `cargo fmt --all` and `cargo lint` (an alias in `.cargo/config.toml` for clippy on all targets with warnings as errors). Lints are set once in the root `Cargo.toml` under `[workspace.lints]`: clippy pedantic, with a few allows that each have a reason, and `unsafe_code = "forbid"`.
- On macOS, GPUI needs the Metal toolchain: `xcodebuild -downloadComponent MetalToolchain`.

## Plan

1. [x] Workspace scaffold and theme
2. [x] Sync: `PUT /tasks` that merges changes, plus local SQLite and background sync in the desktop app
3. [x] Desktop features: add, edit and delete tasks, lists, keyboard shortcuts, tray icon, notifications
4. [ ] iOS app (SwiftUI + SwiftData), widget, swipe actions
5. [ ] PKGBUILD for the CachyOS desktop app, and Xcode sideloading
