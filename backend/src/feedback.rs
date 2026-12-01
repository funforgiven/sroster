mod relay;
#[cfg(test)]
mod tests;

use std::{collections::HashSet, sync::Arc};

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth, db::{ApiError, App, Result}, locale::Locale};

pub(crate) use relay::run;

#[derive(Clone, Default)]
pub(crate) struct Config {
    reviewers: Arc<HashSet<String>>,
    relay: Option<Arc<relay::Relay>>,
}

impl Config {
    pub(crate) fn configured() -> anyhow::Result<Self> {
        let reviewers = optional_env("SROSTER_FEEDBACK_REVIEWERS")?.unwrap_or_default();
        let reviewers: HashSet<_> = reviewers.split(',').map(str::trim).filter(|value| !value.is_empty())
            .map(str::to_owned).collect();
        anyhow::ensure!(reviewers.iter().all(|s| s.len() <= 255 && !s.chars().any(char::is_control)),
            "SROSTER_FEEDBACK_REVIEWERS must contain ZITADEL subjects.");
        let relay = optional_env("SROSTER_FEEDBACK_WEBHOOK")?
            .map(|endpoint| {
                let language = optional_env("SROSTER_FEEDBACK_LOCALE")?;
                let locale = match language.as_deref() {
                    None => Locale::En,
                    Some(value) => Locale::parse(value)
                        .ok_or_else(|| anyhow::anyhow!("SROSTER_FEEDBACK_LOCALE must be en, tr, de, es or pt-BR."))?,
                };
                relay::Relay::new(&endpoint, locale).map(Arc::new)
            }).transpose()?;
        Ok(Self { reviewers: Arc::new(reviewers), relay })
    }

    pub(crate) fn notices_enabled(&self) -> bool {
        self.relay.is_some()
    }

    fn reviewer(&self, db: &Connection, player: i64) -> Result<bool> {
        if self.reviewers.is_empty() {
            return Ok(false);
        }
        let subject: Option<String> = db.query_row("SELECT subject FROM sroster_player WHERE id=?1 AND issuer=?2",
            params![player, auth::ISSUER], |row| row.get(0)).optional()?;
        Ok(subject.is_some_and(|subject| self.reviewers.contains(&subject)))
    }
}

fn optional_env(name: &'static str) -> anyhow::Result<Option<String>> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(_) => anyhow::bail!("{name} is invalid."),
    }
}

#[derive(Serialize)]
pub struct Info {
    can_review: bool,
    discord_notices: bool,
}

pub async fn info(State(app): State<App>, headers: HeaderMap) -> Result<Json<Info>> {
    let player = auth::user(&app, &headers).await?.id;
    let config = app.feedback.clone();
    app.db(move |db| Ok(Json(Info {
        can_review: config.reviewer(db, player)?,
        discord_notices: config.notices_enabled(),
    }))).await
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Category { Incorrect, Missing, Idea, Problem, Translation, Other }

impl Category {
    fn key(&self) -> &'static str {
        match self {
            Self::Incorrect => "incorrect",
            Self::Missing => "missing",
            Self::Idea => "idea",
            Self::Problem => "problem",
            Self::Translation => "translation",
            Self::Other => "other",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    request_id: Uuid,
    category: Category,
    page: Option<String>,
    message: String,
    contact: Option<String>,
}

#[derive(Serialize)]
pub struct Receipt {
    id: String,
    created: i64,
}

fn optional_text(value: Option<&str>, max: usize) -> Result<Option<&str>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else { return Ok(None) };
    if value.chars().count() > max || value.chars().any(char::is_control) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Use single-line text within the page and contact limits."));
    }
    Ok(Some(value))
}

