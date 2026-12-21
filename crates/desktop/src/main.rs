mod assets;
mod display;
mod due;
mod history;
mod hub;
mod input;
mod list_name;
mod notes;
mod notify;
mod quick_add;
mod search;
mod theme;
mod tray;
mod zoom;

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime};
use display::{Display, Group, Heading, Sort};
use due::{DueError, Urgency, edit_text, label, parse_due};
use gpui::{
    Action, App, Application, Bounds, ClickEvent, Context, Entity, FocusHandle, Focusable, Global,
    Hsla, KeyBinding, MouseButton, MouseDownEvent, Pixels, Point, Rems, ScrollHandle, Stateful,
    Subscription, Window, WindowBounds, WindowOptions, actions, div, prelude::*, px, rems, size,
    svg,
};
use history::History;
use hub::{Hub, HubEvent, load};
use input::{InputEvent, TextInput};
use list_name::ListNameError;
use theme::{ActiveTheme, Theme, list_color};
use todo_core::{INBOX, List, ListColor, ListId, Priority, Snapshot, Task, TaskId};
use todo_store::Store;
use tray::Tray;
use zoom::{Zoom, rem};

actions!(
    todo,
    [
        FocusAdd,
        SelectNext,
        SelectPrev,
        ToggleSelected,
        EditSelected,
        EditDue,
        EditNotes,
        EditLabels,
        MoveTask,
        DeleteSelected,
        NewList,
        RenameList,
        DeleteList,
        ToggleSidebar,
        GoBack,
        GoForward,
        ToggleDisplay,
        CloseDisplay,
        OpenSettings,
        OpenUpcoming,
        OpenLabels,
        OpenSearch,
        SearchNext,
        SearchPrev,
        Undo,
        ToggleFavorite,
        NestList,
        MoveListUp,
        MoveListDown,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        OpenMenu,
        CloseMenu,
        ConfirmDeleteList,
        SyncNow,
        DeleteCompleted,
        RescheduleOverdue,
        ToggleShortcuts,
        ModalNext,
        ModalPrev,
        ModalConfirm,
        ModalClose
    ]
);

/// Select the Nth sidebar entry, zero-based.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = todo, no_json)]
struct SelectList(usize);

/// Sets the selected task's priority (`1`..`4` in browsing mode).
#[derive(Clone, PartialEq, Action)]
#[action(namespace = todo, no_json)]
struct SetPriority(Priority);

/// The context a keystroke is dispatched in, so a key bound for browsing never fires while typing.
const CONTEXT: &str = "Todo";

fn bind_keys(cx: &mut App) {
    input::bind_keys(cx);
    let browsing = Some("Browsing");
    cx.bind_keys([
        KeyBinding::new("secondary-n", FocusAdd, Some(CONTEXT)),
        KeyBinding::new("secondary-shift-n", NewList, Some(CONTEXT)),
        KeyBinding::new("secondary-,", OpenSettings, Some(CONTEXT)),
        KeyBinding::new("secondary-u", OpenUpcoming, Some(CONTEXT)),
        KeyBinding::new("secondary-l", OpenLabels, Some(CONTEXT)),
        KeyBinding::new("secondary-k", OpenSearch, Some(CONTEXT)),
        KeyBinding::new("secondary-=", ZoomIn, Some(CONTEXT)),
        KeyBinding::new("secondary-+", ZoomIn, Some(CONTEXT)),
        KeyBinding::new("secondary--", ZoomOut, Some(CONTEXT)),
        KeyBinding::new("secondary-0", ZoomReset, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, browsing),
        KeyBinding::new("j", SelectNext, browsing),
        KeyBinding::new("up", SelectPrev, browsing),
        KeyBinding::new("k", SelectPrev, browsing),
        KeyBinding::new("space", ToggleSelected, browsing),
        KeyBinding::new("enter", EditSelected, browsing),
        KeyBinding::new("d", EditDue, browsing),
        KeyBinding::new("n", EditNotes, browsing),
        KeyBinding::new("l", EditLabels, browsing),
        KeyBinding::new("m", MoveTask, browsing),
        KeyBinding::new("/", OpenSearch, browsing),
        KeyBinding::new("secondary-z", Undo, browsing),
        KeyBinding::new("1", SetPriority(Priority::High), browsing),
        KeyBinding::new("2", SetPriority(Priority::Medium), browsing),
        KeyBinding::new("3", SetPriority(Priority::Low), browsing),
        KeyBinding::new("4", SetPriority(Priority::None), browsing),
        KeyBinding::new("backspace", DeleteSelected, browsing),
        KeyBinding::new("delete", DeleteSelected, browsing),
        KeyBinding::new("secondary-backspace", DeleteSelected, browsing),
        KeyBinding::new("secondary-r", RenameList, browsing),
        KeyBinding::new("secondary-shift-up", MoveListUp, browsing),
        KeyBinding::new("secondary-shift-down", MoveListDown, browsing),
        KeyBinding::new("secondary-shift-backspace", DeleteList, browsing),
        KeyBinding::new("secondary-\\", ToggleSidebar, browsing),
        KeyBinding::new("secondary-[", GoBack, browsing),
        KeyBinding::new("secondary-]", GoForward, browsing),
        KeyBinding::new("?", ToggleShortcuts, browsing),
        KeyBinding::new("shift-/", ToggleShortcuts, browsing),
        KeyBinding::new("escape", CloseDisplay, browsing),
        KeyBinding::new("escape", CloseMenu, Some("Menu")),
        KeyBinding::new("enter", ConfirmDeleteList, Some("Menu")),
        KeyBinding::new("down", ModalNext, Some("Modal")),
        KeyBinding::new("j", ModalNext, Some("Modal")),
        KeyBinding::new("up", ModalPrev, Some("Modal")),
        KeyBinding::new("k", ModalPrev, Some("Modal")),
        KeyBinding::new("enter", ModalConfirm, Some("Modal")),
        KeyBinding::new("escape", ModalClose, Some("Modal")),
        KeyBinding::new("?", ToggleShortcuts, Some("Modal")),
        KeyBinding::new("shift-/", ToggleShortcuts, Some("Modal")),
        KeyBinding::new("down", SearchNext, Some("Searching")),
        KeyBinding::new("up", SearchPrev, Some("Searching")),
    ]);
    cx.bind_keys(
        (0..9)
            .map(|ix| KeyBinding::new(&format!("secondary-{}", ix + 1), SelectList(ix), browsing)),
    );
}

enum Mode {
    Browsing,
    Adding,
    Editing {
        id: TaskId,
        input: Entity<TextInput>,
        _subscriptions: [Subscription; 2],
    },
    EditingDue {
        id: TaskId,
        input: Entity<TextInput>,
        /// Set when the last Enter did not parse. The input stays open and shows it.
        error: Option<DueError>,
        _subscriptions: [Subscription; 2],
    },
    EditingNotes {
        id: TaskId,
        input: Entity<TextInput>,
        _subscriptions: [Subscription; 2],
    },
    EditingLabels {
        id: TaskId,
        input: Entity<TextInput>,
        _subscriptions: [Subscription; 2],
    },
    MovingTask {
        id: TaskId,
        selected: usize,
    },
    SettingParent {
        id: ListId,
        selected: usize,
    },
    Searching {
        input: Entity<TextInput>,
        selected: usize,
        _subscriptions: [Subscription; 2],
    },
    AddingList,
    RenamingList {
        id: ListId,
        input: Entity<TextInput>,
        _subscriptions: [Subscription; 2],
    },
    /// The toolbar's "…" menu is open. It holds the focus, so no browsing key fires under it.
    Menu(Menu),
    /// Per-task right-click or hover `…` context menu, anchored near `position`.
    TaskMenu {
        id: TaskId,
        position: Option<Point<Pixels>>,
    },
    /// Keyboard shortcut cheat sheet modal (`?`).
    Shortcuts,
}

/// What the open "…" menu shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Items,
    /// Asks before `ConfirmDeleteList` deletes this list and its tasks.
    ConfirmDelete(ListId),
}

/// What the task pane shows.
#[derive(Clone, Debug, PartialEq, Eq)]
enum View {
    /// Live, undone tasks due today or earlier, from every list. Like Inbox, it is never
    /// stored, renamed or deleted.
    Today,
    /// Every live scheduled task across all lists, grouped by calendar day.
    Upcoming,
    /// Overview of every label in use with its active task count.
    Labels,
    /// Every live task carrying this label, across all lists.
    Label(gpui::SharedString),
    /// One list, Inbox included.
    List(ListId),
    /// The app's settings. It holds no tasks.
    Settings,
}

impl View {
    /// True for views that show a task list (and therefore have Display, Menu and Add task).
    fn has_tasks(&self) -> bool {
        !matches!(self, View::Settings | View::Labels)
    }
}

/// Debug selectors for the swatches, in `ListColor::ALL` order.
const SWATCH_IDS: [&str; 9] = [
    "swatch-red",
    "swatch-orange",
    "swatch-yellow",
    "swatch-green",
    "swatch-teal",
    "swatch-blue",
    "swatch-purple",
    "swatch-pink",
    "swatch-grey",
];

/// A reversible local snapshot saved before an edit, deletion or completion so `Undo`
/// restores the prior state with a fresh `updated_at` timestamp.
struct UndoEntry {
    tasks: Vec<Task>,
    lists: Vec<List>,
}

const MAX_UNDO: usize = 30;

struct TodoApp {
    hub: Entity<Hub>,
    store: Arc<Mutex<Store>>,
    /// Every live task, whichever list it is in.
    live: Vec<Task>,
    /// Live lists sorted by custom order, then name. Inbox is not one of them.
    lists: Vec<List>,
    current: View,
    /// The views shown before and after `current`, for back and forward.
    history: History<View>,
    /// Hidden with the toolbar's toggle. Kept in the store's local settings, so it
    /// survives a relaunch.
    sidebar_hidden: bool,
    /// How `current` sorts, groups and filters its tasks. Kept per view in the store's local
    /// settings.
    display: Display,
    /// Whether the toolbar's Display menu is open.
    display_open: bool,
    /// The tasks shown for `current`, in display order, every group's rows in turn.
    tasks: Vec<Task>,
    /// Each group's heading, with the index in `tasks` of its first row.
    headings: Vec<(usize, Heading)>,
    mode: Mode,
    focus_handle: FocusHandle,
    add_input: Entity<TextInput>,
    new_list_input: Entity<TextInput>,
    /// Set when the last Enter in a list-name input did not parse. The input stays open and
    /// shows it.
    list_error: Option<ListNameError>,
    selected: Option<TaskId>,
    /// Parent lists whose children are currently folded in the sidebar.
    collapsed_lists: HashSet<ListId>,
    undo_stack: Vec<UndoEntry>,
    toast: Option<&'static str>,
    task_scroll: ScrollHandle,
    sidebar_scroll: ScrollHandle,
    /// The local clock. Tests replace it so "today" is deterministic.
    now: fn() -> NaiveDateTime,
}

/// A task whose list is gone (deleted on another device) belongs to Inbox, so it is never lost.
fn home(list_id: ListId, lists: &[List]) -> ListId {
    if lists.iter().any(|l| l.id == list_id) {
        list_id
    } else {
        INBOX
    }
}

/// The list to name on a task's row: its home list, unless the view is already that list.
/// A list view never shows it; views that gather tasks across lists always do.
fn list_label(home: ListId, view: &View) -> Option<ListId> {
    match view {
        View::Today | View::Upcoming | View::Label(_) => Some(home),
        View::List(id) => (home != *id).then_some(home),
        View::Settings | View::Labels => None,
    }
}

/// A list's effective top-level parent: `None` if it has none, points to itself, points to a
/// missing/deleted list, or points to a list that itself has a parent (keeping nesting depth 1).
fn effective_parent(list: &List, lists: &[List]) -> Option<ListId> {
    let parent_id = list.parent_id?;
    if parent_id == list.id {
        return None;
    }
    let parent = lists.iter().find(|l| l.id == parent_id)?;
    parent.parent_id.is_none().then_some(parent_id)
}

/// Live lists in sidebar tree order: each top-level list by name, immediately followed by its
/// children by name. The boolean is true for a child list.
fn ordered_lists(lists: &[List]) -> Vec<(List, bool)> {
    let mut out = Vec::with_capacity(lists.len());
    for parent in lists
        .iter()
        .filter(|l| effective_parent(l, lists).is_none())
    {
        out.push((parent.clone(), false));
        for child in lists
            .iter()
            .filter(|c| effective_parent(c, lists) == Some(parent.id))
        {
            out.push((child.clone(), true));
        }
    }
    out
}

