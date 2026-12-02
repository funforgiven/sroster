mod sections;
#[cfg(test)]
mod tests;

use crate::{
    auth,
    db::{ApiError, App, Result},
    profile_settings::{self, Panel}, telemetry,
};
use axum::{
    body::{Body, Bytes},
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use futures_util::stream;
use rusqlite::{Connection, types::ValueRef};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::io::{self, BufWriter, Write};
use tokio::sync::Semaphore;
use tokio::sync::mpsc;

static DOWNLOADS: Semaphore = Semaphore::const_new(3);

struct Download(mpsc::Sender<io::Result<Bytes>>);

impl Write for Download {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        tokio::runtime::Handle::current()
            .block_on(async {
                tokio::time::timeout(
                    std::time::Duration::from_secs(30),
                    self.0.send(Ok(Bytes::copy_from_slice(bytes))),
                )
                .await
            })
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "Download stalled"))?
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "Download closed"))?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn format_row(
    section: &str,
    row: &mut Map<String, Value>,
    owned: &HashSet<i64>,
) -> anyhow::Result<()> {
    if section == "characters" {
        if let Some(samples) = row.get_mut("xp_samples") {
            let clean =
                serde_json::from_value::<Vec<(i64, i64, f64, Option<f64>, f64)>>(samples.take())
                    .unwrap_or_default();
            *samples = json!(clean);
        }
        // Older receivers could retain extra fields in their most recent report.
        if let Some(Value::Object(raw)) = row.remove("measurements") {
            let mut safe =
                telemetry::clean(raw.get("level").and_then(Value::as_i64).unwrap_or(0), &raw);
            if !raw.contains_key("level") {
                safe.remove("level");
            }
            for key in ["xp_rate", "xp_percent_per_hour", "botting_since", "botting_seconds"] {
                if let Some(value) = raw.get(key).filter(|v| v.is_number()) {
                    safe.insert(key.into(), value.clone());
                }
            }
            row.insert("measurements".into(), Value::Object(safe));
        }
    } else if let Some(panel) = Panel::for_export(section) {
        if let Some(Value::Object(mut settings)) = row.remove("settings") {
            settings.retain(|key, value| profile_settings::valid(panel, key, value));
            row.insert("settings".into(), Value::Object(settings));
        } else {
            row.insert("settings".into(), Value::Null);
        }
    } else if section == "roster_groups" {
        let mut groups: crate::organization::Organization =
            serde_json::from_value(row["organization"].take())?;
        groups.retain_characters(owned);
        row.insert("organization".into(), json!(groups));
    } else if section == "overlay" {
        let mut settings: crate::overlays::Settings =
            serde_json::from_value(row["settings"].take())?;
        settings.retain_characters(owned);
        row.insert("settings".into(), json!(settings));
    }
    Ok(())
}

fn snapshot(db: &mut Connection, player: i64, mut output: impl Write) -> anyhow::Result<()> {
    let tx = db.transaction()?;
    let owned = tx
        .prepare("SELECT id FROM sroster_character WHERE owner_id=?1")?
        .query_map([player], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    write!(
        output,
        "{{\"version\":1,\"exported_at\":{}",
        Utc::now().timestamp()
    )?;
    let receipt_status = crate::commands::receipt_status_sql();
    for &(name, sql, json_fields) in sections::SECTIONS {
        write!(output, ",\"{name}\":[")?;
        let query = format!("{} {sql}", sections::SCOPE)
            .replace("RECEIPT_STATUS", &receipt_status)
            .replace("SHARED_PICK_RECEIPT", crate::commands::SHARED_PICK_RECEIPT);
        let mut stmt = tx.prepare(&query)?;
        let names: Vec<_> = stmt.column_names().into_iter().map(str::to_owned).collect();
        let mut rows = stmt.query([player])?;
        let mut first = true;
        while let Some(record) = rows.next()? {
            let mut object = Map::new();
            for (i, field) in names.iter().enumerate() {
                let value = match record.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(n) => json!(n),
                    ValueRef::Text(text) if json_fields.contains(&field.as_str()) => {
                        serde_json::from_slice(text)?
                    }
                    ValueRef::Text(text) => json!(std::str::from_utf8(text)?),
                    ValueRef::Blob(bytes) if field == "png_base64" => json!(STANDARD.encode(bytes)),
                    ValueRef::Blob(_) => anyhow::bail!("Unexpected binary field"),
                };
                object.insert(field.clone(), value);
            }
            format_row(name, &mut object, &owned)?;
            if !first {
                output.write_all(b",")?;
            }
            serde_json::to_writer(&mut output, &object)?;
            first = false;
        }
        output.write_all(b"]")?;
    }
    output.write_all(b"}\n")?;
    output.flush()?;
    tx.commit()?;
    Ok(())
}

pub async fn download(State(app): State<App>, headers: HeaderMap) -> Result<Response> {
    let viewer = auth::user(&app, &headers).await?;
    if viewer.locked {
        return Err(ApiError(
            StatusCode::LOCKED,
            "Unlock your dashboard to export account data.",
        ));
    }
    let permit = DOWNLOADS.try_acquire().map_err(|_| {
        ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            "Downloads are busy. Try again shortly.",
        )
    })?;
    let (send, receive) = mpsc::channel(2);
    tokio::spawn(async move {
        let output = send.clone();
        let result = app
            .db(move |db| {
                let _permit = permit;
                let writer = BufWriter::with_capacity(32 * 1024, Download(output));
                snapshot(db, viewer.id, writer).map_err(|_| {
                    ApiError(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Account export interrupted.",
                    )
                })
            })
            .await;
        if result.is_err() {
            let _ = send
                .send(Err(io::Error::other("Account export interrupted.")))
                .await;
        }
    });
    let stream = stream::unfold(receive, |mut rx| async {
        rx.recv().await.map(|chunk| (chunk, rx))
    });
    Ok((
        [
            (header::CONTENT_TYPE, "application/json"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"sroster-account.json\"",
            ),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        Body::from_stream(stream),
    )
        .into_response())
}
