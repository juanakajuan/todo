mod assets;
mod due;
mod history;
mod hub;
mod input;
mod list_name;
mod notes;
mod notify;
mod theme;
mod tray;

use std::sync::{Arc, Mutex};

use chrono::{Datelike, NaiveDate, NaiveDateTime};
use due::{DueError, Urgency, edit_text, label, parse_due};
use gpui::{
    Action, App, Application, Bounds, ClickEvent, Context, Entity, FocusHandle, Focusable, Global,
    Hsla, KeyBinding, MouseButton, Pixels, ScrollHandle, Subscription, Window, WindowBounds,
    WindowOptions, actions, anchored, deferred, div, prelude::*, px, size, svg,
};
use history::History;
use hub::{Hub, HubEvent, load};
use input::{InputEvent, TextInput};
use list_name::ListNameError;
use theme::{ActiveTheme, Theme, list_color};
use todo_core::{INBOX, List, ListColor, ListId, Snapshot, Task, TaskId};
use todo_store::Store;
use tray::Tray;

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
        DeleteSelected,
        NewList,
        RenameList,
        DeleteList,
        ToggleSidebar,
        GoBack,
        GoForward,
        OpenMenu,
        CloseMenu,
        ConfirmDeleteList,
        SyncNow,
        DeleteCompleted
    ]
);

/// Select the Nth sidebar entry, zero-based.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = todo, no_json)]
struct SelectList(usize);

/// The context a keystroke is dispatched in, so a key bound for browsing never fires while typing.
const CONTEXT: &str = "Todo";