impl TodoApp {
    fn new(hub: Entity<Hub>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (store, now) = {
            let hub = hub.read(cx);
            (hub.store.clone(), hub.now)
        };
        let (snapshot, sidebar_hidden) = {
            let store = store.lock().unwrap();
            let hidden = store.setting(SIDEBAR_HIDDEN).unwrap_or_else(|e| {
                eprintln!("read setting: {e}");
                None
            });
            (load(&store), hidden.as_deref() == Some("1"))
        };
        cx.subscribe(&hub, |this, _, event, cx| match event {
            HubEvent::Synced | HubEvent::Tick => {
                let snapshot = load(&this.store.lock().unwrap());
                this.refresh(snapshot);
                cx.notify();
            }
            HubEvent::Zoomed => cx.notify(),
            HubEvent::ShowRequested => {}
        })
        .detach();
        let add_input = Self::add_input(window, cx);
        let new_list_input = cx.new(|cx| TextInput::new("New list", "", cx));
        cx.subscribe_in(
            &new_list_input,
            window,
            |this, _, event, window, cx| match event {
                InputEvent::Submit => this.submit_new_list(cx),
                InputEvent::Cancel => this.leave_new_list(window, cx),
            },
        )
        .detach();
        cx.on_focus_in(
            &new_list_input.focus_handle(cx),
            window,
            |this, window, cx| {
                this.finish_edit(true, window, cx);
                this.mode = Mode::AddingList;
                this.list_error = None;
                cx.notify();
            },
        )
        .detach();
        cx.on_focus_out(
            &new_list_input.focus_handle(cx),
            window,
            |this, _, _, cx| {
                if matches!(this.mode, Mode::AddingList) {
                    this.mode = Mode::Browsing;
                    cx.notify();
                }
            },
        )
        .detach();
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);
        let mut app = Self {
            hub,
            store,
            live: Vec::new(),
            lists: Vec::new(),
            current: View::Today,
            history: History::new(),
            sidebar_hidden,
            display: Display::default_for(&View::Today),
            display_open: false,
            tasks: Vec::new(),
            headings: Vec::new(),
            mode: Mode::Browsing,
            focus_handle,
            add_input,
            new_list_input,
            list_error: None,
            selected: None,
            collapsed_lists: HashSet::new(),
            undo_stack: Vec::new(),
            toast: None,
            task_scroll: ScrollHandle::new(),
            sidebar_scroll: ScrollHandle::new(),
            now,
        };
        app.refresh(snapshot);
        app
    }

    /// The new-task input. Focusing it enters `Mode::Adding`, and Enter adds the task.
    fn add_input(window: &mut Window, cx: &mut Context<Self>) -> Entity<TextInput> {
        let input = cx.new(|cx| TextInput::new("Task name", "", cx));
        cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Submit => this.submit_add(cx),
            InputEvent::Cancel => this.leave_add(window, cx),
        })
        .detach();
        cx.on_focus_in(&input.focus_handle(cx), window, |this, window, cx| {
            this.finish_edit(true, window, cx);
            this.mode = Mode::Adding;
            cx.notify();
        })
        .detach();
        cx.on_focus_out(&input.focus_handle(cx), window, |this, _, _, cx| {
            if matches!(this.mode, Mode::Adding) {
                this.mode = Mode::Browsing;
                cx.notify();
            }
        })
        .detach();
        input
    }

    /// Replaces the view with a snapshot of the store, as of today. A current list that no
    /// longer exists (deleted here or on another device) falls back to Inbox, and leaves
    /// the history.
    fn refresh(&mut self, snapshot: Snapshot) {
        self.live = snapshot.tasks.into_iter().filter(|t| !t.deleted).collect();
        self.lists = snapshot.lists.into_iter().filter(|l| !l.deleted).collect();
        self.lists
            .sort_by(|a, b| (a.order, &a.name, a.id).cmp(&(b.order, &b.name, b.id)));
        if let View::List(id) = self.current
            && home(id, &self.lists) != id
        {
            self.current = View::List(INBOX);
            self.selected = None;
        }
        if let Mode::Menu(Menu::ConfirmDelete(id)) = self.mode
            && !self.lists.iter().any(|l| l.id == id)
        {
            self.mode = Mode::Menu(Menu::Items);
        }
        let lists = &self.lists;
        self.history.retain(&self.current, |view| match view {
            View::Today | View::Upcoming | View::Labels | View::Label(_) | View::Settings => true,
            View::List(id) => home(*id, lists) == *id,
        });
        self.arrange();
    }

    /// Reads `current`'s display options and lays out its tasks with them.
    fn arrange(&mut self) {
        let stored = self
            .store
            .lock()
            .unwrap()
            .setting(&Display::key(&self.current))
            .unwrap_or_else(|e| {
                eprintln!("read setting: {e}");
                None
            });
        self.display = stored.map_or_else(
            || Display::default_for(&self.current),
            |text| Display::decode(&self.current, &text),
        );
        let sections = display::arrange(
            &self.live,
            &self.lists,
            &self.current,
            self.display,
            self.today(),
        );
        self.tasks.clear();
        self.headings.clear();
        for section in sections {
            if let Some(heading) = section.heading {
                self.headings.push((self.tasks.len(), heading));
            }
            self.tasks.extend(section.tasks);
        }
    }

    /// Saves `display` for the current view on this device, and lays the view out again. The
    /// selection stays on its task, which may have moved.
    fn set_display(&mut self, display: Display, cx: &mut Context<Self>) {
        if let Err(e) = self
            .store
            .lock()
            .unwrap()
            .set_setting(&Display::key(&self.current), &display.encode())
        {
            eprintln!("save setting: {e}");
        }
        self.arrange();
        if let Some(ix) = self.selected_index() {
            self.task_scroll.scroll_to_item(ix);
        } else {
            self.selected = None;
        }
        cx.notify();
    }

    /// Settings and Labels overview have no task list, so they have no Display menu.
    fn toggle_display(&mut self, _: &ToggleDisplay, _: &mut Window, cx: &mut Context<Self>) {
        self.display_open = !self.display_open && self.current.has_tasks();
        cx.notify();
    }

    fn close_display(&mut self, _: &CloseDisplay, _: &mut Window, cx: &mut Context<Self>) {
        if self.display_open {
            self.display_open = false;
            cx.notify();
        }
    }

    /// The one path every local edit takes: stamp, persist, refresh the view, sync.
    /// Tasks and lists go in one transaction, so deleting a list is atomic with its tasks.
    fn save_all(&mut self, mut tasks: Vec<Task>, mut lists: Vec<List>, cx: &mut Context<Self>) {
        let now = chrono::Utc::now();
        for t in &mut tasks {
            t.updated_at = now;
        }
        for l in &mut lists {
            l.updated_at = now;
        }
        let mut store = self.store.lock().unwrap();
        if let Err(e) = store.merge_snapshot(Snapshot { tasks, lists }) {
            return eprintln!("save: {e}");
        }
        let snapshot = load(&store);
        drop(store);
        self.refresh(snapshot);
        cx.notify();
        self.hub.update(cx, |hub, cx| hub.edited(cx));
    }

    fn save(&mut self, task: Task, cx: &mut Context<Self>) {
        self.save_all(vec![task], Vec::new(), cx);
    }

    fn push_undo(&mut self, tasks: Vec<Task>, lists: Vec<List>, toast: Option<&'static str>) {
        if self.undo_stack.len() >= MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(UndoEntry { tasks, lists });
        if let Some(msg) = toast {
            self.toast = Some(msg);
        }
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.undo_stack.pop() else {
            return;
        };
        self.toast = None;
        self.save_all(entry.tasks, entry.lists, cx);
    }

    fn edit(&mut self, id: TaskId, f: impl FnOnce(&mut Task), cx: &mut Context<Self>) {
        let Some(mut task) = self.tasks.iter().find(|t| t.id == id).cloned() else {
            return;
        };
        f(&mut task);
        self.save(task, cx);
    }

    fn focus_add(&mut self, _: &FocusAdd, window: &mut Window, cx: &mut Context<Self>) {
        self.open_add(window, cx);
    }

    /// Turns the Add task row at the end of the view into the new-task input, and scrolls to it.
    fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current.has_tasks() {
            return;
        }
        self.finish_edit(true, window, cx);
        self.mode = Mode::Adding;
        window.focus(&self.add_input.focus_handle(cx));
        self.scroll_to_add_row();
        cx.notify();
    }

    fn leave_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = Mode::Browsing;
        window.focus(&self.focus_handle);
        cx.notify();
    }

    fn submit_add(&mut self, cx: &mut Context<Self>) {
        let raw = self.add_input.read(cx).text().trim().to_owned();
        if raw.is_empty() {
            return;
        }
        let default_list = match &self.current {
            View::Today | View::Upcoming | View::Label(_) => INBOX,
            View::List(id) => *id,
            View::Settings | View::Labels => return,
        };
        let parsed = quick_add::parse_quick_add(&raw, &self.lists, self.today());
        self.add_input.update(cx, input::TextInput::clear);
        let list_id = parsed.list_id.unwrap_or(default_list);
        let mut task = Task::new(list_id, parsed.title);
        task.priority = parsed.priority;
        let mut labels = parsed.labels;
        if let View::Label(tag) = &self.current {
            labels.push(tag.to_string());
        }
        task.set_labels(labels);
        if let Some(schedule) = parsed.schedule {
            task.set_schedule(Some(schedule));
        } else if matches!(self.current, View::Today | View::Upcoming) {
            task.due = Some(self.today());
        }
        self.selected = Some(task.id);
        self.save(task, cx);
        self.scroll_to_add_row();
    }

    fn scroll_to_add_row(&self) {
        self.task_scroll.scroll_to_item(self.tasks.len());
    }

    fn title(&self, view: &View) -> String {
        match view {
            View::Today => "Today".into(),
            View::Upcoming => "Upcoming".into(),
            View::Labels => "Labels".into(),
            View::Label(tag) => format!("@{tag}"),
            View::List(id) => self
                .lists
                .iter()
                .find(|l| l.id == *id)
                .map_or_else(|| "Inbox".into(), |l| l.name.clone()),
            View::Settings => "Settings".into(),
        }
    }

    /// Today, Inbox, then the live lists in display tree order. `secondary-1`..`9` index into this.
    fn sidebar(&self) -> Vec<(View, String)> {
        [View::Today, View::List(INBOX)]
            .into_iter()
            .chain(
                ordered_lists(&self.lists)
                    .into_iter()
                    .map(|(l, _)| View::List(l.id)),
            )
            .map(|view| {
                let name = self.title(&view);
                (view, name)
            })
            .collect()
    }

    /// Undone task count for a view, shown muted at the right edge of its sidebar row.
    fn view_count(&self, view: &View) -> usize {
        let today = self.today();
        match view {
            View::Today => self
                .live
                .iter()
                .filter(|t| notify::is_due(t, today))
                .count(),
            View::Upcoming => self
                .live
                .iter()
                .filter(|t| !t.done && t.due.is_some())
                .count(),
            View::Labels => self.label_counts().len(),
            View::Label(tag) => self
                .live
                .iter()
                .filter(|t| !t.done && t.labels.iter().any(|l| l.eq_ignore_ascii_case(tag)))
                .count(),
            View::List(id) => self
                .live
                .iter()
                .filter(|t| !t.done && home(t.list_id, &self.lists) == *id)
                .count(),
            View::Settings => 0,
        }
    }

    /// Every distinct label in use across live tasks, with its active (undone) task count.
    fn label_counts(&self) -> Vec<(String, usize)> {
        let mut counts: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for task in &self.live {
            for label in &task.labels {
                let entry = counts
                    .entry(label.to_lowercase())
                    .or_insert_with(|| (label.clone(), 0));
                if !task.done {
                    entry.1 += 1;
                }
            }
        }
        counts.into_values().collect()
    }

    /// Shows `view` and records the move, so back returns here.
    fn switch_to(&mut self, view: View, cx: &mut Context<Self>) {
        if self.current == view {
            return;
        }
        self.history.visit(self.current.clone());
        self.show(view, cx);
    }

    fn show(&mut self, view: View, cx: &mut Context<Self>) {
        self.display_open &= view.has_tasks();
        self.current = view;
        self.selected = None;
        self.arrange();
        cx.notify();
    }

    fn select_list(&mut self, action: &SelectList, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((view, _)) = self.sidebar().into_iter().nth(action.0) {
            self.switch_to(view, cx);
        }
    }

    fn go_back(&mut self, _: &GoBack, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.history.back(self.current.clone()) {
            self.show(view, cx);
        }
    }

    fn go_forward(&mut self, _: &GoForward, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.history.forward(self.current.clone()) {
            self.show(view, cx);
        }
    }

    fn open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        self.switch_to(View::Settings, cx);
    }

    fn open_upcoming(&mut self, _: &OpenUpcoming, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        self.switch_to(View::Upcoming, cx);
    }

    fn open_labels(&mut self, _: &OpenLabels, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        self.switch_to(View::Labels, cx);
    }

    fn open_search(&mut self, _: &OpenSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        self.display_open = false;
        let input = cx.new(|cx| TextInput::new("Search tasks, lists, labels…", "", cx));
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Submit => this.confirm_search(window, cx),
            InputEvent::Cancel => this.close_search(window, cx),
        });
        let blur = cx.on_focus_out(&input.focus_handle(cx), window, |this, _, window, cx| {
            if matches!(this.mode, Mode::Searching { .. }) {
                this.close_search(window, cx);
            }
        });
        window.focus(&input.focus_handle(cx));
        self.mode = Mode::Searching {
            input,
            selected: 0,
            _subscriptions: [events, blur],
        };
        cx.notify();
    }

    fn search_hits(&self, cx: &App) -> Vec<search::SearchHit> {
        let Mode::Searching { input, .. } = &self.mode else {
            return Vec::new();
        };
        search::search(
            input.read(cx).text(),
            &self.live,
            &self.lists,
            &self.label_counts(),
        )
    }

    fn search_next(&mut self, _: &SearchNext, _: &mut Window, cx: &mut Context<Self>) {
        let len = self.search_hits(cx).len();
        if let Mode::Searching { selected, .. } = &mut self.mode
            && len > 0
        {
            *selected = (*selected + 1).min(len - 1);
            cx.notify();
        }
    }

    fn search_prev(&mut self, _: &SearchPrev, _: &mut Window, cx: &mut Context<Self>) {
        if let Mode::Searching { selected, .. } = &mut self.mode {
            *selected = selected.saturating_sub(1);
            cx.notify();
        }
    }

    fn confirm_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hits = self.search_hits(cx);
        let Mode::Searching { selected, .. } = self.mode else {
            return;
        };
        let pick = hits.get(selected).or_else(|| hits.first()).cloned();
        self.close_search(window, cx);
        if let Some(hit) = pick {
            self.activate_search_hit(hit, cx);
        }
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Searching { .. }) {
            self.mode = Mode::Browsing;
            window.focus(&self.focus_handle);
            cx.notify();
        }
    }

    fn activate_search_hit(&mut self, hit: search::SearchHit, cx: &mut Context<Self>) {
        match hit {
            search::SearchHit::View(view) => self.switch_to(view, cx),
            search::SearchHit::Task { id, list_id, .. } => {
                self.switch_to(View::List(list_id), cx);
                self.selected = Some(id);
                if let Some(ix) = self.selected_index() {
                    self.task_scroll.scroll_to_item(ix);
                }
                cx.notify();
            }
        }
    }

    fn toggle_favorite(&mut self, _: &ToggleFavorite, _: &mut Window, cx: &mut Context<Self>) {
        let Some(mut list) = self.current_list().cloned() else {
            return;
        };
        list.favorite = !list.favorite;
        self.save_all(Vec::new(), vec![list], cx);
    }

    /// Eligible parent lists for `id`: `None` (top level) plus every other top-level list.
    /// Lists that already have children cannot themselves become children, keeping depth at 1.
    fn parent_targets(&self, id: ListId) -> Vec<Option<ListId>> {
        let has_children = self
            .lists
            .iter()
            .any(|l| effective_parent(l, &self.lists) == Some(id));
        let mut out = vec![None];
        if !has_children {
            out.extend(
                self.lists
                    .iter()
                    .filter(|l| l.id != id && effective_parent(l, &self.lists).is_none())
                    .map(|l| Some(l.id)),
            );
        }
        out
    }

    fn nest_list(&mut self, _: &NestList, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.current_list().cloned() else {
            return;
        };
        let current_parent = effective_parent(&list, &self.lists);
        let selected = self
            .parent_targets(list.id)
            .iter()
            .position(|&p| p == current_parent)
            .unwrap_or(0);
        self.finish_edit(true, window, cx);
        self.display_open = false;
        window.focus(&self.focus_handle);
        self.mode = Mode::SettingParent {
            id: list.id,
            selected,
        };
        cx.notify();
    }

    fn apply_parent(&mut self, id: ListId, parent_id: Option<ListId>, cx: &mut Context<Self>) {
        self.mode = Mode::Browsing;
        let Some(mut list) = self.lists.iter().find(|l| l.id == id).cloned() else {
            return cx.notify();
        };
        if list.parent_id == parent_id {
            cx.notify();
        } else {
            list.parent_id = parent_id;
            list.order = self.next_order_under(parent_id);
            self.save_all(Vec::new(), vec![list], cx);
        }
    }

    /// Siblings sharing `parent`, already in sidebar display order.
    fn siblings_under(&self, parent: Option<ListId>) -> Vec<List> {
        self.lists
            .iter()
            .filter(|l| effective_parent(l, &self.lists) == parent)
            .cloned()
            .collect()
    }

    /// Order for a newly added or reparented list: `0` if siblings use alphabetical order,
    /// otherwise placed after the last custom-ordered sibling.
    fn next_order_under(&self, parent: Option<ListId>) -> i32 {
        let siblings = self.siblings_under(parent);
        if siblings.iter().any(|l| l.order != 0) {
            siblings
                .iter()
                .map(|l| l.order)
                .max()
                .unwrap_or(0)
                .saturating_add(10)
        } else {
            0
        }
    }

    fn can_move_list(&self, id: ListId, delta: isize) -> bool {
        let Some(list) = self.lists.iter().find(|l| l.id == id) else {
            return false;
        };
        let siblings = self.siblings_under(effective_parent(list, &self.lists));
        let Some(ix) = siblings.iter().position(|l| l.id == id) else {
            return false;
        };
        ix.checked_add_signed(delta)
            .is_some_and(|next| next < siblings.len())
    }

    fn move_list_up(&mut self, _: &MoveListUp, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = self.current_list() {
            self.move_list_by(list.id, -1, cx);
        }
    }

    fn move_list_down(&mut self, _: &MoveListDown, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = self.current_list() {
            self.move_list_by(list.id, 1, cx);
        }
    }

    fn move_list_by(&mut self, id: ListId, delta: isize, cx: &mut Context<Self>) {
        let Some(list) = self.lists.iter().find(|l| l.id == id) else {
            return;
        };
        let mut siblings = self.siblings_under(effective_parent(list, &self.lists));
        let Some(ix) = siblings.iter().position(|l| l.id == id) else {
            return;
        };
        let Some(target) = ix.checked_add_signed(delta) else {
            return;
        };
        if target >= siblings.len() {
            return;
        }
        let item = siblings.remove(ix);
        siblings.insert(target, item);
        self.save_sibling_order(siblings, cx);
    }

    fn reorder_list_onto(&mut self, dragged: ListId, target: ListId, cx: &mut Context<Self>) {
        if dragged == target {
            return;
        }
        let Some(dragged_list) = self.lists.iter().find(|l| l.id == dragged) else {
            return;
        };
        let Some(target_list) = self.lists.iter().find(|l| l.id == target) else {
            return;
        };
        let dragged_parent = effective_parent(dragged_list, &self.lists);
        let target_parent = effective_parent(target_list, &self.lists);
        if dragged_parent != target_parent {
            return;
        }
        let mut siblings = self.siblings_under(target_parent);
        let (Some(from), Some(to)) = (
            siblings.iter().position(|l| l.id == dragged),
            siblings.iter().position(|l| l.id == target),
        ) else {
            return;
        };
        let item = siblings.remove(from);
        siblings.insert(to, item);
        self.save_sibling_order(siblings, cx);
    }

    fn save_sibling_order(&mut self, siblings: Vec<List>, cx: &mut Context<Self>) {
        let changed: Vec<List> = siblings
            .into_iter()
            .enumerate()
            .filter_map(|(ix, mut list)| {
                let order =
                    i32::try_from(ix.saturating_add(1).saturating_mul(10)).unwrap_or(i32::MAX);
                if list.order == order {
                    None
                } else {
                    list.order = order;
                    Some(list)
                }
            })
            .collect();
        if !changed.is_empty() {
            self.save_all(Vec::new(), changed, cx);
        }
    }

    fn set_zoom(&self, zoom: impl FnOnce(Zoom) -> Zoom, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| {
            let next = zoom(hub.zoom());
            hub.set_zoom(next, cx);
        });
    }

    fn zoom_in(&mut self, _: &ZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(Zoom::zoomed_in, cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(Zoom::zoomed_out, cx);
    }

    fn zoom_reset(&mut self, _: &ZoomReset, _: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(|_| Zoom::default(), cx);
    }

    fn toggle_sidebar(&mut self, _: &ToggleSidebar, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        if matches!(self.mode, Mode::AddingList) {
            self.leave_new_list(window, cx);
        }
        self.sidebar_hidden = !self.sidebar_hidden;
        let value = if self.sidebar_hidden { "1" } else { "0" };
        if let Err(e) = self
            .store
            .lock()
            .unwrap()
            .set_setting(SIDEBAR_HIDDEN, value)
        {
            eprintln!("save setting: {e}");
        }
        cx.notify();
    }

    fn new_list(&mut self, _: &NewList, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        self.mode = Mode::AddingList;
        self.list_error = None;
        window.focus(&self.new_list_input.focus_handle(cx));
        cx.notify();
    }

    fn leave_new_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = Mode::Browsing;
        self.list_error = None;
        window.focus(&self.focus_handle);
        cx.notify();
    }

    fn submit_new_list(&mut self, cx: &mut Context<Self>) {
        let text = self.new_list_input.read(cx).text().to_owned();
        if text.trim().is_empty() {
            return;
        }
        let spec = match list_name::parse(&text) {
            Ok(spec) => spec,
            Err(e) => {
                self.list_error = Some(e);
                cx.notify();
                return;
            }
        };
        self.list_error = None;
        self.new_list_input.update(cx, input::TextInput::clear);
        let mut list = List::new(spec.name);
        list.emoji = spec.emoji;
        list.color = spec.color;
        list.order = self.next_order_under(None);
        let id = list.id;
        self.save_all(Vec::new(), vec![list], cx);
        self.switch_to(View::List(id), cx);
    }

    fn rename_list(&mut self, _: &RenameList, window: &mut Window, cx: &mut Context<Self>) {
        if let View::List(id) = self.current {
            self.start_rename(id, window, cx);
        }
    }

    fn start_rename(&mut self, id: ListId, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        let Some(text) = self
            .lists
            .iter()
            .find(|l| l.id == id)
            .map(list_name::format)
        else {
            return;
        };
        self.list_error = None;
        let input = cx.new(|cx| TextInput::new("", &text, cx));
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Submit => this.submit_rename(window, cx),
            InputEvent::Cancel => this.finish_edit(false, window, cx),
        });
        let blur = cx.on_focus_out(&input.focus_handle(cx), window, |this, _, window, cx| {
            this.finish_edit(true, window, cx);
        });
        window.focus(&input.focus_handle(cx));
        self.mode = Mode::RenamingList {
            id,
            input,
            _subscriptions: [events, blur],
        };
        cx.notify();
    }

    fn submit_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::RenamingList { input, .. } = &self.mode else {
            return;
        };
        match list_name::parse(input.read(cx).text()) {
            Ok(_) => self.finish_edit(true, window, cx),
            Err(e) => {
                self.list_error = Some(e);
                cx.notify();
            }
        }
    }

    /// The swatch row's click: rewrites the `#colour` suffix of the open list-name input.
    fn pick_color(&mut self, color: Option<ListColor>, cx: &mut Context<Self>) {
        let input = match &self.mode {
            Mode::RenamingList { input, .. } => input,
            Mode::AddingList => &self.new_list_input,
            _ => return,
        };
        let text = list_name::with_color(input.read(cx).text(), color);
        input.update(cx, |input, cx| input.set_text(&text, cx));
        self.list_error = None;
        cx.notify();
    }

    /// Opens the "…" menu, asking to confirm the delete of the current list.
    fn delete_list(&mut self, _: &DeleteList, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = self.current_list() {
            let id = list.id;
            self.open_menu(Menu::ConfirmDelete(id), window, cx);
        }
    }

    fn confirm_delete_list(
        &mut self,
        _: &ConfirmDeleteList,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Mode::Menu(Menu::ConfirmDelete(id)) = self.mode else {
            return;
        };
        self.mode = Mode::Browsing;
        let Some(mut list) = self.lists.iter().find(|l| l.id == id).cloned() else {
            return cx.notify();
        };
        let before_lists: Vec<List> = std::iter::once(list.clone())
            .chain(
                self.lists
                    .iter()
                    .filter(|l| l.parent_id == Some(list.id))
                    .cloned(),
            )
            .collect();
        let before_tasks: Vec<Task> = self
            .live
            .iter()
            .filter(|t| t.list_id == list.id)
            .cloned()
            .collect();
        self.push_undo(before_tasks.clone(), before_lists, Some("List deleted"));
        list.deleted = true;
        let mut changed_lists = vec![list.clone()];
        for child in self.lists.iter().filter(|l| l.parent_id == Some(list.id)) {
            let mut promoted = child.clone();
            promoted.parent_id = None;
            changed_lists.push(promoted);
        }
        let tasks = before_tasks
            .into_iter()
            .map(|mut t| {
                t.deleted = true;
                t
            })
            .collect();
        self.save_all(tasks, changed_lists, cx);
    }

    /// The stored list the view shows. None for virtual views and Inbox.
    fn current_list(&self) -> Option<&List> {
        let View::List(id) = self.current else {
            return None;
        };
        self.lists.iter().find(|l| l.id == id)
    }

    fn open_menu(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        self.list_error = None;
        window.focus(&self.focus_handle);
        self.display_open = false;
        self.mode = Mode::Menu(menu);
        cx.notify();
    }

    fn show_menu(&mut self, _: &OpenMenu, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu(Menu::Items, window, cx);
    }

    fn close_menu(&mut self, _: &CloseMenu, _: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Menu(_) | Mode::TaskMenu { .. }) {
            self.mode = Mode::Browsing;
            cx.notify();
        }
    }

    fn open_task_menu(
        &mut self,
        id: TaskId,
        position: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_edit(true, window, cx);
        self.list_error = None;
        self.display_open = false;
        self.selected = Some(id);
        window.focus(&self.focus_handle);
        self.mode = Mode::TaskMenu { id, position };
        cx.notify();
    }

    fn toggle_shortcuts(
        &mut self,
        _: &ToggleShortcuts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.mode, Mode::Shortcuts) {
            self.mode = Mode::Browsing;
        } else {
            self.finish_edit(true, window, cx);
            self.display_open = false;
            window.focus(&self.focus_handle);
            self.mode = Mode::Shortcuts;
        }
        cx.notify();
    }

    fn sync_now(&mut self, _: &SyncNow, _: &mut Window, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| hub.sync_now(cx));
    }

    /// The done tasks that belong to the current view, also those "Show completed" hides.
    fn completed_in_view(&self) -> Vec<Task> {
        let display = Display {
            show_completed: true,
            ..self.display
        };
        display::arrange(
            &self.live,
            &self.lists,
            &self.current,
            display,
            self.today(),
        )
        .into_iter()
        .flat_map(|section| section.tasks)
        .filter(|t| t.done)
        .collect()
    }

    fn delete_completed(&mut self, _: &DeleteCompleted, _: &mut Window, cx: &mut Context<Self>) {
        let before = self.completed_in_view();
        if before.is_empty() {
            return;
        }
        self.push_undo(before.clone(), Vec::new(), Some("Completed tasks deleted"));
        let done: Vec<Task> = before
            .into_iter()
            .map(|mut t| {
                t.deleted = true;
                t
            })
            .collect();
        if self
            .selected
            .is_some_and(|id| done.iter().any(|t| t.id == id))
        {
            self.selected = None;
        }
        self.save_all(done, Vec::new(), cx);
    }

    /// Undone tasks in the current view whose due date is strictly before today.
    fn overdue_in_view(&self) -> Vec<Task> {
        let today = self.today();
        self.live
            .iter()
            .filter(|t| !t.done && t.due.is_some_and(|d| d < today))
            .filter(|t| match &self.current {
                View::Today | View::Upcoming => true,
                View::List(id) => home(t.list_id, &self.lists) == *id,
                View::Label(tag) => t.labels.iter().any(|l| l.eq_ignore_ascii_case(tag)),
                View::Settings | View::Labels => false,
            })
            .cloned()
            .collect()
    }

    /// Moves every overdue task in the current view to today, keeping any time and repeat.
    fn reschedule_overdue(
        &mut self,
        _: &RescheduleOverdue,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.overdue_in_view();
        if before.is_empty() {
            return;
        }
        let today = self.today();
        self.push_undo(
            before.clone(),
            Vec::new(),
            Some("Overdue tasks rescheduled"),
        );
        let updated: Vec<Task> = before
            .into_iter()
            .map(|mut t| {
                t.due = Some(today);
                t
            })
            .collect();
        self.save_all(updated, Vec::new(), cx);
    }

    /// Sets or clears a task's due date from a quick preset chip, keeping any time of day.
    fn apply_due_preset(
        &mut self,
        id: TaskId,
        date: Option<NaiveDate>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mode = Mode::Browsing;
        if let Some(before) = self.live.iter().find(|t| t.id == id).cloned() {
            let mut next = before.clone();
            match date {
                Some(d) => next.due = Some(d),
                None => next.set_due(None),
            }
            if next != before {
                self.push_undo(vec![before], Vec::new(), None);
                self.save(next, cx);
            }
        }
        window.focus(&self.focus_handle);
        cx.notify();
    }

    fn toggle(&mut self, id: TaskId, cx: &mut Context<Self>) {
        let today = self.today();
        if let Some(before) = self.tasks.iter().find(|t| t.id == id).cloned() {
            let msg = if before.done {
                "Task reopened"
            } else {
                "Task completed"
            };
            self.push_undo(vec![before], Vec::new(), Some(msg));
        }
        self.edit(
            id,
            |t| {
                if t.done {
                    t.done = false;
                } else {
                    t.complete(today);
                }
            },
            cx,
        );
    }

    fn selected_index(&self) -> Option<usize> {
        let id = self.selected?;
        self.tasks.iter().position(|t| t.id == id)
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(last) = self.tasks.len().checked_sub(1) else {
            return;
        };
        let ix = match self.selected_index() {
            Some(ix) => ix.saturating_add_signed(delta).min(last),
            None if delta > 0 => 0,
            None => last,
        };
        self.selected = Some(self.tasks[ix].id);
        self.task_scroll.scroll_to_item(ix);
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(1, cx);
    }

    fn select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(-1, cx);
    }

    fn toggle_selected(&mut self, _: &ToggleSelected, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            self.toggle(id, cx);
            if let Some(ix) = self.selected_index() {
                self.task_scroll.scroll_to_item(ix);
            }
        }
    }

    fn delete_selected(&mut self, _: &DeleteSelected, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            self.delete_task(id, cx);
        }
    }

    fn delete_task(&mut self, id: TaskId, cx: &mut Context<Self>) {
        let Some(ix) = self.tasks.iter().position(|t| t.id == id) else {
            return;
        };
        let before = self.tasks[ix].clone();
        self.push_undo(vec![before], Vec::new(), Some("Task deleted"));
        self.edit(id, |t| t.deleted = true, cx);
        let next = ix.min(self.tasks.len().saturating_sub(1));
        self.selected = self.tasks.get(next).map(|t| t.id);
    }

    fn today(&self) -> NaiveDate {
        (self.now)().date()
    }

    fn edit_due(&mut self, _: &EditDue, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            self.start_due(id, window, cx);
        }
    }

    fn start_due(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        let Some(task) = self.tasks.iter().find(|t| t.id == id) else {
            return;
        };
        let current = task.schedule().map(edit_text).unwrap_or_default();
        let input = cx.new(|cx| TextInput::new("Due: today, fri 9am, +3, 12/24…", &current, cx));
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Submit => this.submit_due(window, cx),
            InputEvent::Cancel => this.finish_edit(false, window, cx),
        });
        let blur = cx.on_focus_out(&input.focus_handle(cx), window, |this, _, window, cx| {
            this.finish_edit(false, window, cx);
        });
        window.focus(&input.focus_handle(cx));
        self.mode = Mode::EditingDue {
            id,
            input,
            error: None,
            _subscriptions: [events, blur],
        };
        cx.notify();
    }

    fn submit_due(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let today = self.today();
        let Mode::EditingDue { input, error, .. } = &mut self.mode else {
            return;
        };
        match parse_due(input.read(cx).text(), today) {
            Ok(_) => self.finish_edit(true, window, cx),
            Err(e) => {
                *error = Some(e);
                cx.notify();
            }
        }
    }

    fn edit_notes(&mut self, _: &EditNotes, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            self.start_notes(id, window, cx);
        }
    }

    fn edit_labels(&mut self, _: &EditLabels, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            self.start_labels(id, window, cx);
        }
    }

    fn start_labels(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        let Some(task) = self.tasks.iter().find(|t| t.id == id) else {
            return;
        };
        let current = task.labels.join(", ");
        let input = cx.new(|cx| TextInput::new("Labels: errands, phone…", &current, cx));
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Submit => this.finish_edit(true, window, cx),
            InputEvent::Cancel => this.finish_edit(false, window, cx),
        });
        let blur = cx.on_focus_out(&input.focus_handle(cx), window, |this, _, window, cx| {
            this.finish_edit(true, window, cx);
        });
        window.focus(&input.focus_handle(cx));
        self.mode = Mode::EditingLabels {
            id,
            input,
            _subscriptions: [events, blur],
        };
        cx.notify();
    }

    fn set_priority(&mut self, action: &SetPriority, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            self.set_task_priority(id, action.0, cx);
        }
    }

    fn set_task_priority(&mut self, id: TaskId, priority: Priority, cx: &mut Context<Self>) {
        if self
            .tasks
            .iter()
            .any(|t| t.id == id && t.priority != priority)
        {
            self.edit(id, |t| t.priority = priority, cx);
        }
    }

    /// Inbox followed by every live list, in sidebar order, for the Move-task picker.
    fn move_targets(&self) -> Vec<ListId> {
        std::iter::once(INBOX)
            .chain(self.lists.iter().map(|l| l.id))
            .collect()
    }

    fn move_task(&mut self, _: &MoveTask, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            self.start_move_task(id, window, cx);
        }
    }

    fn start_move_task(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.tasks.iter().find(|t| t.id == id) else {
            return;
        };
        let current = home(task.list_id, &self.lists);
        let selected = self
            .move_targets()
            .iter()
            .position(|&list_id| list_id == current)
            .unwrap_or(0);
        self.finish_edit(true, window, cx);
        self.display_open = false;
        self.selected = Some(id);
        window.focus(&self.focus_handle);
        self.mode = Mode::MovingTask { id, selected };
        cx.notify();
    }

    fn apply_move(&mut self, id: TaskId, target: ListId, cx: &mut Context<Self>) {
        self.mode = Mode::Browsing;
        if let Some(before) = self
            .tasks
            .iter()
            .find(|t| t.id == id && t.list_id != target)
            .cloned()
        {
            self.push_undo(vec![before], Vec::new(), Some("Task moved"));
            self.edit(id, |t| t.list_id = target, cx);
        } else {
            cx.notify();
        }
    }

    fn modal_next(&mut self, _: &ModalNext, _: &mut Window, cx: &mut Context<Self>) {
        let len = match self.mode {
            Mode::MovingTask { .. } => self.move_targets().len(),
            Mode::SettingParent { id, .. } => self.parent_targets(id).len(),
            _ => return,
        };
        if let Mode::MovingTask { selected, .. } | Mode::SettingParent { selected, .. } =
            &mut self.mode
            && len > 0
        {
            *selected = (*selected + 1).min(len - 1);
            cx.notify();
        }
    }

    fn modal_prev(&mut self, _: &ModalPrev, _: &mut Window, cx: &mut Context<Self>) {
        match &mut self.mode {
            Mode::MovingTask { selected, .. } | Mode::SettingParent { selected, .. } => {
                *selected = selected.saturating_sub(1);
                cx.notify();
            }
            _ => {}
        }
    }

    fn modal_confirm(&mut self, _: &ModalConfirm, _: &mut Window, cx: &mut Context<Self>) {
        match self.mode {
            Mode::MovingTask { id, selected } => {
                if let Some(&target) = self.move_targets().get(selected) {
                    self.apply_move(id, target, cx);
                }
            }
            Mode::SettingParent { id, selected } => {
                if let Some(&parent) = self.parent_targets(id).get(selected) {
                    self.apply_parent(id, parent, cx);
                }
            }
            _ => {}
        }
    }

    fn modal_close(&mut self, _: &ModalClose, _: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.mode,
            Mode::MovingTask { .. } | Mode::SettingParent { .. } | Mode::Shortcuts
        ) {
            self.mode = Mode::Browsing;
            cx.notify();
        }
    }

    fn start_notes(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        let Some(task) = self.tasks.iter().find(|t| t.id == id) else {
            return;
        };
        let line = notes::first_line(&task.notes).to_owned();
        let input = cx.new(|cx| TextInput::new("Notes", &line, cx));
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Submit => this.finish_edit(true, window, cx),
            InputEvent::Cancel => this.finish_edit(false, window, cx),
        });
        let blur = cx.on_focus_out(&input.focus_handle(cx), window, |this, _, window, cx| {
            this.finish_edit(true, window, cx);
        });
        window.focus(&input.focus_handle(cx));
        self.mode = Mode::EditingNotes {
            id,
            input,
            _subscriptions: [events, blur],
        };
        cx.notify();
    }

    fn edit_selected(&mut self, _: &EditSelected, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            self.start_edit(id, window, cx);
        }
    }

    fn start_edit(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        let Some(title) = self
            .tasks
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.title.clone())
        else {
            return;
        };
        self.selected = Some(id);
        let input = cx.new(|cx| TextInput::new("", &title, cx));
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Submit => this.finish_edit(true, window, cx),
            InputEvent::Cancel => this.finish_edit(false, window, cx),
        });
        let blur = cx.on_focus_out(&input.focus_handle(cx), window, |this, _, window, cx| {
            this.finish_edit(true, window, cx);
        });
        window.focus(&input.focus_handle(cx));
        self.mode = Mode::Editing {
            id,
            input,
            _subscriptions: [events, blur],
        };
        cx.notify();
    }

    /// A no-op outside Editing and `RenamingList`, so blur and Enter can both end an edit without double-saving.
    fn finish_edit(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.mode, Mode::Browsing) {
            Mode::Editing { id, input, .. } => {
                let title = input.read(cx).text().trim().to_owned();
                if commit && !title.is_empty() {
                    self.edit(id, |t| t.title = title, cx);
                }
            }
            Mode::EditingDue { id, input, .. } => {
                let due = parse_due(input.read(cx).text(), self.today());
                if commit
                    && let Ok(due) = due
                    && self.tasks.iter().any(|t| t.id == id && t.schedule() != due)
                {
                    self.edit(id, |t| t.set_schedule(due), cx);
                }
            }
            Mode::EditingNotes { id, input, .. } => {
                let line = input.read(cx).text().to_owned();
                let notes = self
                    .tasks
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| notes::replace_first_line(&t.notes, &line));
                if commit
                    && let Some(notes) = notes
                    && self.tasks.iter().any(|t| t.id == id && t.notes != notes)
                {
                    self.edit(id, |t| t.notes = notes, cx);
                }
            }
            Mode::EditingLabels { id, input, .. } => {
                let labels = quick_add::parse_labels(input.read(cx).text());
                if commit && self.tasks.iter().any(|t| t.id == id && t.labels != labels) {
                    self.edit(id, |t| t.labels = labels, cx);
                }
            }
            Mode::RenamingList { id, input, .. } => {
                let spec = list_name::parse(input.read(cx).text());
                let list = self.lists.iter().find(|l| l.id == id).cloned();
                if let Some(mut list) = list
                    && commit
                    && let Ok(spec) = spec
                    && (&spec.name, &spec.emoji, spec.color)
                        != (&list.name, &list.emoji, list.color)
                {
                    list.name = spec.name;
                    list.emoji = spec.emoji;
                    list.color = spec.color;
                    self.save_all(Vec::new(), vec![list], cx);
                }
            }
            other => {
                self.mode = other;
                return;
            }
        }
        self.list_error = None;
        window.focus(&self.focus_handle);
        cx.notify();
    }
}

