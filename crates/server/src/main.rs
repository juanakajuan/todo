use std::sync::{Arc, Mutex};

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use rusqlite::Connection;
use todo_core::Task;

type Db = Arc<Mutex<Connection>>;

fn open(path: &str) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tasks (
            id TEXT PRIMARY KEY,
            updated_at TEXT NOT NULL,
            body TEXT NOT NULL
        );",
    )?;
    Ok(conn)
}

async fn list_tasks(State(db): State<Db>) -> Result<Json<Vec<Task>>, StatusCode> {
    let conn = db.lock().unwrap();
    let mut stmt = conn
        .prepare("SELECT body FROM tasks")
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let tasks = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .filter_map(|body| serde_json::from_str(&body.ok()?).ok())
        .collect();
    Ok(Json(tasks))
}

#[tokio::main]
async fn main() {
    let path = std::env::var("TODO_DB").unwrap_or_else(|_| "todo.sqlite".into());
    let db: Db = Arc::new(Mutex::new(open(&path).expect("open database")));
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/tasks", get(list_tasks))
        .with_state(db);
    let addr = std::env::var("TODO_ADDR").unwrap_or_else(|_| "0.0.0.0:8787".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    println!("listening on {addr}");
    axum::serve(listener, app).await.unwrap();
}
