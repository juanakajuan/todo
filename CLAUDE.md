# todo

A personal todo app: a Rust desktop app (GPUI), a native SwiftUI iOS app, and a small self-hosted sync server.

## Decisions

- **Desktop:** Rust + GPUI (gpui 0.2.2, pinned). Native look on Linux is not a goal. It is developed on macOS and run on CachyOS (KDE).
- **iOS:** SwiftUI + SwiftData. It must feel fully native.
- **Sync:** a server we host ourselves, in Rust (Axum + SQLite). It runs on the MacBook (plugged in, sleep disabled), because the CachyOS PC is switched off at night. It listens on `127.0.0.1:8787`, and `tailscale serve --bg --tcp 8787 tcp://127.0.0.1:8787` exposes it to the tailnet. That avoids the macOS firewall, which blocks incoming connections to the unsigned server binary. A launchd agent (`~/Library/LaunchAgents/dev.todo.server.plist`, outside the repo) runs `~/.local/bin/todo-server` at login. Sync is last-write-wins on `updated_at`, and deletions are tombstones (`deleted: true`).
- **Shared code:** `todo-core` is shared between the server and the desktop app. iOS writes its own models against the same JSON shape.
- **Theme:** neutral dark. Semantic tokens live in `crates/desktop/src/theme.rs`. The accent is `#0A84FF`, which is iOS's own blue in dark mode. iOS mirrors the same token names.

## Layout

- `crates/todo-core`: `Task`, `TaskId`, `ListId`, `Priority`, and `Task::merge`
- `crates/todo-store`: `Store`, the SQLite task table shared by the server and desktop. `merge_in` applies `Task::merge` per row in one transaction and is idempotent.
- `crates/server`: Axum on `TODO_ADDR` (default `127.0.0.1:8787`; set it to the Tailscale IP to serve the phone), with SQLite at `TODO_DB`. There is no auth: Tailscale is the access control, so the server refuses any address that is not loopback or Tailscale. It has `GET /health`, `GET /tasks`, and `PUT /tasks`, which merges the posted tasks and returns the full merged set, tombstones included.
- `crates/desktop`: the GPUI app. Tasks live in local SQLite at `TODO_LOCAL_DB` (default `<data dir>/todo/todo.sqlite`). If `TODO_SERVER_URL` is set (for example `http://host:8787`), it syncs with `PUT /tasks` every 30s and after each edit. Otherwise it runs local-only. Never commit a server address. Every local edit goes through `TodoApp::save` (stamp `updated_at`, `merge_in`, refresh, sync). `input.rs` is the text input, ported from GPUI's example. Keys are GPUI actions: `Browsing` bindings only fire in browsing mode, and `src/tests.rs` drives the real app with simulated keystrokes.

## Build

- `cargo build`, `cargo test`, `cargo run -p desktop`, `cargo run -p server`
- On macOS, GPUI needs the Metal toolchain: `xcodebuild -downloadComponent MetalToolchain`.

## Plan

1. [x] Workspace scaffold and theme
2. [x] Sync: `PUT /tasks` that merges changes, plus local SQLite and background sync in the desktop app
3. [ ] Desktop features: add, edit and delete tasks, lists, keyboard shortcuts, tray icon, notifications
4. [ ] iOS app (SwiftUI + SwiftData), widget, swipe actions
5. [ ] PKGBUILD for the CachyOS desktop app, a launchd agent for the server on the MacBook, and Xcode sideloading
