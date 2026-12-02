use crate::{
    auth,
    db::{ApiError, App, Result},
    history::EVENT_PRIVACY,
    roster::VISIBLE,
    telemetry::label,
};
use axum::{Json, extract::{Path, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, Row, params, types::Type};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::num::NonZeroU32;

const WINDOW: u16 = 30_000;
const LIMIT: usize = 64;
const MAX_HP: u64 = (1 << 53) - 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Upload {
    session: String,
    context: Recap,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Recap {
    hits: Vec<Hit>,
    hp: Vec<Health>,
    buffs: Option<Vec<Buff>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    potions: Option<PotionObservation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fatal_pvp: Option<u8>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Hit {
    before_ms: u16,
    attacker: Option<Attacker>,
    skill: NonZeroU32,
    skill_name: Option<String>,
    damage: u32,
    fatal: bool,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum AttackerKind {
    Monster,
    Player,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Attacker {
    kind: AttackerKind,
    model: Option<NonZeroU32>,
    name: Option<String>,
    native_rank: Option<u8>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Health {
    before_ms: u16,
    hp: u64,
    max: Option<u64>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Buff {
    id: NonZeroU32,
    name: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PotionObservation {
    covered: bool,
    uses: Vec<PotionUse>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PotionUse {
    before_ms: u16,
    model: NonZeroU32,
    kind: PotionKind,
    name: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum PotionKind {
    Hp,
    Mp,
    Vigor,
}

impl PotionObservation {
    pub(super) fn valid(&self) -> bool {
        self.uses.len() <= LIMIT
            && ordered(self.uses.iter().map(|potion| potion.before_ms))
            && self.uses.iter().all(|potion| potion.name.as_deref().is_none_or(|name| label(name, 120)))
    }
}

#[derive(Serialize)]
pub(crate) struct Summary {
    pub(crate) killer: String,
    pub(crate) damage: u32,
}

impl Summary {
    pub(crate) fn from_row(row: &Row<'_>) -> rusqlite::Result<Option<Self>> {
        let column = row.as_ref().column_index("death_context")?;
        let Some(raw) = row.get::<_, Option<String>>(column)? else { return Ok(None); };
        let recap = serde_json::from_str::<Recap>(&raw)
            .map_err(|error| rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(error)))?;
        let mut fatal_hits = recap.hits.into_iter().filter(|hit| hit.fatal);
        let Some(hit) = fatal_hits.next() else { return Ok(None); };
        if fatal_hits.next().is_some() {
            return Ok(None);
        }
        Ok(hit.attacker.and_then(|actor| actor.name).map(|killer| Self { killer, damage: hit.damage }))
    }
}

fn ordered(ages: impl Iterator<Item = u16>) -> bool {
    let mut prior = WINDOW;
    for age in ages {
        if age > prior {
            return false;
        }
        prior = age;
    }
    true
}

impl Upload {
    pub(super) fn valid(&self) -> bool {
        let Recap { hits, hp, buffs, potions, fatal_pvp } = &self.context;
        crate::social::valid_session(&self.session)
            && (!hits.is_empty() || !hp.is_empty() || buffs.is_some())
            && potions.is_none()
            && fatal_pvp.is_none()
            && hits.len() <= LIMIT
            && hp.len() <= LIMIT
            && ordered(hits.iter().map(|hit| hit.before_ms))
            && ordered(hp.iter().map(|sample| sample.before_ms))
            && hits.iter().all(|hit| {
                (1..=0xff_ffff).contains(&hit.damage)
                    && hit.skill_name.as_deref().is_none_or(|name| label(name, 120))
                    && hit.attacker.as_ref().is_none_or(|actor| {
                        actor.name.as_deref().is_none_or(|name| label(name, 120))
                            && (actor.native_rank.is_none() || matches!(actor.kind, AttackerKind::Monster))
                    })
            })
            && hp.iter().all(|sample| {
                sample.hp <= MAX_HP && sample.max.is_none_or(|max| (1..=MAX_HP).contains(&max) && sample.hp <= max)
            })
            && buffs.as_ref().is_none_or(|buffs| {
                buffs.len() <= 80
                    && buffs.windows(2).all(|pair| pair[0].id < pair[1].id)
                    && buffs.iter().all(|buff| buff.name.as_deref().is_none_or(|name| label(name, 120)))
            })
    }

    pub(super) fn valid_fatal_pvp(&self, state: u8) -> bool {
        let mut fatal = self.context.hits.iter().filter(|hit| hit.fatal);
        state <= 2 && fatal.next().is_some_and(|hit| {
            hit.attacker.as_ref().is_some_and(|attacker| matches!(attacker.kind, AttackerKind::Player)
                && attacker.name.is_some())
        }) && fatal.next().is_none()
    }

    pub(super) fn with_context(mut self, potions: Option<PotionObservation>, fatal_pvp: Option<u8>) -> Self {
        self.context.potions = potions;
        self.context.fatal_pvp = fatal_pvp;
        self
    }

    pub(super) fn record(
        self, db: &Connection, event: i64, character: i64, installation: i64, account: Option<i64>,
    ) -> Result<()> {
        let Some(account) = account else { return Ok(()); };
        let active = db.prepare(
            "SELECT 1 FROM social_frames f JOIN sroster_character c ON c.id=f.character
             WHERE c.id=?1 AND f.installation=?2 AND f.account=?3 AND f.session=?4
               AND f.game_disconnected_at IS NULL AND c.latest->>'game_locale'=?5"
        )?.exists(params![character, installation, account, self.session, crate::social::VSRO_LOCALE])?;
        if active {
            let context = serde_json::to_string(&self.context).map_err(|_| unavailable())?;
            db.execute("INSERT INTO death_recaps(event,context) VALUES(?1,?2)", params![event, context])?;
        }
        Ok(())
    }
}

fn unavailable() -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Resource unavailable.")
}

pub(crate) async fn detail(
    State(app): State<App>, headers: HeaderMap, Path(event): Path<i64>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    app.db(move |db| {
        let context = db.query_row(&format!(
            "SELECT r.context FROM death_recaps r JOIN character_events e ON e.id=r.event
             JOIN sroster_character c ON c.id=e.character
             WHERE r.event=?2 AND e.kind='death' AND e.account=c.account_id AND {VISIBLE} AND {EVENT_PRIVACY}"
        ), params![user.id, event], |row| row.get::<_, String>(0)).optional()?
            .ok_or(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."))?;
        serde_json::from_str(&context).map(Json).map_err(|_| unavailable())
    }).await
}
