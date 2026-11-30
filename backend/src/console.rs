use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Filter {
    source: Option<String>,
    character: Option<i64>,
    after: Option<String>,
}

fn invalid() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid console filter.")
}

pub async fn list(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let source = filter.source.as_deref().unwrap_or("all");
    if !matches!(source, "all" | "events" | "commands") {
        return Err(invalid());
    }
    let events = source != "commands";
    let commands = source != "events";
    let (at, sequence) = match filter.after {
        Some(cursor) => {
            let (at, sequence) = cursor.split_once('.').ok_or_else(invalid)?;
            (
                at.parse::<i64>().map_err(|_| invalid())?,
                sequence.parse::<i64>().map_err(|_| invalid())?,
            )
        }
        None => (0, 0),
    };
    let sql=format!("WITH visible AS (
        SELECT c.id,c.name,c.server,c.account_id,c.owner_id=?1 AS owned FROM sroster_character c
        WHERE {VISIBLE} AND (?2 IS NULL OR c.id=?2)
    ), activity AS (
        SELECT e.id*2 AS sequence,e.at,c.id,c.name,c.server,'event' AS source,e.kind,e.label,e.amount,e.previous,NULL AS status,t.elapsed
        FROM visible c JOIN character_events e ON e.character=c.id
        LEFT JOIN character_level_times t ON t.event=e.id
        WHERE ?3 AND (c.owned OR e.account IS c.account_id) AND e.at>=unixepoch()-86400 AND e.kind NOT IN ('bot_start','bot_stop')
        UNION ALL
        SELECT g.rowid*2+1,coalesce(g.completed,g.created),c.id,c.name,c.server,'command',g.action,NULL,NULL,NULL,
        CASE WHEN g.expires<=unixepoch() AND g.status='queued' THEN 'expired'
             WHEN g.expires<=unixepoch() AND g.status='dispatched' THEN 'unconfirmed' ELSE g.status END,NULL
        FROM visible c JOIN gameplay_commands g ON g.target=c.id LEFT JOIN command_accounts a ON a.command=g.id
        WHERE ?4 AND (c.owned OR (a.command IS NOT NULL AND a.account IS c.account_id))
          AND coalesce(g.completed,g.created)>=unixepoch()-86400
    )
    SELECT * FROM activity WHERE (at,sequence)>(?5,?6) ORDER BY at DESC,sequence DESC LIMIT 50");
    let rows=app.db(move|db|{
        let mut statement=db.prepare(&sql)?;
        let rows=statement.query_map(params![viewer,filter.character,events,commands,at,sequence], |r|Ok(json!({
            "id":r.get::<_,i64>(0)?,"at":r.get::<_,i64>(1)?,"character_id":r.get::<_,i64>(2)?,
            "character":r.get::<_,String>(3)?,"server":r.get::<_,String>(4)?,"source":r.get::<_,String>(5)?,
            "kind":r.get::<_,String>(6)?,"label":r.get::<_,Option<String>>(7)?,"amount":r.get::<_,Option<i64>>(8)?,
            "previous":r.get::<_,Option<i64>>(9)?,"status":r.get::<_,Option<String>>(10)?,"elapsed_seconds":r.get::<_,Option<i64>>(11)?
        })))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }).await?;
    Ok(Json(json!({"events":rows})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{router, tests::fixture};
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;
    #[tokio::test]
    async fn console_merges_receipts_and_events_and_rechecks_scope_at_each_cursor() {
        let (_tmp, app, friend) = fixture().await;
        let server = router(app.clone());
        let owner = auth::random();
        let hash = auth::digest(&owner);
        app.db(move|db|{
            db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
            db.execute_batch("INSERT INTO character_events(character,event_key,at,kind) VALUES
                (1,'event',unixepoch(),'rare_drop'),(1,'command:cmd',unixepoch(),'bot_start');
                INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('cmd','key',1,1,1,'start_bot','done',unixepoch(),unixepoch()+60),('old','prior',1,1,1,'stop_bot','done',unixepoch(),unixepoch()+60);
                DELETE FROM command_accounts WHERE command='old'")?;
            Ok(())
        }).await.unwrap();
        let read = async |session: &str, path: &str| {
            let reply = server
                .clone()
                .oneshot(
                    Request::get(path)
                        .header("cookie", format!("sroster_session={session}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(reply.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 65536).await.unwrap())
                .unwrap()
        };
        assert_eq!(
            read(&owner, "/api/console?source=commands").await["events"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let page = read(&friend, "/api/console?character=1").await;
        let rows = page["events"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        let latest = &rows[0];
        let next = format!("/api/console?after={}.{}", latest["at"], latest["id"]);
        assert_eq!(read(&friend, &next).await["events"], json!([]));
        assert_eq!(
            read(&friend, "/api/console?source=commands").await["events"][0]["kind"],
            "start_bot"
        );
        assert_eq!(
            read(&friend, "/api/console?source=events").await["events"][0]["kind"],
            "rare_drop"
        );
        app.db(|db|{db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES (7,'Legion',8,1);
             UPDATE sroster_character SET account_id=7 WHERE id=1")?;Ok(())}).await.unwrap();
        assert_eq!(read(&friend, "/api/console").await["events"], json!([]));
        assert_eq!(
            read(&friend, "/api/characters/1/commands").await["commands"],
            json!([])
        );
        assert_eq!(
            read(&owner, "/api/characters/1/commands").await["commands"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }
    #[tokio::test]
    async fn a_command_cannot_follow_a_character_to_a_different_game_account() {
        let (_tmp, app, _) = fixture().await;
        let credential = format!("sroster_{}", auth::random());
        let hash = auth::digest(&credential);
        app.db(move|db|{
            db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[hash])?;
            db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('pending','queued',1,1,1,'stop_bot','queued',unixepoch(),unixepoch()+60);
                INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES (7,'Legion',8,1);
                UPDATE sroster_character SET account_id=7,latest=json_object('bot_controls',json('true')) WHERE id=1;")?;
            Ok(())
        }).await.unwrap();
        let req = Request::post("/v1/commands/next")
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {credential}"))
            .body(Body::from(
                json!({"server":"Legion","name":"Blade"}).to_string(),
            ))
            .unwrap();
        let reply = router(app.clone()).oneshot(req).await.unwrap();
        assert_eq!(reply.status(), 200);
        let payload: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 1024).await.unwrap()).unwrap();
        assert!(payload["command"].is_null());
        app.db(|db| {
            assert_eq!(
                db.query_row(
                    "SELECT status FROM gameplay_commands WHERE id='pending'",
                    [],
                    |r| r.get::<_, String>(0)
                )?,
                "cancelled"
            );
            Ok(())
        })
        .await
        .unwrap();
    }
}
