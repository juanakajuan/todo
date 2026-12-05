mod theme;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use gpui::{
    App, Application, AsyncApp, Bounds, Context, WeakEntity, Window, WindowBounds, WindowOptions,
    div, prelude::*, px, size,
};
use theme::{ActiveTheme, Theme};
use todo_core::{Task, TaskId};
use todo_store::Store;

const SYNC_INTERVAL: Duration = Duration::from_secs(30);
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone)]
struct Remote {
    url: String,
    token: String,
}

impl Remote {
    fn from_env() -> Option<Self> {
        let Ok(url) = std::env::var("TODO_SERVER_URL") else {
            eprintln!("TODO_SERVER_URL not set, running local-only");
            return None;
        };
        let Ok(token) = std::env::var("TODO_TOKEN") else {
            eprintln!("TODO_TOKEN not set, running local-only");
            return None;
        };
        Some(Self { url, token })
    }
}

struct TodoApp {
    store: Arc<Mutex<Store>>,
    server: Option<Remote>,
    tasks: Vec<Task>,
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

fn push_pull(remote: &Remote, local: &[Task]) -> Result<Vec<Task>, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .build()
        .into();
    agent
        .put(format!("{}/tasks", remote.url))
        .header("Authorization", format!("Bearer {}", remote.token))
        .send_json(local)?
        .body_mut()
        .read_json()
}

impl TodoApp {
    fn new(store: Store, server: Option<Remote>, cx: &mut Context<Self>) -> Self {
        let tasks = view(&store);
        let app = Self {
            store: Arc::new(Mutex::new(store)),
            server,
            tasks,
        };
        if app.server.is_some() {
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
        let Ok(Some((store, remote))) = this.read_with(cx, |app, _| {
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
            .spawn(async move { push_pull(&remote, &local) })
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

    fn toggle(&mut self, id: TaskId, cx: &mut Context<Self>) {
        let Some(mut task) = self.tasks.iter().find(|t| t.id == id).cloned() else {
            return;
        };
        task.done = !task.done;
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
}

impl Render for TodoApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .bg(theme.background)
            .text_color(theme.text)
            .child(div().text_xl().pb_2().child("Inbox"))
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
                    .border_color(theme.border)
                    .hover(|s| s.bg(theme.surface_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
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
    let server = Remote::from_env();
    Application::new().run(|cx: &mut App| {
        cx.set_global(Theme::dark());
        let bounds = Bounds::centered(None, size(px(420.), px(560.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| TodoApp::new(store, server, cx)),
        )
        .unwrap();
        cx.activate(true);
    });
}
