//! App-level state that outlives the window: the store, the sync and notification loops,
//! and the tray. Closing the window drops the `TodoApp` view; the hub keeps running, and
//! the next window is built from the same store.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use chrono::{Local, NaiveDateTime};
use gpui::{AsyncApp, Context, EventEmitter, WeakEntity};
use todo_core::Snapshot;
use todo_store::Store;

use crate::{
    notify::{Notice, due_count, notices, notifiable},
    tray::{Tray, TrayCommand},
    zoom::Zoom,
};

/// The `Store::setting` key for the zoom, in `Zoom::to_setting` form.
const ZOOM: &str = "zoom";

const SYNC_INTERVAL: Duration = Duration::from_secs(30);
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);
const NOTIFY_INTERVAL: Duration = Duration::from_mins(1);
const TRAY_POLL: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy)]
pub enum HubEvent {
    /// A sync changed the store. An open view reloads from it.
    Synced,
    /// The notification tick (every `NOTIFY_INTERVAL`). An open view recomputes what is
    /// due, so Today rolls over at midnight and a timed task turns overdue on time.
    Tick,
    /// The tray asked for the window.
    ShowRequested,
    /// The zoom changed. Every open view redraws at the new scale.
    Zoomed,
}

pub struct Hub {
    pub store: Arc<Mutex<Store>>,
    server: Option<String>,
    /// The local clock. Tests replace it so "today" is deterministic.
    pub now: fn() -> NaiveDateTime,
    tray: Option<Tray>,
    /// One zoom for every window, kept in the store's local settings.
    zoom: Zoom,
}

impl EventEmitter<HubEvent> for Hub {}

pub fn load(store: &Store) -> Snapshot {
    store.snapshot().unwrap_or_else(|e| {
        eprintln!("read local db: {e}");
        Snapshot::default()
    })
}

fn push_pull(url: &str, local: &Snapshot) -> Result<Snapshot, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .build()
        .into();
    agent
        .put(format!("{url}/sync"))
        .send_json(local)?
        .body_mut()
        .read_json()
}

impl Hub {
    pub fn new(
        store: Store,
        server: Option<String>,
        tray: Option<Tray>,
        cx: &mut Context<Self>,
    ) -> Self {
        let zoom = match store.setting(ZOOM) {
            Ok(value) => value.as_deref().and_then(Zoom::parse).unwrap_or_default(),
            Err(e) => {
                eprintln!("read setting: {e}");
                Zoom::default()
            }
        };
        let hub = Self {
            zoom,
            store: Arc::new(Mutex::new(store)),
            server,
            now: || Local::now().naive_local(),
            tray,
        };
        hub.update_tray();
        if hub.server.is_none() {
            eprintln!(
                "no server URL (TODO_SERVER_URL or ~/.config/todo/server-url), running local-only"
            );
        } else {
            cx.spawn(async move |this, cx| {
                loop {
                    Self::sync_once(&this, cx).await;
                    cx.background_executor().timer(SYNC_INTERVAL).await;
                }
            })
            .detach();
        }
        hub.start_notifier(cx);
        if hub.tray.is_some() {
            cx.spawn(async move |this, cx| {
                loop {
                    if this.update(cx, Self::poll_tray).is_err() {
                        return;
                    }
                    cx.background_executor().timer(TRAY_POLL).await;
                }
            })
            .detach();
        }
        hub
    }

    pub fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    pub fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// Saves the zoom and tells every open view to redraw at it.
    pub fn set_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        if zoom == self.zoom {
            return;
        }
        self.zoom = zoom;
        if let Err(e) = self
            .store
            .lock()
            .unwrap()
            .set_setting(ZOOM, &zoom.to_setting())
        {
            eprintln!("save setting: {e}");
        }
        cx.emit(HubEvent::Zoomed);
    }

    /// Called after a local edit is saved.
    pub fn edited(&self, cx: &mut Context<Self>) {
        self.update_tray();
        self.sync_now(cx);
    }

    /// False when the app runs local-only.
    pub fn can_sync(&self) -> bool {
        self.server.is_some()
    }

    /// Starts one sync with the server now, outside the 30s loop. A no-op when local-only.
    pub fn sync_now(&self, cx: &mut Context<Self>) {
        if self.server.is_some() {
            cx.spawn(async move |this, cx| Self::sync_once(&this, cx).await)
                .detach();
        }
    }

    fn update_tray(&self) {
        if let Some(tray) = &self.tray {
            let tasks = load(&self.store.lock().unwrap()).tasks;
            tray.set_due_count(due_count(&tasks, (self.now)().date()));
        }
    }

    fn poll_tray(&mut self, cx: &mut Context<Self>) {
        while let Some(command) = self.tray.as_ref().and_then(Tray::try_recv) {
            match command {
                TrayCommand::Show => cx.emit(HubEvent::ShowRequested),
                TrayCommand::Quit => cx.quit(),
            }
        }
    }

    /// Notices for tasks that became notifiable since the last call. Each (task, due)
    /// pair is recorded as it is returned, so a second call returns nothing for it.
    pub fn due_notices(&self) -> Vec<Notice> {
        let now = (self.now)();
        let store = self.store.lock().unwrap();
        let snapshot = load(&store);
        let pending = notifiable(&snapshot.tasks, now, |id, due| {
            store.mark_notified(id, due).unwrap_or_else(|e| {
                eprintln!("notify: record sent: {e}");
                false
            })
        });
        notices(&pending, now.date(), |t| {
            snapshot
                .lists
                .iter()
                .find(|l| l.id == t.list_id && !l.deleted)
                .map_or("Inbox", |l| &l.name)
        })
    }

    fn start_notifier(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(notices) = this.update(cx, |hub, cx| {
                    hub.update_tray();
                    cx.emit(HubEvent::Tick);
                    hub.due_notices()
                }) else {
                    return;
                };
                if !notices.is_empty() {
                    cx.background_executor()
                        .spawn(async move {
                            for notice in notices {
                                if let Err(e) = notice.send() {
                                    eprintln!("notification failed: {e}");
                                }
                            }
                        })
                        .detach();
                }
                cx.background_executor().timer(NOTIFY_INTERVAL).await;
            }
        })
        .detach();
    }

    /// The mutex is never held across the HTTP call, so local edits stay responsive offline.
    async fn sync_once(this: &WeakEntity<Self>, cx: &mut AsyncApp) {
        let Ok(Some((store, url))) = this.read_with(cx, |hub, _| {
            hub.server.clone().map(|u| (hub.store.clone(), u))
        }) else {
            return;
        };
        let local = match store.lock().unwrap().snapshot() {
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
        if let Err(e) = store.lock().unwrap().merge_snapshot(remote) {
            return eprintln!("sync: merge failed: {e}");
        }
        this.update(cx, |hub, cx| {
            hub.update_tray();
            cx.emit(HubEvent::Synced);
        })
        .ok();
    }
}
