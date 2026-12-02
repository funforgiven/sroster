use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::Value;
use tower::ServiceExt;

#[tokio::test]
async fn private_png_rejects_a_change_between_card_read_and_render_completion() {
    use super::{Target, read, render_current_picture};
    use crate::db::ApiError;
    use axum::http::{HeaderMap, StatusCode, header};

    for (during_draw, expected_status) in [
        (r#"UPDATE sroster_character SET latest='{"inventory":[{"slot":13,"name":"Blade","model":19,"plus":7}]}' WHERE id=1"#,
            StatusCode::CONFLICT),
        ("DELETE FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", StatusCode::NOT_FOUND),
        ("DELETE FROM web_sessions WHERE player=2", StatusCode::UNAUTHORIZED),
    ] {
        let (_tmp, app, viewer) = fixture().await;
        app.db(|db| {
            db.execute(r#"UPDATE sroster_character SET latest='{"inventory":[{"slot":13,"name":"Blade","model":19,"plus":6}]}' WHERE id=1"#, [])?;
            Ok(())
        }).await.unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, format!("sroster_session={viewer}").parse().unwrap());
        let target: Target = (1, "carried".to_owned(), 13);
        let card = read(&app, &headers, target.clone()).await.unwrap();
        let app = &app;
        let result = render_current_picture(app, &headers, target, &card.fingerprint, |initial| async move {
            assert_eq!(initial.item.plus, Some(6));
            app.db(move |db| {
                assert_eq!(db.execute(during_draw, [])?, 1);
                Ok(())
            }).await?;
            Ok(vec![1, 2, 3])
        }).await;
        assert!(matches!(result, Err(ApiError(status, _)) if status == expected_status), "{during_draw}");
    }
}

