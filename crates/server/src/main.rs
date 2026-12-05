use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::{Request, State},
    http::{StatusCode, header::AUTHORIZATION},
    middleware::{self, Next},
    response::Response,
    routing::{get, put},
};
use todo_core::Task;
use todo_store::Store;

type Db = Arc<Mutex<Store>>;

const ERR: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const MIN_TOKEN_LEN: usize = 32;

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

/// Constant-time so response timing doesn't leak how much of a guess matched.
fn token_matches(given: &[u8], expected: &[u8]) -> bool {
    given.len() == expected.len()
        && given
            .iter()
            .zip(expected)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

async fn require_token(
    State(token): State<Arc<str>>,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let given = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    if token_matches(given.as_bytes(), token.as_bytes()) {
        Ok(next.run(req).await)
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

fn router(db: Db, token: Arc<str>) -> Router {
    Router::new()
        .route("/tasks", get(list_tasks).merge(put(sync_tasks)))
        .route_layer(middleware::from_fn_with_state(token, require_token))
        .route("/health", get(|| async { "ok" }))
        .with_state(db)
}

#[tokio::main]
async fn main() {
    let token: Arc<str> = match std::env::var("TODO_TOKEN") {
        Ok(t) if t.len() >= MIN_TOKEN_LEN => t.into(),
        _ => {
            eprintln!(
                "TODO_TOKEN must be set to at least {MIN_TOKEN_LEN} characters (try `openssl rand -hex 32`)"
            );
            std::process::exit(1);
        }
    };
    let path = std::env::var("TODO_DB").unwrap_or_else(|_| "todo.sqlite".into());
    let db: Db = Arc::new(Mutex::new(Store::open(&path).expect("open database")));
    let addr = std::env::var("TODO_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    println!("listening on {addr}");
    axum::serve(listener, router(db, token)).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    async fn status(method: &str, uri: &str, auth: Option<&str>) -> StatusCode {
        let db = Arc::new(Mutex::new(Store::open_in_memory().unwrap()));
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(a) = auth {
            req = req.header(AUTHORIZATION, a);
        }
        if method == "PUT" {
            req = req.header("content-type", "application/json");
        }
        let body = if method == "PUT" {
            Body::from("[]")
        } else {
            Body::empty()
        };
        router(db, TOKEN.into())
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap()
            .status()
    }

    #[tokio::test]
    async fn tasks_require_the_token() {
        let good = format!("Bearer {TOKEN}");
        let wrong = format!("Bearer {}", TOKEN.replace('0', "1"));
        for method in ["GET", "PUT"] {
            assert_eq!(
                status(method, "/tasks", None).await,
                StatusCode::UNAUTHORIZED
            );
            assert_eq!(
                status(method, "/tasks", Some(&wrong)).await,
                StatusCode::UNAUTHORIZED
            );
            assert_eq!(
                status(method, "/tasks", Some(TOKEN)).await,
                StatusCode::UNAUTHORIZED
            );
            assert_eq!(status(method, "/tasks", Some(&good)).await, StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn health_is_open() {
        assert_eq!(status("GET", "/health", None).await, StatusCode::OK);
    }
}
