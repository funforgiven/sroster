use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body,to_bytes},
    http::{Method,Request},
};
use base64::{Engine,engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    agreement::{ECDH_P256,EphemeralPrivateKey},
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING,EcdsaKeyPair},
};
use serde_json::{Value,json};
use tower::ServiceExt;

#[test]
fn only_known_https_push_provider_endpoints_are_routable() {
    for known in [
        "https://fcm.googleapis.com/fcm/send/fixture",
        "https://fcm.googleapis.com/wp/fixture",
        "https://updates.push.services.mozilla.com/wpush/v2/fixture",
        "https://web.push.apple.com/fixture",
        "https://wns2-client-test.notify.windows.com/w/?token=fixture",
    ] {
        assert!(subscription::endpoint(known).is_ok());
    }
    for unknown in [
        "http://fcm.googleapis.com/fcm/send/fixture",
        "https://fcm.googleapis.com:9443/fcm/send/fixture",
        "https://fcm.googleapis.com@127.0.0.1/fcm/send/fixture",
        "https://notpush.apple.com/fixture",
        "https://notify.windows.com.outside.example/w/",
        "https://updates.push.services.mozilla.com/internal",
    ] {
        assert!(subscription::endpoint(unknown).is_err());
    }
}

#[tokio::test]
async fn push_devices_are_private_independent_and_revocable_on_signout() {
    let (_tmp, mut app, first) = fixture().await;
    let second = auth::random();
    let unrelated = auth::random();
    let second_digest = auth::digest(&second);
    let unrelated_digest = auth::digest(&unrelated);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600),(?2,1,'fixture-csrf',unixepoch()+600)",
            params![second_digest,unrelated_digest],
        )?;
        Ok(())
    }).await.unwrap();
    let rng = SystemRandom::new();
    let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING,&rng).unwrap();
    let push = Push::new(&URL_SAFE_NO_PAD.encode([97;32]),&URL_SAFE_NO_PAD.encode(key.as_ref()),"mailto:test@example.com".into()).unwrap();
    let public = push.vapid.public().to_owned();
    app.push = Some(Arc::new(push));
    let router = router(app.clone());
    let browser = EphemeralPrivateKey::generate(&ECDH_P256,&rng).unwrap().compute_public_key().unwrap();
    let peer = URL_SAFE_NO_PAD.encode(browser.as_ref());
    let enrollment = |endpoint: &str,name: &str| json!({
        "name":name,"public_key":public,
        "subscription":{"endpoint":format!("https://fcm.googleapis.com/fcm/send/{endpoint}"),"expirationTime":null,
            "keys":{"p256dh":peer,"auth":URL_SAFE_NO_PAD.encode([27;16])}}
    });
    let call = async |method: Method, path: &str, token: &str, input: Option<Value>| {
        let response = router.clone().oneshot(Request::builder().method(method).uri(path)
            .header(header::COOKIE,format!("sroster_session={token}"))
            .header("x-csrf-token","fixture-csrf")
            .header(header::CONTENT_TYPE,"application/json")
            .body(input.map_or_else(Body::empty,|v|Body::from(v.to_string()))).unwrap()).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(),8000).await.unwrap();
        assert!(!String::from_utf8_lossy(&body).contains("fcm.googleapis.com"));
        (status,serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let path = "/api/alerts/push";
    let a = call(Method::POST,path,&first,Some(enrollment("first","Home"))).await;
    let b = call(Method::POST,path,&second,Some(enrollment("second","Phone"))).await;
    assert_eq!(a.0,200);
    assert_eq!(b.0,200);
    assert_eq!(b.1["devices"].as_array().unwrap().len(),2);
    let first_id = a.1["devices"][0]["id"].as_str().unwrap();
    let second_id = b.1["devices"].as_array().unwrap().iter().find(|d|d["name"]=="Phone").unwrap()["id"].as_str().unwrap();
    let test = format!("{path}/{second_id}/test");
    assert_eq!(call(Method::POST,path,&unrelated,Some(enrollment("second","Foreign"))).await.0,409);
    assert_eq!(call(Method::POST,&test,&unrelated,None).await.0,404);
    assert_eq!(call(Method::POST,&test,&second,None).await.0,202);
    assert_eq!(call(Method::POST,&test,&second,None).await.0,429);
    assert_eq!(call(Method::POST,"/auth/logout",&first,None).await.0,204);
    let devices = call(Method::GET,path,&second,None).await.1;
    assert_eq!(devices["devices"].as_array().unwrap().len(),1);
    assert_eq!(devices["devices"][0]["id"],second_id);
    assert_eq!(devices["devices"][0]["last_test"]["state"],"queued");
    assert_eq!(call(Method::DELETE,&format!("{path}/{first_id}"),&second,None).await.0,404);
    assert_eq!(call(Method::DELETE,&format!("{path}/{second_id}"),&second,None).await.0,204);
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM push_devices")?.exists([])?);
        assert!(!db.prepare("SELECT 1 FROM push_alert_deliveries")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn push_settings_and_browser_reset_stay_with_the_initiating_session() {
    let (_tmp, app, first) = fixture().await;
    let same_account = auth::random();
    let different_account = auth::random();
    let browser = auth::random();
    let another_browser = auth::random();
    let local = Uuid::new_v4();
    let remote = Uuid::new_v4();
    let endpoint = auth::digest("https://fcm.googleapis.com/wp/local-fixture");
    let local_endpoint = endpoint.clone();
    let browser_hash = auth::digest(&browser);
    let other_browser_hash = auth::digest(&another_browser);
    let first_hash = auth::digest(&first);
    let same_hash = auth::digest(&same_account);
    let other_hash = auth::digest(&different_account);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600),(?2,1,'fixture-csrf',unixepoch()+600)",
            params![same_hash, other_hash],
        )?;
        db.execute(
            "INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
             VALUES(?1,2,?2,?3,?4,X'01','vapid','Local',unixepoch()),
                   (?5,2,'remote-endpoint',?6,?4,X'02','vapid','Remote',unixepoch())",
            params![local.to_string(), local_endpoint, browser_hash, first_hash, remote.to_string(), other_browser_hash],
        )?;
        db.execute(
            "INSERT INTO push_alert_deliveries(device,kind,occurred_at,created,due) VALUES(?1,'test',unixepoch(),unixepoch(),unixepoch())",
            [local.to_string()],
        )?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let call = async |method: Method, path: &str, token: &str, browser: &str,
                      expected_scope: &str, csrf: &str, input: Option<Value>| {
        let request = Request::builder().method(method).uri(path)
            .header(header::COOKIE, format!("sroster_session={token}; sroster_push_browser={browser}"))
            .header("x-csrf-token", csrf).header(header::CONTENT_TYPE, "application/json");
        let request = if expected_scope.is_empty() { request }
            else { request.header("x-sroster-cache-scope", expected_scope) };
        let reply = api.clone().oneshot(request
            .body(input.map_or_else(Body::empty, |data| Body::from(data.to_string()))).unwrap()).await.unwrap();
        let status = reply.status();
        let cookies = reply.headers().get_all(header::SET_COOKIE).iter()
            .map(|cookie| cookie.to_str().unwrap().to_owned()).collect::<Vec<_>>();
        let body = to_bytes(reply.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null), cookies)
    };
    let scope = call(Method::GET, "/api/session", &first, &browser, "", "", None).await
        .1["cache_scope"].as_str().unwrap().to_owned();
    let path = "/api/alerts/push";
    let reset = "/api/alerts/push/reset";
    let input = Some(json!({"endpoint_digest":endpoint}));
    let devices = call(Method::GET, path, &first, &browser, &scope, "", None).await.1;
    assert_eq!(devices["devices"].as_array().unwrap().len(), 2);
    assert!(!devices.to_string().contains(endpoint.as_str()));
    assert_eq!(devices["devices"].as_array().unwrap().iter().find(|row| row["name"] == "Local").unwrap()["current"], true);
    for replacement in [&same_account, &different_account] {
        assert_eq!(call(Method::GET, path, replacement, &browser, &scope, "", None).await.0, 409);
        let enrollment = json!({"name":"Old tab","public_key":"unused","subscription":{
            "endpoint":"https://fcm.googleapis.com/wp/local-fixture","expirationTime":null,"keys":{"p256dh":"","auth":""},
        }});
        assert_eq!(call(Method::POST, path, replacement, &browser, &scope, "fixture-csrf",
            Some(enrollment)).await.0, 409);
        assert_eq!(call(Method::DELETE, &format!("{path}/{local}"), replacement, &browser, &scope, "fixture-csrf", None).await.0, 409);
        assert_eq!(call(Method::POST, &format!("{path}/{local}/test"), replacement, &browser, &scope, "fixture-csrf", None).await.0, 409);
        assert_eq!(call(Method::POST, reset, replacement, &browser, &scope, "fixture-csrf", input.clone()).await.0, 409);
    }
    assert_eq!(call(Method::POST, reset, &first, &browser, &scope, "", input.clone()).await.0, 403);
    assert_eq!(call(Method::POST, reset, &different_account, &browser, "", "fixture-csrf", input.clone()).await.0, 409);
    assert_eq!(call(Method::POST, reset, &first, &browser, &scope, "fixture-csrf",
        Some(json!({"endpoint_digest":"bad"}))).await.0, 400);
    let orphan = call(Method::POST, reset, &first, &browser, &scope, "fixture-csrf",
        Some(json!({"endpoint_digest":auth::digest("unregistered")}))).await;
    assert_eq!(orphan.0, 204);
    assert!(orphan.2.is_empty());
    assert_eq!(call(Method::GET, path, &first, &browser, &scope, "", None).await.1["devices"], devices["devices"]);

    let removed = call(Method::POST, reset, &first, &browser, &scope, "fixture-csrf", input).await;
    assert_eq!(removed.0, 204);
    assert!(removed.2.iter().any(|cookie| cookie.starts_with("sroster_push_browser=") && cookie.contains("Max-Age=0")));
    let remaining = call(Method::GET, path, &first, &browser, &scope, "", None).await.1;
    assert_eq!(remaining["devices"].as_array().unwrap().len(), 1);
    assert_eq!(remaining["devices"][0]["name"], "Remote");
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM push_alert_deliveries")?.exists([])?);
        Ok(())
    }).await.unwrap();

    let absent = call(Method::POST, reset, &first, &another_browser, &scope, "fixture-csrf",
        Some(json!({"endpoint_digest":null}))).await;
    assert_eq!(absent.0, 204);
    assert!(absent.2.iter().any(|cookie| cookie.starts_with("sroster_push_browser=")));
    assert_eq!(call(Method::GET, path, &first, &browser, &scope, "", None).await.1["devices"], json!([]));
}

