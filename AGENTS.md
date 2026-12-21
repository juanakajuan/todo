# todo

A personal todo app with three parts: a Rust desktop app built on GPUI, a native SwiftUI iOS app, and a small sync server that we host ourselves.

## Rules

- **The repo is public.** Never commit a server address, Tailscale IP, hostname, Apple team ID or device ID. Each of these comes from an env var or a gitignored file. Scan the diff before you commit.
- **There is no auth on sync.** Tailscale is the access control. Don't add tokens; the user rejected them.
- **Track open work as GitHub issues.** Label each issue when you create it, with a label from `gh label list`.
- **Show visible changes in issues and PRs.** When an issue reports, or a PR changes, something a user can see, add screenshots. Use a short video for motion, such as an animation, a swipe or a sheet transition. A PR shows before and after.
  - iOS: the `verify-ios` skill in `.agents/skills/verify-ios/`, `xcrun simctl io booted screenshot` or `recordVideo`, or shots saved from a UI test (`TEST_RUNNER_SHOT_DIR`). Desktop: the `verify` skill in `.agents/skills/verify/`.
  - `gh` can't upload images. Publish the media as a private Artifact page and link it in the issue or PR body.
  - Check every frame first: no server URL, tailnet hostname or device name may show, for example on the Settings screen.

## Decisions

- **Desktop:** Rust + GPUI, pinned at gpui 0.2.2. A native look on Linux is not a goal. The app is developed on macOS and runs on CachyOS (KDE, Wayland).
- **iOS:** SwiftUI + SwiftData. It must feel fully native.
- **Sync:**
  - The server is Rust (Axum + SQLite). It runs on the CachyOS PC as a systemd user service with lingering enabled, so it starts at boot, and listens on `127.0.0.1:8787`.
  - `tailscale serve --bg --tcp 8787 tcp://127.0.0.1:8787` exposes it to the tailnet.
  - The PC is off at night. Every client keeps a full local copy and syncs when the server is back.
  - Conflicts resolve last-write-wins on `updated_at`. Deletions are tombstones (`deleted: true`).
- **Shared code:** the server and the desktop app share `todo-core`. iOS has its own models, written against the same JSON shape.
- **Theme:** neutral dark. The semantic tokens live in `crates/desktop/src/theme.rs`. The accent is `#0A84FF`, iOS's own blue in dark mode, and iOS mirrors the same token names.

## Layout

### `crates/todo-core`

- `Task`, `List`, `TaskId`, `ListId`, `Priority` and `Snapshot`, the sync payload `{tasks, lists}`.
- Each type's `merge` is commutative: equal timestamps break ties on a total order (`tiebreak_key`).
- `INBOX` is a built-in virtual list. It is never stored as a `List`, never renamed and never deleted.
- A task's due is two wire fields: `due` (a date) and `due_time` (an optional `NaiveTime`, `#[serde(default)]` so older rows parse). Read and write them together through `Task::due_at` and `Task::set_due`, which use `Due`. `Due` sorts by date, then timed before untimed, then time.
- `repeat` is an optional `Repeat` (`#[serde(default)]`): every N days, weekly on a set of weekdays, or monthly on one or more days (`MonthlyDays`, shorter months use their last day). On the wire it is one canonical string (`days:2`, `weekly:mon,thu`, `monthly:31`, `monthly:15,28`), and the merge tiebreak compares that string. It needs a due date: `set_due(None)` clears it. `Task::schedule` and `Task::set_schedule` read and write due and repeat together.
- `labels` is a normalized `Vec<String>` (`#[serde(default)]`) on `Task`, sorted by UTF-8 bytes and compared last in `tiebreak_key`.
- `List` has optional `parent_id: Option<ListId>` (one-level nesting), `favorite: bool`, and `order: i32`, all `#[serde(default)]` and included in `List::tiebreak_key`.
- `created_at` is an optional timestamp (`#[serde(default)]`), set by `Task::new`, for the "date added" sort. Older rows have none and sort as the oldest. The merge tiebreak compares it last.
- `Task::complete` checks a task off. A repeating task stays undone and its due date moves to the next occurrence after both today and the old date, keeping its time. So an overdue chore counts from today, and one checked off early still moves forward. The notification ledger keys on (task id, due), so each occurrence re-arms.

