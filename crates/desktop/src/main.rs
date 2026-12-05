mod input;
mod theme;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use gpui::{
    App, Application, AsyncApp, Bounds, Context, Entity, FocusHandle, Focusable, KeyBinding,
    WeakEntity, Window, WindowBounds, WindowOptions, actions, div, prelude::*, px, size,
};
use input::{InputEvent, TextInput};
use theme::{ActiveTheme, Theme};
use todo_core::{INBOX, Task, TaskId};
use todo_store::Store;

const SYNC_INTERVAL: Duration = Duration::from_secs(30);
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

actions!(todo, [FocusAdd]);

/// The context a keystroke is dispatched in, so a key bound for browsing never fires while typing.
const CONTEXT: &str = "Todo";

fn bind_keys(cx: &mut App) {
    input::bind_keys(cx);
    cx.bind_keys([KeyBinding::new("secondary-n", FocusAdd, Some(CONTEXT))]);
}

enum Mode {
    Browsing,
    Adding,
}

struct TodoApp {
    store: Arc<Mutex<Store>>,
    server: Option<String>,
    tasks: Vec<Task>,
    mode: Mode,
    focus_handle: FocusHandle,
    add_input: Entity<TextInput>,
    selected: Option<TaskId>,
}

fn visible(mut tasks: Vec<Task>) -> Vec<Task> {
    tasks.retain(|t| !t.deleted);
    tasks.sort_by(|a, b| (a.done, &a.title).cmp(&(b.done, &b.title)));
    tasks
}

fn view(store: &Store) -> Vec<Task> {
    visible(store.all().unwrap_or_else(|e| {
        eprintln!("read local db: {e}");
        Vec::new()
    }))
}

fn push_pull(url: &str, local: &[Task]) -> Result<Vec<Task>, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .build()
        .into();
    agent
        .put(format!("{url}/tasks"))
        .send_json(local)?
        .body_mut()
        .read_json()
}

impl TodoApp {
    fn new(
        store: Store,
        server: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tasks = view(&store);
        let add_input = cx.new(|cx| TextInput::new("Add a task", "", cx));
        cx.subscribe_in(&add_input, window, |this, _, event, window, cx| {
            match event {
                InputEvent::Submit => this.submit_add(cx),
                InputEvent::Cancel => this.leave_add(window, cx),
            }
        })
        .detach();
        cx.on_focus_in(&add_input.focus_handle(cx), window, |this, _, cx| {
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
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);
        let app = Self {
            store: Arc::new(Mutex::new(store)),
            server,
            tasks,
            mode: Mode::Browsing,
            focus_handle,
            add_input,
            selected: None,
        };
        if app.server.is_none() {
            eprintln!("TODO_SERVER_URL not set, running local-only");
        } else {
            cx.spawn(async move |this, cx| {
                loop {
                    Self::sync_once(&this, cx).await;
                    cx.background_executor().timer(SYNC_INTERVAL).await;
                }
            })
            .detach();
        }
        app
    }

    /// The mutex is never held across the HTTP call, so local edits stay responsive offline.
    async fn sync_once(this: &WeakEntity<Self>, cx: &mut AsyncApp) {
        let Ok(Some((store, url))) = this.read_with(cx, |app, _| {
            app.server.clone().map(|u| (app.store.clone(), u))
        }) else {
            return;
        };
        let local = match store.lock().unwrap().all() {
            Ok(local) => local,
            Err(e) => return eprintln!("sync: read local db: {e}"),
        };
        let remote = cx
            .background_executor()
            .spawn(async move { push_pull(&url, &local) })
            .await;
        let remote = match remote {
            Ok(remote) => remote,
            Err(e) => return eprintln!("sync failed: {e}"),
        };
        let tasks = {
            let mut store = store.lock().unwrap();
            if let Err(e) = store.merge_in(remote) {
                return eprintln!("sync: merge failed: {e}");
            }
            view(&store)
        };
        this.update(cx, |app, cx| {
            app.tasks = tasks;
            cx.notify();
        })
        .ok();
    }

    /// The one path every local edit takes: stamp, persist, refresh the view, sync.
    fn save(&mut self, mut task: Task, cx: &mut Context<Self>) {
        task.updated_at = chrono::Utc::now();
        let mut store = self.store.lock().unwrap();
        if let Err(e) = store.merge_in([task]) {
            return eprintln!("save task: {e}");
        }
        self.tasks = view(&store);
        drop(store);
        cx.notify();
        if self.server.is_some() {
            cx.spawn(async move |this, cx| Self::sync_once(&this, cx).await)
                .detach();
        }
    }

    fn edit(&mut self, id: TaskId, f: impl FnOnce(&mut Task), cx: &mut Context<Self>) {
        let Some(mut task) = self.tasks.iter().find(|t| t.id == id).cloned() else {
            return;
        };
        f(&mut task);
        self.save(task, cx);
    }

    fn focus_add(&mut self, _: &FocusAdd, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.add_input.focus_handle(cx));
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
        self.add_input.update(cx, |input, cx| input.clear(cx));
        let task = Task::new(INBOX, title);
        self.selected = Some(task.id);
        self.save(task, cx);
    }

    fn toggle(&mut self, id: TaskId, cx: &mut Context<Self>) {
        self.edit(id, |t| t.done = !t.done, cx);
    }
}

impl Render for TodoApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mode_context = match self.mode {
            Mode::Browsing => "Browsing",
            Mode::Adding => "Adding",
        };
        div()
            .key_context(format!("{CONTEXT} {mode_context}").as_str())
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::focus_add))
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .bg(theme.background)
            .text_color(theme.text)
            .child(div().text_xl().pb_2().child("Inbox"))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(theme.surface)
                    .border_1()
                    .border_color(if matches!(self.mode, Mode::Adding) {
                        theme.accent
                    } else {
                        theme.border
                    })
                    .child(self.add_input.clone()),
            )
            .when(self.tasks.is_empty(), |d| {
                d.child(div().text_color(theme.text_muted).child("No tasks"))
            })
            .children(self.tasks.iter().enumerate().map(|(ix, task)| {
                let id = task.id;
                div()
                    .id(ix)
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(theme.surface)
                    .border_1()
                    .border_color(if self.selected == Some(id) {
                        theme.accent
                    } else {
                        theme.border
                    })
                    .hover(|s| s.bg(theme.surface_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = Some(id);
                        this.toggle(id, cx);
                    }))
                    .child(
                        div()
                            .size_4()
                            .rounded_sm()
                            .border_1()
                            .border_color(theme.accent)
                            .when(task.done, |d| d.bg(theme.accent)),
                    )
                    .child(
                        div()
                            .when(task.done, |d| d.line_through().text_color(theme.text_muted))
                            .child(task.title.clone()),
                    )
            }))
    }
}

fn local_db_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("TODO_LOCAL_DB") {
        return p.into();
    }
    let dir = dirs::data_dir().expect("no data dir").join("todo");
    std::fs::create_dir_all(&dir).expect("create data dir");
    dir.join("todo.sqlite")
}

fn main() {
    let store = Store::open(local_db_path()).expect("open local database");
    let server = std::env::var("TODO_SERVER_URL").ok();
    Application::new().run(|cx: &mut App| {
        cx.set_global(Theme::dark());
        bind_keys(cx);
        let bounds = Bounds::centered(None, size(px(420.), px(560.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| TodoApp::new(store, server, window, cx)),
        )
        .unwrap();
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests;
