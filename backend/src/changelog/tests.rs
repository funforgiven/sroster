use std::collections::HashSet;

use axum::{body::{Body, to_bytes}, http::{Request, header}};
use serde_json::Value;
use tower::ServiceExt;

use super::*;
use crate::{router, tests::fixture};

#[tokio::test]
async fn public_changelog_paginates_each_filter_and_negotiates_the_ui_locale() {
    let (_temp, app, session) = fixture().await;
    let api = router(app);
    let get = async |query: &str, signed_in: bool| {
        let mut request = Request::get(format!("/api/public/changelog{query}"))
            .header(header::ACCEPT_LANGUAGE, "fr, de-DE;q=0.8, en;q=0.6");
        if signed_in {
            request = request.header(header::COOKIE, format!("sroster_session={session}"));
        }
        api.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap()
    };
    let read = async |response: Response| -> Value {
        let body = to_bytes(response.into_body(), 65_536).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    };

    let response = get("", false).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_LANGUAGE], "en");
    assert_eq!(response.headers()[header::VARY], "Accept-Language");
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let first = read(response).await;
    assert_eq!(first["locale"], "de");
    assert_eq!(first["content_locale"], "en");
    assert_eq!(first["page"], 1);
    assert!(first["previous_page"].is_null());
    assert_eq!(first["next_page"], 2);
    assert_eq!(first["entries"].as_array().unwrap().len(), 10);
    assert_eq!(read(get("?kind=all&page=1", true).await).await, first);

    let second = read(get("?page=2", false).await).await;
    assert_eq!(second["page"], 2);
    assert_eq!(second["previous_page"], 1);
    let first_ids: HashSet<_> = first["entries"].as_array().unwrap().iter().map(|entry| entry["id"].as_str()).collect();
    assert!(second["entries"].as_array().unwrap().iter().all(|entry| !first_ids.contains(&entry["id"].as_str())));
    let last_date = first["entries"][9]["at"].as_str().unwrap().parse::<DateTime<FixedOffset>>().unwrap();
    let next_date = second["entries"][0]["at"].as_str().unwrap().parse::<DateTime<FixedOffset>>().unwrap();
    assert!(last_date >= next_date);

    for (query, kind, page, locale) in [
        ("?kind=site&page=2", "site", 2, "de"),
        ("?kind=plugin&locale=pt-BR", "plugin", 1, "pt-BR"),
    ] {
        let result = read(get(query, false).await).await;
        assert_eq!(result["page"], page);
        assert_eq!(result["locale"], locale);
        let entries = result["entries"].as_array().unwrap();
        assert!(!entries.is_empty());
        assert!(entries.iter().all(|entry| entry["kind"] == kind));
    }
    assert_eq!(get("?kind=profile", false).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(get("?page=0", false).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(get("?page=999", false).await.status(), StatusCode::NOT_FOUND);
}

#[test]
fn entries_have_unique_ids_and_preserve_the_recorded_build_date() {
    let mut ids = HashSet::new();
    for entry in ENTRIES.iter() {
        assert!(ids.insert(&entry.id));
        assert!(!entry.changes.is_empty());
        assert!(entry.changes.iter().all(|change| !change.trim().is_empty()));
    }
    let news = ENTRIES.iter().find(|entry| entry.id == "public-news").unwrap();
    assert_eq!(news.at.format("%Y.%m.%d-%H%M").to_string(), "2026.12.01-0005");
}
