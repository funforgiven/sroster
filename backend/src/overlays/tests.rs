use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn response(reply: Response) -> Value {
    assert_eq!(reply.status(), StatusCode::OK);
    serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap()
}

#[tokio::test]
async fn public_sources_have_independent_scopes_and_revocation() {
    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
        db.execute_batch(r#"UPDATE sroster_character SET latest='{"level":114,"xp":123,"hp":120,"chat":"private","location":"private","gold":400,"job_level":4,"job_xp":15,"job_name":"PrivateAlias"}';"#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let mutate = |path: &str, session: &str, body: Value| {
        let req = if path == "/api/overlay" {
            Request::put(path)
        } else {
            Request::post(path)
        };
        req.header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let get = |url: &str| {
        Request::get("/api/public/stream")
            .header(
                "authorization",
                format!("Bearer {}", url.split('#').nth(1).unwrap()),
            )
            .body(Body::empty())
            .unwrap()
    };
    let mut settings = json!({"characters":[1],"corner":"bottom_left","hide_names":true,"split":true,
        "panels":true,"level_xp":true,"hp_mp":false,"job":true,"drops":true,"session_totals":true});
    let save = |revision: u32, settings: &Value| json!({"revision":revision,"settings":settings});
    assert_eq!(
        api.clone()
            .oneshot(mutate("/api/overlay", &friend, save(0, &settings)))
            .await
            .unwrap()
            .status(),
        404
    );
    let saved = response(
        api.clone()
            .oneshot(mutate("/api/overlay", &owner, save(0, &settings)))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(saved["revision"], 1);
    app.db(|db|{db.execute("INSERT INTO character_events(character,event_key,kind,at,label) VALUES(1,'item','rare_drop',unixepoch(),'Elixir')",[])?;Ok(())}).await.unwrap();
    let links = response(
        api.clone()
            .oneshot(mutate("/api/overlay/links", &owner, json!({"revision":1})))
            .await
            .unwrap(),
    )
    .await;
    let panel = links["panel"].as_str().unwrap();
    let drops = links["drops"].as_str().unwrap();
    for kind in ["characters", "rare_drop", "blue_drop"] {
        let started = response(
            api.clone()
                .oneshot(mutate(
                    "/api/overlay/preview/samples",
                    &owner,
                    json!({"kind":kind}),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert!(started["expires_at"].as_i64().unwrap() > chrono::Utc::now().timestamp());
    }
    let preview = async |session: &str| {
        let req = Request::get("/api/overlay/preview")
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty())
            .unwrap();
        response(api.clone().oneshot(req).await.unwrap()).await
    };
    let samples = preview(&owner).await;
    assert_eq!(samples["panels"].as_array().unwrap().len(), 3);
    assert_eq!(samples["drops"].as_array().unwrap().len(), 3);
    assert_eq!(samples["panels"][1]["name"], "Sample character 1");
    assert!(samples["panels"][1].get("hp").is_none());
    assert!(
        samples["drops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["attributes"].is_array())
    );
    assert_eq!(preview(&friend).await["panels"], json!([]));
    let data = response(api.clone().oneshot(get(panel)).await.unwrap()).await;
    assert_eq!(data["panels"].as_array().unwrap().len(), 1);
    assert_eq!(
        data["panels"][0],
        json!({"name":"Character 1","level":114,"xp":123,"job_level":4,"job_xp":15,"session":{"deaths":0,"drops":1,"carried_gold_change":null,"xp_change":null,"kills":null}})
    );
    assert_eq!(data["drops"], json!([]));
    let cards = response(api.clone().oneshot(get(drops)).await.unwrap()).await;
    assert_eq!(cards["drops"].as_array().unwrap().len(), 1);
    assert_eq!(cards["panels"], json!([]));
    assert_eq!(cards["drops"][0]["item"], "Elixir");
    assert!(!cards.to_string().contains("Blade"));
    app.db(|db| {
        db.execute(
            "UPDATE overlay_preview_samples SET started=unixepoch()-20",
            [],
        )?;
        assert_eq!(
            db.query_row("SELECT count(*) FROM character_events", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
    let expired = preview(&owner).await;
    assert_eq!(expired["panels"].as_array().unwrap().len(), 1);
    assert_eq!(expired["drops"].as_array().unwrap().len(), 1);
    assert!(expired["sample_expires_at"].is_null());
    assert_eq!(
        api.clone()
            .oneshot(mutate(
                "/api/overlay/session",
                &owner,
                json!({"revision":2})
            ))
            .await
            .unwrap()
            .status(),
        204
    );
    let cleared = response(api.clone().oneshot(get(drops)).await.unwrap()).await;
    assert_eq!(cleared["drops"], json!([]));
    settings["split"] = json!(false);
    assert_eq!(
        api.clone()
            .oneshot(mutate("/api/overlay", &owner, save(2, &settings)))
            .await
            .unwrap()
            .status(),
        409
    );
    response(
        api.clone()
            .oneshot(mutate("/api/overlay", &owner, save(3, &settings)))
            .await
            .unwrap(),
    )
    .await;
    for url in [panel, drops] {
        assert_eq!(api.clone().oneshot(get(url)).await.unwrap().status(), 404);
    }
    let next = response(
        api.clone()
            .oneshot(mutate("/api/overlay/links", &owner, json!({"revision":4})))
            .await
            .unwrap(),
    )
    .await;
    assert!(next["drops"].is_null());
    let replacement = response(
        api.clone()
            .oneshot(mutate("/api/overlay/links", &owner, json!({"revision":5})))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        api.clone()
            .oneshot(get(next["panel"].as_str().unwrap()))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        api.clone()
            .oneshot(mutate("/api/overlay/revoke", &owner, json!({"revision":6})))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.oneshot(get(replacement["panel"].as_str().unwrap()))
            .await
            .unwrap()
            .status(),
        404
    );
}
