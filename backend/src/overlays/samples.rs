use super::{Settings, panel};
use crate::{
    auth,
    db::{App, Result},
    live::Change,
};
use axum::{Json, extract::State, http::HeaderMap};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Characters,
    RareDrop,
    BlueDrop,
}

impl Kind {
    fn name(&self) -> &'static str {
        match self {
            Self::Characters => "characters",
            Self::RareDrop => "rare_drop",
            Self::BlueDrop => "blue_drop",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    kind: Kind,
}

const DURATION: i64 = 20;

pub async fn start(
    State(app): State<App>,
    headers: HeaderMap,
    Json(body): Json<Request>,
) -> Result<Json<Value>> {
    let owner = auth::writer(&app, &headers).await?.id;
    let start = app
        .db(move |db| {
            Ok(db.query_row(
                "INSERT INTO overlay_preview_samples(owner,kind,started) VALUES(?1,?2,unixepoch())
            ON CONFLICT(owner,kind) DO UPDATE SET started=excluded.started RETURNING started",
                params![owner, body.kind.name()],
                |r| r.get::<_, i64>(0),
            )?)
        })
        .await?;
    let _ = app.view_changes.send(Change::OverlayPreviewSamples(owner));
    Ok(Json(json!({"expires_at":start + DURATION})))
}

pub(super) fn include(
    db: &Connection,
    owner: i64,
    settings: &Settings,
    frame: &mut Value,
) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT kind,started FROM overlay_preview_samples
        WHERE owner=?1 AND started+?2>unixepoch() ORDER BY started DESC,kind",
    )?;
    let mut rows = stmt.query(params![owner, DURATION])?;
    let mut earliest = None;
    while let Some(row) = rows.next()? {
        let kind: String = row.get(0)?;
        let start: i64 = row.get(1)?;
        let rare = kind == "rare_drop";
        let blue = kind == "blue_drop";
        if kind != "characters" && !settings.drop_filter.includes(rare, blue) {
            continue;
        }
        let end = start + DURATION;
        earliest = Some(earliest.unwrap_or(end).min(end));
        if kind == "characters" {
            for (i, name) in ["Sample Blade", "Sample Bard"].into_iter().enumerate() {
                let stats = json!({"level":72+i,"xp":32500,"max_xp":80000,"hp":5800,"hp_max":6700,"mp":2500,"mp_max":3100,
                    "job_level":12,"job_xp":4300,"job_max_xp":7800,"job_name":"Sample trader"});
                let alias = format!("Sample character {}", i + 1);
                let mut p = panel(
                    settings,
                    if settings.hide_names { &alias } else { name },
                    &stats,
                );
                p["sample"] = json!(true);
                p["sample_slot"] = json!(i + 1);
                if settings.hide_names {
                    p["alias_number"] = json!(i + 1);
                }
                if settings.session_totals {
                    p["session"] = json!({"deaths":0,"drops":2,"carried_gold_change":7800,
                        "adjusted_gold_change":7800,"xp_change":12500,"kills":24});
                }
                frame["panels"]
                    .as_array_mut()
                    .expect("overlay panel list")
                    .push(p);
            }
        } else {
            let mut card = json!({"name":"Sample character","sample":true,"sample_kind":kind,"at":start,"rare":rare,
                "item":if rare {"Seal of Star blade"} else {"Sword with blue attributes"}});
            if blue {
                card["attributes"] = json!(["Strength +3", "Intelligence +2"]);
            }
            frame["drops"]
                .as_array_mut()
                .expect("overlay drop list")
                .push(card);
        }
    }
    frame["sample_expires_at"] = json!(earliest);
    Ok(())
}
