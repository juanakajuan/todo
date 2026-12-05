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
use todo_core::Task;
use todo_store::Store;

type Db = Arc<Mutex<Store>>;

const ERR: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

async fn list_tasks(State(db): State<Db>) -> Result<Json<Vec<Task>>, StatusCode> {
    let store = db.lock().unwrap();
    Ok(Json(store.all().map_err(|_| ERR)?))
}

async fn sync_tasks(
    State(db): State<Db>,
    Json(tasks): Json<Vec<Task>>,
) -> Result<Json<Vec<Task>>, StatusCode> {
    let mut store = db.lock().unwrap();
    store.merge_in(tasks).map_err(|_| ERR)?;
    Ok(Json(store.all().map_err(|_| ERR)?))
}

/// The server has no auth: Tailscale decides who can reach it. So it may only
/// listen on loopback or a Tailscale address (100.64.0.0/10, fd7a:115c:a1e0::/48).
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
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/tasks", get(list_tasks).merge(put(sync_tasks)))
        .with_state(db);
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    println!("listening on {addr}");
    axum::serve(listener, app).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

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
