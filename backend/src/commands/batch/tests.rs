use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn town_and_party_reverse_arrival_require_authorized_dispatch_and_current_native_login() {
    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let session = "a".repeat(32);
    let bound = session.clone();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1",
            [json!({"bot_controls":true,"return_controls":true,"reverse_scrolls":3,"reverse_busy":false,
                "reverse_party_targets":["Bard"]}).to_string()])?;
        db.execute("INSERT INTO social_frames(character,installation,account,session)
            SELECT id,installation_id,account_id,?1 FROM sroster_character WHERE id=1", [bound])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let browser = |uri: &str, payload: Option<Value>| service.clone().oneshot(
        Request::builder().method(if payload.is_some() { "POST" } else { "GET" }).uri(uri)
            .header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(payload.map_or_else(String::new, |body| body.to_string()))).unwrap(),
    );
    let native = |uri: &str, payload: Value| service.clone().oneshot(
        Request::post(uri).header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json").body(Body::from(payload.to_string())).unwrap(),
    );
    let dispatch = json!({"server":"Legion","name":"Blade","game_session":session,"authorize_dispatch":true});
    let readback = json!({"server":"Legion","name":"Blade","success":true,"arrival_observed":true});
    for (action, flag, retired) in [
        ("return_to_town", "observe_return_arrival", false),
        ("reverse_return", "observe_party_reverse_arrival", false),
        ("return_to_town", "observe_return_arrival", true),
        ("reverse_return", "observe_party_reverse_arrival", true),
    ] {
        let mut request = json!({"action":action,"request_id":Uuid::new_v4()});
        if action == "reverse_return" {
            request["parameters"] = json!({"mode":"party_member","target":"Bard","expected_scrolls":3});
        }
        let response = browser("/api/characters/1/commands", Some(request)).await.unwrap();
        assert_eq!(response.status(), 202);
        let receipt: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        let id = receipt["id"].as_str().unwrap();
        let response = native("/v1/commands/next", dispatch.clone()).await.unwrap();
        let claim: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        assert_eq!(claim["command"]["id"], id);
        assert_eq!(claim["command"][flag], true);
        let acknowledge = format!("/v1/commands/{id}/ack");
        assert_eq!(native(&acknowledge, readback.clone()).await.unwrap().status(), 404);
        let authorize = format!("/v1/commands/{id}/authorize");
        assert_eq!(native(&authorize, dispatch.clone()).await.unwrap().status(), 204);
        if retired {
            app.db(|db| {
                db.execute("UPDATE social_frames SET session=?1 WHERE character=1", ["b".repeat(32)])?;
                Ok(())
            }).await.unwrap();
        }
        let expected = if retired { 404 } else { 204 };
        assert_eq!(native(&acknowledge, readback.clone()).await.unwrap().status(), expected);
        assert_eq!(native(&acknowledge, readback.clone()).await.unwrap().status(), expected);
        let response = browser(&format!("/api/commands/receipts?ids={id}"), None).await.unwrap();
        let receipts: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        assert_eq!(receipts["commands"][0]["arrival_observed"], !retired);
        if retired {
            let accepted = session.clone();
            app.db(move |db| {
                db.execute("UPDATE social_frames SET session=?1 WHERE character=1", [accepted])?;
                Ok(())
            }).await.unwrap();
        }
    }
}

