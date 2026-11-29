use std::{path::PathBuf, sync::Arc, time::Duration};

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rusqlite::Connection;
use serde_json::json;
use tokio::sync::watch;

#[derive(Clone)]
pub struct App {
    pub path: Arc<PathBuf>,
    pub origin: Arc<str>,
    pub changes: watch::Sender<u64>,
}

#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub &'static str);

pub type Result<T> = std::result::Result<T, ApiError>;

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(error: rusqlite::Error) -> Self {
        if matches!(error, rusqlite::Error::QueryReturnedNoRows) {
            Self(StatusCode::NOT_FOUND, "Resource unavailable.")
        } else {
            eprintln!("SQLite operation failed ({:?}).", error.sqlite_error_code());
            Self(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Database operation failed.",
            )
        }
    }
}

impl App {
    pub async fn new(path: PathBuf, origin: String) -> Result<Self> {
        let (changes, _) = watch::channel(0);
        let app = Self {
            path: Arc::new(path),
            origin: origin.into(),
            changes,
        };
        app.db(|db| {
            db.execute_batch("PRAGMA journal_mode=WAL; BEGIN IMMEDIATE;")?;
            db.execute_batch(include_str!("schema.sql"))?;
            db.execute_batch("COMMIT")?;
            Ok(())
        })
        .await?;
        Ok(app)
    }

    pub async fn db<T: Send + 'static>(
        &self,
        query: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let path = Arc::clone(&self.path);
        tokio::task::spawn_blocking(move || {
            let mut db = Connection::open(path.as_ref())?;
            db.busy_timeout(Duration::from_secs(10))?;
            db.pragma_update(None, "foreign_keys", true)?;
            query(&mut db)
        })
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Database unavailable."))?
    }

    pub fn notify(&self) {
        self.changes
            .send_modify(|version| *version = version.wrapping_add(1));
    }
}
