use std::collections::HashSet;
use std::num::NonZeroU32;

use axum::{Json, extract::{Path, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{auth, db::{ApiError, App, Result}, roster::VISIBLE, telemetry::label};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QuestNpc {
    model: NonZeroU32,
    name: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Quest {
    id: NonZeroU32,
    name: String,
    code: Option<String>,
    npcs: Vec<QuestNpc>,
    objectives_completed: Option<bool>,
    completed: Option<bool>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum PetKind { Attack, Wolf, Horse, Transport, Pick, Fellow, Unknown }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Pet {
    kind: PetKind,
    name: Option<String>,
    code: Option<String>,
    model: Option<NonZeroU32>,
    hp: Option<u32>,
    hp_max: Option<NonZeroU32>,
    level: Option<u8>,
    mounted: Option<bool>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    quests: Option<Vec<Quest>>,
    pets: Option<Vec<Pet>>,
}

fn optional_label(value: &Option<String>) -> bool {
    value.as_deref().is_none_or(|name| label(name, 120))
}

impl Observation {
    fn valid(&self) -> bool {
        let mut quests = HashSet::new();
        self.quests.as_ref().is_none_or(|rows| rows.len() <= 128 && rows.iter().all(|quest| {
            let mut npcs = HashSet::new();
            quests.insert(quest.id) && label(&quest.name, 200) && optional_label(&quest.code)
                && quest.npcs.len() <= 16 && quest.npcs.iter().all(|npc| {
                    npcs.insert(npc.model) && optional_label(&npc.name)
                })
        })) && self.pets.as_ref().is_none_or(|rows| rows.len() <= 16 && rows.iter().all(|pet| {
            optional_label(&pet.name) && optional_label(&pet.code) && pet.level != Some(0)
                && pet.hp.zip(pet.hp_max).is_none_or(|(hp, max)| hp <= max.get())
        }))
    }
}

// Activity describes the same game as the accepted character report. Clearing
// it on omission also covers older publishers and a change of native account.
pub(crate) fn save(db: &Connection, character: i64, at: i64, value: Option<&Value>) -> Result<()> {
    let snapshot = value.and_then(|raw| serde_json::from_value::<Observation>(raw.clone()).ok());
    if let Some(snapshot) = snapshot.filter(Observation::valid) {
        db.execute(
            "INSERT INTO activity_frames(character,at,observations) VALUES(?1,?2,?3)
             ON CONFLICT(character) DO UPDATE SET at=excluded.at,observations=excluded.observations",
            params![character, at, json!(snapshot).to_string()],
        )?;
    } else {
        db.execute("DELETE FROM activity_frames WHERE character=?1", [character])?;
    }
    Ok(())
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let activity = app.db(move |db| {
        let (at, fresh, raw): (Option<i64>, bool, Option<String>) = db.query_row(
            &format!("SELECT f.at,coalesce(f.at IS NOT NULL AND unixepoch(c.received_at)>=unixepoch()-90,0),f.observations
             FROM sroster_character c LEFT JOIN activity_frames f ON f.character=c.id AND f.at=c.reported_at
             WHERE c.id=?2 AND {VISIBLE}"),
            params![user.id, id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        let observations = raw.map(|raw| serde_json::from_str::<Observation>(&raw)).transpose()
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Character activity unavailable."))?;
        Ok(json!({"at":at,"fresh":fresh,"observations":observations}))
    }).await?;
    Ok(Json(activity))
}

#[cfg(test)]
mod tests;
