use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

#[tokio::test]
async fn social_frames_require_a_matching_report_and_follow_current_grants() {
    let (_temp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1",[at-10])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = |req| {
        let api = api.clone();
        async move {
            let reply = api.oneshot(req).await.unwrap();
            let status = reply.status();
            let bytes = to_bytes(reply.into_body(),80_000).await.unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        }
    };
    let read = |path: &str| Request::get(path).header("cookie",format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap();
    let publish = |route: &str, body: Value| Request::post(route)
        .header("authorization",format!("Bearer {credential}"))
        .header("content-type","application/json").body(Body::from(body.to_string())).unwrap();
    let session = "a".repeat(32);
    let base = |time, game_session: &str, guild: &str| publish("/v1/report",json!({
        "version":1,"server":"Legion","name":"Blade","level":50,"at":time,
        "game_account_id":17,"game_session":game_session,"guild":guild,
    }));
    let observations = json!({
        "party":[{"name":"Bard","level":51,"hp":3,"mp":10,"nearby":false}],
        "guild":[],"guild_union":[{"name":"Fixture guild","level":5,"count":23}],"academy":null,
    });
    let side = |time, game_session: &str, values: Value| publish("/v1/social",json!({
        "server":"Legion","name":"Blade","at":time,"game_session":game_session,"observations":values,
    }));
    let path = "/api/characters/1/social";
    assert_eq!(send(Request::get(path).body(Body::empty()).unwrap()).await.0,StatusCode::UNAUTHORIZED);
    assert_eq!(send(read(path)).await.1["observations"],Value::Null);
    assert_eq!(send(side(at,&session,observations.clone())).await.0,StatusCode::CONFLICT);
    assert_eq!(send(base(at,&session,"Guild A")).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(side(at,&"b".repeat(32),observations.clone())).await.0,StatusCode::CONFLICT);
    let mut invalid = observations.clone();
    invalid["party"][0]["hp"] = json!(11);
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["party"][0]["position"] = json!({"region":22,"x":3,"y":5});
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    assert_eq!(send(side(at,&session,observations)).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(side(at,&session,json!({"party":[]}))).await.0,StatusCode::NO_CONTENT);
    let accepted = send(read(path)).await.1;
    assert_eq!(accepted["observations"]["party"][0]["hp"],3);
    assert_eq!(accepted["observations"]["guild"],json!([]));
    assert_eq!(accepted["observations"]["academy"],Value::Null);
    assert!(accepted.get("game_session").is_none());
    assert!(send(read("/api/characters/1")).await.1["character"].get("observations").is_none());

    assert_eq!(send(base(at+1,&session,"Guild A")).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(read(path)).await.1["at"],at);
    app.db(|db| { db.execute("UPDATE social_frames SET received=unixepoch()-91 WHERE character=1",[])?; Ok(()) }).await.unwrap();
    assert_eq!(send(read(path)).await.1["fresh"],false);
    assert_eq!(send(base(at+2,&session,"Guild B")).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(read(path)).await.1["observations"],Value::Null);
    assert_eq!(send(side(at+2,&session,json!({"party":[]}))).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(base(at+3,&"c".repeat(32),"Guild B")).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(read(path)).await.1["observations"],Value::Null);
    assert_eq!(send(side(at+2,&session,json!({"party":[]}))).await.0,StatusCode::CONFLICT);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant",[])?; Ok(()) }).await.unwrap();
    assert_eq!(send(read(path)).await.0,StatusCode::NOT_FOUND);
}
