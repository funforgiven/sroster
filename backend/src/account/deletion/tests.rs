use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn deletion_requires_the_exact_browser_proof_and_cascades_only_its_owned_data() {
    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let other_browser = auth::random();
    let proof = auth::random();
    let link = auth::random();
    let installation = format!("sroster_{}", auth::random());
    let owner_digest = auth::digest(&owner);
    let second_digest = auth::digest(&other_browser);
    let proof_digest = auth::digest(&proof);
    let public_digest = auth::digest(&link);
    let installation_digest = auth::digest(&installation);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600),(?2,1,'fixture-csrf',unixepoch()+600)",
            [&owner_digest, &second_digest],
        )?;
        db.execute(
            "INSERT INTO account_deletion_proofs VALUES(?1,?2,unixepoch()+60)",
            [&owner_digest, &proof_digest],
        )?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_digest])?;
        db.execute(
            "INSERT INTO sroster_publiclink VALUES(1,?1,'Public preview','[]',CURRENT_TIMESTAMP,NULL,1)",
            [public_digest],
        )?;
        db.execute_batch("
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',10,1),(2,'Legion',11,2);
            UPDATE sroster_character SET account_id=1 WHERE id=1;
            INSERT INTO sroster_installation VALUES(2,'Friend publisher','friend-fixture',CURRENT_TIMESTAMP,NULL,2);
            INSERT INTO sroster_character(id,server,name,reported_at,received_at,latest,xp_samples,owner_id,installation_id,account_id)
                VALUES(2,'Legion','Friend character',unixepoch(),CURRENT_TIMESTAMP,'{\"level\":41}','[]',2,2,2);
            INSERT INTO sroster_friendgrant(access,grantee_id,all_accounts_owner) VALUES('play',2,1);
            INSERT INTO sroster_friendgrant(access,grantee_id,account_id) VALUES('play',1,2);
            INSERT INTO friend_grant_expirations VALUES(1,unixepoch()+60);
            INSERT INTO notes VALUES('owner-note',1,'Private owner note','',0,'[]',1,unixepoch()),
                ('friend-note',2,'Keep this text','Friend journal',0,'[]',1,unixepoch());
            INSERT INTO note_characters VALUES('friend-note',1),('friend-note',2);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('friend-command','a',2,1,1,'start_bot','queued',unixepoch(),unixepoch()+60),
                    ('owner-command','b',1,2,2,'stop_bot','queued',unixepoch(),unixepoch()+60),
                    ('own-other','c',2,2,2,'start_bot','done',unixepoch(),unixepoch()+60);
            INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
                VALUES('friend-schedule',2,1,'start_bot',50,127,'UTC',1,1,unixepoch()+60),
                    ('owner-schedule',1,2,'stop_bot',60,127,'UTC',1,1,unixepoch()+60);
            INSERT INTO native_route_requests(id,actor,character,installation,account,destination,mode,status,created,expires)
                VALUES('recent-path',1,2,2,2,'{}','walking','queued',unixepoch(),unixepoch()+20);
            INSERT INTO character_admissions(id,owner,server,name,installation,state,first_seen)
                VALUES('pending',1,'Legion','Pending',1,'pending',unixepoch());
        ")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let delete = async |token: &str, confirmation: &str, csrf: &str, include_proof: bool| {
        let mut cookies = format!("sroster_session={token}");
        if include_proof {
            cookies.push_str(&format!("; sroster_delete_proof={proof}"));
        }
        service.clone().oneshot(Request::post("/api/account/delete")
            .header(header::COOKIE,cookies)
            .header("x-csrf-token",csrf)
            .header(header::CONTENT_TYPE,"application/json")
            .body(Body::from(json!({"confirmation":confirmation}).to_string())).unwrap()).await.unwrap()
    };
    assert_eq!(delete(&owner,"DELETE","wrong",true).await.status(),403);
    assert_eq!(delete(&owner,"delete","fixture-csrf",true).await.status(),400);
    for (token, with_proof) in [(&friend,true),(&other_browser,true),(&owner,false)] {
        assert_eq!(delete(token,"DELETE","fixture-csrf",with_proof).await.status(),428);
    }
    let public = Request::get("/api/public/profile")
        .header(header::AUTHORIZATION,format!("Bearer {link}")).body(Body::empty()).unwrap();
    assert_eq!(service.clone().oneshot(public).await.unwrap().status(),200);
    app.db(|db| {
        db.execute_batch("CREATE TABLE legacy_character_reference (
            character INTEGER REFERENCES sroster_character(id)
        ); INSERT INTO legacy_character_reference VALUES(1);")?;
        Ok(())
    }).await.unwrap();
    assert_eq!(delete(&owner,"DELETE","fixture-csrf",true).await.status(),500);
    app.db(|db| {
        assert!(db.prepare("SELECT 1 FROM notes WHERE id='owner-note'")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM sroster_publiclink WHERE id=1")?.exists([])?);
        db.execute("DROP TABLE legacy_character_reference", [])?;
        Ok(())
    }).await.unwrap();
    let response = delete(&owner,"DELETE","fixture-csrf",true).await;
    assert_eq!(response.status(),StatusCode::NO_CONTENT);
    assert_eq!(response.headers().get_all(header::SET_COOKIE).iter().count(),2);
    assert_eq!(delete(&owner,"DELETE","fixture-csrf",true).await.status(),401);

    for (token, status) in [(&owner,401),(&other_browser,401),(&friend,200)] {
        let response = service.clone().oneshot(Request::get("/api/party")
            .header(header::COOKIE,format!("sroster_session={token}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(),status);
        if status == 200 {
            let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 64_000).await.unwrap()).unwrap();
            assert_eq!(body["members"].as_array().unwrap().len(),1);
            assert_eq!(body["members"][0]["name"],"Friend character");
        }
    }
    let public = service.clone().oneshot(Request::get("/api/public/profile")
        .header(header::AUTHORIZATION,format!("Bearer {link}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(public.status(),404);
    let publish = service.oneshot(Request::post("/v1/report")
        .header(header::AUTHORIZATION,format!("Bearer {installation}"))
        .header(header::CONTENT_TYPE,"application/json")
        .body(Body::from(json!({"version":1,"at":chrono::Utc::now().timestamp(),"server":"Legion","name":"Blade","level":42}).to_string())).unwrap()).await.unwrap();
    assert_eq!(publish.status(),401);
    app.db(|db| {
        for table in ["sroster_friendgrant","friend_grant_expirations","schedules","native_route_requests",
                      "character_admissions","account_deletion_proofs","sroster_publiclink"] {
            assert!(!db.prepare(&format!("SELECT 1 FROM {table}"))?.exists([])?);
        }
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE id='own-other'")?.exists([])?);
        assert!(!db.prepare("SELECT 1 FROM gameplay_commands WHERE id!='own-other'")?.exists([])?);
        assert_eq!(db.query_row("SELECT body FROM notes WHERE id='friend-note'",[],|r| r.get::<_,String>(0))?,"Friend journal");
        assert!(!db.prepare("SELECT 1 FROM note_characters WHERE character=1")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM note_characters WHERE character=2")?.exists([])?);
        assert!(!db.prepare("PRAGMA foreign_key_check")?.exists([])?);
        Ok(())
    }).await.unwrap();
}