impl Render for TodoApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(self.hub.read(cx).zoom().rem_size());
        let theme = cx.theme();
        let mode_context = match self.mode {
            Mode::Browsing => "Browsing",
            Mode::Adding => "Adding",
            Mode::Editing { .. } => "Editing",
            Mode::EditingDue { .. } => "EditingDue",
            Mode::EditingNotes { .. } => "EditingNotes",
            Mode::EditingLabels { .. } => "EditingLabels",
            Mode::MovingTask { .. } | Mode::SettingParent { .. } | Mode::Shortcuts => "Modal",
            Mode::Searching { .. } => "Searching",
            Mode::AddingList => "AddingList",
            Mode::RenamingList { .. } => "RenamingList",
            Mode::Menu(_) | Mode::TaskMenu { .. } => "Menu",
        };
        div()
            .key_context(format!("{CONTEXT} {mode_context}").as_str())
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::focus_add))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::toggle_selected))
            .on_action(cx.listener(Self::edit_selected))
            .on_action(cx.listener(Self::edit_due))
            .on_action(cx.listener(Self::edit_notes))
            .on_action(cx.listener(Self::edit_labels))
            .on_action(cx.listener(Self::set_priority))
            .on_action(cx.listener(Self::move_task))
            .on_action(cx.listener(Self::delete_selected))
            .on_action(cx.listener(Self::select_list))
            .on_action(cx.listener(Self::new_list))
            .on_action(cx.listener(Self::rename_list))
            .on_action(cx.listener(Self::delete_list))
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::go_back))
            .on_action(cx.listener(Self::go_forward))
            .on_action(cx.listener(Self::toggle_display))
            .on_action(cx.listener(Self::close_display))
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(Self::open_upcoming))
            .on_action(cx.listener(Self::open_labels))
            .on_action(cx.listener(Self::open_search))
            .on_action(cx.listener(Self::search_next))
            .on_action(cx.listener(Self::search_prev))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::toggle_favorite))
            .on_action(cx.listener(Self::nest_list))
            .on_action(cx.listener(Self::move_list_up))
            .on_action(cx.listener(Self::move_list_down))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::zoom_reset))
            .on_action(cx.listener(Self::show_menu))
            .on_action(cx.listener(Self::close_menu))
            .on_action(cx.listener(Self::confirm_delete_list))
            .on_action(cx.listener(Self::sync_now))
            .on_action(cx.listener(Self::delete_completed))
            .on_action(cx.listener(Self::reschedule_overdue))
            .on_action(cx.listener(Self::toggle_shortcuts))
            .on_action(cx.listener(Self::modal_next))
            .on_action(cx.listener(Self::modal_prev))
            .on_action(cx.listener(Self::modal_confirm))
            .on_action(cx.listener(Self::modal_close))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!self.sidebar_hidden, |d| d.child(self.render_sidebar(cx)))
                    .child(self.render_tasks(cx)),
            )
            .when(self.display_open, |d| d.child(self.render_display_menu(cx)))
            .when_some(self.render_menu(window, cx), ParentElement::child)
            .when_some(self.render_task_menu(window, cx), ParentElement::child)
            .when_some(self.render_move_picker(cx), ParentElement::child)
            .when_some(self.render_parent_picker(cx), ParentElement::child)
            .when_some(self.render_search(cx), ParentElement::child)
            .when_some(self.render_shortcuts(cx), ParentElement::child)
            .when_some(self.render_toast(cx), ParentElement::child)
    }
}