#[tokio::test]
async fn simultaneous_disconnects_claim_once_per_device() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now = Utc::now().timestamp();
        db.execute_batch("INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
            VALUES('home',2,'one','one','one',X'01','vapid','Home',unixepoch()),
                  ('phone',2,'two','two','two',X'02','vapid','Phone',unixepoch());")?;
        let due = super::super::tests::seed_outbound_disconnect_group(db, now, now)?;
        assert!(queue::claim(db, due-1, "vapid")?.is_none());
        let first = queue::claim(db, due, "vapid")?.expect("one group for the first device");
        let second = queue::claim(db, due, "vapid")?.expect("one group for the second device");
        assert_ne!(first.device, second.device);
        assert!(matches!(&first.content, super::super::delivery::Content::Disconnects(members) if members.len()==3));
        assert!(matches!(&second.content, super::super::delivery::Content::Disconnects(members) if members.len()==3));
        assert!(queue::claim(db, due, "vapid")?.is_none());
        queue::finish(db, &first, queue::Outcome::Sent, due)?;
        queue::finish(db, &second, queue::Outcome::Sent, due)?;
        assert_eq!(db.query_row("SELECT count(*) FROM push_alert_deliveries WHERE state='sent'", [], |r| r.get::<_, i64>(0))?, 6);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn queued_shared_alerts_recheck_access_and_provider_expiry_removes_only_that_device() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now = Utc::now().timestamp();
        db.execute_batch("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES(2,1,0,1,'[\"death\"]');
          INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
            VALUES('home',2,'one','one','one',X'01','vapid','Home',unixepoch()),
                  ('phone',2,'two','two','two',X'02','vapid','Phone',unixepoch());
          INSERT INTO character_events(id,character,event_key,at,kind) VALUES(1,1,'death',unixepoch(),'death');")?;
        crate::alerts::event(db,1,"death")?;
        assert_eq!(db.query_row("SELECT count(*) FROM push_alert_deliveries",[],|r|r.get::<_,i64>(0))?,2);
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2",[])?;
        assert!(queue::claim(db,now+5,"vapid")?.is_none());
        assert_eq!(db.query_row("SELECT count(*) FROM push_alert_deliveries WHERE state='cancelled'",[],|r|r.get::<_,i64>(0))?,2);

        queue::enqueue_test(db,2,"phone","vapid")?;
        let phone = queue::claim(db,now+5,"vapid")?.expect("explicit test");
        assert_eq!(phone.device,"phone");
        queue::finish(db,&phone,queue::Outcome::ExpiredDevice,now+5)?;
        assert!(!db.prepare("SELECT 1 FROM push_devices WHERE id='phone'")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM push_devices WHERE id='home'")?.exists([])?);
        assert!(!db.prepare("SELECT 1 FROM push_alert_deliveries WHERE device='phone'")?.exists([])?);
        Ok(())
    }).await.unwrap();
}