fn bind_keys(cx: &mut App) {
    input::bind_keys(cx);
    let browsing = Some("Browsing");
    cx.bind_keys([
        KeyBinding::new("secondary-n", FocusAdd, Some(CONTEXT)),
        KeyBinding::new("secondary-shift-n", NewList, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, browsing),
        KeyBinding::new("j", SelectNext, browsing),
        KeyBinding::new("up", SelectPrev, browsing),
        KeyBinding::new("k", SelectPrev, browsing),
        KeyBinding::new("space", ToggleSelected, browsing),
        KeyBinding::new("enter", EditSelected, browsing),
        KeyBinding::new("d", EditDue, browsing),
        KeyBinding::new("n", EditNotes, browsing),
        KeyBinding::new("backspace", DeleteSelected, browsing),
        KeyBinding::new("delete", DeleteSelected, browsing),
        KeyBinding::new("secondary-backspace", DeleteSelected, browsing),
        KeyBinding::new("secondary-r", RenameList, browsing),
        KeyBinding::new("secondary-shift-backspace", DeleteList, browsing),
        KeyBinding::new("secondary-\\", ToggleSidebar, browsing),
        KeyBinding::new("secondary-[", GoBack, browsing),
        KeyBinding::new("secondary-]", GoForward, browsing),
        KeyBinding::new("escape", CloseMenu, Some("Menu")),
        KeyBinding::new("enter", ConfirmDeleteList, Some("Menu")),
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
    AddingList,
    RenamingList {
        id: ListId,
        input: Entity<TextInput>,
        _subscriptions: [Subscription; 2],
    },
    /// The toolbar's "…" menu is open. It holds the focus, so no browsing key fires under it.
    Menu(Menu),
}

/// What the open "…" menu shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Items,
    /// Asks before `ConfirmDeleteList` deletes this list and its tasks.
    ConfirmDelete(ListId),
}

/// What the task pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    /// Live, undone tasks due today or earlier, from every list. Like Inbox, it is never
    /// stored, renamed or deleted.
    Today,
    /// One list, Inbox included.
    List(ListId),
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

struct TodoApp {
    hub: Entity<Hub>,
    store: Arc<Mutex<Store>>,
    /// Every live task, whichever list it is in.
    live: Vec<Task>,
    /// Live lists sorted by name. Inbox is not one of them.
    lists: Vec<List>,
    current: View,
    /// The views shown before and after `current`, for back and forward.
    history: History<View>,
    /// Hidden with the toolbar's toggle. Kept in the store's local settings, so it
    /// survives a relaunch.
    sidebar_hidden: bool,
    /// The tasks shown for `current`.
    tasks: Vec<Task>,
    mode: Mode,
    focus_handle: FocusHandle,
    add_input: Entity<TextInput>,
    new_list_input: Entity<TextInput>,
    /// Set when the last Enter in a list-name input did not parse. The input stays open and
    /// shows it.
    list_error: Option<ListNameError>,
    selected: Option<TaskId>,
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
/// A list view never shows it; Today, which gathers every list, always does.
fn list_label(home: ListId, view: View) -> Option<ListId> {
    match view {
        View::Today => Some(home),
        View::List(id) => (home != id).then_some(home),
    }
}

fn shown(live: &[Task], lists: &[List], view: View, today: NaiveDate) -> Vec<Task> {
    let mut tasks: Vec<Task> = live
        .iter()
        .filter(|t| match view {
            View::Today => notify::is_due(t, today),
            View::List(id) => home(t.list_id, lists) == id,
        })
        .cloned()
        .collect();
    tasks.sort_by(|a, b| {
        (a.done, a.due.is_none(), a.due_at(), &a.title).cmp(&(
            b.done,
            b.due.is_none(),
            b.due_at(),
            &b.title,
        ))
    });
    tasks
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
        cx.subscribe(&hub, |this, _, event, cx| {
            if matches!(event, HubEvent::Synced | HubEvent::Tick) {
                let snapshot = load(&this.store.lock().unwrap());
                this.refresh(snapshot);
                cx.notify();
            }
        })
        .detach();
        let add_input = cx.new(|cx| TextInput::new("Task name", "", cx));
        cx.subscribe_in(
            &add_input,
            window,
            |this, _, event, window, cx| match event {
                InputEvent::Submit => this.submit_add(cx),
                InputEvent::Cancel => this.leave_add(window, cx),
            },
        )
        .detach();
        cx.on_focus_in(&add_input.focus_handle(cx), window, |this, window, cx| {
            this.finish_edit(true, window, cx);
            this.mode = Mode::Adding;
            cx.notify();
        })
        .detach();
        cx.on_focus_out(&add_input.focus_handle(cx), window, |this, _, _, cx| {
            if matches!(this.mode, Mode::Adding) {
                this.mode = Mode::Browsing;
                cx.notify();
            }
        })
        .detach();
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
            tasks: Vec::new(),
            mode: Mode::Browsing,
            focus_handle,
            add_input,
            new_list_input,
            list_error: None,
            selected: None,
            task_scroll: ScrollHandle::new(),
            sidebar_scroll: ScrollHandle::new(),
            now,
        };
        app.refresh(snapshot);
        app
    }

    /// Replaces the view with a snapshot of the store, as of today. A current list that no
    /// longer exists (deleted here or on another device) falls back to Inbox, and leaves
    /// the history.
    fn refresh(&mut self, snapshot: Snapshot) {
        self.live = snapshot.tasks.into_iter().filter(|t| !t.deleted).collect();
        self.lists = snapshot.lists.into_iter().filter(|l| !l.deleted).collect();
        self.lists
            .sort_by(|a, b| (&a.name, a.id).cmp(&(&b.name, b.id)));
        if let View::List(id) = self.current
            && home(id, &self.lists) != id
        {
            self.current = View::List(INBOX);
            self.selected = None;
        }
        // A sync can delete the list the menu asks about. The question goes with it.
        if let Mode::Menu(Menu::ConfirmDelete(id)) = self.mode
            && !self.lists.iter().any(|l| l.id == id)
        {
            self.mode = Mode::Menu(Menu::Items);
        }
        let lists = &self.lists;
        self.history.retain(self.current, |view| match view {
            View::Today => true,
            View::List(id) => home(id, lists) == id,
        });
        self.tasks = shown(&self.live, &self.lists, self.current, self.today());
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
        self.finish_edit(true, window, cx);
        self.mode = Mode::Adding;
        window.focus(&self.add_input.focus_handle(cx));
        self.task_scroll.scroll_to_item(self.tasks.len());
        cx.notify();
    }

    fn leave_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = Mode::Browsing;
        window.focus(&self.focus_handle);
        cx.notify();
    }

    fn submit_add(&mut self, cx: &mut Context<Self>) {
        let title = self.add_input.read(cx).text().trim().to_owned();
        if title.is_empty() {
            return;
        }
        self.add_input.update(cx, input::TextInput::clear);
        let task = match self.current {
            View::Today => {
                let mut task = Task::new(INBOX, title);
                task.due = Some(self.today());
                task
            }
            View::List(id) => Task::new(id, title),
        };
        self.selected = Some(task.id);
        self.save(task, cx);
        // The input stays open for the next task, so it stays in view.
        self.task_scroll.scroll_to_item(self.tasks.len());
    }

    fn title(&self, view: View) -> &str {
        match view {
            View::Today => "Today",
            View::List(id) => self
                .lists
                .iter()
                .find(|l| l.id == id)
                .map_or("Inbox", |l| &l.name),
        }
    }

    /// Today, Inbox, then the live lists by name. The order `secondary-1`..`9` index into.
    fn sidebar(&self) -> Vec<(View, String)> {
        [View::Today, View::List(INBOX)]
            .into_iter()
            .chain(self.lists.iter().map(|l| View::List(l.id)))
            .map(|view| (view, self.title(view).to_owned()))
            .collect()
    }

    /// Shows `view` and records the move, so back returns here.
    fn switch_to(&mut self, view: View, cx: &mut Context<Self>) {
        if self.current == view {
            return;
        }
        self.history.visit(self.current);
        self.show(view, cx);
    }

    fn show(&mut self, view: View, cx: &mut Context<Self>) {
        self.current = view;
        self.selected = None;
        self.tasks = shown(&self.live, &self.lists, view, self.today());
        cx.notify();
    }

    fn select_list(&mut self, action: &SelectList, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.sidebar().get(action.0) {
            self.switch_to(*id, cx);
        }
    }

    fn go_back(&mut self, _: &GoBack, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.history.back(self.current) {
            self.show(view, cx);
        }
    }

    fn go_forward(&mut self, _: &GoForward, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.history.forward(self.current) {
            self.show(view, cx);
        }
    }

    fn toggle_sidebar(&mut self, _: &ToggleSidebar, window: &mut Window, cx: &mut Context<Self>) {
        // The sidebar's inputs go with it: end a rename or a new list first.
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
        list.deleted = true;
        let tasks = self
            .live
            .iter()
            .filter(|t| t.list_id == list.id)
            .cloned()
            .map(|mut t| {
                t.deleted = true;
                t
            })
            .collect();
        self.save_all(tasks, vec![list], cx);
    }

    /// The stored list the view shows. None for Today and Inbox.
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
        self.mode = Mode::Menu(menu);
        cx.notify();
    }

    fn show_menu(&mut self, _: &OpenMenu, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu(Menu::Items, window, cx);
    }

    fn close_menu(&mut self, _: &CloseMenu, _: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Menu(_)) {
            self.mode = Mode::Browsing;
            cx.notify();
        }
    }

    fn sync_now(&mut self, _: &SyncNow, _: &mut Window, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| hub.sync_now(cx));
    }

    /// Tombstones the done tasks the view shows.
    fn delete_completed(&mut self, _: &DeleteCompleted, _: &mut Window, cx: &mut Context<Self>) {
        let done: Vec<Task> = self
            .tasks
            .iter()
            .filter(|t| t.done)
            .cloned()
            .map(|mut t| {
                t.deleted = true;
                t
            })
            .collect();
        if done.is_empty() {
            return;
        }
        if self
            .selected
            .is_some_and(|id| done.iter().any(|t| t.id == id))
        {
            self.selected = None;
        }
        self.save_all(done, Vec::new(), cx);
    }

    fn toggle(&mut self, id: TaskId, cx: &mut Context<Self>) {
        let today = self.today();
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
            // Done tasks sort last, so the selection can move out of view.
            if let Some(ix) = self.selected_index() {
                self.task_scroll.scroll_to_item(ix);
            }
        }
    }

    fn delete_selected(&mut self, _: &DeleteSelected, _: &mut Window, cx: &mut Context<Self>) {
        let (Some(id), Some(ix)) = (self.selected, self.selected_index()) else {
            return;
        };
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
        let theme = cx.theme();
        let mode_context = match self.mode {
            Mode::Browsing => "Browsing",
            Mode::Adding => "Adding",
            Mode::Editing { .. } => "Editing",
            Mode::EditingDue { .. } => "EditingDue",
            Mode::EditingNotes { .. } => "EditingNotes",
            Mode::AddingList => "AddingList",
            Mode::RenamingList { .. } => "RenamingList",
            Mode::Menu(_) => "Menu",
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
            .on_action(cx.listener(Self::delete_selected))
            .on_action(cx.listener(Self::select_list))
            .on_action(cx.listener(Self::new_list))
            .on_action(cx.listener(Self::rename_list))
            .on_action(cx.listener(Self::delete_list))
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::go_back))
            .on_action(cx.listener(Self::go_forward))
            .on_action(cx.listener(Self::show_menu))
            .on_action(cx.listener(Self::close_menu))
            .on_action(cx.listener(Self::confirm_delete_list))
            .on_action(cx.listener(Self::sync_now))
            .on_action(cx.listener(Self::delete_completed))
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
            .when_some(self.render_menu(window, cx), ParentElement::child)
    }
}