impl TodoApp {
    /// The sidebar toggle, then back and forward, which dim when there is nothing to go to.
    /// The "…" menu button sits at the far right.
    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let button =
            |id: &'static str, icon: &'static str, enabled: bool, action: Box<dyn Action>| {
                action_button(id, enabled, action, theme)
                    .size(rem(28.))
                    .child(svg().path(icon).size(rem(16.)).text_color(if enabled {
                        theme.text_muted
                    } else {
                        theme.text_muted.opacity(0.35)
                    }))
            };
        div()
            .flex_none()
            .h(rem(40.))
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(button(
                "toggle-sidebar",
                assets::SIDEBAR,
                true,
                Box::new(ToggleSidebar),
            ))
            .child(button(
                "back",
                assets::BACK,
                self.history.can_go_back(),
                Box::new(GoBack),
            ))
            .child(button(
                "forward",
                assets::FORWARD,
                self.history.can_go_forward(),
                Box::new(GoForward),
            ))
            .child(button("search", assets::SEARCH, true, Box::new(OpenSearch)))
            .child(div().flex_1())
            .when(self.current.has_tasks(), |d| {
                d.child(button(
                    "display",
                    assets::DISPLAY,
                    true,
                    Box::new(ToggleDisplay),
                ))
                .child(button("menu", assets::MORE, true, Box::new(OpenMenu)))
            })
    }

    /// The Display menu under the toolbar's Display button: sort, group and show completed
    /// for the current view. A pick applies at once and leaves the menu open. A click
    /// outside it, or Escape, closes it.
    fn render_display_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let display = self.display;
        let heading = |text: &'static str| {
            div()
                .px_2()
                .pt_2()
                .pb_1()
                .text_xs()
                .text_color(theme.text_muted)
                .child(text)
        };
        let menu = div()
            .id("display-menu")
            .debug_selector(|| "display-menu".into())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .absolute()
            .top(rem(38.))
            .right(rem(40.))
            .w(rem(200.))
            .p_1()
            .flex()
            .flex_col()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .shadow_lg()
            .text_sm()
            .child(heading("Sort by"))
            .children(Sort::ALL.map(|sort| {
                self.display_option(
                    format!("display-sort-{}", sort.name()),
                    sort.label(),
                    display.sort == sort,
                    Display { sort, ..display },
                    cx,
                )
            }))
            .child(heading("Group by"))
            .children(Group::choices(&self.current).iter().copied().map(|group| {
                self.display_option(
                    format!("display-group-{}", group.name()),
                    group.label(),
                    display.group == group,
                    Display { group, ..display },
                    cx,
                )
            }))
            .child(div().my_1().h(px(1.)).bg(theme.border))
            .child(self.display_option(
                "display-completed".into(),
                "Show completed",
                display.show_completed,
                Display {
                    show_completed: !display.show_completed,
                    ..display
                },
                cx,
            ));
        gpui::deferred(
            div()
                .id("display-backdrop")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.display_open = false;
                        cx.notify();
                    }),
                )
                .child(menu),
        )
    }

    /// A Display menu row: a check while `on`, then `label`. A click applies `next`.
    fn display_option(
        &self,
        id: String,
        label: &'static str,
        on: bool,
        next: Display,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = cx.theme();
        let selector = id.clone();
        div()
            .id(gpui::SharedString::from(id))
            .debug_selector(move || selector.clone())
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|s| s.bg(theme.surface_hover))
            .on_click(cx.listener(move |this, _, _, cx| this.set_display(next, cx)))
            .child(
                svg()
                    .path(assets::CHECK)
                    .size(rem(14.))
                    .flex_none()
                    .text_color(if on {
                        theme.accent
                    } else {
                        gpui::transparent_black()
                    }),
            )
            .child(label)
    }

    /// A group's title over its first row: a list's name, a calendar date, or a due-date group.
    fn render_heading(&self, heading: Heading, theme: &Theme) -> gpui::Div {
        let row = div()
            .debug_selector(|| "heading".into())
            .px(rem(ROW_PAD))
            .pt_3()
            .pb_1()
            .text_sm()
            .font_weight(gpui::FontWeight::SEMIBOLD);
        match heading {
            Heading::List(id) => row.child(self.render_name(&View::List(id), theme)),
            Heading::Due(group) => {
                let overdue = group == display::DueGroup::Overdue;
                row.flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_color(if overdue {
                                theme.danger
                            } else {
                                theme.text_muted
                            })
                            .child(group.label()),
                    )
                    .when(overdue, |d| {
                        d.child(reschedule_button("reschedule-overdue", "Reschedule", theme))
                    })
            }
            Heading::Date(date) => {
                let today = self.today();
                let is_today = date == today;
                let is_tomorrow = Some(date) == today.checked_add_days(Days::new(1));
                let date_part = if date.year() == today.year() {
                    date.format("%b %-d").to_string()
                } else {
                    date.format("%b %-d, %Y").to_string()
                };
                let weekday = date.format("%A");
                let text = if is_today {
                    format!("{date_part} · Today · {weekday}")
                } else if is_tomorrow {
                    format!("{date_part} · Tomorrow · {weekday}")
                } else {
                    format!("{date_part} · {weekday}")
                };
                row.text_color(if is_today {
                    theme.text
                } else {
                    theme.text_muted
                })
                .child(text)
            }
        }
    }

    fn sidebar_view_icon(
        &self,
        view: &View,
        current: bool,
        theme: &Theme,
    ) -> Option<gpui::AnyElement> {
        let color = if current {
            theme.accent
        } else {
            theme.text_muted
        };
        let icon = |path| {
            svg()
                .path(path)
                .size(rem(16.))
                .flex_none()
                .text_color(color)
                .into_any_element()
        };
        match view {
            View::Today => Some(self.today_icon(rem(16.), theme).into_any_element()),
            View::List(list_id) if *list_id == INBOX => Some(icon(assets::INBOX)),
            View::Upcoming => Some(icon(assets::UPCOMING)),
            View::Labels => Some(icon(assets::TAG)),
            _ => None,
        }
    }

    fn render_chevron(
        &self,
        ix: usize,
        parent_id: ListId,
        collapsed: bool,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = cx.theme();
        div()
            .id(("chevron", ix))
            .size(rem(14.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if !this.collapsed_lists.remove(&parent_id) {
                    this.collapsed_lists.insert(parent_id);
                }
                cx.notify();
            }))
            .child(
                svg()
                    .path(if collapsed {
                        assets::CHEVRON_RIGHT
                    } else {
                        assets::CHEVRON_DOWN
                    })
                    .size(rem(12.))
                    .text_color(theme.text_muted),
            )
    }

    /// One clickable sidebar navigation row (built-in view or list), with optional right-aligned count.
    fn render_sidebar_row(
        &self,
        id: (&'static str, usize),
        view: &View,
        indent: bool,
        chevron: Option<(ListId, bool)>,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let theme = cx.theme();
        let current = *view == self.current;
        let renaming = matches!(
            &self.mode,
            Mode::RenamingList { id: rid, .. } if View::List(*rid) == *view
        );
        let count = self.view_count(view);
        let click_view = view.clone();
        let icon = self.sidebar_view_icon(view, current, theme);
        let drag_list = match view {
            View::List(list_id) if *list_id != INBOX && id.0 == "list" => Some(*list_id),
            _ => None,
        };
        let drag_label = gpui::SharedString::from(self.title(view));
        let entry = div()
            .id(id)
            .px_2()
            .when(indent, |d| d.pl(rem(22.)))
            .py_1()
            .rounded_md()
            .border_t_1()
            .border_color(gpui::transparent_black())
            .when(current, |d| {
                d.bg(theme.surface_hover).text_color(theme.accent)
            })
            .hover(|s| s.bg(theme.surface_hover))
            .cursor_pointer()
            .when_some(drag_list, |d, list_id| {
                let label = drag_label.clone();
                let accent = theme.accent;
                d.on_drag(DragList { id: list_id, label }, |drag, _, _, cx| {
                    cx.new(|_| drag.clone())
                })
                .drag_over::<DragList>(move |style, _, _, _| style.border_color(accent))
                .on_drop(cx.listener(move |this, drag: &DragList, _, cx| {
                    this.reorder_list_onto(drag.id, list_id, cx);
                }))
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.switch_to(click_view.clone(), cx);
                if let View::List(list_id) = click_view
                    && event.click_count() >= 2
                {
                    this.start_rename(list_id, window, cx);
                }
            }))
            .flex()
            .items_center()
            .gap_2()
            .children(chevron.map(|(pid, collapsed)| self.render_chevron(id.1, pid, collapsed, cx)))
            .children(icon)
            .child(match &self.mode {
                Mode::RenamingList {
                    id: renaming_id,
                    input,
                    ..
                } if View::List(*renaming_id) == *view => {
                    div().flex_1().min_w_0().child(input.clone())
                }
                _ => div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.render_name(view, theme)),
            })
            .when(!renaming && count > 0, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(count.to_string()),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(entry)
            .when(renaming, |d| d.child(self.render_picker(cx)))
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let favorites: Vec<List> = self.lists.iter().filter(|l| l.favorite).cloned().collect();
        let tree = ordered_lists(&self.lists);
        let section_label = |text: &'static str| {
            div()
                .px_2()
                .pt_2()
                .pb_1()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(text)
        };
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        for (ix, view) in [View::Today, View::List(INBOX), View::Upcoming, View::Labels]
            .into_iter()
            .enumerate()
        {
            rows.push(
                self.render_sidebar_row(("nav", ix), &view, false, None, cx)
                    .into_any_element(),
            );
        }
        if !favorites.is_empty() {
            rows.push(section_label("Favorites").into_any_element());
            for (ix, list) in favorites.into_iter().enumerate() {
                rows.push(
                    self.render_sidebar_row(("fav", ix), &View::List(list.id), false, None, cx)
                        .into_any_element(),
                );
            }
        }
        if !tree.is_empty() {
            rows.push(section_label("Lists").into_any_element());
            for (ix, (list, is_child)) in tree.into_iter().enumerate() {
                if is_child
                    && let Some(parent_id) = effective_parent(&list, &self.lists)
                    && self.collapsed_lists.contains(&parent_id)
                {
                    continue;
                }
                let has_children = !is_child
                    && self
                        .lists
                        .iter()
                        .any(|c| effective_parent(c, &self.lists) == Some(list.id));
                let chevron =
                    has_children.then(|| (list.id, self.collapsed_lists.contains(&list.id)));
                rows.push(
                    self.render_sidebar_row(
                        ("list", ix),
                        &View::List(list.id),
                        is_child,
                        chevron,
                        cx,
                    )
                    .into_any_element(),
                );
            }
        }
        div()
            .w(rem(210.))
            .h_full()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .bg(theme.surface)
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        div()
                            .id("sidebar-lists")
                            .size_full()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .overflow_y_scroll()
                            .track_scroll(&self.sidebar_scroll)
                            .children(rows),
                    )
                    .children(scrollbar(
                        &self.sidebar_scroll,
                        rem(-9.),
                        self.rem_size(cx),
                        theme,
                    )),
            )
            .when(matches!(self.mode, Mode::AddingList), |d| {
                d.child(self.render_picker(cx))
            })
            .child(self.render_new_list(theme))
            .child(self.render_settings_entry(cx))
    }

    /// The new-list input box, its border in the accent while it is open.
    fn render_new_list(&self, theme: &Theme) -> gpui::Div {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(theme.background)
            .border_1()
            .border_color(if matches!(self.mode, Mode::AddingList) {
                theme.accent
            } else {
                theme.border
            })
            .child(self.new_list_input.clone())
    }

    /// The sidebar's last row, under the new-list input: opens Settings, like `secondary-,`.
    fn render_settings_entry(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let current = self.current == View::Settings;
        div()
            .id("settings")
            .debug_selector(|| "settings".into())
            .px_2()
            .py_1()
            .rounded_md()
            .flex()
            .items_center()
            .gap_2()
            .when(current, |d| {
                d.bg(theme.surface_hover).text_color(theme.accent)
            })
            .hover(|s| s.bg(theme.surface_hover))
            .cursor_pointer()
            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx))
            .child(
                svg()
                    .path(assets::SETTINGS)
                    .size(rem(16.))
                    .flex_none()
                    .text_color(if current {
                        theme.accent
                    } else {
                        theme.text_muted
                    }),
            )
            .child("Settings")
    }

    /// The window's rem size, which the zoom sets.
    fn rem_size(&self, cx: &App) -> Pixels {
        self.hub.read(cx).zoom().rem_size()
    }

    /// The Settings view's body: one row per setting, for now the zoom.
    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let zoom = self.hub.read(cx).zoom();
        let button =
            |id: &'static str, label: &'static str, enabled: bool, action: Box<dyn Action>| {
                action_button(id, enabled, action, theme)
                    .h(rem(28.))
                    .min_w(rem(28.))
                    .px_2()
                    .border_1()
                    .border_color(theme.border)
                    .text_color(if enabled {
                        theme.text
                    } else {
                        theme.text_muted.opacity(0.35)
                    })
                    .child(label)
            };
        column("settings").child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .px(rem(ROW_PAD))
                .py_2()
                .rounded_md()
                .bg(theme.surface)
                .child(div().child("Zoom").child(
                    div().text_sm().text_color(theme.text_muted).child(format!(
                        "{SECONDARY}= zoom in, {SECONDARY}- zoom out, {SECONDARY}0 reset"
                    )),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(button(
                            "zoom-out",
                            "−",
                            zoom.zoomed_out() != zoom,
                            Box::new(ZoomOut),
                        ))
                        .child(
                            div()
                                .debug_selector(|| "zoom-value".into())
                                .w(rem(52.))
                                .flex()
                                .justify_center()
                                .child(format!("{}%", zoom.percent())),
                        )
                        .child(button(
                            "zoom-in",
                            "+",
                            zoom.zoomed_in() != zoom,
                            Box::new(ZoomIn),
                        ))
                        .child(button(
                            "zoom-reset",
                            "Reset",
                            zoom != Zoom::default(),
                            Box::new(ZoomReset),
                        )),
                ),
        )
    }

    /// The Labels overview: every label in use across live tasks with its active count.
    fn render_labels_overview(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let labels = self.label_counts();
        column("labels").child(if labels.is_empty() {
            div()
                .px(rem(ROW_PAD))
                .py_2()
                .text_sm()
                .text_color(theme.text_muted)
                .child("No labels yet. Press l on a task or type @label when adding one.")
        } else {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .children(labels.into_iter().enumerate().map(|(ix, (tag, count))| {
                    let target = gpui::SharedString::from(tag.clone());
                    div()
                        .id(("label-row", ix))
                        .px(rem(ROW_PAD))
                        .py_2()
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.surface_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.switch_to(View::Label(target.clone()), cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    svg()
                                        .path(assets::TAG)
                                        .size(rem(16.))
                                        .flex_none()
                                        .text_color(theme.text_muted),
                                )
                                .child(tag),
                        )
                        .when(count > 0, |d| {
                            d.child(
                                div()
                                    .text_sm()
                                    .text_color(theme.text_muted)
                                    .child(count.to_string()),
                            )
                        })
                }))
        })
    }

    /// The header, the rows and the Add task row share one centered `column`. The scroll area
    /// spans the whole pane, so the wheel works in the margins and the scrollbar sits at the
    /// pane's right edge.
    fn render_tasks(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let task_bar = scrollbar(&self.task_scroll, rem(4.), self.rem_size(cx), theme);
        let now = (self.now)();
        let settings = (self.current == View::Settings).then(|| self.render_settings(cx));
        let labels_view = (self.current == View::Labels).then(|| self.render_labels_overview(cx));
        let theme = cx.theme();
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .py_4()
            .child(column("header").child(self.render_header(theme)))
            .children(settings)
            .children(labels_view)
            .when(self.current.has_tasks(), |d| {
                d.child(
                    div()
                        .flex_1()
                        .w_full()
                        .min_h_0()
                        .relative()
                        .child(
                            div()
                                .id("tasks")
                                .debug_selector(|| "tasks".into())
                                .size_full()
                                .flex()
                                .flex_col()
                                .overflow_y_scroll()
                                .track_scroll(&self.task_scroll)
                                .children(self.tasks.iter().enumerate().map(|(ix, task)| {
                                    let heading =
                                        self.headings.iter().find(|(start, _)| *start == ix);
                                    column("row")
                                        .children(
                                            heading
                                                .map(|(_, h)| self.render_heading(*h, cx.theme())),
                                        )
                                        .child(self.render_task(ix, task, now, cx))
                                }))
                                .child(column("add").child(self.render_add(cx))),
                        )
                        .children(task_bar),
                )
            })
    }

    /// Live preview pills under the open Add task input showing recognized quick-add tokens.
    fn render_add_chips(&self, cx: &Context<Self>) -> Vec<gpui::AnyElement> {
        if !matches!(self.mode, Mode::Adding) {
            return Vec::new();
        }
        let theme = cx.theme();
        let parsed =
            quick_add::parse_quick_add(self.add_input.read(cx).text(), &self.lists, self.today());
        let now = (self.now)();
        let chip = |color: Hsla| {
            div()
                .px_2()
                .py(rem(2.))
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .text_xs()
                .text_color(color)
        };
        let mut out = Vec::new();
        if let Some(sched) = parsed.schedule {
            let (due_text, _) = label(sched.due, now);
            out.push(chip(theme.accent).child(due_text).into_any_element());
        }
        if parsed.priority != Priority::None {
            out.push(
                chip(priority_color(parsed.priority, theme))
                    .child(priority_badge(parsed.priority))
                    .into_any_element(),
            );
        }
        for tag in &parsed.labels {
            out.push(
                chip(theme.text_muted)
                    .child(format!("@{tag}"))
                    .into_any_element(),
            );
        }
        if let Some(list_id) = parsed.list_id {
            out.push(
                chip(theme.text_muted)
                    .child(self.render_name(&View::List(list_id), theme))
                    .into_any_element(),
            );
        }
        out
    }

    /// The last row of every view: an accent plus and a muted "Add task" that a click turns
    /// into the new-task input in place. The icon and text sit where a task's checkbox and
    /// title do, and the border is always drawn, so opening it moves nothing.
    fn render_add(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let adding = matches!(self.mode, Mode::Adding);
        let chips = self.render_add_chips(cx);
        div()
            .id("add-task")
            .debug_selector(|| "add-task".into())
            .flex()
            .flex_col()
            .gap_1()
            .px(rem(ROW_PAD))
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(if adding {
                theme.accent
            } else {
                gpui::transparent_black()
            })
            .when(adding, |d| d.bg(theme.surface))
            .when(!adding, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(theme.surface_hover))
                    .on_click(cx.listener(|this, _, window, cx| this.open_add(window, cx)))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(ROW_GAP))
                    .child(
                        svg()
                            .path(assets::PLUS)
                            .size(rem(CHECK))
                            .flex_none()
                            .text_color(theme.accent),
                    )
                    .child(if adding {
                        div().flex_1().min_w_0().child(self.add_input.clone())
                    } else {
                        div().text_color(theme.text_muted).child("Add task")
                    }),
            )
            .when(!chips.is_empty(), |d| {
                d.child(
                    div()
                        .ml(rem(CHECK + ROW_GAP))
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .children(chips),
                )
            })
    }

    /// The first line of the notes under the title, with its links clickable, or the notes
    /// input while it is open. `None` when there are no notes to show.
    fn render_notes(&self, task: &Task, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        let theme = cx.theme();
        if let Mode::EditingNotes { id, input, .. } = &self.mode
            && *id == task.id
        {
            return Some(input.clone().into_any_element());
        }
        let line = notes::first_line(&task.notes);
        if line.is_empty() {
            return None;
        }
        Some(render_linked_text(
            format!("notes-{}", task.id.0),
            line,
            true,
            false,
            theme,
        ))
    }

    /// The left side of the task metadata line: due date with repeat icon, then clickable `@label` tags.
    fn render_meta_left(
        &self,
        task: &Task,
        due: Option<(String, Hsla)>,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let theme = cx.theme();
        let id = task.id;
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_3()
            .gap_y_1()
            .children(due.map(|(text, color)| {
                div()
                    .id(gpui::SharedString::from(format!("due-{}", id.0)))
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_color(color)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.selected = Some(id);
                        this.start_due(id, window, cx);
                    }))
                    .child(
                        svg()
                            .path(assets::CALENDAR)
                            .size(rem(14.))
                            .flex_none()
                            .text_color(color),
                    )
                    .child(text)
                    .when(task.repeat.is_some(), |d| {
                        d.child(
                            svg()
                                .path(assets::REPEAT)
                                .size(rem(14.))
                                .flex_none()
                                .text_color(theme.success),
                        )
                    })
            }))
            .children(task.labels.iter().enumerate().map(|(ix, tag)| {
                let target = gpui::SharedString::from(tag.clone());
                div()
                    .id((gpui::SharedString::from(format!("tag-{}", task.id.0)), ix))
                    .flex()
                    .items_center()
                    .gap(rem(3.))
                    .text_color(theme.text_muted)
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.switch_to(View::Label(target.clone()), cx);
                    }))
                    .child(
                        svg()
                            .path(assets::TAG)
                            .size(rem(12.))
                            .flex_none()
                            .text_color(theme.text_muted),
                    )
                    .child(tag.clone())
            }))
    }

    /// Compact quick-schedule chips shown under the inline due input and inside the task menu.
    fn render_due_presets(&self, id: TaskId, cx: &Context<Self>) -> gpui::Div {
        let theme = cx.theme();
        let today = self.today();
        let tomorrow = today + Days::new(1);
        let next_week = next_monday(today);
        let presets: [(&'static str, &'static str, Option<NaiveDate>); 4] = [
            ("due-preset-today", "Today", Some(today)),
            ("due-preset-tomorrow", "Tomorrow", Some(tomorrow)),
            ("due-preset-next-week", "Next week", Some(next_week)),
            ("due-preset-clear", "Clear", None),
        ];
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .children(presets.into_iter().map(|(sel, label, target)| {
                div()
                    .id(sel)
                    .debug_selector(move || sel.into())
                    .px(rem(6.))
                    .py(rem(2.))
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(if target.is_none() {
                        theme.text_muted
                    } else {
                        theme.text
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.surface_hover))
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.apply_due_preset(id, target, window, cx);
                    }))
                    .child(label)
            }))
    }

    /// The line under the title: due date, labels and list badge, or the inline due/label
    /// editor while open. `None` when there is nothing to show.
    fn render_meta(
        &self,
        task: &Task,
        now: NaiveDateTime,
        cx: &Context<Self>,
    ) -> Option<gpui::Div> {
        let theme = cx.theme();
        let id = task.id;
        let list = list_label(home(task.list_id, &self.lists), &self.current);
        let due = task.due_at().map(|due| {
            let (text, urgency) = label(due, now);
            let color = match urgency {
                _ if task.done => theme.text_muted,
                Urgency::Overdue => theme.danger,
                Urgency::Today => theme.accent,
                Urgency::Later => theme.text_muted,
            };
            (text, color)
        });
        let has_labels = !task.labels.is_empty();
        match &self.mode {
            Mode::EditingDue {
                id: editing,
                input,
                error,
                ..
            } if *editing == id => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w(rem(280.))
                    .child(input.clone())
                    .child(self.render_due_presets(id, cx))
                    .children(error.as_ref().map(|e| {
                        div()
                            .text_sm()
                            .text_color(theme.danger)
                            .child(e.to_string())
                    })),
            ),
            Mode::EditingLabels {
                id: editing, input, ..
            } if *editing == id => Some(div().flex().flex_col().w(rem(240.)).child(input.clone())),
            _ if due.is_some() || has_labels || list.is_some() => Some(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x_2()
                    .gap_y_1()
                    .items_center()
                    .justify_between()
                    .text_sm()
                    .child(self.render_meta_left(task, due, cx))
                    .children(list.map(|list| {
                        let name = self.render_name(&View::List(list), theme);
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_color(theme.text_muted)
                            .when(list == INBOX, |d| {
                                d.child(
                                    svg()
                                        .path(assets::INBOX)
                                        .size(rem(14.))
                                        .flex_none()
                                        .text_color(theme.text_muted),
                                )
                            })
                            .child(name)
                    })),
            ),
            _ => None,
        }
    }

    /// Modal picker to move a task to Inbox or any live list (`m` in browsing mode).
    fn render_move_picker(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let Mode::MovingTask { id, selected } = self.mode else {
            return None;
        };
        let theme = cx.theme();
        let current_list = self
            .tasks
            .iter()
            .find(|t| t.id == id)
            .map(|t| home(t.list_id, &self.lists));
        let targets = self.move_targets();
        let panel = div()
            .id("move-picker")
            .debug_selector(|| "move-picker".into())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(rem(280.))
            .max_h(rem(360.))
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .shadow_lg()
            .text_sm()
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Move task to…"),
            )
            .children(targets.into_iter().enumerate().map(|(ix, list_id)| {
                let is_selected = ix == selected;
                let is_current = current_list == Some(list_id);
                div()
                    .id(("move-target", ix))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .when(is_selected, |d| d.bg(theme.surface_hover))
                    .hover(|s| s.bg(theme.surface_hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.apply_move(id, list_id, cx)))
                    .child(self.render_name(&View::List(list_id), theme))
                    .when(is_current, |d| {
                        d.child(
                            svg()
                                .path(assets::CHECK)
                                .size(rem(14.))
                                .flex_none()
                                .text_color(theme.accent),
                        )
                    })
            }));
        Some(gpui::deferred(
            div()
                .id("move-backdrop")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.modal_close(&ModalClose, window, cx)),
                )
                .child(panel),
        ))
    }

    /// Modal picker to nest the current list under a top-level parent list (or promote to top level).
    fn render_parent_picker(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let Mode::SettingParent { id, selected } = self.mode else {
            return None;
        };
        let theme = cx.theme();
        let current_parent = self
            .lists
            .iter()
            .find(|l| l.id == id)
            .and_then(|l| effective_parent(l, &self.lists));
        let targets = self.parent_targets(id);
        let panel = div()
            .id("parent-picker")
            .debug_selector(|| "parent-picker".into())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(rem(280.))
            .max_h(rem(360.))
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .shadow_lg()
            .text_sm()
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Nest list under…"),
            )
            .children(targets.into_iter().enumerate().map(|(ix, parent_id)| {
                let is_selected = ix == selected;
                let is_current = current_parent == parent_id;
                div()
                    .id(("parent-target", ix))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .when(is_selected, |d| d.bg(theme.surface_hover))
                    .hover(|s| s.bg(theme.surface_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_parent(id, parent_id, cx);
                    }))
                    .child(match parent_id {
                        None => div().text_color(theme.text_muted).child("None (top level)"),
                        Some(pid) => self.render_name(&View::List(pid), theme),
                    })
                    .when(is_current, |d| {
                        d.child(
                            svg()
                                .path(assets::CHECK)
                                .size(rem(14.))
                                .flex_none()
                                .text_color(theme.accent),
                        )
                    })
            }));
        Some(gpui::deferred(
            div()
                .id("parent-backdrop")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.modal_close(&ModalClose, window, cx)),
                )
                .child(panel),
        ))
    }

    /// Floating command/search palette (`Ctrl+K` or `/`).
    fn render_search(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let Mode::Searching {
            input, selected, ..
        } = &self.mode
        else {
            return None;
        };
        let theme = cx.theme();
        let hits = self.search_hits(cx);
        let selected = (*selected).min(hits.len().saturating_sub(1));
        let rows: Vec<gpui::AnyElement> = if hits.is_empty() {
            vec![
                div()
                    .px_2()
                    .py_2()
                    .text_sm()
                    .text_color(theme.text_muted)
                    .child("No matches")
                    .into_any_element(),
            ]
        } else {
            hits.into_iter()
                .enumerate()
                .map(|(ix, hit)| self.render_search_row(ix, hit, ix == selected, cx))
                .collect()
        };
        let panel = div()
            .id("search-modal")
            .debug_selector(|| "search-modal".into())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(rem(440.))
            .max_h(rem(400.))
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.accent)
                    .child(
                        svg()
                            .path(assets::SEARCH)
                            .size(rem(14.))
                            .flex_none()
                            .text_color(theme.text_muted),
                    )
                    .child(div().flex_1().min_w_0().child(input.clone())),
            )
            .child(div().flex().flex_col().gap_1().children(rows));
        Some(gpui::deferred(
            div()
                .id("search-backdrop")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .pt(rem(72.))
                .flex()
                .items_start()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_search(window, cx)),
                )
                .child(panel),
        ))
    }

    fn render_search_row(
        &self,
        ix: usize,
        hit: search::SearchHit,
        is_selected: bool,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let theme = cx.theme();
        let click_hit = hit.clone();
        let content = match hit {
            search::SearchHit::View(ref view) => div()
                .flex()
                .items_center()
                .gap_2()
                .children(self.sidebar_view_icon(view, false, theme))
                .child(self.render_name(view, theme)),
            search::SearchHit::Task {
                list_id,
                title,
                done,
                ..
            } => div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(done, |d| d.line_through().text_color(theme.text_muted))
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(self.render_name(&View::List(list_id), theme)),
                ),
        };
        div()
            .id(("search-hit", ix))
            .px_2()
            .py_1()
            .rounded_md()
            .text_sm()
            .cursor_pointer()
            .when(is_selected, |d| d.bg(theme.surface_hover))
            .hover(|s| s.bg(theme.surface_hover))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_search(window, cx);
                this.activate_search_hit(click_hit.clone(), cx);
            }))
            .child(content)
            .into_any_element()
    }

    /// Bottom-center undo banner shown after completing, deleting or moving items.
    fn render_toast(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let message = self.toast?;
        let theme = cx.theme();
        Some(
            div()
                .id("undo-toast")
                .debug_selector(|| "undo-toast".into())
                .absolute()
                .bottom(rem(16.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .occlude()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.surface)
                        .shadow_lg()
                        .flex()
                        .items_center()
                        .gap_3()
                        .text_sm()
                        .child(message)
                        .child(
                            div()
                                .id("toast-undo")
                                .debug_selector(|| "toast-undo".into())
                                .text_color(theme.accent)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.undo(&Undo, window, cx);
                                }))
                                .child("Undo"),
                        )
                        .child(
                            div()
                                .id("toast-dismiss")
                                .text_color(theme.text_muted)
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toast = None;
                                    cx.notify();
                                }))
                                .child("×"),
                        ),
                ),
        )
    }

    /// A view's name where it is listed: `[emoji ]name` and, for a stored list, its `#` marker
    /// in the list's colour (muted when it has none). Virtual views and Inbox are plain text.
    fn render_name(&self, view: &View, theme: &Theme) -> gpui::Div {
        let list = match view {
            View::List(id) => self.lists.iter().find(|l| l.id == *id),
            View::Today | View::Upcoming | View::Labels | View::Label(_) | View::Settings => None,
        };
        let Some(list) = list else {
            return div().child(self.title(view));
        };
        let text = match &list.emoji {
            Some(emoji) => format!("{emoji} {}", list.name),
            None => list.name.clone(),
        };
        div().flex().items_center().gap_1().child(text).child(
            div()
                .text_color(list.color.map_or(theme.text_muted, list_color))
                .child("#"),
        )
    }

    /// The swatches under an open list-name input: "none", then the palette. A click rewrites
    /// the input's `#colour`, and never takes the focus from it. The list-name error, if any,
    /// follows.
    fn render_picker(&self, cx: &Context<Self>) -> gpui::Div {
        let theme = cx.theme();
        let input = match &self.mode {
            Mode::RenamingList { input, .. } => Some(input),
            Mode::AddingList => Some(&self.new_list_input),
            _ => None,
        };
        let chosen = input.and_then(|i| list_name::color_of(i.read(cx).text()));
        let swatch = |name: &'static str, color: Option<ListColor>| {
            let fill = color.map_or(theme.text_muted.opacity(0.0), list_color);
            div()
                .id(name)
                .debug_selector(move || name.into())
                .size(rem(12.))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(if chosen == color {
                    theme.text
                } else if color.is_none() {
                    theme.text_muted
                } else {
                    gpui::transparent_black()
                })
                .bg(fill)
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |this, _, _, cx| this.pick_color(color, cx)))
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(3.))
                    .child(swatch("swatch-none", None))
                    .children(
                        ListColor::ALL
                            .into_iter()
                            .zip(SWATCH_IDS)
                            .map(|(c, id)| swatch(id, Some(c))),
                    ),
            )
            .children(self.list_error.as_ref().map(|e| {
                div()
                    .text_sm()
                    .text_color(theme.danger)
                    .child(e.to_string())
            }))
    }

    /// The open "…" menu, over a backdrop that closes it on a click outside.
    fn render_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let Mode::Menu(menu) = self.mode else {
            return None;
        };
        let theme = cx.theme();
        let panel = div()
            .id("menu-panel")
            .absolute()
            .top(rem(38.))
            .right(rem(8.))
            .w(rem(260.))
            .p_1()
            .flex()
            .flex_col()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let panel = match menu {
            Menu::Items => panel.children(self.menu_items(window, cx)),
            Menu::ConfirmDelete(id) => panel.child(self.render_confirm_delete(id, cx)),
        };
        Some(gpui::deferred(
            div()
                .id("menu-backdrop")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_menu(&CloseMenu, window, cx)),
                )
                .child(panel),
        ))
    }

    fn render_menu_item(
        id: &'static str,
        label: &'static str,
        enabled: bool,
        danger: bool,
        action: Box<dyn Action>,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let theme = cx.theme();
        let key = gpui::KeyContext::parse("Todo Browsing")
            .ok()
            .and_then(|context| {
                window.highest_precedence_binding_for_action_in_context(action.as_ref(), context)
            })
            .map(|binding| {
                binding
                    .keystrokes()
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            });
        let color = match (enabled, danger) {
            (false, _) => theme.text_muted.opacity(0.5),
            (true, true) => theme.danger,
            (true, false) => theme.text,
        };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .h(rem(28.))
            .px_2()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .rounded_md()
            .text_sm()
            .text_color(color)
            .child(label)
            .children(key.map(|key| div().text_color(theme.text_muted).child(key)))
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(theme.surface_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.close_menu(&CloseMenu, window, cx);
                        window.dispatch_action(action.boxed_clone(), cx);
                    }))
            })
            .into_any_element()
    }

    /// List actions for a stored list, then the actions every view has. A dim item does
    /// nothing. Each item shows its key, where it has one.
    fn menu_items(&self, window: &Window, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let theme = cx.theme();
        let mut items = Vec::new();
        if let Some(list) = self.current_list() {
            items.push(Self::render_menu_item(
                "menu-rename",
                "Rename, icon and colour",
                true,
                false,
                Box::new(RenameList),
                window,
                cx,
            ));
            items.push(Self::render_menu_item(
                "menu-favorite",
                if list.favorite {
                    "Remove from favorites"
                } else {
                    "Add to favorites"
                },
                true,
                false,
                Box::new(ToggleFavorite),
                window,
                cx,
            ));
            items.push(Self::render_menu_item(
                "menu-nest",
                "Nest under list…",
                true,
                false,
                Box::new(NestList),
                window,
                cx,
            ));
            items.push(Self::render_menu_item(
                "menu-move-up",
                "Move up",
                self.can_move_list(list.id, -1),
                false,
                Box::new(MoveListUp),
                window,
                cx,
            ));
            items.push(Self::render_menu_item(
                "menu-move-down",
                "Move down",
                self.can_move_list(list.id, 1),
                false,
                Box::new(MoveListDown),
                window,
                cx,
            ));
            items.push(Self::render_menu_item(
                "menu-delete-list",
                "Delete list…",
                true,
                true,
                Box::new(DeleteList),
                window,
                cx,
            ));
            items.push(div().my_1().h(px(1.)).bg(theme.border).into_any_element());
        }
        let can_sync = self.hub.read(cx).can_sync();
        items.push(Self::render_menu_item(
            "menu-sync",
            "Sync now",
            can_sync,
            false,
            Box::new(SyncNow),
            window,
            cx,
        ));
        let any_done = !self.completed_in_view().is_empty();
        items.push(Self::render_menu_item(
            "menu-delete-completed",
            "Delete completed tasks",
            any_done,
            false,
            Box::new(DeleteCompleted),
            window,
            cx,
        ));
        items.push(div().my_1().h(px(1.)).bg(theme.border).into_any_element());
        items.push(Self::render_menu_item(
            "menu-shortcuts",
            "Keyboard shortcuts",
            true,
            false,
            Box::new(ToggleShortcuts),
            window,
            cx,
        ));
        items
    }

    /// Per-task right-click or hover `…` context menu, clamped inside the window viewport.
    fn render_task_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let Mode::TaskMenu { id, position } = self.mode else {
            return None;
        };
        let task = self.live.iter().find(|t| t.id == id)?.clone();
        let viewport = window.viewport_size();
        let rem_size = self.rem_size(cx);
        let menu_w = rem(272.).to_pixels(rem_size);
        let menu_h = rem(350.).to_pixels(rem_size);
        let pad = rem(8.).to_pixels(rem_size);
        let anchor = position.unwrap_or_else(|| {
            Point::new(
                ((viewport.width - menu_w) * 0.5).max(pad),
                ((viewport.height - menu_h) * 0.35).max(pad),
            )
        });
        let left = anchor
            .x
            .min((viewport.width - menu_w - pad).max(pad))
            .max(pad);
        let top = anchor
            .y
            .min((viewport.height - menu_h - pad).max(pad))
            .max(pad);
        let panel = self.render_task_menu_panel(&task, left, top, cx);
        Some(gpui::deferred(
            div()
                .id("task-menu-backdrop")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_menu(&CloseMenu, window, cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| this.close_menu(&CloseMenu, window, cx)),
                )
                .child(panel),
        ))
    }

    fn render_task_menu_panel(
        &self,
        task: &Task,
        left: Pixels,
        top: Pixels,
        cx: &Context<Self>,
    ) -> Stateful<gpui::Div> {
        let id = task.id;
        let theme = cx.theme();
        div()
            .id("task-menu-panel")
            .debug_selector(|| "task-menu-panel".into())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .absolute()
            .top(top)
            .left(left)
            .w(rem(272.))
            .p_1()
            .flex()
            .flex_col()
            .gap(rem(2.))
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .shadow_lg()
            .child(self.task_menu_row(
                "task-menu-edit",
                "Edit title",
                "Enter",
                false,
                cx.listener(move |this, _, window, cx| this.start_edit(id, window, cx)),
                theme,
            ))
            .child(self.task_menu_row(
                "task-menu-notes",
                "Edit notes",
                "n",
                false,
                cx.listener(move |this, _, window, cx| this.start_notes(id, window, cx)),
                theme,
            ))
            .child(self.task_menu_row(
                "task-menu-labels",
                "Edit labels",
                "l",
                false,
                cx.listener(move |this, _, window, cx| this.start_labels(id, window, cx)),
                theme,
            ))
            .child(self.task_menu_row(
                "task-menu-due",
                "Due date…",
                "d",
                false,
                cx.listener(move |this, _, window, cx| this.start_due(id, window, cx)),
                theme,
            ))
            .child(div().px_2().py_1().child(self.render_due_presets(id, cx)))
            .child(div().my_1().h(px(1.)).bg(theme.border))
            .child(self.render_task_menu_priorities(id, task.priority, cx))
            .child(div().my_1().h(px(1.)).bg(theme.border))
            .child(self.task_menu_row(
                "task-menu-move",
                "Move to list…",
                "m",
                false,
                cx.listener(move |this, _, window, cx| this.start_move_task(id, window, cx)),
                theme,
            ))
            .child(self.task_menu_row(
                "task-menu-toggle",
                if task.done { "Reopen" } else { "Complete" },
                "Space",
                false,
                cx.listener(move |this, _, window, cx| {
                    this.close_menu(&CloseMenu, window, cx);
                    this.toggle(id, cx);
                }),
                theme,
            ))
            .child(div().my_1().h(px(1.)).bg(theme.border))
            .child(self.task_menu_row(
                "task-menu-delete",
                "Delete task",
                "⌫",
                true,
                cx.listener(move |this, _, window, cx| {
                    this.close_menu(&CloseMenu, window, cx);
                    this.delete_task(id, cx);
                }),
                theme,
            ))
    }

    fn task_menu_row(
        &self,
        id: &'static str,
        label: &'static str,
        key: &'static str,
        danger: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        theme: &Theme,
    ) -> Stateful<gpui::Div> {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .h(rem(26.))
            .px_2()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .rounded_md()
            .text_sm()
            .text_color(if danger { theme.danger } else { theme.text })
            .cursor_pointer()
            .hover(|s| s.bg(theme.surface_hover))
            .on_click(on_click)
            .child(label)
            .child(div().text_xs().text_color(theme.text_muted).child(key))
    }

    fn render_task_menu_priorities(
        &self,
        id: TaskId,
        current: Priority,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let theme = cx.theme();
        let choices = [
            ("task-menu-p1", Priority::High),
            ("task-menu-p2", Priority::Medium),
            ("task-menu-p3", Priority::Low),
            ("task-menu-p4", Priority::None),
        ];
        div()
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Priority"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .children(choices.into_iter().map(|(sel, priority)| {
                        let active = current == priority;
                        let color = priority_color(priority, theme);
                        div()
                            .id(sel)
                            .debug_selector(move || sel.into())
                            .px_2()
                            .py(rem(2.))
                            .rounded_md()
                            .border_1()
                            .border_color(if active { color } else { theme.border })
                            .when(active, |d| d.bg(theme.surface_hover))
                            .text_xs()
                            .text_color(color)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.surface_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.close_menu(&CloseMenu, window, cx);
                                this.set_task_priority(id, priority, cx);
                            }))
                            .child(priority_badge(priority))
                    })),
            )
    }

    /// Keyboard shortcut cheat sheet modal (`?`).
    fn render_shortcuts(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        if !matches!(self.mode, Mode::Shortcuts) {
            return None;
        }
        let theme = cx.theme();
        let panel = div()
            .id("shortcuts-modal")
            .debug_selector(|| "shortcuts-modal".into())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(rem(600.))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Keyboard shortcuts"),
                    )
                    .child(
                        div()
                            .id("shortcuts-close")
                            .px_2()
                            .rounded_md()
                            .text_color(theme.text_muted)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.surface_hover).text_color(theme.text))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.modal_close(&ModalClose, window, cx);
                            }))
                            .child("×"),
                    ),
            )
            .child(shortcut_columns(theme));
        Some(gpui::deferred(
            div()
                .id("shortcuts-backdrop")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.modal_close(&ModalClose, window, cx)),
                )
                .child(panel),
        ))
    }

    /// Asks before a list and its tasks go. Enter deletes, Escape cancels.
    fn render_confirm_delete(&self, id: ListId, cx: &mut Context<Self>) -> gpui::Div {
        let theme = cx.theme();
        let name = self
            .lists
            .iter()
            .find(|l| l.id == id)
            .map(|l| match &l.emoji {
                Some(emoji) => format!("{emoji} {}", l.name),
                None => l.name.clone(),
            })
            .unwrap_or_default();
        let n = self.live.iter().filter(|t| t.list_id == id).count();
        let detail = match n {
            0 => "It has no tasks.".to_owned(),
            1 => "Its one task is deleted too.".to_owned(),
            n => format!("Its {n} tasks are deleted too."),
        };
        let button = |id: &'static str, label: &'static str, bg: Hsla, fg: Hsla| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .h(rem(28.))
                .px_3()
                .flex()
                .items_center()
                .rounded_md()
                .text_sm()
                .bg(bg)
                .text_color(fg)
                .cursor_pointer()
                .hover(|s| s.opacity(0.85))
                .child(label)
        };
        div()
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_sm().child(format!("Delete “{name}”?")))
            .child(div().text_sm().text_color(theme.text_muted).child(detail))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("menu-cancel", "Cancel", theme.surface_hover, theme.text).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.close_menu(&CloseMenu, window, cx);
                            }),
                        ),
                    )
                    .child(
                        button("menu-confirm-delete", "Delete", theme.danger, theme.text).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.confirm_delete_list(&ConfirmDeleteList, window, cx);
                            }),
                        ),
                    ),
            )
    }

    /// The view's title. Today and Upcoming add their icon and a muted task count.
    fn render_header(&self, theme: &Theme) -> gpui::Div {
        let title = self.render_name(&self.current, theme).text_xl();
        match &self.current {
            View::List(_) | View::Settings | View::Labels => div().pb_2().child(title),
            View::Label(_) => div()
                .pb_2()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    svg()
                        .path(assets::TAG)
                        .size(rem(20.))
                        .flex_none()
                        .text_color(theme.accent),
                )
                .child(title),
            View::Today => {
                let n = self.tasks.iter().filter(|t| !t.done).count();
                let has_overdue = !self.overdue_in_view().is_empty();
                div()
                    .pb_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.today_icon(rem(24.), theme))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div().text_sm().text_color(theme.text_muted).child(format!(
                                    "✓ {n} {}",
                                    if n == 1 { "task" } else { "tasks" }
                                )),
                            )
                            .when(has_overdue, |d| {
                                d.child(reschedule_button(
                                    "reschedule-overdue",
                                    "Reschedule overdue",
                                    theme,
                                ))
                            }),
                    )
            }
            View::Upcoming => {
                let n = self.tasks.iter().filter(|t| !t.done).count();
                div()
                    .pb_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                svg()
                                    .path(assets::UPCOMING)
                                    .size(rem(24.))
                                    .flex_none()
                                    .text_color(theme.accent),
                            )
                            .child(title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.text_muted)
                            .child(format!("✓ {n} {}", if n == 1 { "task" } else { "tasks" })),
                    )
            }
        }
    }

    /// Today's calendar icon: in `danger` while a task is overdue, else in the accent.
    fn today_icon(&self, size: Rems, theme: &Theme) -> gpui::Div {
        let now = (self.now)();
        let today = now.date();
        let overdue = self.live.iter().any(|t| {
            notify::is_due(t, today) && t.due_at().is_some_and(|due| due::is_overdue(due, now))
        });
        calendar_icon(
            today.day(),
            size,
            if overdue { theme.danger } else { theme.accent },
        )
    }

    /// Hover quick-actions on the right edge of a task row (also visible while selected).
    fn render_task_actions(
        &self,
        ix: usize,
        id: TaskId,
        selected: bool,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let theme = cx.theme();
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(rem(2.))
            .when(!selected, |d| {
                d.opacity(0.0).group_hover("task-row", |s| s.opacity(1.0))
            })
            .child(task_action_button(
                "task-act-edit",
                ix,
                assets::EDIT,
                cx.listener(move |this, _, window, cx| this.start_edit(id, window, cx)),
                theme,
            ))
            .child(task_action_button(
                "task-act-due",
                ix,
                assets::CALENDAR,
                cx.listener(move |this, _, window, cx| this.start_due(id, window, cx)),
                theme,
            ))
            .child(task_action_button(
                "task-act-move",
                ix,
                assets::MOVE_LIST,
                cx.listener(move |this, _, window, cx| this.start_move_task(id, window, cx)),
                theme,
            ))
            .child(task_action_button(
                "task-act-more",
                ix,
                assets::MORE,
                cx.listener(move |this, event: &ClickEvent, window, cx| {
                    this.open_task_menu(id, Some(event.position()), window, cx);
                }),
                theme,
            ))
    }

    fn render_checkbox(&self, task: &Task, cx: &Context<Self>) -> Stateful<gpui::Div> {
        let theme = cx.theme();
        let id = task.id;
        div()
            .id("check")
            .mt(rem(3.))
            .size(rem(CHECK))
            .flex_none()
            .rounded_full()
            .border_1()
            .border_color(priority_color(task.priority, theme))
            .when(task.done, |d| {
                d.bg(if task.priority == Priority::None {
                    theme.accent
                } else {
                    priority_color(task.priority, theme)
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.selected = Some(id);
                this.toggle(id, cx);
            }))
    }

    fn render_task(
        &self,
        ix: usize,
        task: &Task,
        now: NaiveDateTime,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let id = task.id;
        let selected = self.selected == Some(id);
        let editing_this = matches!(
            self.mode,
            Mode::Editing { id: eid, .. }
                | Mode::EditingDue { id: eid, .. }
                | Mode::EditingNotes { id: eid, .. }
                | Mode::EditingLabels { id: eid, .. }
                if eid == id
        );
        let meta = self.render_meta(task, now, cx);
        div()
            .id(ix)
            .group("task-row")
            .flex()
            .flex_col()
            .rounded_md()
            .border_1()
            .border_color(if selected {
                theme.accent
            } else {
                gpui::transparent_black()
            })
            .hover(|s| s.bg(theme.surface_hover))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_task_menu(id, Some(event.position), window, cx);
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.selected = Some(id);
                if event.click_count() >= 2 {
                    this.start_edit(id, window, cx);
                }
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(rem(ROW_GAP))
                    .px(rem(ROW_PAD))
                    .py_2()
                    .child(self.render_checkbox(task, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(match &self.mode {
                                Mode::Editing {
                                    id: editing, input, ..
                                } if *editing == id => {
                                    div().child(input.clone()).into_any_element()
                                }
                                _ => render_linked_text(
                                    format!("title-{}", task.id.0),
                                    &task.title,
                                    false,
                                    task.done,
                                    theme,
                                ),
                            })
                            .children(self.render_notes(task, cx))
                            .children(meta),
                    )
                    .when(!editing_this, |d| {
                        d.child(self.render_task_actions(ix, id, selected, cx))
                    }),
            )
            .child(
                div()
                    .h(px(1.))
                    .ml(rem(ROW_PAD + CHECK + ROW_GAP))
                    .bg(theme.border),
            )
    }
}

