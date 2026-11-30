use std::{collections::HashMap, sync::LazyLock};

use axum::{
    Json,
    extract::{Path, Query},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::db::{ApiError, Result};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Locale {
    En,
    Tr,
    De,
    Es,
    #[serde(rename = "pt-BR")]
    PtBr,
}

impl Locale {
    fn parse(tag: &str) -> Option<Self> {
        let language = tag.trim().split('-').next()?.to_ascii_lowercase();
        match language.as_str() {
            "en" => Some(Self::En),
            "tr" => Some(Self::Tr),
            "de" => Some(Self::De),
            "es" => Some(Self::Es),
            "pt" => Some(Self::PtBr),
            _ => None,
        }
    }

    fn header(self) -> HeaderValue {
        HeaderValue::from_static(match self {
            Self::En => "en",
            Self::Tr => "tr",
            Self::De => "de",
            Self::Es => "es",
            Self::PtBr => "pt-BR",
        })
    }
}

#[derive(Deserialize)]
pub struct Language {
    locale: Option<String>,
}

fn requested_locale(headers: &HeaderMap, explicit: Option<&str>) -> Locale {
    if let Some(tag) = explicit {
        return Locale::parse(tag).unwrap_or(Locale::En);
    }
    let mut best = (Locale::En, 0.0);
    for language in headers.get_all(header::ACCEPT_LANGUAGE).iter()
        .filter_map(|value| value.to_str().ok()).flat_map(|value| value.split(','))
    {
        let (tag, qualifier) = language.split_once(';').unwrap_or((language, "q=1"));
        let Some(locale) = Locale::parse(tag) else { continue };
        let weight = qualifier.trim().strip_prefix("q=").and_then(|q| q.trim().parse::<f32>().ok());
        if let Some(weight) = weight.filter(|weight| *weight > best.1 && *weight <= 1.0) {
            best = (locale, weight);
        }
    }
    best.0
}

#[derive(Deserialize)]
struct PictureText {
    alt: String,
    caption: String,
}

#[derive(Deserialize)]
struct ArticleText {
    title: String,
    summary: String,
    body: Vec<String>,
    #[serde(default)]
    pictures: Vec<PictureText>,
}

#[derive(Deserialize)]
struct Article {
    slug: String,
    published: NaiveDate,
    #[serde(default)]
    pictures: Vec<String>,
    translations: HashMap<Locale, ArticleText>,
}

static ARTICLES: LazyLock<Vec<Article>> = LazyLock::new(|| {
    let mut entries: Vec<Article> = serde_json::from_str(include_str!("../assets/news/articles.json"))
        .expect("valid public news articles");
    entries.sort_unstable_by(|a, b| b.published.cmp(&a.published).then_with(|| a.slug.cmp(&b.slug)));
    entries
});

#[derive(Serialize)]
struct Summary<'a> {
    slug: &'a str,
    published: NaiveDate,
    locale: Locale,
    title: &'a str,
    summary: &'a str,
}

#[derive(Serialize)]
struct Picture<'a> {
    url: String,
    alt: &'a str,
    caption: &'a str,
    width: u16,
    height: u16,
}

#[derive(Serialize)]
struct Detail<'a> {
    #[serde(flatten)]
    summary: Summary<'a>,
    body: &'a [String],
    pictures: Vec<Picture<'a>>,
}

impl Article {
    fn localized(&self, locale: Locale) -> (Summary<'_>, &ArticleText) {
        let (locale, text) = self.translations.get(&locale).map_or_else(
            || (Locale::En, &self.translations[&Locale::En]),
            |text| (locale, text),
        );
        (Summary { slug: &self.slug, published: self.published, locale, title: &text.title,
            summary: &text.summary }, text)
    }
}

fn localized(locale: Locale, data: impl Serialize) -> Response {
    let mut response = Json(data).into_response();
    response.headers_mut().insert(header::CONTENT_LANGUAGE, locale.header());
    response.headers_mut().insert(header::VARY, HeaderValue::from_static("Accept-Language"));
    response
}

#[derive(Serialize)]
struct Archive<'a> {
    locale: Locale,
    entries: Vec<Summary<'a>>,
}

pub async fn list(headers: HeaderMap, Query(language): Query<Language>) -> Response {
    let locale = requested_locale(&headers, language.locale.as_deref());
    let entries = ARTICLES.iter().map(|article| article.localized(locale).0).collect();
    localized(locale, Archive { locale, entries })
}

pub async fn article(Path(slug): Path<String>, headers: HeaderMap, Query(language): Query<Language>) -> Result<Response> {
    let article = ARTICLES.iter().find(|article| article.slug == slug)
        .ok_or(ApiError(StatusCode::NOT_FOUND, "News article unavailable."))?;
    let (summary, text) = article.localized(requested_locale(&headers, language.locale.as_deref()));
    let pictures = article.pictures.iter().zip(&text.pictures).filter_map(|(id, picture)| {
        let image = illustration(id)?;
        Some(Picture { url: format!("/api/public/news/media/{id}"), alt: &picture.alt, caption: &picture.caption,
            width: image.width, height: image.height })
    }).collect();
    Ok(localized(summary.locale, Detail { summary, body: &text.body, pictures }))
}

struct Illustration {
    bytes: &'static [u8],
    width: u16,
    height: u16,
}

fn illustration(id: &str) -> Option<Illustration> {
    let (bytes, width, height): (&'static [u8], _, _) = match id {
        "sharing-ledger" => (include_bytes!("../assets/news/sharing-ledger.webp"), 1536, 1024),
        "sharing-map" => (include_bytes!("../assets/news/sharing-map.webp"), 1536, 1024),
        _ => return None,
    };
    Some(Illustration { bytes, width, height })
}

pub async fn media(Path(id): Path<String>) -> Result<Response> {
    let image = illustration(&id).ok_or(ApiError(StatusCode::NOT_FOUND, "News picture unavailable."))?;
    Ok(([(header::CONTENT_TYPE, "image/webp")], image.bytes).into_response())
}

#[cfg(test)]
mod tests;