impl TodoApp {
    /// The sidebar toggle, then back and forward, which dim when there is nothing to go to.
    /// The "…" menu button sits at the far right.
    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let button =
            |id: &'static str, icon: &'static str, enabled: bool, action: Box<dyn Action>| {
                let color = if enabled {
                    theme.text_muted
                } else {
                    theme.text_muted.opacity(0.35)
                };
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .size(px(28.))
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
                    .child(svg().path(icon).size(px(16.)).text_color(color))
            };
        div()
            .flex_none()
            .h(px(40.))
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
            .child(div().flex_1())
            .child(button("menu", assets::MORE, true, Box::new(OpenMenu)))
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .w(px(180.))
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
                            .children(self.sidebar().into_iter().enumerate().map(
                                |(ix, (view, _))| {
                                    let current = view == self.current;
                                    let renaming = matches!(
                                        &self.mode,
                                        Mode::RenamingList { id, .. } if View::List(*id) == view
                                    );
                                    let entry = div()
                                        .id(("list", ix))
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .when(current, |d| {
                                            d.bg(theme.surface_hover).text_color(theme.accent)
                                        })
                                        .hover(|s| s.bg(theme.surface_hover))
                                        .cursor_pointer()
                                        .on_click(cx.listener(
                                            move |this, event: &ClickEvent, window, cx| {
                                                this.switch_to(view, cx);
                                                if let View::List(id) = view
                                                    && event.click_count() >= 2
                                                {
                                                    this.start_rename(id, window, cx);
                                                }
                                            },
                                        ))
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .when(view == View::Today, |d| {
                                            d.child(self.today_icon(px(16.), theme))
                                        })
                                        .child(match &self.mode {
                                            Mode::RenamingList {
                                                id: renaming,
                                                input,
                                                ..
                                            } if View::List(*renaming) == view => {
                                                div().flex_1().child(input.clone())
                                            }
                                            _ => self.render_name(view, theme),
                                        });
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(entry)
                                        .when(renaming, |d| d.child(self.render_picker(cx)))
                                },
                            )),
                    )
                    .children(scrollbar(&self.sidebar_scroll, px(-9.), theme)),
            )
            .when(matches!(self.mode, Mode::AddingList), |d| {
                d.child(self.render_picker(cx))
            })
            .child(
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
                    .child(self.new_list_input.clone()),
            )
    }

    /// The header, the rows and the Add task row share one centered `column`. The scroll area
    /// spans the whole pane, so the wheel works in the margins and the scrollbar sits at the
    /// pane's right edge.
    fn render_tasks(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let task_bar = scrollbar(&self.task_scroll, px(4.), theme);
        let now = (self.now)();
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .py_4()
            .child(column("header").child(self.render_header(theme)))
            .child(
                div()
                    .flex_1()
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
                            // One child per task, then the Add task row at index
                            // `tasks.len()`: `scroll_to_item` indexes these.
                            .children(self.tasks.iter().enumerate().map(|(ix, task)| {
                                column("row").child(self.render_task(ix, task, now, cx))
                            }))
                            .child(column("add").child(self.render_add(cx))),
                    )
                    .children(task_bar),
            )
    }

    /// The last row of every view: an accent plus and a muted "Add task" that a click turns
    /// into the new-task input in place. The icon and text sit where a task's checkbox and
    /// title do, and the border is always drawn, so opening it moves nothing.
    fn render_add(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let adding = matches!(self.mode, Mode::Adding);
        div()
            .id("add-task")
            .debug_selector(|| "add-task".into())
            .flex()
            .items_center()
            .gap(px(ROW_GAP))
            .px(px(ROW_PAD))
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
                svg()
                    .path(assets::PLUS)
                    .size(px(CHECK))
                    .flex_none()
                    .text_color(theme.accent),
            )
            .child(if adding {
                div().flex_1().min_w_0().child(self.add_input.clone())
            } else {
                div().text_color(theme.text_muted).child("Add task")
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
        let underline = gpui::HighlightStyle {
            color: Some(theme.accent),
            underline: Some(gpui::UnderlineStyle {
                thickness: px(1.),
                color: Some(theme.accent),
                wavy: false,
            }),
            ..Default::default()
        };
        let styled = gpui::StyledText::new(text)
            .with_highlights(ranges.iter().map(|r| (r.clone(), underline)));
        Some(
            div()
                .text_sm()
                .text_color(theme.text_muted)
                .truncate()
                .child(
                    gpui::InteractiveText::new(
                        gpui::SharedString::from(format!("notes-{}", task.id.0)),
                        styled,
                    )
                    .on_click(ranges, move |ix, _, cx| cx.open_url(&urls[ix])),
                )
                .into_any_element(),
        )
    }

    /// The line under the title: the due label on the left, the list label on the right, or the
    /// due editor while it is open. `None` when there is nothing to show.
    fn render_meta(
        &self,
        task: &Task,
        now: NaiveDateTime,
        cx: &Context<Self>,
    ) -> Option<gpui::Div> {
        let theme = cx.theme();
        let id = task.id;
        let list = list_label(home(task.list_id, &self.lists), self.current);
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
                    .w(px(240.))
                    .child(input.clone())
                    .children(error.as_ref().map(|e| {
                        div()
                            .text_sm()
                            .text_color(theme.danger)
                            .child(e.to_string())
                    })),
            ),
            _ if due.is_some() || list.is_some() => Some(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_sm()
                    .child(div().children(due.map(|(text, color)| {
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_color(color)
                            .child(
                                svg()
                                    .path(assets::CALENDAR)
                                    .size(px(14.))
                                    .flex_none()
                                    .text_color(color),
                            )
                            .child(text)
                            .when(task.repeat.is_some(), |d| {
                                d.child(
                                    svg()
                                        .path(assets::REPEAT)
                                        .size(px(14.))
                                        .flex_none()
                                        .text_color(theme.success),
                                )
                            })
                    })))
                    .children(list.map(|list| {
                        let name = self.render_name(View::List(list), theme);
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_color(theme.text_muted)
                            .when(list == INBOX, |d| {
                                d.child(
                                    svg()
                                        .path(assets::INBOX)
                                        .size(px(14.))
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

    /// A view's name where it is listed: `[emoji ]name` and, for a stored list, its `#` marker
    /// in the list's colour (muted when it has none). Today and Inbox are plain text.
    fn render_name(&self, view: View, theme: &Theme) -> gpui::Div {
        let list = match view {
            View::List(id) => self.lists.iter().find(|l| l.id == id),
            View::Today => None,
        };
        let Some(list) = list else {
            return div().child(self.title(view).to_owned());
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
                .size(px(12.))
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
                    .gap(px(3.))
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
            .top(px(36.))
            .right(px(8.))
            .w(px(260.))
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
        let viewport = window.viewport_size();
        Some(deferred(
            anchored().position(gpui::point(px(0.), px(0.))).child(
                div()
                    .id("menu-backdrop")
                    .w(viewport.width)
                    .h(viewport.height)
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.close_menu(&CloseMenu, window, cx)),
                    )
                    .child(panel),
            ),
        ))
    }

    /// List actions for a stored list, then the actions every view has. A dim item does
    /// nothing. Each item shows its key, where it has one.
    fn menu_items(&self, window: &Window, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let theme = cx.theme();
        let browsing = gpui::KeyContext::parse("Todo Browsing").ok();
        let item = |id: &'static str,
                    label: &'static str,
                    enabled: bool,
                    danger: bool,
                    action: Box<dyn Action>| {
            let key = browsing.clone().and_then(|context| {
                window.highest_precedence_binding_for_action_in_context(action.as_ref(), context)
            });
            let key = key.map(|binding| {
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
                .h(px(28.))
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
        };
        let mut items = Vec::new();
        if self.current_list().is_some() {
            items.push(item(
                "menu-rename",
                "Rename, icon and colour",
                true,
                false,
                Box::new(RenameList),
            ));
            items.push(item(
                "menu-delete-list",
                "Delete list…",
                true,
                true,
                Box::new(DeleteList),
            ));
            items.push(div().my_1().h(px(1.)).bg(theme.border).into_any_element());
        }
        let can_sync = self.hub.read(cx).can_sync();
        items.push(item(
            "menu-sync",
            "Sync now",
            can_sync,
            false,
            Box::new(SyncNow),
        ));
        let any_done = self.tasks.iter().any(|t| t.done);
        items.push(item(
            "menu-delete-completed",
            "Delete completed tasks",
            any_done,
            false,
            Box::new(DeleteCompleted),
        ));
        items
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
                .h(px(28.))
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

    /// The view's title. Today adds its icon and a muted count of its tasks.
    fn render_header(&self, theme: &Theme) -> gpui::Div {
        let title = self.render_name(self.current, theme).text_xl();
        match self.current {
            View::List(_) => div().pb_2().child(title),
            View::Today => {
                let n = self.tasks.len();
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
                            .child(self.today_icon(px(24.), theme))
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
    fn today_icon(&self, size: Pixels, theme: &Theme) -> gpui::Div {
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
        let meta = self.render_meta(task, now, cx);
        div()
            .id(ix)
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
                    .gap(px(ROW_GAP))
                    .px(px(ROW_PAD))
                    .py_2()
                    .child(
                        div()
                            .id("check")
                            .mt(px(3.))
                            .size(px(CHECK))
                            .flex_none()
                            .rounded_full()
                            .border_1()
                            .border_color(theme.accent)
                            .when(task.done, |d| d.bg(theme.accent))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.selected = Some(id);
                                this.toggle(id, cx);
                            })),
                    )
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
                                } if *editing == id => div().child(input.clone()),
                                _ => div()
                                    .when(task.done, |d| {
                                        d.line_through().text_color(theme.text_muted)
                                    })
                                    .child(task.title.clone()),
                            })
                            .children(self.render_notes(task, cx))
                            .children(meta),
                    ),
            )
            // The divider starts under the title. Every task has one, since the Add task row
            // follows the last.
            .child(
                div()
                    .h(px(1.))
                    .ml(px(ROW_PAD + CHECK + ROW_GAP))
                    .bg(theme.border),
            )
    }
}

/// A calendar page with `day` on it: a solid header strip over the number.
fn calendar_icon(day: u32, size: Pixels, color: Hsla) -> gpui::Div {
    div()
        .flex_none()
        .size(size)
        .flex()
        .flex_col()
        .rounded(size * 0.18)
        .border_1()
        .border_color(color)
        .overflow_hidden()
        .child(div().h(size * 0.22).bg(color))
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(size * 0.5)
                .line_height(size * 0.5)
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

struct AppHub(Entity<Hub>);

impl Global for AppHub {}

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
        .max_w(px(COLUMN_MAX_WIDTH))
        .mx_auto()
        .px_4()
}

/// A thin scrollbar thumb at the right edge of a container tracked by `handle`, inset by
/// `right`. A negative `right` puts it in the parent's padding, clear of the content. GPUI's
/// `div` draws none. It reads the handle's last layout; GPUI re-renders the view on each
/// scroll, so the thumb follows. `None` when the content fits.
fn scrollbar(handle: &ScrollHandle, right: Pixels, theme: &Theme) -> Option<gpui::Div> {
    let (top, height) = thumb(
        handle.bounds().size.height,
        handle.max_offset().height,
        handle.offset().y,
    )?;
    Some(
        div()
            .absolute()
            .top(top)
            .right(right)
            .w(px(6.))
            .h(height)
            .rounded_full()
            .bg(theme.text_muted.opacity(0.5)),
    )
}

/// The thumb's (top, height) for a viewport of height `view` that can scroll `max` further,
/// at scroll offset `offset_y` (0 at the top, negative below it).
fn thumb(view: Pixels, max: Pixels, offset_y: Pixels) -> Option<(Pixels, Pixels)> {
    const MIN_THUMB: f32 = 24.;
    if max <= px(0.) || view <= px(0.) {
        return None;
    }
    let height = (view * (view / (view + max))).max(px(MIN_THUMB)).min(view);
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
            // Set after creation: GPUI's Wayland backend ignores the title and app id in
            // `WindowOptions`. The app id matches `packaging/arch/todo.desktop`.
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
    // Clicking the Dock icon, or opening the app again from Spotlight, only sends a reopen
    // event once the window is closed and the app lives on in the tray.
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
        // With a tray the app outlives its window. Without one, nothing could reopen it.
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