/// Checkbox ring colour by priority: P1 red, P2 orange, P3 blue, P4 muted.
fn priority_color(priority: Priority, theme: &Theme) -> Hsla {
    match priority {
        Priority::High => theme.danger,
        Priority::Medium => theme.warning,
        Priority::Low => theme.accent,
        Priority::None => theme.text_muted,
    }
}

fn priority_badge(priority: Priority) -> &'static str {
    match priority {
        Priority::High => "P1",
        Priority::Medium => "P2",
        Priority::Low => "P3",
        Priority::None => "P4",
    }
}

/// Next Monday strictly after `today`, for the "Next week" quick-date preset.
fn next_monday(today: NaiveDate) -> NaiveDate {
    let days_ahead = 7 - today.weekday().num_days_from_monday();
    today + Days::new(u64::from(days_ahead))
}

fn reschedule_button(id: &'static str, label: &'static str, theme: &Theme) -> Stateful<gpui::Div> {
    action_button(id, true, Box::new(RescheduleOverdue), theme)
        .px_2()
        .py(rem(2.))
        .text_sm()
        .font_weight(gpui::FontWeight::NORMAL)
        .text_color(theme.accent)
        .child(label)
}

fn task_action_button(
    prefix: &'static str,
    ix: usize,
    icon: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
) -> Stateful<gpui::Div> {
    div()
        .id((prefix, ix))
        .debug_selector(move || format!("{prefix}-{ix}"))
        .size(rem(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .hover(|s| s.bg(theme.surface))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            on_click(event, window, cx);
        })
        .child(
            svg()
                .path(icon)
                .size(rem(14.))
                .flex_none()
                .text_color(theme.text_muted),
        )
}