### `crates/todo-store`

- `Store` is shared by the server and the desktop app.
- The `Record` trait, implemented by `Task` and `List`, names a table of `(id, updated_at, body)` rows. `all::<T>()` and `merge_in::<T>()` are generic over it.
- `merge_in` applies the record's `merge` per row, in one transaction, and is idempotent.
- `snapshot()` and `merge_snapshot()` cover both tables in one transaction.
- `mark_notified` records the local-only `notified` table, which is not part of `Snapshot`.
- `setting` and `set_setting` read and write the local-only `settings` table (key, value), also not part of `Snapshot`.

### `crates/server`

- Listens on `TODO_ADDR`, by default `127.0.0.1:8787`, and keeps SQLite at `TODO_DB`.
- Refuses any address that isn't loopback or Tailscale.
- Routes:
  - `GET /health`
  - `GET /sync` returns the full `Snapshot`.
  - `PUT /sync` merges the posted `Snapshot` and returns the full merged one, tombstones included.

### `crates/desktop`

**Storage and sync**
- Local SQLite lives at `TODO_LOCAL_DB`, by default `<data dir>/todo/todo.sqlite`.
- The server URL comes from `TODO_SERVER_URL`, or else from the first line of `<config dir>/todo/server-url`. On Linux that file is `~/.config/todo/server-url`; on macOS it is `~/Library/Application Support/todo/server-url`. The fallback makes menu and Dock launches sync. With neither, the app runs local-only.
- With a URL, the app syncs with `PUT /sync` every 30s and after each edit.
- Every local edit goes through `TodoApp::save_all`: stamp `updated_at`, `merge_snapshot`, refresh, sync.

**Structure**
- `hub.rs` (`Hub`, a GPUI entity) owns the store, the sync loop, the notification loop and the tray, so all of them keep running after the window closes.
- `TodoApp` is only the view. It is built from the hub's `Arc<Mutex<Store>>`, reloads on `HubEvent::Synced` and `HubEvent::Tick`, and calls `Hub::edited` after each save.
- The window title is `Todo` and the app id is `todo`, which matches `packaging/arch/todo.desktop`. Both are set after the window is created, because GPUI's Wayland backend ignores them in `WindowOptions`.
- `input.rs` is the text input, ported from GPUI's example.
- Every view's task list ends in an "Add task" row (`render_add`), the scroll container's last child at index `tasks.len()`. A click or `secondary-n` (`open_add`) turns it into the add input in place (`Mode::Adding`). Enter adds the task and keeps the input open; Escape closes it.
- The task list and the sidebar's lists each scroll in an `overflow_y_scroll` container with a `ScrollHandle` (`task_scroll`, `sidebar_scroll`). Keyboard selection, adding a task and `Space` call `scroll_to_item`, so the selected task, or the open add input, stays in view. GPUI's `div` draws no scrollbar, so `scrollbar` overlays a thumb whose geometry comes from the pure `thumb` function.

