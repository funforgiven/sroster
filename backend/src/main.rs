mod auth;
mod db;
mod live;
mod roster;
use axum::{
    Json, Router,
    body::Body,
    http::{HeaderValue, Request, header},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};
use serde_json::json;

async fn response_headers(req: Request<Body>, next: Next) -> Response {
    let mut response = next.run(req).await;
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    response
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let bind = std::env::var("SROSTER_BIND").unwrap_or_else(|_| "127.0.0.1:8001".into());
    let origin = std::env::var("SROSTER_ORIGIN").unwrap_or_else(|_| "http://localhost:8000".into());
    let url = url::Url::parse(&origin)?;
    anyhow::ensure!(
        url.origin().ascii_serialization() == origin
            && (url.scheme() == "https"
                || (url.scheme() == "http"
                    && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))),
        "Invalid public origin"
    );
    let db = std::env::var("SROSTER_DB").unwrap_or_else(|_| "sroster.sqlite3".into());
    let state = db::App::new(db.into(), origin)
        .await
        .map_err(|_| anyhow::anyhow!("Database initialization failed"))?;
    let app = router(state);
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

fn router(state: db::App) -> Router {
    Router::new()
        .route("/healthz", get(|| async { Json(json!({"status":"ok"})) }))
        .route("/auth/login", get(auth::login))
        .route("/auth/callback", get(auth::callback))
        .route("/auth/logout", post(auth::logout))
        .route("/api/session", get(auth::session))
        .route("/api/party", get(roster::party))
        .route("/api/characters/{id}", get(roster::detail))
        .route("/api/live", get(live::upgrade))
        .with_state(state)
        .layer(middleware::from_fn(response_headers))
}

#[cfg(test)]
mod tests;