fn shortcut_columns(theme: &Theme) -> gpui::Div {
    let tasks = shortcut_group(
        "Tasks",
        &[
            ("Add task", format!("{SECONDARY}N")),
            ("Complete / reopen", "Space".into()),
            ("Edit title", "Enter".into()),
            ("Due date & repeat", "d".into()),
            ("Edit notes", "n".into()),
            ("Edit labels", "l".into()),
            ("Move to list", "m".into()),
            ("Priority P1 – P4", "1 – 4".into()),
            ("Delete task", "Backspace".into()),
            ("Undo", format!("{SECONDARY}Z")),
        ],
        theme,
    );
    let nav = shortcut_group(
        "Navigation",
        &[
            ("Select next / prev", "j / k or ↑ / ↓".into()),
            ("Quick search", format!("{SECONDARY}K or /")),
            ("Jump to list", format!("{SECONDARY}1 – 9")),
            ("Upcoming", format!("{SECONDARY}U")),
            ("Labels", format!("{SECONDARY}L")),
            ("Back / forward", format!("{SECONDARY}[ / ]")),
            ("Toggle sidebar", format!("{SECONDARY}\\")),
            ("Settings", format!("{SECONDARY},")),
        ],
        theme,
    );
    let lists = shortcut_group(
        "Lists & View",
        &[
            ("New list", format!("{SECONDARY}Shift+N")),
            ("Rename list", format!("{SECONDARY}R")),
            ("Reorder list", format!("{SECONDARY}Shift+↑ / ↓")),
            ("Delete list", format!("{SECONDARY}Shift+⌫")),
            ("Zoom in / out / reset", format!("{SECONDARY}= / - / 0")),
            ("This cheat sheet", "?".into()),
        ],
        theme,
    );
    div()
        .flex()
        .gap_4()
        .child(div().flex_1().child(tasks))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap_3()
                .child(nav)
                .child(lists),
        )
}