**Toolbar**
- A bar across the top of the window: the sidebar toggle (`secondary-\`), back (`secondary-[`), forward (`secondary-]`), and search (`secondary-k` or `/`). A button with nothing to go to is dim and does nothing.
- The `…` button at the far right, after the Display button, opens the view menu (`Mode::Menu`, drawn by `render_menu` over a backdrop). Opening it closes the Display menu. Settings and Labels overview have no `…` button. For a stored list it has "Rename, icon and colour" (the rename input), "Add/Remove from favorites", "Nest under list…" (one-level parent picker), "Move up"/"Move down" (custom sibling order, also `secondary-shift-up`/`down` and sidebar drag-and-drop), and "Delete list…" (promotes children to top level). Every view has "Sync now" (`Hub::sync_now`, dim when local-only), "Delete completed tasks" (tombstones the done tasks that belong to the view, also those that Show completed hides; dim with none), and "Keyboard shortcuts" (`?`). Each item shows its key, read from the keymap. A click outside or Escape closes it.
- Delete list asks first, from the menu and from `secondary-shift-backspace`: the menu shows `Menu::ConfirmDelete`. Enter or Delete confirms; Escape, Cancel or a click outside keeps the list.
- The hidden state is the store setting `sidebar_hidden`, so it survives a relaunch and stays on this device.
- `TodoApp::history` (`history.rs`) records the views shown, per window and unsynced. `switch_to` records a visit; back and forward use `show`, which does not. `refresh` drops lists that no longer exist from the history.
- Left of the `…` button, the Display button (`ToggleDisplay`) opens the Display menu: Sort by, Group by and Show completed for the current view. A pick applies at once and the menu stays open. A backdrop click or `escape` (`CloseDisplay`) closes it. Settings has no tasks, so it has no Display button, and opening it closes the menu.

**Display** (`display.rs`)
- `Display { sort, group, show_completed }` is per view and per device: the store setting `display:today` or `display:<list id>`, as `sort=due;group=none;completed=1`. A bad field keeps the view's default. It never syncs.
- Sorts: Smart (the default and the old order: done, undated last, due, title), Due date, Priority (High to None), Title (case ignored), Date added. Each ends on the task id.
- Groups: Today offers None or List (Inbox, then sidebar order); Upcoming defaults to Day (Overdue, each calendar date, Completed) and also offers List or None; a label view offers None, List or Due date; a list offers None or Due date (Overdue, Today, Tomorrow, Later, No date, Completed).
- Show completed is on by default in a list and off in Today. In Today it adds done tasks due up to today and last changed today.
- `display::arrange` is pure and returns `Section`s. `TodoApp` flattens them into `tasks`, and `headings` holds each group's first index. A heading is drawn inside its first row's child, so `scroll_to_item` indexes stay one per task.

**Settings and zoom**
- `View::Settings` is a view in the main window, like Today: the last sidebar row (under the new-list input) or `secondary-,` opens it. It is not in `sidebar()`, so `secondary-1` to `9` are unchanged, and it has no Add task row.
- It holds the zoom (`zoom.rs`): one of 80% to 200% in steps, 100% by default. `secondary-=` (or `secondary-+`), `secondary--` and `secondary-0` change it in every mode; the view's `−`, `+` and Reset buttons do the same.
- `Hub` owns the zoom, so every window shares it. It is the store setting `zoom`, read in `Hub::new`. `Hub::set_zoom` saves it and emits `HubEvent::Zoomed`, and each `TodoApp` redraws.
- `TodoApp::render` calls `window.set_rem_size(zoom.rem_size())`. Every size in the UI is in rems, written with `zoom::rem(px_at_100)`, so that one value scales it all. Do not add `px(...)` sizes to the UI; only 1px lines and the window size stay in pixels. The scrollbar's minimum thumb and the input's caret follow the rem size too.

**Lists and Today**
- The sidebar shows Today, Inbox, Upcoming (`secondary-u`), Labels (`secondary-l`), an optional Favorites section, then live lists in tree order (top-level lists with collapsible sub-lists), each with right-aligned active task counts. `TodoApp::current` is a `View` (`Today`, `Upcoming`, `Labels`, `Label(tag)`, `List(ListId)` or `Settings`) and decides where new tasks go.
- Today is virtual, like `INBOX`, and the launch view. It shows live, undone tasks due today or earlier from every list (`notify::is_due`, the same rule as the tray count). A task added there goes to Inbox, due today. Its calendar icon shows the day number, in `danger` while a task is overdue. The view reloads on `HubEvent::Tick` (the 60s notify tick), so it rolls over at midnight.
- A live task whose list is missing shows in Inbox.
- A list has an optional emoji and a palette colour (`ListColor`, colours in `theme::list_color`). `list_name.rs` parses and formats the one text form, `[emoji] name [#colour]`, for example `🧺 Chores #blue`. The emoji is the leading token when it has no ASCII or alphanumeric character. A bare `#` means no colour.
- The new-list and rename inputs both go through `list_name::parse`. The rename input opens with `list_name::format` written out, so Enter keeps the emoji and colour. An invalid entry stays open, with the error in `danger`.
- While one of these inputs is open, a swatch row (`render_picker`: none, then the palette) sits with it. A click rewrites the input's `#colour` and does not take the focus. The input text is the only source of truth.
- `render_name` draws a list's name everywhere: `[emoji ]name`, then a `#` in the list's colour (`text_muted` with none). The sidebar, the List header and a task row's list label all use it. Today and Inbox stay plain.
- `Mode::AddingList` and `Mode::RenamingList` drive the sidebar inputs.

**Due dates**
- A due is a date with an optional time of day. `d` on the selected task (or clicking its due badge / hover calendar button) opens an inline input with quick presets (`Today`, `Tomorrow`, `Next week`, `Clear`). Overdue headers and Today show a one-click Reschedule button that moves overdue tasks to today while keeping any time and repeat (undoable via `secondary-z`).
- `due.rs` parses `today`, `tmr`, weekdays, `+3`, `2w`, `12/24` and `2026-12-24`, each with an optional time after it (`1pm`, `9:30 am`, `13:00`). A time alone means today. An empty entry clears the date. An invalid entry stays open, with the error shown in `danger`.
- A leading `every` rule repeats the task: `every day`, `every 2 days`, `every 2 weeks`, `every other day/week/<weekday>`, `every mon,thu`, `every week`, `every month`, `every 15th`, `every 10`, or `every 15th, 28th`, with an optional `[at] <time>` suffix (`every fri at 5pm`). A date after the rule sets the first occurrence; without one it is the first match from today, and `week` and `month` repeat on that day. The input opens with the repeat written out (`every 2 days 2026-12-08`), so Enter keeps it. A repeating row shows a repeat icon in `success`. `space` calls `Task::complete`.
- Each row shows a label at the right: overdue in `danger`, today in the accent, later dates muted. A timed task shows `1 PM` today and `Tue 1 PM` later, and is overdue once its time passes. The hub emits `HubEvent::Tick` every 60s, so the view redraws when that happens.
- By default tasks sort by (done, undated last, due, title), with `Due`'s order inside a day. The Display menu changes this per view. `TodoApp::now` is the injectable clock.

**Notifications** (`notify.rs`, using `notify-rust`)
- A live, undone, date-only task due today or earlier is announced once local time reaches 09:00 (`NOTIFY_HOUR`). A timed task is announced at its time. The app checks at startup and every 60s.
- With 1 to 3 pending there is one notification per task; with more, one summary.
- Each (task id, due) pair notifies once per device, so changing the due date or time re-arms it.

**Tray** (`tray.rs`)
- macOS uses `tray-icon`, with a template icon and the due count as the status item title.
- Linux uses `ksni`, a StatusNotifierItem on its own thread, with the count in the title and tooltip.
- Both icons are drawn in code and share one menu: Show Todo, "N due today", Quit. The hub polls the tray every 150ms.
- The count is `notify::due_count`, refreshed after each save, sync and notification tick.
- With a tray, closing the window leaves the app running, and Show opens a new `TodoApp` on the same hub. With no tray, closing the last window quits.
- On macOS the Dock icon stays, because GPUI forces the regular activation policy and `LSUIElement` would be overridden. Clicking the Dock icon, or opening the app again from Spotlight, raises the window or opens a new one (`on_reopen`).
- On macOS, `notify-rust` sends as Finder unless `notify::use_bundle_identity` calls `set_application("com.juanakajuan.todo")`. It does so only when the executable is inside a `.app` bundle, because the call works once and fails for an id LaunchServices does not know. So notifications carry the app's name only when you run `Todo.app`, not `cargo run`.

**Keys**
- Keys are GPUI actions. `Browsing` bindings fire only in browsing mode.
- `n` edits the first line of the selected task's notes in place (`Mode::EditingNotes`). `l` edits its labels (`Mode::EditingLabels`), `m` moves it to another list (`Mode::MovingTask`), `1`..`4` set priority (`1` High / P1 through `4` None / P4, coloring the checkbox ring), `?` toggles the keyboard shortcut cheat sheet (`Mode::Shortcuts`), and `secondary-z` undoes the last completion/delete/move/reschedule (with a bottom Undo toast). Task rows also expose hover quick-actions (edit, due, move, `…`) and a right-click context menu (`Mode::TaskMenu`).
- `quick_add.rs` parses inline `p1`..`p4`, `@label`, `#list`, and trailing due/repeat phrases when adding a task, showing live preview chips under the input. `search.rs` drives the `secondary-k` / `/` quick-search palette across views, lists, labels and tasks.
- A row shows clickable `[text](url)` and bare `http(s)` links in both its title and first line of notes (`notes.rs`). A click on a link calls `cx.open_url`.
- `secondary-1` to `9` select the Nth sidebar entry (1 is Today, 2 is Inbox). `secondary-shift-n` focuses the new-list input. `secondary-r` (or a double-click) renames the current list. `secondary-shift-backspace` asks, then deletes the list and its tasks.

**Tests**
- `src/tests.rs` drives the real app with simulated keystrokes.
- `.agents/skills/verify/` drives the real app in a headless KWin session.

### `crates/lint`

- The binary behind `cargo lint`. `comments.rs` is a small lexer for Rust and Swift. It knows strings, raw strings, Swift interpolation, char literals and nested block comments, so a `//` in a string is not a comment.

### `ios`

**Project**
- iOS 18, Swift 6, dark only.
- `ios/project.yml` is the source of truth. After you add or move files, run `xcodegen` in `ios/` to regenerate `Todo.xcodeproj`. The project file is committed too, so Xcode opens it directly.
- `ios/Signing.xcconfig` turns on automatic signing and includes the gitignored `ios/Local.xcconfig`, which holds `DEVELOPMENT_TEAM`.
- The App Group `group.com.juanakajuan.todo` is enabled on the app and widget App IDs. `ENTITLEMENTS_ALLOWED[sdk=iphonesimulator*]` keeps the group in simulator builds that have no team.
- The app icon (default, dark and tinted) is rendered by `swift scripts/make-app-icon.swift`, run from `ios/`. It uses the same design as `packaging/arch/todo.svg`.
- Test with `xcodebuild test -project ios/Todo.xcodeproj -scheme Todo -destination 'platform=iOS Simulator,name=iPhone 18 Pro'`. The tests are Swift Testing, in `TodoTests`.

**Code**
- `Shared/` is compiled into both the app and the `TodoWidget` extension. It holds Wire, Models, Presentation, Theme and `Storage`.
- `Wire/` has:
  - the Codable DTOs `WireTask`, `WireList` and `Snapshot`;
  - an exact-integer nanosecond `Timestamp`;
  - `ClockTime` (`HH:MM:SS`, like chrono's `NaiveTime`) and `Due`, a `CalendarDay` with an optional `ClockTime`. `TaskItem.dueAt` reads and writes both stored fields together;
  - `Merge.swift`, which uses the same total order as `todo-core` (UTF-8 byte order for strings, and `nil < some`).
  - `Repeat`, with the same canonical string and dates as `todo_core::Repeat`. `WireTask.recurrence` holds it, because `repeat` is a Swift keyword; the JSON key is `repeat`.
- `TodoTests/Fixtures/server_snapshot.json` is a real server response.
- `Models/` has the SwiftData `TaskItem` and `TaskList`, the display rules, and `TodoStore`. In `TodoStore`, every local edit stamps `updated_at`, deletes are tombstones, and `merge` applies a server snapshot.
- A list has an optional emoji and a `ListColor`, as `WireList.emoji` and `WireList.color`. Older rows lack both and decode to nil. `WireList.tiebreak` compares name, emoji, then the colour's wire name, like `todo-core`. `TaskList` stores the colour as `colorName` and exposes `color`.
- The emoji shows before the list name (`TaskList.title`) in the Lists row, the list's title and the task row's list label. The row icon takes `Theme.list(color)`. Edit List (`EditListSheet`, from the list's Edit action) holds a draft like Edit Task: name, one emoji Character and a colour picker. New List is still an alert, with a name only.
- Each task list's navigation bar has a `…` menu (`viewMenu`). For a stored list it has Edit List (`EditListSheet`) and Delete List, which asks with the same dialog as the Lists screen (`confirmsListDelete`). Every view has Sync Now (disabled when local-only) and Delete Completed Tasks (`TodoStore.delete([TaskItem])`, one save). It deletes the done tasks that belong to the screen, also those Show Completed hides, and is disabled with none. The menu sits after the Display menu and hides while the Add task field is open, where Done takes its place.
- `TaskItem.setDone` follows `Task::complete`: a repeating task moves to its next occurrence instead of being checked off. The Due and Edit sheets have a Repeat menu (Never, Daily, Weekly, Monthly on the due day, plus any repeat set on the desktop). A repeating row shows a `repeat` symbol in `Theme.success`.
- Today is a `ListRef` case, like `.inbox`, and the launch screen: `RootView` starts its `NavigationStack` path at `[.today]`, so Back reaches Lists. It shows `dueNow` (the widget's rule), adds tasks to Inbox due today, and recomputes the day on scene activation and `.NSCalendarDayChanged`.
- `TodoStore.didChange` runs after any save that changed something, whether a local edit or a sync merge. It reloads the widget timelines and replans reminders.
- A task row shows the first line of `notes` under the title, muted, one line (`NotesPreview` in `Shared/`). `[text](url)` and bare `http(s)://` URLs are links in `Theme.accent` that open in Safari; no other Markdown is rendered. A tap on a link doesn't open the Edit sheet.
- The nav bar's Display menu (`id:display`, `DisplayOptions` and `arrange` in `Models/Display.swift`) mirrors the desktop's: Sort By and Group By submenus and a Show Completed toggle, with the same defaults and stored text. Each screen keeps its options in UserDefaults (`@AppStorage`, key `display:today` or `display:<list id>`). They never sync. Grouped, each group is a `Section` with a title, and the Add task row gets its own section.
- `WireTask.createdAt` (`created_at`) and `TaskItem.createdAt` back the Date Added sort. `TodoStore.addTask` sets it.
- Each task list ends in an "Add task" row (`addTask`). A tap turns it into the `quickAdd` field in place. Return adds the task and keeps the field and keyboard up; the nav-bar Done (`doneAdding`), or anything else that takes focus, closes it.
- Sheets close one of two ways. Edit Task holds a draft: Cancel and Save, and `interactiveDismissDisabled` blocks a swipe-down while the draft has changes. Due and Settings apply at once: a Due day pick applies and closes, the time applies and stays open (Done closes), and Settings saves the URL whenever the sheet closes, by Done or by swipe-down.
- The SwiftData store lives in the App Group (`Storage.appContainer`). If the group is unavailable, it falls back to SwiftData's default location.

**Sync** (`Sync/SyncService`)
- Sends the full snapshot with `PUT {server}/sync` and merges the answer.
- Runs on launch and on foreground, every 30s while active, 1s after edits, and on pull-to-refresh.
- A failure only sets a status ("Offline").
- The server URL is typed in Settings and stored in UserDefaults `serverURL`; empty means local-only. `TODO_SERVER_URL`, as an environment variable or a `-TODO_SERVER_URL` launch argument, overrides it.
- `Info.plist` allows local networking over http, because the URL is an unqualified tailnet hostname.

**Widget** (`TodoWidget/`)
- Small and medium sizes. It shows tasks due today and overdue, in display order.
- It has a timeline entry for each midnight, and one a minute after each timed task due today, so the task turns overdue.
- Each row is a `Button(intent: CompleteTaskIntent)`. The intent runs in the widget extension, writes the shared store through `Storage.widgetContainer`, and marks the task done with `TaskItem.complete`. That uses `TaskItem.setDone(_:at:)`, the same as `TodoStore.setDone`, so `updated_at` is stamped the same way. It also removes the task's pending reminders by `ReminderID.taskPrefix`.
- The app's `ModelContext` doesn't see writes from another process. So `RootView` calls `TodoStore.reloadFromDisk()`, a context rollback, each time the scene becomes active, before it syncs. Without that, the next sync pushes stale state.

**Reminders** (`Notifications/`)
- `ReminderPlanner.plan` is a pure function of tasks, now and a ledger of (task id, due) pairs. It mirrors the desktop `notify.rs` rules.
- Future due dates become `UNCalendarNotificationTrigger`s at 09:00, or at the task's time, with stable ids, so replanning is idempotent. Tasks already due fire at once (date-only ones only after 09:00).
- `ReminderScheduler` applies the plan. It asks for permission the first time a task has a due date.

**UI tests**
- `TodoUITests` (scheme `TodoUITests`, run by hand) drives the app against a seeded local server.
- Pass `TEST_RUNNER_TODO_SERVER_URL` and `TEST_RUNNER_SHOT_DIR`.
- `TODO_IN_MEMORY=1` starts the app on an empty database.
- `DriverTests` (`TodoUITests/Driver.swift`) is the engine of `.agents/skills/verify-ios/`: a long-running UI test that executes commands from a file. It skips unless `TEST_RUNNER_DRIVE_DIR` is set.
- `ThemeTests` needs no server. It samples screenshot pixels to check that sheet rows use `Theme.surface`.

## Build and deploy

- Build and test: `cargo build`, `cargo test`, `cargo run -p desktop`, `cargo run -p server`.
- Before each commit, run `cargo fmt --all` and `cargo lint`.
  - `cargo lint` is an alias in `.cargo/config.toml` that runs `crates/lint`. It runs clippy on all targets, with warnings as errors, then the comment check.
  - The comment check reads every tracked `.rs` and `.swift` file outside `vendor/`. It allows doc comments (`///`, `//!`, `/** */`). It refuses any other comment that has no `http(s)` link. Adjacent `//` lines count as one comment. Do not write a comment to explain our own code: change a name, a type or a test. Keep a comment only for a constraint that we cannot change, such as GPUI or Apple behavior, and put a link to the proof in it.
  - The lints are set once in the root `Cargo.toml` under `[workspace.lints]`: clippy pedantic, a few allows that each give a reason, and `unsafe_code = "forbid"`.
- `vendor/xattr` is patched in to fix a libc problem on Linux. Leave it alone.
- On macOS, GPUI needs the Metal toolchain: `xcodebuild -downloadComponent MetalToolchain`.
- `scripts/deploy` builds and installs everything this machine can deploy:
  - `scripts/deploy ios` (macOS) builds Release and installs it on the paired iPhone, which it finds with `devicectl`.
  - `scripts/deploy mac` (macOS) builds the release desktop app, wraps it as `Todo.app` with `packaging/macos/bundle` (Info.plist, an icns drawn from `packaging/arch/todo.svg`, a codesign) and installs it with `ditto` into `$TODO_APP_DIR`, by default `~/Applications`. It signs ad hoc. For a real identity, set `TODO_CODESIGN_IDENTITY` in the gitignored `packaging/macos/Local.env`, as `ios/Local.xcconfig` holds the team id. The server URL fallback file works as before.
  - `scripts/deploy login on|off` (macOS) writes or removes `~/Library/LaunchAgents/com.juanakajuan.todo.plist`, which opens the installed app at login. It is opt-in, and `scripts/deploy mac` repoints it if it is on. `packaging/macos/test` checks the bundler and the login item against a stub binary and a temporary `HOME`.
  - `scripts/deploy linux` (CachyOS) runs `makepkg -sif` in `packaging/arch`, then restarts the server. The package installs `/usr/bin/todo`, `/usr/bin/todo-server`, the user unit in `/usr/lib/systemd/user`, a menu entry and an icon.
  - `scripts/deploy remote` runs the Linux deploy over SSH on `$TODO_DEPLOY_HOST`. Plain `scripts/deploy` on macOS runs `mac`, then `ios`, then this when that variable is set.
  - The PKGBUILD has a fixed `pkgver`, because a `pkgver()` function would rewrite the tracked file on every build.
