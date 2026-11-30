use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use std::collections::HashSet;
use tower::ServiceExt;

#[tokio::test]
async fn archive_articles_and_pictures_are_public_and_localized() {
    let (_tmp, app, session) = fixture().await;
    let api = router(app);
    let get = async |path: &str, languages: &str, cookie: Option<&str>| {
        let mut request = Request::get(path).header(header::ACCEPT_LANGUAGE, languages);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, format!("sroster_session={cookie}"));
        }
        api.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap()
    };
    let json_body = async |response: Response| -> Value {
        let body = to_bytes(response.into_body(), 40_000).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    };

    let response = get("/api/public/news", "fr-FR, es-MX;q=0.5, de-DE;q=0.8, tr;q=0", None).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_LANGUAGE], "de");
    assert_eq!(response.headers()[header::VARY], "Accept-Language");
    let entries = json_body(response).await;
    assert_eq!(entries["locale"], "de");
    let summaries = entries["entries"].as_array().unwrap();
    let sharing = summaries.iter().find(|entry| entry["slug"] == "choose-what-you-share").unwrap();
    assert_eq!(sharing["title"], "Legen Sie fest, was ein Charakterlink zeigt");
    assert!(sharing.get("body").is_none());
    assert!(summaries.windows(2).all(|pair| pair[0]["published"].as_str() >= pair[1]["published"].as_str()));
    let signed_in = get("/api/public/news", "de", Some(&session)).await;
    assert_eq!(json_body(signed_in).await, entries);

    let response = get("/api/public/news/choose-what-you-share?locale=pt-BR", "de", None).await;
    assert_eq!(response.headers()[header::CONTENT_LANGUAGE], "pt-BR");
    let article = json_body(response).await;
    assert_eq!(article["title"], "Escolha o que o link de um personagem compartilha");
    assert_eq!(article["pictures"].as_array().unwrap().len(), 2);
    for picture in article["pictures"].as_array().unwrap() {
        assert!(picture["alt"].as_str().is_some_and(|alt| !alt.is_empty()));
        assert_eq!(picture["width"], 1536);
        assert_eq!(picture["height"], 1024);
        let response = get(picture["url"].as_str().unwrap(), "", None).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/webp");
        assert_eq!(response.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        let data = to_bytes(response.into_body(), 1_000_000).await.unwrap();
        assert_eq!(&data[..4], b"RIFF");
        assert_eq!(&data[8..12], b"WEBP");
    }

    for (path, language) in [
        ("/api/public/news/choose-what-you-share?locale=fr", "tr"),
        ("/api/public/news/choose-what-you-share", "fr, tr;q=0, es;q=0"),
    ] {
        let response = get(path, language, None).await;
        assert_eq!(response.headers()[header::CONTENT_LANGUAGE], "en");
        assert_eq!(json_body(response).await["locale"], "en");
    }
    assert_eq!(get("/api/public/news/unknown-article", "en", None).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(get("/api/public/news/media/unknown-file", "en", None).await.status(), StatusCode::NOT_FOUND);
}

#[test]
fn articles_fall_back_as_a_unit_and_every_picture_has_localized_text() {
    let mut slugs = HashSet::new();
    for article in ARTICLES.iter() {
        assert!(slugs.insert(&article.slug));
        assert!(article.translations.contains_key(&Locale::En));
        assert!(article.pictures.iter().all(|id| illustration(id).is_some()));
        for translation in article.translations.values() {
            assert!(!translation.title.is_empty());
            assert!(!translation.body.is_empty());
            assert_eq!(article.pictures.len(), translation.pictures.len());
            assert!(translation.pictures.iter().all(|p| !p.alt.is_empty() && !p.caption.is_empty()));
        }
    }

    let english_only: Article = serde_json::from_value(json!({
        "slug":"english-only", "published":"2026-12-01", "translations": {
            "en":{"title":"English only","summary":"English summary","body":["English article."]}
        }
    })).unwrap();
    let (summary, copy) = english_only.localized(Locale::Es);
    assert_eq!(summary.locale, Locale::En);
    assert_eq!(summary.title, "English only");
    assert_eq!(copy.body[0], "English article.");
}
