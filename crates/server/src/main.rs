use std::{
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, put},
};
use todo_core::Snapshot;
use todo_store::Store;

type Db = Arc<Mutex<Store>>;

const ERR: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

async fn get_sync(State(db): State<Db>) -> Result<Json<Snapshot>, StatusCode> {
    Ok(Json(db.lock().unwrap().snapshot().map_err(|_| ERR)?))
}

async fn put_sync(
    State(db): State<Db>,
    Json(incoming): Json<Snapshot>,
) -> Result<Json<Snapshot>, StatusCode> {
    let mut store = db.lock().unwrap();
    store.merge_snapshot(incoming).map_err(|_| ERR)?;
    Ok(Json(store.snapshot().map_err(|_| ERR)?))
}

fn app(db: Db) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/sync", get(get_sync).merge(put(put_sync)))
        .with_state(db)
}

/// The server has no auth: Tailscale decides who can reach it. So it may only
/// listen on loopback or a Tailscale address (100.64.0.0/10, `fd7a:115c:a1e0::/48`).
fn reachable_only_by_tailnet(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            v6.is_loopback() || (s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0)
        }
    }
}

#[tokio::main]
async fn main() {
    let addr = std::env::var("TODO_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let addr: SocketAddr = addr.parse().expect("TODO_ADDR must be ip:port");
    if !reachable_only_by_tailnet(addr.ip()) {
        eprintln!("refusing to listen on {addr}: use 127.0.0.1 or this machine's Tailscale IP");
        std::process::exit(1);
    }
    let path = std::env::var("TODO_DB").unwrap_or_else(|_| "todo.sqlite".into());
    let db: Db = Arc::new(Mutex::new(Store::open(&path).expect("open database")));
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    println!("listening on {addr}");
    axum::serve(listener, app(db)).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, header::CONTENT_TYPE},
    };
    use http_body_util::BodyExt;
    use todo_core::{INBOX, List, Task};
    use tower::ServiceExt;

    async fn call(router: &Router, method: &str, body: Option<&Snapshot>) -> Snapshot {
        let req = Request::builder()
            .method(method)
            .uri("/sync")
            .header(CONTENT_TYPE, "application/json")
            .body(match body {
                Some(s) => Body::from(serde_json::to_vec(s).unwrap()),
                None => Body::empty(),
            })
            .unwrap();
        let res = router.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn put_sync_merges_tasks_and_lists_and_get_sync_returns_both() {
        let router = app(Arc::new(Mutex::new(Store::open_in_memory().unwrap())));
        let list = List::new("Home");
        let task = Task::new(list.id, "milk");
        let inbox_task = Task::new(INBOX, "call");
        let sent = Snapshot {
            tasks: vec![task.clone(), inbox_task.clone()],
            lists: vec![list.clone()],
        };
        let merged = call(&router, "PUT", Some(&sent)).await;
        assert_eq!(merged.lists, std::slice::from_ref(&list));
        assert_eq!(merged.tasks.len(), 2);

        let mut renamed = list.clone();
        renamed.name = "House".into();
        renamed.updated_at += chrono::Duration::seconds(1);
        let other = Snapshot {
            tasks: vec![],
            lists: vec![renamed.clone()],
        };
        let after_put = call(&router, "PUT", Some(&other)).await;
        assert_eq!(after_put.lists, [renamed.clone()]);
        assert_eq!(after_put.tasks.len(), 2);

        let got = call(&router, "GET", None).await;
        assert_eq!(got, after_put);
        assert!(got.tasks.contains(&task) && got.tasks.contains(&inbox_task));
    }

    #[tokio::test]
    async fn the_old_tasks_route_is_gone() {
        let router = app(Arc::new(Mutex::new(Store::open_in_memory().unwrap())));
        let req = Request::builder()
            .uri("/tasks")
            .body(Body::empty())
            .unwrap();
        let res = router.oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn only_loopback_and_tailscale_addresses_are_allowed() {
        for ok in [
            "127.0.0.1",
            "::1",
            "100.64.0.1",
            "100.101.102.103",
            "100.127.255.255",
            "fd7a:115c:a1e0::1",
        ] {
            assert!(reachable_only_by_tailnet(ok.parse().unwrap()), "{ok}");
        }
        for bad in [
            "0.0.0.0",
            "::",
            "192.168.1.20",
            "10.0.0.5",
            "100.63.255.255",
            "100.128.0.1",
            "fd00::1",
        ] {
            assert!(!reachable_only_by_tailnet(bad.parse().unwrap()), "{bad}");
        }
    }
}