fn shortcut_group(
    title: &'static str,
    rows: &[(&'static str, String)],
    theme: &Theme,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(rem(3.))
        .child(
            div()
                .pb(rem(2.))
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(title),
        )
        .children(rows.iter().map(|(label, key)| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .text_xs()
                .child(*label)
                .child(
                    div()
                        .px(rem(6.))
                        .py(rem(1.))
                        .rounded_md()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.background)
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(key.clone()),
                )
        }))
}

/// Renders one line of text with `[text](url)` and bare `http(s)` links underlined and clickable.
fn render_linked_text(
    id: String,
    line: &str,
    muted_small: bool,
    strikethrough: bool,
    theme: &Theme,
) -> gpui::AnyElement {
    let mut text = String::new();
    let mut ranges = Vec::new();
    let mut urls = Vec::new();
    for span in notes::spans(line) {
        match span {
            notes::Span::Text(t) => text.push_str(t),
            notes::Span::Link { text: t, url } => {
                ranges.push(text.len()..text.len() + t.len());
                urls.push(url.to_owned());
                text.push_str(t);
            }
        }
    }
    let container = div()
        .when(muted_small, |d| {
            d.text_sm().text_color(theme.text_muted).truncate()
        })
        .when(strikethrough, |d| {
            d.line_through().text_color(theme.text_muted)
        });
    if ranges.is_empty() {
        return container.child(text).into_any_element();
    }
    let underline = gpui::HighlightStyle {
        color: Some(theme.accent),
        underline: Some(gpui::UnderlineStyle {
            thickness: px(1.),
            color: Some(theme.accent),
            wavy: false,
        }),
        ..Default::default()
    };
    let styled =
        gpui::StyledText::new(text).with_highlights(ranges.iter().map(|r| (r.clone(), underline)));
    container
        .child(
            gpui::InteractiveText::new(gpui::SharedString::from(id), styled)
                .on_click(ranges, move |ix, _, cx| cx.open_url(&urls[ix])),
        )
        .into_any_element()
}

