use std::sync::LazyLock;

use axum::{extract::Query, http::{HeaderMap, StatusCode}, response::Response};
use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};

use crate::{db::{ApiError, Result}, locale::{Locale, localized_json, requested_locale}};

const PAGE_SIZE: usize = 10;

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind { Site, Plugin }

#[derive(Deserialize, Serialize)]
struct Entry {
    id: String,
    kind: Kind,
    at: DateTime<FixedOffset>,
    changes: Vec<String>,
}

static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut entries: Vec<Entry> = serde_json::from_str(include_str!("../assets/changelog.json"))
        .expect("valid public changelog");
    entries.sort_unstable_by(|a, b| b.at.cmp(&a.at).then_with(|| a.id.cmp(&b.id)));
    entries
});

#[derive(Deserialize)]
pub struct Filters {
    kind: Option<String>,
    page: Option<usize>,
    locale: Option<String>,
}

#[derive(Serialize)]
struct Change<'a> {
    #[serde(flatten)]
    entry: &'a Entry,
    build: String,
}

#[derive(Serialize)]
struct Page<'a> {
    locale: Locale,
    content_locale: Locale,
    entries: Vec<Change<'a>>,
    page: usize,
    previous_page: Option<usize>,
    next_page: Option<usize>,
}

pub async fn list(headers: HeaderMap, Query(filters): Query<Filters>) -> Result<Response> {
    let kind = match filters.kind.as_deref() {
        None | Some("all") => None,
        Some("site") => Some(Kind::Site),
        Some("plugin") => Some(Kind::Plugin),
        _ => return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown changelog filter.")),
    };
    let page = filters.page.unwrap_or(1);
    if page == 0 {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Changelog pages start at 1."));
    }
    let entries: Vec<_> = ENTRIES.iter().filter(|entry| kind.is_none_or(|kind| entry.kind == kind)).collect();
    let page_count = entries.len().div_ceil(PAGE_SIZE).max(1);
    if page > page_count {
        return Err(ApiError(StatusCode::NOT_FOUND, "Changelog page unavailable."));
    }
    let entries = entries.into_iter().skip((page - 1) * PAGE_SIZE).take(PAGE_SIZE)
        .map(|entry| Change { entry, build: entry.at.format("%Y.%m.%d-%H%M").to_string() }).collect();
    Ok(localized_json(Locale::En, Page {
        locale: requested_locale(&headers, filters.locale.as_deref()),
        content_locale: Locale::En,
        entries,
        page,
        previous_page: (page > 1).then_some(page - 1),
        next_page: (page < page_count).then_some(page + 1),
    }))
}

#[cfg(test)]
mod tests;
