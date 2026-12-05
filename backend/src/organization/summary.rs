use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{auth, db::{ApiError, App, Result}, live::Change};
use super::repeated;

const DEFAULT_METRICS: &[&str] = &["next_level", "training_area", "last_return", "bot_activity", "uninterrupted", "drops_24h"];
const EXTRA_METRICS: &[&str] = &["free_slots", "gold"];
const ITEM_LIMIT: usize = 256;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum View { Summary, Table }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ItemChoice {
    server: String,
    locale: Option<i64>,
    model: i64,
    label: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DropMode { Rare, PickFilterRare, PickFilter, All, Selected }

impl DropMode {
    pub(crate) fn uses_pick_filter(self) -> bool {
        matches!(self, Self::PickFilter | Self::PickFilterRare)
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) enum DropPeriod {
    #[serde(rename = "run")]
    Run,
    #[default]
    #[serde(rename = "24h")]
    Day,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    pub revision: i64,
    view: View,
    visible: Vec<String>,
    drop_items: Option<Vec<ItemChoice>>,
    #[serde(default)]
    drop_mode: Option<DropMode>,
    #[serde(default)]
    pub(crate) drop_period: DropPeriod,
}

impl Preferences {
    pub(crate) fn read(db: &Connection, viewer: i64) -> Result<Self> {
        let saved: Option<String> = db.query_row("SELECT settings FROM roster_summary_preferences WHERE player=?1",
            [viewer], |row| row.get(0)).optional()?;
        match saved {
            Some(raw) => {
                let mut saved: Self = serde_json::from_str(&raw)
                    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Summary settings unavailable."))?;
                saved.drop_mode = Some(saved.mode());
                Ok(saved)
            }
            None => Ok(Self { revision: 0, view: View::Summary, visible: DEFAULT_METRICS.iter().map(|s| (*s).to_owned()).collect(), drop_items: None,
                drop_mode: Some(DropMode::Rare), drop_period: DropPeriod::Run }),
        }
    }

    pub(crate) fn mode(&self) -> DropMode {
        self.drop_mode.unwrap_or(if self.drop_items.is_some() { DropMode::Selected } else { DropMode::All })
    }

    pub(crate) fn selects_model(&self, server: &str, locale: Option<i64>, model: i64) -> bool {
        self.drop_items.as_ref().is_some_and(|items| items.iter().any(|item|
            item.server == server && item.locale == locale && item.model == model))
    }

    fn valid(&self) -> bool {
        self.visible.iter().all(|id| DEFAULT_METRICS.contains(&id.as_str()) || EXTRA_METRICS.contains(&id.as_str()))
            && !repeated(&self.visible)
            && self.drop_items.as_ref().is_none_or(|items| items.len() <= ITEM_LIMIT
                && items.iter().all(|item| crate::telemetry::label(&item.server, 120)
                    && item.locale.is_none_or(|v| (1..=255).contains(&v))
                    && (1..=i64::from(u32::MAX)).contains(&item.model)
                    && item.label.as_ref().is_none_or(|label| crate::telemetry::label(label, 120)))
                && !repeated(items.iter().map(|item| (&item.server, item.locale, item.model))))
    }
}

pub(crate) fn snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    Ok(json!(Preferences::read(db, viewer)?))
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| snapshot(db, viewer).map(Json)).await
}

pub async fn save(State(app): State<App>, headers: HeaderMap, Json(mut settings): Json<Preferences>) -> Result<Json<Value>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    if !settings.valid() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid summary settings."));
    }
    let saved = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if Preferences::read(&tx, viewer)?.revision != settings.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Summary settings changed in another session."));
        }
        settings.drop_mode = Some(settings.mode());
        settings.revision += 1;
        let data = json!(settings);
        tx.execute("INSERT INTO roster_summary_preferences(player,settings) VALUES(?1,?2)
            ON CONFLICT(player) DO UPDATE SET settings=excluded.settings", params![viewer, data.to_string()])?;
        tx.commit()?;
        Ok(data)
    }).await?;
    let _ = app.view_changes.send(Change::RosterSummaryPreferences(viewer));
    Ok(Json(saved))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use tower::ServiceExt;

    #[tokio::test]
    async fn private_summary_choices_survive_reloads_and_filter_by_native_identity() {
        let (_temp, app, cookie) = fixture().await;
        let api = router(app.clone());
        let request = async |method: &str, session: bool, csrf: bool, body: Value| {
            let mut req = Request::builder().method(method).uri("/api/roster/summary-preferences").header("content-type","application/json");
            if session { req = req.header("cookie",format!("sroster_session={cookie}")); }
            if csrf { req = req.header("x-csrf-token","fixture-csrf"); }
            let res = api.clone().oneshot(req.body(Body::from(body.to_string())).unwrap()).await.unwrap();
            let status = res.status();
            let data: Value = serde_json::from_slice(&to_bytes(res.into_body(),20000).await.unwrap()).unwrap();
            (status, data)
        };
        assert_eq!(request("GET",false,false,Value::Null).await.0,401);
        let mut choice = request("GET",true,false,Value::Null).await.1;
        assert_eq!(choice["visible"],json!(DEFAULT_METRICS));
        assert!(choice["drop_items"].is_null());
        assert_eq!(choice["drop_mode"], "rare");
        assert_eq!(choice["drop_period"], "run");
        choice["drop_mode"] = json!("selected");
        choice["view"] = json!("table");
        choice["visible"] = json!(["drops_24h", "free_slots"]);
        let item = json!({"server":"Silkroad","locale":22,"model":45,"label":"Native name"});
        choice["drop_items"] = json!([item.clone(),item.clone()]);
        assert_eq!(request("PUT",true,true,choice.clone()).await.0,400);
        choice["drop_items"] = json!([item]);
        assert_eq!(request("PUT",true,false,choice.clone()).await.0,403);
        assert_eq!(request("PUT",true,true,choice.clone()).await.0,200);
        assert_eq!(request("PUT",true,true,choice.clone()).await.0,409);
        choice["revision"] = json!(1);
        assert_eq!(request("GET",true,false,Value::Null).await.1,choice);
        app.db(|db| {
            let prefs = Preferences::read(db,2)?;
            assert!(prefs.selects_model("Silkroad",Some(22),45));
            assert!(!prefs.selects_model("Silkroad",None,45));
            assert!(!prefs.selects_model("Other",Some(22),45));
            assert!(!prefs.selects_model("Silkroad",Some(22),46));
            assert_eq!(Preferences::read(db,1)?.mode(), DropMode::Rare);
            Ok(())
        }).await.unwrap();
        choice["visible"] = json!([]);
        choice["drop_items"] = json!([]);
        assert_eq!(request("PUT",true,true,choice).await.0,200);
        app.db(|db| { assert!(!Preferences::read(db,2)?.selects_model("Silkroad",Some(22),45)); Ok(()) }).await.unwrap();
    }
}