pub async fn submit(State(app): State<App>, headers: HeaderMap, Json(input): Json<Submission>)
    -> Result<(StatusCode, Json<Receipt>)>
{
    let player = auth::writer(&app, &headers).await?.id;
    let message = input.message.replace("\r\n", "\n");
    let message = message.trim().to_owned();
    if !(10..=2000).contains(&message.chars().count()) || message.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Enter a message with 10 to 2000 characters."));
    }
    let page = optional_text(input.page.as_deref(), 240)?.map(str::to_owned);
    let contact = optional_text(input.contact.as_deref(), 160)?.map(str::to_owned);
    let category = input.category.key();
    let request = input.request_id.to_string();
    let relay_tag = app.feedback.relay.as_ref().map(|relay| relay.tag.clone());
    let relay = if relay_tag.is_some() { "queued" } else { "not_configured" };

    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(entry) = tx.query_row(
            "SELECT id,created,category,page,message,contact,relay_state FROM feedback WHERE author=?1 AND request_id=?2",
            params![player, request], entry_from_row,
        ).optional()? {
            if entry.category != category || entry.page != page || entry.message != message || entry.contact != contact {
                return Err(ApiError(StatusCode::CONFLICT, "That feedback request ID already belongs to a different submission."));
            }
            return Ok((StatusCode::OK, Json(Receipt { id: entry.id, created: entry.created })));
        }
        if tx.prepare("SELECT 1 FROM feedback WHERE author=?1 AND created>unixepoch()-15 LIMIT 1")?.exists([player])? {
            return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Wait 15 seconds between feedback submissions."));
        }
        let id = Uuid::new_v4().to_string();
        let created = tx.query_row("INSERT INTO feedback(id,author,request_id,category,page,message,contact,created,relay_state,relay_tag)
            VALUES(?1,?2,?3,?4,?5,?6,?7,unixepoch(),?8,?9) RETURNING created",
            params![id, player, request, category, page, message, contact, relay, relay_tag], |row| row.get(0))?;
        tx.commit()?;
        Ok((StatusCode::CREATED, Json(Receipt { id, created })))
    }).await
}

#[derive(Serialize)]
pub struct Entry {
    id: String,
    created: i64,
    category: String,
    page: Option<String>,
    message: String,
    contact: Option<String>,
    relay_state: String,
}

fn entry_from_row(row: &Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry { id: row.get(0)?, created: row.get(1)?, category: row.get(2)?, page: row.get(3)?,
        message: row.get(4)?, contact: row.get(5)?, relay_state: row.get(6)? })
}

const COLUMNS: &str = "id,created,category,page,message,contact,relay_state";

fn require_reviewer(config: &Config, db: &Connection, user: &auth::User) -> Result<()> {
    if !config.reviewer(db, user.id)? {
        return Err(ApiError(StatusCode::NOT_FOUND, "Feedback inbox unavailable."));
    }
    if user.locked {
        return Err(ApiError(StatusCode::LOCKED, "Unlock your dashboard to review feedback."));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Pagination { offset: Option<u32> }

#[derive(Serialize)]
pub struct Inbox { entries: Vec<Entry>, next_offset: Option<u32> }

pub async fn inbox(State(app): State<App>, headers: HeaderMap, Query(page): Query<Pagination>) -> Result<Json<Inbox>> {
    let user = auth::user(&app, &headers).await?;
    let config = app.feedback.clone();
    let offset = page.offset.unwrap_or(0);
    if offset > 1_000_000 {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Feedback page is out of range."));
    }
    app.db(move |db| {
        require_reviewer(&config, db, &user)?;
        let mut statement = db.prepare(&format!("SELECT {COLUMNS} FROM feedback ORDER BY created DESC,id DESC LIMIT 51 OFFSET ?1"))?;
        let mut entries = statement.query_map([offset], entry_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        let next_offset = (entries.len() > 50).then(|| offset + 50);
        entries.truncate(50);
        Ok(Json(Inbox { entries, next_offset }))
    }).await
}

pub async fn detail(State(app): State<App>, headers: HeaderMap, Path(id): Path<Uuid>) -> Result<Json<Entry>> {
    let user = auth::user(&app, &headers).await?;
    let config = app.feedback.clone();
    app.db(move |db| {
        require_reviewer(&config, db, &user)?;
        Ok(Json(db.query_row(&format!("SELECT {COLUMNS} FROM feedback WHERE id=?1"),
            [id.to_string()], entry_from_row)?))
    }).await
}
