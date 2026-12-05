use std::sync::{Arc, Mutex};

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

#[tokio::main]
async fn main() {
    let path = std::env::var("TODO_DB").unwrap_or_else(|_| "todo.sqlite".into());
    let db: Db = Arc::new(Mutex::new(Store::open(&path).expect("open database")));
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/tasks", get(list_tasks))
        .route("/tasks", put(sync_tasks))
        .with_state(db);
    let addr = std::env::var("TODO_ADDR").unwrap_or_else(|_| "0.0.0.0:8787".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    println!("listening on {addr}");
    axum::serve(listener, app).await.unwrap();
}