/// A calendar page with `day` on it: a solid header strip over the number.
fn calendar_icon(day: u32, size: Rems, color: Hsla) -> gpui::Div {
    let part = |fraction: f32| rems(size.0 * fraction);
    div()
        .flex_none()
        .size(size)
        .flex()
        .flex_col()
        .rounded(part(0.18))
        .border_1()
        .border_color(color)
        .overflow_hidden()
        .child(div().h(part(0.22)).bg(color))
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(part(0.5))
                .line_height(part(0.5))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(color)
                .child(day.to_string()),
        )
}

/// `TODO_SERVER_URL`, else the first line of `<config dir>/todo/server-url`, so an app
/// started from the desktop menu or Dock syncs without a shell environment.
fn server_url() -> Option<String> {
    if let Ok(url) = std::env::var("TODO_SERVER_URL") {
        return Some(url);
    }
    let file = std::fs::read_to_string(dirs::config_dir()?.join("todo/server-url")).ok()?;
    let url = file.lines().next()?.trim();
    (!url.is_empty()).then(|| url.to_owned())
}

fn local_db_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("TODO_LOCAL_DB") {
        return p.into();
    }
    let dir = dirs::data_dir().expect("no data dir").join("todo");
    std::fs::create_dir_all(&dir).expect("create data dir");
    dir.join("todo.sqlite")
}

/// The `Store::setting` key for a hidden sidebar, `"1"` when hidden.
const SIDEBAR_HIDDEN: &str = "sidebar_hidden";

/// How the shortcut hints name the `secondary` modifier.
const SECONDARY: &str = if cfg!(target_os = "macos") {
    "⌘"
} else {
    "Ctrl+"
};

/// A clickable box that dispatches `action`, or does nothing while `enabled` is false. The
/// caller sets its size and content.
fn action_button(
    id: &'static str,
    enabled: bool,
    action: Box<dyn Action>,
    theme: &Theme,
) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(theme.surface_hover))
                .on_click(move |_, window, cx| {
                    window.dispatch_action(action.boxed_clone(), cx);
                })
        })
}

struct AppHub(Entity<Hub>);

impl Global for AppHub {}

/// Payload and drag preview for reordering lists in the sidebar.
#[derive(Clone)]
struct DragList {
    id: ListId,
    label: gpui::SharedString,
}

impl Render for DragList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(theme.accent)
            .bg(theme.surface)
            .text_sm()
            .text_color(theme.text)
            .shadow_lg()
            .child(self.label.clone())
    }
}

/// A task row's horizontal padding, its checkbox's size and the gap after it. The Add task
/// row uses the same, so its text lines up with the titles.
const ROW_PAD: f32 = 12.;
const CHECK: f32 = 18.;
const ROW_GAP: f32 = 12.;

/// The widest the task column grows, gutters included. A narrower pane gets a full-width column.
const COLUMN_MAX_WIDTH: f32 = 832.;

/// One horizontal band of the task column: centered in the pane, at most `COLUMN_MAX_WIDTH`
/// wide, with a gutter on each side. `name` tags it for layout tests.
fn column(name: &'static str) -> gpui::Div {
    div()
        .debug_selector(|| name.into())
        .w_full()
        .max_w(rem(COLUMN_MAX_WIDTH))
        .mx_auto()
        .px_4()
}

/// A thin scrollbar thumb at the right edge of a container tracked by `handle`, inset by
/// `right`. A negative `right` puts it in the parent's padding, clear of the content. GPUI's
/// `div` draws none. It reads the handle's last layout, in pixels; GPUI re-renders the view
/// on each scroll, so the thumb follows. `None` when the content fits.
fn scrollbar(
    handle: &ScrollHandle,
    right: Rems,
    rem_size: Pixels,
    theme: &Theme,
) -> Option<gpui::Div> {
    let (top, height) = thumb(
        handle.bounds().size.height,
        handle.max_offset().height,
        handle.offset().y,
        rem(MIN_THUMB).to_pixels(rem_size),
    )?;
    Some(
        div()
            .absolute()
            .top(top)
            .right(right)
            .w(rem(6.))
            .h(height)
            .rounded_full()
            .bg(theme.text_muted.opacity(0.5)),
    )
}

/// The shortest scrollbar thumb at 100%, so a long list keeps one that can be grabbed.
const MIN_THUMB: f32 = 24.;

/// The thumb's (top, height) for a viewport of height `view` that can scroll `max` further,
/// at scroll offset `offset_y` (0 at the top, negative below it). It is at least `min` tall.
fn thumb(view: Pixels, max: Pixels, offset_y: Pixels, min: Pixels) -> Option<(Pixels, Pixels)> {
    if max <= px(0.) || view <= px(0.) {
        return None;
    }
    let height = (view * (view / (view + max))).max(min).min(view);
    let progress = (-offset_y / max).clamp(0., 1.);
    Some(((view - height) * progress, height))
}

fn open_window(hub: Entity<Hub>, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(680.), px(560.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        },
        |window, cx| {
            // GPUI's Wayland backend drops the title and app id in `WindowOptions`:
            // https://docs.rs/crate/gpui/0.2.2/source/src/platform/linux/wayland/window.rs
            window.set_window_title("Todo");
            window.set_app_id("todo");
            cx.new(|cx| TodoApp::new(hub, window, cx))
        },
    )
    .unwrap();
}

/// Raises the open window, or opens a new one on the same hub.
fn show_window(cx: &mut App) {
    match cx.windows().first() {
        Some(window) => {
            window
                .update(cx, |_, window, _| window.activate_window())
                .ok();
        }
        None => {
            if let Some(hub) = cx.try_global::<AppHub>().map(|hub| hub.0.clone()) {
                open_window(hub, cx);
            }
        }
    }
    cx.activate(true);
}

fn main() {
    #[cfg(target_os = "macos")]
    notify::use_bundle_identity();
    let store = Store::open(local_db_path()).expect("open local database");
    let server = server_url();
    let application = Application::new().with_assets(assets::Assets);
    // GPUI on macOS sends reopen only while no window is open:
    // https://docs.rs/crate/gpui/0.2.2/source/src/platform/mac/platform.rs
    application.on_reopen(show_window);
    application.run(|cx: &mut App| {
        cx.set_global(Theme::dark());
        bind_keys(cx);
        let tray = Tray::new();
        let hub = cx.new(|cx| Hub::new(store, server, tray, cx));
        cx.set_global(AppHub(hub.clone()));
        cx.subscribe(&hub, |_, event, cx| {
            if matches!(event, HubEvent::ShowRequested) {
                show_window(cx);
            }
        })
        .detach();
        if !hub.read(cx).has_tray() {
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
        }
        open_window(hub, cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests;