#[tokio::test]
async fn open_item_picture_details_follow_live_slots_expiry_and_access() {
    use crate::auth;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::json;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    async fn card_view(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>, slot: i64) -> Value {
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            while let Some(Ok(Message::Text(text))) = socket.next().await {
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["type"] == "view" {
                    assert_eq!(frame["view"], json!({"topic":"item_card","character":1,"source":"carried","index":slot}));
                    return frame["data"].clone();
                }
            }
            panic!("Item card subscription closed");
        }).await.unwrap()
    }

    let (_tmp, app, friend) = fixture().await;
    let publisher = format!("sroster_{}", auth::random());
    let hash = auth::digest(&publisher);
    let at = chrono::Utc::now().timestamp() - 8;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at-1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| {
        let response = api.clone().oneshot(Request::post(path).header("authorization", format!("Bearer {publisher}"))
            .header("content-type", "application/json").body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or_default())
    };
    let login = "a".repeat(32);
    let first = json!({"slot":13,"model":19,"name":"Native blade","quantity":1,"plus":2});
    let second = json!({"slot":14,"model":20,"name":"Native shield","quantity":1,"plus":3});
    send("/v1/report", json!({"server":"Legion","name":"Blade","at":at,"level":114,"version":1,
        "game_account_id":17,"game_session":login,"inventory":[first,second]})).await;
    let live = |sequence, items| json!({"server":"Legion","name":"Blade","at":at,"game_session":login,
        "sequence":sequence,"carried":{"size":16,"items":items},"equipment":{"size":13,"items":[]}});

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let views = [13,14].map(|index| json!({"topic":"item_card","character":1,"source":"carried","index":index}));
    socket.send(Message::Text(json!({"type":"subscribe","views":views}).to_string().into())).await.unwrap();
    let path = "/api/characters/1/cards/carried/13";
    let original = card_view(&mut socket, 13).await;
    assert_eq!(original, read(path).await.1);
    assert_eq!(original["can_share"], false);
    assert_eq!(card_view(&mut socket, 14).await["item"]["model"], 20);

    let mut moved = first.clone();
    moved["plus"] = json!(7);
    send("/v1/telemetry/inventory", live(1, json!([moved,second]))).await;
    let current = card_view(&mut socket, 13).await;
    assert_eq!(current, read(path).await.1);
    assert_eq!(current["item"]["plus"], 7);
    assert_ne!(current["fingerprint"], original["fingerprint"]);
    let expired_picture = format!("{path}/picture?theme=dark&show_name=false&expected={}", original["fingerprint"].as_str().unwrap());
    assert_eq!(read(&expired_picture).await.0, 409);

    let replacement = json!({"slot":13,"model":21,"name":"Native blade","quantity":1,"plus":7});
    send("/v1/telemetry/inventory", live(2, json!([replacement,second]))).await;
    let changed = card_view(&mut socket, 13).await;
    assert_eq!(changed, read(path).await.1);
    assert_eq!(changed["item"]["name"], current["item"]["name"]);
    assert_eq!(changed["item"]["model"], 21);
    assert_ne!(changed["fingerprint"], current["fingerprint"]);

    app.db(|db| {
        db.execute("UPDATE live_inventory_frames SET at=unixepoch()-7 WHERE character=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(card_view(&mut socket, 13).await, original);
    send("/v1/telemetry/inventory", live(3, json!([second]))).await;
    assert!(card_view(&mut socket, 13).await.is_null());
    assert_eq!(read(path).await.0, 404);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    // The access change may resend the already empty first target before the second is cleared.
    let gone = tokio::time::timeout(std::time::Duration::from_secs(3), async {
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["type"] == "view" && frame["view"]["index"] == 14 { return frame["data"].clone(); }
        }
        panic!("Item card subscription closed");
    }).await.unwrap();
    assert!(gone.is_null());
    assert_eq!(read("/api/characters/1/cards/carried/14").await.0, 404);
    server.abort();
}

#[tokio::test]
async fn native_item_art_is_scoped_and_only_published_with_the_asset_set_opt_in() {
    use crate::auth;
    use resvg::tiny_skia::{Color, Pixmap};
    use serde_json::json;
    use sha2::{Digest, Sha256};
    let (_tmp, mut app, friend) = fixture().await;
    let assets = tempfile::tempdir().unwrap();
    let mut icon = Pixmap::new(2, 2).unwrap();
    icon.fill(Color::from_rgba8(223, 14, 97, 255));
    let png = icon.encode_png().unwrap();
    let file = format!("{:x}", Sha256::digest(&png));
    let icon_path = assets.path().join(format!("{file}.png"));
    std::fs::write(&icon_path, &png).unwrap();
    let install = |app: &mut crate::db::App, public| {
        let manifest = json!({"version":1,"sets":[{"server":"Legion","public":public,
             "items":[{"model":19,"name":"Bracelet","code":"ITEM_TEST","file":file}]}]});
        std::fs::write(assets.path().join("manifest.json"), manifest.to_string()).unwrap();
        app.item_art = Some(super::art::Art::load(assets.path()).unwrap().into());
    };
    install(&mut app, false);
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [hash])?;
        db.execute(r#"UPDATE sroster_character SET latest='{"inventory":[{"slot":13,"name":"Native Bracelet","model":19,"code":"ITEM_TEST"}]}'"#, [])?;
        db.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Blade','Other',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2);")?;
        Ok(())
    }).await.unwrap();
    let call = async |app: &crate::db::App, method: &str, path: &str, session: &str, body: Value| {
        let response = router(app.clone()).oneshot(Request::builder()
            .method(method).uri(path).header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "csrf").header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        (response.status(), to_bytes(response.into_body(), 2_000_000).await.unwrap())
    };
    let icon_url = "/api/characters/1/item-icons/19?code=ITEM_TEST";
    assert_eq!(call(&app,"GET",icon_url,"",Value::Null).await.0,401);
    let (status, bytes) = call(&app,"GET",icon_url,&friend,Value::Null).await;
    assert_eq!(status,200);
    assert_eq!(bytes.as_ref(), png.as_slice());
    assert_eq!(call(&app,"GET","/api/characters/1/item-icons/19?code=DIFFERENT&name=Bracelet",&friend,Value::Null).await.0,404);
    assert_eq!(call(&app,"GET","/api/characters/1/item-icons/19?name=Bracelet",&friend,Value::Null).await.0,200);
    assert_eq!(call(&app,"GET","/api/characters/1/item-icons/20?name=Bracelet",&friend,Value::Null).await.0,404);
    assert_eq!(call(&app,"GET","/api/characters/2/item-icons/19?code=ITEM_TEST",&friend,Value::Null).await.0,404);
    let path = "/api/characters/1/cards/carried/13";
    let card: Value = serde_json::from_slice(&call(&app,"GET",path,&owner,Value::Null).await.1).unwrap();
    let expected = card["fingerprint"].as_str().unwrap();
    let picture = format!("{path}/picture?theme=dark&show_name=false&expected={expected}");
    let has_art = |bytes: &[u8]| Pixmap::decode_png(bytes).unwrap().pixel(75,115) == icon.pixel(0,0);
    assert!(has_art(&call(&app,"GET",&picture,&friend,Value::Null).await.1));
    let issue = async |app: &crate::db::App| {
        let (status, body) = call(app,"POST",&format!("{path}/links"),&owner,json!({
            "request_id":uuid::Uuid::new_v4(),"expected":expected,"theme":"dark","show_name":false
        })).await;
        assert_eq!(status,201);
        let link: Value = serde_json::from_slice(&body).unwrap();
        (link["id"].as_i64().unwrap(), url::Url::parse(link["url"].as_str().unwrap()).unwrap())
    };
    let (_, text_only) = issue(&app).await;
    assert!(!has_art(&call(&app,"GET",text_only.path(),"",Value::Null).await.1));
    install(&mut app, true);
    let (id, published) = issue(&app).await;
    assert!(has_art(&call(&app,"GET",published.path(),"",Value::Null).await.1));
    std::fs::remove_file(icon_path).unwrap();
    assert_eq!(call(&app,"GET",icon_url,&friend,Value::Null).await.0,404);
    let manage = format!("/api/picture-links/{id}");
    assert_eq!(call(&app,"PUT",&manage,&owner,json!({"revision":1,"theme":"light","show_name":true})).await.0,204);
    assert!(has_art(&call(&app,"GET",published.path(),"",Value::Null).await.1));
    assert_eq!(call(&app,"DELETE",&manage,&owner,Value::Null).await.0,204);
    assert_eq!(call(&app,"GET",published.path(),"",Value::Null).await.0,404);
    app.db(move |db| {
        let cleared: Option<Vec<u8>> = db.query_row("SELECT icon_png FROM item_picture_links WHERE id=?1", [id], |r| r.get(0))?;
        assert!(cleared.is_none());
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(call(&app,"GET",&picture,&friend,Value::Null).await.0,404);
}

#[tokio::test]
async fn public_pictures_freeze_the_item_and_enforce_owner_revision_and_seven_day_expiry() {
    use crate::auth;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::json;
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    async fn list_view(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
        tokio::time::timeout(Duration::from_secs(7), async {
            while let Some(message) = socket.next().await {
                let Message::Text(text) = message.unwrap() else { continue };
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["type"] == "view" {
                    assert_eq!(frame["view"], json!({"topic":"picture_links","character":1}));
                    return frame["data"].clone();
                }
            }
            panic!("Picture link subscription closed");
        }).await.unwrap()
    }

    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)",[hash])?;
        db.execute("UPDATE sroster_friendgrant SET access='play'",[])?;
        db.execute(r#"UPDATE sroster_character SET latest='{"inventory":[{"slot":13,"name":"Native spirit","model":19,"quantity":1,"plus":2,"expires_at":1800000000}]}'"#,[])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let socket_service = service.clone();
    let server = tokio::spawn(async move { axum::serve(listener, socket_service).await.unwrap() });
    let subscribe = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let first = tokio::time::timeout(Duration::from_secs(3), socket.next()).await.unwrap().unwrap().unwrap();
        let roster: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
        assert_eq!(roster["type"], "roster");
        let subscription = json!({"type":"subscribe","views":[{"topic":"picture_links","character":1}]});
        socket.send(Message::Text(subscription.to_string().into())).await.unwrap();
        socket
    };
    let mut owner_view = subscribe(&owner).await;
    let mut friend_view = subscribe(&friend).await;
    let empty = json!({"links":[]});
    assert_eq!(list_view(&mut owner_view).await, empty);
    assert_eq!(list_view(&mut friend_view).await, Value::Null);
    let call = async |method: &str, path: &str, session: &str, csrf: &str, body: Value| {
        let resp = service
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header("cookie", format!("sroster_session={session}"))
                    .header("x-csrf-token", csrf)
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (parts, body) = resp.into_parts();
        (
            parts.status,
            parts.headers,
            to_bytes(body, 2_000_000).await.unwrap(),
        )
    };
    let data = |b: &[u8]| serde_json::from_slice::<Value>(b).unwrap();
    let base = "/api/characters/1/cards/carried/13";
    let collection = "/api/characters/1/picture-links";
    let issue_path = format!("{base}/links");
    let card = data(&call("GET", base, &owner, "", Value::Null).await.2);
    assert_eq!(card["item"]["expires_at"], 1_800_000_000);
    let request = json!({"theme":"dark","show_name":false,"locale":"de","expected":card["fingerprint"],"request_id":uuid::Uuid::new_v4()});
    assert_eq!(
        call(
            "POST",
            &issue_path,
            &friend,
            "fixture-csrf",
            request.clone()
        )
        .await
        .0,
        404
    );
    assert_eq!(
        call("POST", &issue_path, &owner, "wrong", request.clone())
            .await
            .0,
        403
    );
    let now = chrono::Utc::now().timestamp();
    let (status, _, issued) = call("POST", &issue_path, &owner, "csrf", request.clone()).await;
    assert_eq!(status, 201);
    let link = data(&issued);
    let expires = link["expires_at"].as_i64().unwrap();
    assert!((now + 604800..=chrono::Utc::now().timestamp() + 604800).contains(&expires));
    let raw_url = link["url"].as_str().unwrap();
    let url = url::Url::parse(raw_url).unwrap();
    let image_path = url.path();
    let id = link["id"].as_i64().unwrap();
    let stored_expiry: Option<String> = app.db(move |db| {
        Ok(db.query_row("SELECT json_type(item,'$.expires_at') FROM item_picture_links WHERE id=?1", [id], |row| row.get(0))?)
    }).await.unwrap();
    assert!(stored_expiry.is_none());
    let manage = format!("/api/picture-links/{id}");
    assert_eq!(
        call("POST", &issue_path, &owner, "csrf", request.clone())
            .await
            .0,
        409
    );
    assert_eq!(
        call("GET", collection, &friend, "", Value::Null).await.0,
        404
    );
    let rows = data(&call("GET", collection, &owner, "", Value::Null).await.2);
    assert_eq!(list_view(&mut owner_view).await, rows);
    assert_eq!(rows["links"].as_array().unwrap().len(), 1);
    assert_eq!(rows["links"][0]["locale"], "de");
    assert!(!rows.to_string().contains(raw_url));
    let (status, headers, original) = call("GET", image_path, "", "", Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(headers["content-type"], "image/png");
    assert_eq!(headers["content-language"], "de");
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(
        original,
        call(
            "GET",
            &format!(
                "{base}/picture?theme=dark&show_name=false&locale=de&expected={}",
                card["fingerprint"].as_str().unwrap()
            ),
            &owner,
            "",
            Value::Null
        )
        .await
        .2
    );
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest='{}'", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        call("GET", image_path, "", "", Value::Null).await.2,
        original
    );
    let edit = json!({"revision":1,"theme":"light","show_name":true});
    assert_eq!(
        call("PUT", &manage, &friend, "fixture-csrf", edit.clone())
            .await
            .0,
        404
    );
    assert_eq!(
        call("PUT", &manage, &owner, "csrf", edit.clone()).await.0,
        204
    );
    assert_eq!(call("PUT", &manage, &owner, "csrf", edit).await.0, 409);
    let fresh = data(&call("GET", collection, &owner, "", Value::Null).await.2);
    assert_eq!(list_view(&mut owner_view).await, fresh);
    assert_eq!(fresh["links"][0]["expires_at"], expires);
    assert_eq!(fresh["links"][0]["revision"], 2);
    assert_eq!(fresh["links"][0]["locale"], "de");
    let (status, headers, updated) = call("GET", image_path, "", "", Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(headers["content-language"], "de");
    assert_ne!(original, updated);
    let change_locale = json!({"revision":2,"theme":"light","show_name":true,"locale":"pt-BR"});
    assert_eq!(call("PUT", &manage, &owner, "csrf", change_locale).await.0, 204);
    let (status, headers, translated) = call("GET", image_path, "", "", Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(headers["content-language"], "pt-BR");
    assert_ne!(updated, translated);
    let fresh = data(&call("GET", collection, &owner, "", Value::Null).await.2);
    assert_eq!(list_view(&mut owner_view).await, fresh);
    let mut reconnected = subscribe(&owner).await;
    assert_eq!(list_view(&mut reconnected).await, fresh);
    assert!(tokio::time::timeout(Duration::from_millis(250), list_view(&mut friend_view)).await.is_err());
    assert_eq!(fresh["links"][0]["expires_at"], expires);
    assert_eq!(fresh["links"][0]["locale"], "pt-BR");
    app.db(move |db| {
        db.execute(
            "UPDATE item_picture_links SET expires_at=unixepoch() WHERE id=?1",
            [id],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(call("GET", image_path, "", "", Value::Null).await.0, 404);
    assert_eq!(
        data(&call("GET", collection, &owner, "", Value::Null).await.2)["links"],
        json!([])
    );
    assert_eq!(list_view(&mut owner_view).await, empty);
    app.db(move |db| {
        db.execute(
            "UPDATE item_picture_links SET expires_at=unixepoch()+100 WHERE id=?1",
            [id],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    app.notify();
    assert_eq!(list_view(&mut owner_view).await["links"][0]["id"], id);
    assert_eq!(
        call("DELETE", &manage, &friend, "fixture-csrf", Value::Null)
            .await
            .0,
        404
    );
    assert_eq!(
        call("DELETE", &manage, &owner, "csrf", Value::Null).await.0,
        204
    );
    assert_eq!(call("GET", image_path, "", "", Value::Null).await.0, 404);
    assert_eq!(list_view(&mut owner_view).await, empty);
    assert_eq!(
        call(
            "PUT",
            &manage,
            &owner,
            "csrf",
            json!({"revision":3,"theme":"dark","show_name":false})
        )
        .await
        .0,
        404
    );
    server.abort();
}

#[tokio::test]
async fn pictures_use_the_current_scoped_item_and_render_both_themes_without_gameplay() {
    let (_tmp, app, friend) = fixture().await;
    app.db(|db| {
        db.execute_batch(r#"UPDATE sroster_character SET latest='{"inventory":[{"slot":13,"name":"Ébène & jade","model":108,"quantity":1,"plus":7,"private":"private-tag","facts":{"level":66,"max_stack":1,"cash_item":false,"rare":true,"degree":8,"requirements":{"race":"chinese","gender":"unrestricted","level":66,"masteries":[{"id":0,"name":"private-tag","level":66}]},"private":"private-tag"}}]}' WHERE id=1;
            INSERT INTO inventory_containers(character,kind,installation,at,contents)
              VALUES(1,'storage',1,10,'{"size":12,"items":[{"slot":1,"name":"Jade <ring>","plus":4}]}');
            INSERT INTO character_events(id,character,event_key,at,kind,label,amount) VALUES
                (10,1,'drop',100,'rare_drop','Mirage Bow',4188),(11,1,'level',100,'level_up','Level up',45),
                (12,1,'unknown',100,'drop',NULL,25),(13,1,'literal',100,'drop','Unknown item',26);
            INSERT INTO drop_items(event,source,category,facts) VALUES(10,'equipment','weapons',
                '{"level":80,"cash_item":true,"blue_options":0,"stat_rolls":{"critical":0},"base_stats":{"physical_attack":[15,18]}}');
            INSERT INTO character_stalls(character,installation,at,received,open,native) VALUES(1,1,10,10,1,1);
            INSERT INTO stall_items(character,slot,name,search_name,category,quantity,total_gold)
                VALUES(1,2,'Native stack','native stack','other',3,101);"#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let get = async |path: &str, session: &str| {
        let resp = api
            .clone()
            .oneshot(
                Request::get(format!("/api/characters/1/cards/{path}"))
                    .header("cookie", format!("sroster_session={session}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let body = to_bytes(resp.into_body(), 2_000_000).await.unwrap();
        (status, headers, body)
    };
    let as_json = |body: &[u8]| serde_json::from_slice::<Value>(body).unwrap();
    let (status, _, body) = get("carried/13", &friend).await;
    assert_eq!(status, 200);
    let card = as_json(&body);
    assert!(!card.to_string().contains("private-tag"));
    assert_eq!(card["item"]["model"], 108);
    assert_eq!(card["item"]["facts"], serde_json::json!({"level":66,"max_stack":1,"cash_item":false,"rare":true,
        "degree":8,"requirements":{"race":"chinese","level":66}}));
    assert_eq!(card["can_share"], false);
    assert_eq!(
        as_json(&get("storage/1", &friend).await.2)["item"]["name"],
        "Jade <ring>"
    );
    let drop = as_json(&get("drop/10", &friend).await.2);
    assert_eq!(drop["item"]["rare"], true);
    assert_eq!(drop["item"]["category"], "weapons");
    assert_eq!(drop["item"]["blue_options"], 0);
    assert_eq!(drop["item"]["stat_rolls"], serde_json::json!({"critical":0}));
    assert_eq!(drop["item"]["facts"], serde_json::json!({"level":80,"cash_item":true,
        "base_stats":{"physical_attack":[15.0,18.0]}}));
    let drop_picture = format!("drop/10/picture?expected={}&theme=dark&show_name=false",
        drop["fingerprint"].as_str().unwrap());
    assert_eq!(get(&drop_picture, &friend).await.0, 200);
    app.db(|db| {
        db.execute("UPDATE drop_items SET facts=json_set(facts,'$.stat_rolls.critical',100) WHERE event=10", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(&drop_picture, &friend).await.0, 409);
    let rerolled = as_json(&get("drop/10", &friend).await.2);
    assert_eq!(rerolled["item"]["stat_rolls"]["critical"], 100);
    let drop_picture = format!("drop/10/picture?expected={}&theme=dark&show_name=false",
        rerolled["fingerprint"].as_str().unwrap());
    app.db(|db| {
        db.execute("UPDATE drop_items SET facts=json_set(facts,'$.base_stats.physical_attack[1]',19)
            WHERE event=10", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(&drop_picture, &friend).await.0, 409);
    app.db(|db| {
        db.execute("UPDATE drop_items SET facts=json_set(facts,'$.blue_options',3,'$.blue_attributes',json(?1))
            WHERE event=10", [r#"[{"id":11,"label":"Str 5 Increase"}]"#])?;
        Ok(())
    }).await.unwrap();
    let updated_drop = as_json(&get("drop/10", &friend).await.2);
    assert_eq!(updated_drop["item"]["blue_attributes"], serde_json::json!([{"id":11,"label":"Str 5 Increase"}]));
    assert_eq!(get("drop/11", &friend).await.0, 404);
    let unnamed = as_json(&get("drop/12", &friend).await.2);
    assert_eq!(unnamed["item"]["name"], "Unknown item");
    assert_eq!(unnamed["item"]["name_known"], false);
    assert!(unnamed["item"].get("blue_options").is_none());
    assert!(as_json(&get("drop/13", &friend).await.2)["item"].get("name_known").is_none());
    let unnamed_path = format!("drop/12/picture?expected={}&theme=dark&show_name=false&locale=tr",
        unnamed["fingerprint"].as_str().unwrap());
    assert_eq!(get(&unnamed_path, &friend).await.1["content-language"], "tr");
    let stall = as_json(&get("stall/2", &friend).await.2);
    assert_eq!(stall["item"]["quantity"], 3);
    assert_eq!(stall["item"]["total_gold"], "101");
    assert!(stall["item"]["unit_gold"].is_null());
    let stall_picture = format!("stall/2/picture?expected={}&theme=dark&show_name=false&locale=pt-BR",
        stall["fingerprint"].as_str().unwrap());
    let (status, headers, bytes) = get(&stall_picture, &friend).await;
    assert_eq!(status, 200);
    assert_eq!(headers["content-language"], "pt-BR");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    app.db(|db| {
        db.execute("UPDATE stall_items SET total_gold=100 WHERE character=1 AND slot=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(&stall_picture, &friend).await.0, 409);
    assert_eq!(get("storage/1", "").await.0, 401);
    let picture = |theme: &str, name: bool| {
        format!(
            "carried/13/picture?expected={}&theme={theme}&show_name={name}",
            card["fingerprint"].as_str().unwrap()
        )
    };
    let (status, headers, dark) = get(&picture("dark", false), &friend).await;
    assert_eq!(status, 200);
    assert_eq!(headers["content-type"], "image/png");
    assert_eq!(headers["content-language"], "en");
    let unsupported = format!("{}&locale=fr", picture("dark", false));
    assert_eq!(get(&unsupported, &friend).await.0, 400);
    let light = get(&picture("light", false), &friend).await.2;
    let named = get(&picture("dark", true), &friend).await.2;
    assert_eq!(&dark[..8], b"\x89PNG\r\n\x1a\n");
    assert_ne!(dark, light);
    assert_ne!(dark, named);
    let decode = |bytes: &[u8]| resvg::tiny_skia::Pixmap::decode_png(bytes).unwrap();
    assert_eq!(decode(&dark).width(), 720);
    assert!(decode(&named).height() > decode(&dark).height());
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.inventory[0].facts.requirements.level',67)", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(&picture("dark", false), &friend).await.0, 409);
    let revised = as_json(&get("carried/13", &friend).await.2);
    assert_eq!(revised["item"]["facts"]["requirements"]["level"], 67);
    let revised_path = format!("carried/13/picture?expected={}&theme=dark&show_name=false",
        revised["fingerprint"].as_str().unwrap());
    assert_eq!(get(&revised_path, &friend).await.0, 200);
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET latest=json_remove(latest,'$.inventory[0].facts.rare')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(get(&revised_path, &friend).await.0, 409);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        assert!(!db.prepare("SELECT 1 FROM gameplay_commands")?.exists([])?);
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(get("drop/10", &friend).await.0, 404);
    assert_eq!(get(&picture("light", true), &friend).await.0, 404);
}