#[tokio::test]
async fn reverse_batches_validate_each_scroll_count_and_recheck_eligible_targets() {
    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let measurements = json!({"bot_controls":true,"reverse_scrolls":3,"reverse_busy":false,
        "reverse_party_targets":["Bard","Bard"," Unknown",""],"reverse_places":["Jangan","Hotan","Jangan",""]});
    let blade = crate::telemetry::clean(50, measurements.as_object().unwrap());
    assert_eq!(blade["reverse_party_targets"], json!(["Bard"]));
    assert_eq!(blade["reverse_places"], json!(["Jangan","Hotan"]));
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!(blade).to_string()])?;
        db.execute_batch(r#"
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),
                '{"bot_controls":true,"reverse_scrolls":1,"reverse_busy":false,"reverse_places":["Hotan"]}','[]');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('play',2,2);
        "#)?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let send = async |path: &str, data: Value| {
        service.clone().oneshot(Request::post(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap()
    };
    let claim = async |name: &str| {
        let result = service.clone().oneshot(Request::post("/v1/commands/next")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"server":"Legion","name":name}).to_string())).unwrap()).await.unwrap();
        assert_eq!(result.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(result.into_body(), 8192).await.unwrap())
            .unwrap()["command"].clone()
    };
    let single = "/api/characters/1/commands";
    let batch = "/api/commands/batch";
    let command = |parameters: Value| json!({"action":"reverse_return","request_id":Uuid::new_v4(),"parameters":parameters});
    assert_eq!(send(single, command(json!({"mode":"last_return","expected_scrolls":3}))).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    for invalid in [json!({"mode":"last_death","expected_scrolls":3,"target":"Bard"}),
        json!({"mode":"place","expected_scrolls":3}), json!({"mode":"last_death","expected_scrolls":0})] {
        assert_eq!(send(single, command(invalid)).await.status(), 400);
    }
    let party = |target: &str| command(json!({"mode":"party_member","target":target,"expected_scrolls":3}));
    assert_eq!(send(single, party("Visitor")).await.status(), 409);
    assert_eq!(send(single, party("Bard")).await.status(), 202);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_remove(latest,'$.reverse_party_targets') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert!(claim("Blade").await.is_null());

    let data = json!({"action":"reverse_return","targets":[
        {"character":1,"request_id":Uuid::new_v4(),"parameters":{"mode":"place","target":"Hotan","expected_scrolls":3}},
        {"character":2,"request_id":Uuid::new_v4(),"parameters":{"mode":"place","target":"Hotan","expected_scrolls":1}}
    ]});
    let mut stale = data.clone();
    stale["targets"][1]["parameters"]["expected_scrolls"] = json!(3);
    assert_eq!(send(batch, stale).await.status(), 409);
    assert!(claim("Blade").await.is_null());
    let accepted = send(batch, data.clone()).await;
    let replay = send(batch, data.clone()).await;
    assert_eq!(accepted.status(), 202);
    assert_eq!(replay.status(), 202);
    assert_eq!(to_bytes(accepted.into_body(), 8192).await.unwrap(),
        to_bytes(replay.into_body(), 8192).await.unwrap());

    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.reverse_busy',json('true')) WHERE id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert!(claim("Bard").await.is_null());
    let dispatched = claim("Blade").await;
    assert_eq!(dispatched["action"], "reverse_return");
    assert_eq!(dispatched["parameters"], data["targets"][0]["parameters"]);
    assert!(claim("Blade").await.is_null());

    let ack = async |id: &str, name: &str, success: bool, arrived: bool| {
        let mut payload = json!({"server":"Legion","name":name,"success":success});
        if arrived { payload["arrival_observed"] = true.into(); }
        service.clone().oneshot(Request::post(format!("/v1/commands/{id}/ack"))
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status()
    };
    let id = dispatched["id"].as_str().unwrap();
    assert_eq!(ack(id, "Blade", false, true).await, 400);
    assert_eq!(ack(id, "Bard", true, true).await, 404);
    app.db(|db| {
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES (7,'Legion',8,1);
            UPDATE sroster_character SET account_id=7 WHERE id=1;")?;
        Ok(())
    }).await.unwrap();
    assert_eq!(ack(id, "Blade", true, true).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET account_id=NULL WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(ack(id, "Blade", true, true).await, 204);
    assert_eq!(ack(id, "Blade", true, true).await, 204);
    assert_eq!(ack(id, "Blade", true, false).await, 404);

    let read = async |path: &str| -> Value {
        let result = service.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(result.status(), 200);
        serde_json::from_slice(&to_bytes(result.into_body(), 16384).await.unwrap()).unwrap()
    };
    for path in [format!("{single}?id={id}"), format!("/api/commands/receipts?ids={id}")] {
        let view = read(&path).await;
        assert_eq!(view["commands"][0]["status"], "done");
        assert_eq!(view["commands"][0]["arrival_observed"], true);
    }
    let console = read("/api/console?source=commands").await;
    assert!(console["events"].as_array().unwrap().iter().any(|row| {
        row["kind"] == "reverse_return" && row["arrival_observed"] == true
    }));

    assert_eq!(send(single, command(json!({"mode":"last_return","expected_scrolls":3}))).await.status(), 202);
    let previous = claim("Blade").await;
    let previous_id = previous["id"].as_str().unwrap();
    assert_eq!(ack(previous_id, "Blade", true, true).await, 404);
    assert_eq!(ack(previous_id, "Blade", true, false).await, 204);
    assert_eq!(read(&format!("{single}?id={previous_id}")).await["commands"][0]["arrival_observed"], false);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&format!("/api/commands/receipts?ids={id}")).await["commands"], json!([]));
    let console = read("/api/console?source=commands").await;
    assert!(console["events"].as_array().unwrap().iter().all(|row| row["arrival_observed"] != true));
}

#[tokio::test]
async fn training_area_batches_use_each_current_profile_camp_and_revision() {
    let (_tmp, app, viewer) = fixture().await;
    let field = "a".repeat(64);
    let inactive = "b".repeat(64);
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let report = json!({"bot_controls":true,"profile":"","camp":"Field",
        "training_area_options":["Field","Forest"],"training_area_revision":field});
    let second = json!({"bot_controls":true,"profile":"Support",
        "training_area_options":["Forest"],"training_area_revision":inactive});
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [report.to_string()])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),?1,'[]')", [second.to_string()])?;
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('play',2,2)", [])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let publish_request = async |path: &str, data: Value| {
        service.clone().oneshot(Request::post(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap()
    };
    let claim = async |name: &str| {
        let res = service.clone().oneshot(Request::post("/v1/commands/next")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"server":"Legion","name":name}).to_string())).unwrap()).await.unwrap();
        assert_eq!(res.status(), 200);
        let body = to_bytes(res.into_body(), 10000).await.unwrap();
        serde_json::from_slice::<Value>(&body).unwrap()["command"].clone()
    };
    let targets = json!([{"character":1,"request_id":Uuid::new_v4(),
        "parameters":{"expected_profile":"","expected_camp":"Field","revision":"a".repeat(64),"area":"Forest"}},
        {"character":2,"request_id":Uuid::new_v4(),
        "parameters":{"expected_profile":"Support","expected_camp":null,"revision":"b".repeat(64),"area":"Forest"}}]);
    let batch = "/api/commands/batch";
    let single = "/api/characters/1/commands";
    let action = "set_training_area";
    let data = json!({"action":action,"targets":targets});
    assert_eq!(publish_request(batch, data.clone()).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();

    let mut stale = data.clone();
    stale["targets"][1]["parameters"]["revision"] = json!("c".repeat(64));
    assert_eq!(publish_request(batch, stale).await.status(), 409);
    assert!(claim("Blade").await.is_null());
    let no_change = json!({"action":action,"request_id":Uuid::new_v4(),
        "parameters":{"expected_profile":"","expected_camp":"Field","revision":"a".repeat(64),"area":"Field"}});
    assert_eq!(publish_request(single, no_change).await.status(), 400);
    let accepted = publish_request(batch, data.clone()).await;
    assert_eq!(accepted.status(), 202);
    let replay = publish_request(batch, data).await;
    assert_eq!(replay.status(), 202);
    assert_eq!(to_bytes(accepted.into_body(), 10000).await.unwrap(),
        to_bytes(replay.into_body(), 10000).await.unwrap());

    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.training_area_revision',?1) WHERE id=2", ["d".repeat(64)])?;
        Ok(())
    }).await.unwrap();
    let blade = claim("Blade").await;
    assert_eq!(blade["action"], action);
    assert_eq!(blade["parameters"]["area"], "Forest");
    assert_eq!(blade["parameters"]["expected_camp"], "Field");
    assert!(claim("Bard").await.is_null());
    app.db(|db| {
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE target=2 AND status='cancelled'")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn profile_batches_validate_targets_atomically_and_cancel_a_changed_profile_at_claim() {
    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}",auth::random());
    let digest = auth::digest(&credential);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1",[digest])?;
        db.execute_batch(r#"
            UPDATE sroster_character SET latest='{"bot_controls":true,"profile":"Camp","available_profiles":["","Camp","Town"]}' WHERE id=1;
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
              VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),
                '{"bot_controls":true,"profile":"Desk","available_profiles":["","Desk","Town"]}','[]');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('play',2,2);
        "#)?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let send = async |data: Value| {
        let response = service.clone().oneshot(
            Request::post("/api/commands/batch")
                .header("cookie",format!("sroster_session={viewer}"))
                .header("x-csrf-token","fixture-csrf")
                .header("content-type","application/json")
                .body(Body::from(data.to_string())).unwrap()
        ).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(),10000).await.unwrap();
        (status,serde_json::from_slice::<Value>(&body).unwrap())
    };
    let claim = async |name: &str| {
        let response = service.clone().oneshot(
            Request::post("/v1/commands/next")
                .header("authorization",format!("Bearer {credential}"))
                .header("content-type","application/json")
                .body(Body::from(json!({"server":"Legion","name":name}).to_string())).unwrap()
        ).await.unwrap();
        assert_eq!(response.status(),200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(),10000).await.unwrap()).unwrap()["command"].clone()
    };
    let request = |second_expected: &str| json!({"action":"set_profile","targets":[
        {"character":1,"request_id":Uuid::new_v4(),"parameters":{"expected_profile":"Camp","profile":""}},
        {"character":2,"request_id":Uuid::new_v4(),"parameters":{"expected_profile":second_expected,"profile":""}},
    ]});
    assert_eq!(send(request("Desk")).await.0,404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1",[])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(request("stale")).await.0,409);
    assert!(claim("Blade").await.is_null());
    let mut invalid = request("Desk");
    invalid["targets"][1]["parameters"]["profile"] = json!("../outside");
    assert_eq!(send(invalid).await.0,400);
    let valid = request("Desk");
    let (status, receipts) = send(valid.clone()).await;
    assert_eq!(status,202);
    assert_eq!(send(valid).await.1,receipts);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Other') WHERE id=2",[])?;
        Ok(())
    }).await.unwrap();
    let blade = claim("Blade").await;
    assert_eq!(blade["action"],"set_profile");
    assert_eq!(blade["parameters"],json!({"expected_profile":"Camp","profile":""}));
    assert!(claim("Bard").await.is_null());
    app.db(|db| {
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE target=2 AND status='cancelled'")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn batch_is_atomic_idempotent_and_receipts_follow_current_scopes() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
        db.execute_batch("UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true'));
          INSERT INTO sroster_character(name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
          VALUES('Second','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let call = async |session: &str, path: &str, data: Option<Value>| {
        let builder = if data.is_some() {
            Request::post(path)
        } else {
            Request::get(path)
        };
        let req = builder
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(data.map(|v| v.to_string()).unwrap_or_default()))
            .unwrap();
        let reply = service.clone().oneshot(req).await.unwrap();
        let status = reply.status();
        let body: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
        (status, body)
    };
    let count = async || {
        app.db(|db| {
            Ok(
                db.query_row("SELECT count(*) FROM gameplay_commands", [], |r| {
                    r.get::<_, i64>(0)
                })?,
            )
        })
        .await
        .unwrap()
    };
    let batch = json!({"action":"start_bot","targets":[{"character":1,"request_id":Uuid::new_v4()},
        {"character":2,"request_id":Uuid::new_v4()}]});
    let path = "/api/commands/batch";
    assert_eq!(call(&owner, path, Some(batch.clone())).await.0, 409);
    assert_eq!(count().await, 0);
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true'))",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(call(&friend, path, Some(batch.clone())).await.0, 404);
    let mut duplicate = batch.clone();
    duplicate["targets"][1]["character"] = json!(1);
    assert_eq!(call(&owner, path, Some(duplicate)).await.0, 400);
    let mut wrong = batch.clone();
    wrong["targets"][1]["character"] = json!(99);
    assert_eq!(call(&owner, path, Some(wrong)).await.0, 404);
    assert_eq!(count().await, 0);
    let (status, first) = call(&owner, path, Some(batch.clone())).await;
    assert_eq!(status, 202);
    assert_eq!(first["commands"].as_array().unwrap().len(), 2);
    assert_eq!(call(&owner, path, Some(batch.clone())).await.1, first);
    let mut conflict = batch;
    conflict["action"] = json!("stop_bot");
    assert_eq!(call(&owner, path, Some(conflict)).await.0, 409);
    assert_eq!(count().await, 2);
    let receipts = first["commands"].as_array().unwrap();
    let url = format!(
        "/api/commands/receipts?ids={},{}",
        receipts[0]["id"].as_str().unwrap(),
        receipts[1]["id"].as_str().unwrap()
    );
    let read = async |session: &str| call(session, &url, None).await.1["commands"].clone();
    assert_eq!(read(&owner).await.as_array().unwrap().len(), 2);
    assert_eq!(read(&friend).await.as_array().unwrap().len(), 1);
    assert_eq!(read(&friend).await[0]["status"], "queued");
    app.db(|db| {
        db.execute_batch(
            "UPDATE gameplay_commands SET status='dispatched', expires=unixepoch()-1;
       INSERT INTO sroster_gameaccount VALUES(10,'Legion',100,1);
       UPDATE sroster_character SET account_id=10 WHERE id=1;",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(read(&owner).await[0]["status"], "unconfirmed");
    assert_eq!(read(&friend).await, json!([]));
}

#[tokio::test]
async fn open_batch_receipts_follow_native_outcomes_and_live_access() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn snapshot(socket: &mut Socket, view: &Value) -> Value {
        tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(Ok(message)) = socket.next().await {
                let Message::Text(message) = message else { continue };
                let frame: Value = serde_json::from_str(message.as_str()).unwrap();
                if frame["type"] == "view" {
                    assert_eq!(&frame["view"], view);
                    return frame["data"].clone();
                }
            }
            panic!("Batch receipt subscription closed");
        }).await.unwrap()
    }

    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let owner_digest = auth::digest(&owner);
    let publisher_digest = auth::digest(&credential);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [publisher_digest])?;
        db.execute_batch(r#"
            UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true')) WHERE id=1;
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Blade','Another server',1,1,CURRENT_TIMESTAMP,unixepoch(),'{"bot_controls":true}','[]');
        "#)?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let request = async |builder: axum::http::request::Builder, data: Value| {
        let response = service.clone().oneshot(builder.header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 32768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let (status, accepted) = request(Request::post("/api/commands/batch")
        .header("cookie", format!("sroster_session={owner}")).header("x-csrf-token", "fixture-csrf"),
        json!({"action":"stop_bot","targets":[{"character":1,"request_id":Uuid::new_v4()},
            {"character":2,"request_id":Uuid::new_v4()}]})).await;
    assert_eq!(status, 202);
    let blade = accepted["commands"][0]["id"].as_str().unwrap();
    let other = accepted["commands"][1]["id"].as_str().unwrap();
    let ids = [other.to_string(), blade.to_string()].into_iter()
        .chain((0..98).map(|_| Uuid::new_v4().to_string())).collect::<Vec<_>>();
    let path = format!("/api/commands/receipts?ids={}", ids.join(","));
    let view = json!({"topic":"command_receipts","ids":ids});
    let read = async |session: &str| {
        let (status, data) = request(Request::get(path.as_str()).header("cookie", format!("sroster_session={session}")), Value::Null).await;
        assert_eq!(status, 200);
        data
    };

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = service.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let open = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(json!({"type":"subscribe","views":[view]}).to_string().into())).await.unwrap();
        socket
    };
    let mut owner_socket = open(&owner).await;
    let mut friend_socket = open(&friend).await;
    let owner_initial = snapshot(&mut owner_socket, &view).await;
    assert_eq!(owner_initial, read(&owner).await);
    assert_eq!(owner_initial["commands"][0]["id"], other);
    assert_eq!(owner_initial["commands"][0]["server"], "Another server");
    assert_eq!(owner_initial["commands"][1]["id"], blade);
    let shared_initial = snapshot(&mut friend_socket, &view).await;
    assert_eq!(shared_initial, read(&friend).await);
    assert_eq!(shared_initial["commands"].as_array().unwrap().len(), 1);
    assert_eq!(shared_initial["commands"][0]["status"], "queued");

    let publish = async |path: &str, body: Value| {
        request(Request::post(path).header("authorization", format!("Bearer {credential}")), body).await
    };
    let (status, claimed) = publish("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
    assert_eq!(status, 200);
    assert_eq!(claimed["command"]["id"], blade);
    assert_eq!(snapshot(&mut owner_socket, &view).await["commands"][1]["status"], "dispatched");
    assert_eq!(snapshot(&mut friend_socket, &view).await["commands"][0]["status"], "dispatched");
    let ack = format!("/v1/commands/{blade}/ack");
    assert_eq!(publish(&ack, json!({"server":"Legion","name":"Blade","success":true})).await.0, 204);
    assert_eq!(snapshot(&mut owner_socket, &view).await["commands"][1]["status"], "done");
    assert_eq!(snapshot(&mut friend_socket, &view).await["commands"][0]["status"], "done");

    let other = other.to_string();
    app.db(move |db| {
        db.execute("UPDATE gameplay_commands SET expires=unixepoch() WHERE id=?1", [other])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(snapshot(&mut owner_socket, &view).await["commands"][0]["status"], "expired");
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(snapshot(&mut friend_socket, &view).await, json!({"commands":[]}));
    assert_eq!(read(&friend).await, json!({"commands":[]}));
    server.abort();
}
