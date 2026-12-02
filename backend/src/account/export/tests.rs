use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Request, header},
};
use serde_json::Value;
use tower::ServiceExt;

#[tokio::test]
async fn account_download_streams_owned_data_and_omits_authority_and_shared_telemetry() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'private-owner-csrf',unixepoch()+600)", [hash])?;
        db.execute_batch(r#"
            UPDATE sroster_player SET friend_code='private-invitation-code' WHERE id=1;
            UPDATE sroster_installation SET credential_digest='private-digest';
            UPDATE sroster_character SET latest='{"level":45,"xp_rate":2,"legacy_secret":"private-legacy","inventory":[{"name":"Owned ore","slot":14,"quantity":3,"other":"private-field"}]}';
            INSERT INTO sroster_installation VALUES(2,'Friend computer','friend-digest',CURRENT_TIMESTAMP,NULL,2);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(2,'Friend-only Blade','Legion',2,2,CURRENT_TIMESTAMP,1,'{"level":24}','[]');
            UPDATE sroster_character SET latest=json_set(latest,'$.combat_run',replace(hex(zeroblob(16)),'0','a'));
            INSERT INTO combat_encounters VALUES(1,replace(hex(zeroblob(16)),'0','a'),1,1,'{"name":"Owned encounter"}'),
                (2,replace(hex(zeroblob(16)),'0','a'),1,1,'{"name":"Friend-only encounter"}');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('play',2,1);
            INSERT INTO notes VALUES('n1',1,'Owner journal','Personal body',0,'[]',0,1),('n2',2,'Friend journal','Friend-only body',0,'[]',0,1);
            INSERT INTO feedback(id,author,request_id,category,message,created,relay_state) VALUES
                ('owner-feedback',1,'one','idea','An owner feedback entry.',1,'not_configured'),
                ('friend-feedback',2,'two','problem','Friend-only feedback entry.',1,'not_configured');
            INSERT INTO note_characters VALUES('n1',1),('n1',2);
            INSERT INTO roster_organization VALUES(1,3,'{"revision":3,"order":[2,1],"groups":[]}');
            INSERT INTO appearance_preferences(player,revision,character_page,icon_style,theme,locale,alchemy_show_all_items)
                VALUES(1,3,'simple','color_badge','light','pt-BR',1),(2,7,'full','soft_color','dark',NULL,0);
            INSERT INTO expiry_warning_preferences(player,revision,days,style)
                VALUES(1,2,3,'pulsing'),(2,1,7,'color');
            INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,watch_terms,watch_term_labels)
                VALUES(1,3,1,0,'[]','["rare blade"]','[" Rare  BLADE "]'),
                      (2,1,1,0,'[]','["friend-only watch"]',NULL);
            INSERT INTO stream_overlays(owner,revision,session_at,session_event,settings) VALUES(1,3,0,0,'{"characters":[1,2],"corner":"top_left","hide_names":false,"split":false,"panels":true,"level_xp":true,"hp_mp":true,"drops":true,"session_totals":false}');
            INSERT INTO sroster_publiclink VALUES(1,'private-link-digest','For friends','[]',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO protection_frames(character,installation,account,profile,at,settings)
            VALUES(1,1,NULL,'Default',1,'{"old_private_setting":"private-native-setting"}');
            INSERT INTO bot_notification_frames(character,installation,account,profile,at,settings)
            VALUES(1,1,NULL,'Default',1,'{"notification.Chat Logging":false,"notification.Drop":1,"notification.Contents":"private-native-log"}'),
                  (2,2,NULL,'Default',1,'{"notification.Chat Logging":true}');
            INSERT INTO pet_settings_frames(character,installation,account,profile,at,settings)
            VALUES(1,1,NULL,'Default',1,'{"attack.UseAttackPet":false,"attack.MaxGrassOfLife":1001,"fellow.Other":"private-native-pet"}'),
                  (2,2,NULL,'Default',1,'{"fellow.Use Growth Potion":true}');
            INSERT INTO quest_option_frames(character,installation,account,profile,at,settings)
            VALUES(1,1,NULL,'Default',1,'{"loop.Higher Quests Level":5,"loop.Danger":"true","loop.Quest Training Area":{"test":"local"}}'),
                  (2,2,NULL,'Default',1,'{"loop.QuestEvent":true}');
            INSERT INTO pick_filter_frames(character,installation,account,profile,at,settings)
            VALUES(1,1,NULL,'Default',1,'{"store_blue.Int":true,"sell_blue.Int":false,"options.Local":"private-native-pick"}');
            UPDATE sroster_character SET latest=json_set(latest,'$.pick_rules_revision',replace(hex(zeroblob(32)),'0','a')) WHERE id=1;
            INSERT INTO pick_rule_frames(character,installation,account,at,revision,rules)
            VALUES(1,1,NULL,1,replace(hex(zeroblob(32)),'0','a'),'[{"id":17,"name":"Owned ore","pick":true}]');
            UPDATE sroster_character SET latest=json_set(latest,'$.town_buy_revision',replace(hex(zeroblob(32)),'0','b')) WHERE id=1;
            INSERT INTO town_buy_frames(character,installation,account,at,revision,items)
            VALUES(1,1,NULL,1,replace(hex(zeroblob(32)),'0','b'),'[{"id":99,"quantity":20,"enabled":true}]');
            WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1500)
                INSERT INTO character_events(character,event_key,at,kind,label) SELECT 1,'fixture-'||x,x,'rare_drop','Owned ore' FROM n;
            INSERT INTO character_events(character,event_key,at,kind,label) VALUES(2,'other',7,'rare_drop','Friend-only drop');
        "#)?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let get = async |session: Option<&str>| {
        let mut req = Request::get("/api/account/export");
        if let Some(token) = session {
            req = req.header(header::COOKIE, format!("sroster_session={token}"));
        }
        service
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap()
    };
    assert_eq!(get(None).await.status(), 401);
    let response = get(Some(&owner)).await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.headers()[header::CONTENT_DISPOSITION],
        "attachment; filename=\"sroster-account.json\""
    );
    assert!(
        response.headers()[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("no-store")
    );
    let bytes = to_bytes(response.into_body(), 2_000_000).await.unwrap();
    assert!(bytes.len() > 65_536);
    let result: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(result["alert_preferences"], serde_json::json!([
        {"revision":3,"in_app":1,"shared":0,"kinds":[],"no_progress_minutes":15,"watch_terms":[" Rare  BLADE "]}
    ]));
    assert_eq!(result["characters"].as_array().unwrap().len(), 1);
    assert_eq!(result["combat_encounters"], serde_json::json!([
        {"character":1,"sequence":1,"observation":{"name":"Owned encounter"}}
    ]));
    assert_eq!(result["characters"][0]["measurements"]["xp_rate"], 2);
    assert_eq!(
        result["characters"][0]["measurements"]["inventory"][0]["quantity"],
        3
    );
    assert_eq!(result["protection"][0]["settings"], serde_json::json!({}));
    assert_eq!(result["bot_notifications"], serde_json::json!([
        {"character":1,"profile":"Default","at":1,"settings":{"notification.Chat Logging":false}}
    ]));
    assert_eq!(result["pet_settings"], serde_json::json!([
        {"character":1,"profile":"Default","at":1,"settings":{"attack.UseAttackPet":false}}
    ]));
    assert_eq!(result["quest_options"], serde_json::json!([
        {"character":1,"profile":"Default","at":1,"settings":{"loop.Higher Quests Level":5}}
    ]));
    assert_eq!(result["pick_filter"], serde_json::json!([
        {"character":1,"profile":"Default","at":1,"settings":{"store_blue.Int":true,"sell_blue.Int":false}}
    ]));
    assert_eq!(result["pick_rules"], serde_json::json!([
        {"character":1,"at":1,"source":"personal","rules":[{"id":17,"name":"Owned ore","pick":true}]}
    ]));
    assert_eq!(result["town_buy"], serde_json::json!([
        {"character":1,"at":1,"items":[{"id":99,"quantity":20,"enabled":true}]}
    ]));
    assert_eq!(result["notes"][0]["body"], "Personal body");
    assert_eq!(result["events"].as_array().unwrap().len(), 1500);
    assert_eq!(result["note_characters"].as_array().unwrap().len(), 1);
    assert_eq!(
        result["roster_groups"][0]["organization"]["order"],
        serde_json::json!([1])
    );
    assert_eq!(
        result["overlay"][0]["settings"]["characters"],
        serde_json::json!([1])
    );
    assert_eq!(result["incoming_grants"][0]["access"], "play");
    assert_eq!(result["feedback"].as_array().unwrap().len(), 1);
    assert_eq!(result["feedback"][0]["id"], "owner-feedback");
    assert_eq!(result["appearance_preferences"], serde_json::json!([
        {"revision":3,"character_page":"simple","icon_style":"color_badge","theme":"light","locale":"pt-BR","alchemy_show_all_items":true}
    ]));
    assert_eq!(result["expiry_warning_preferences"], serde_json::json!([
        {"revision":2,"days":3,"style":"pulsing"}
    ]));
    let contents = std::str::from_utf8(&bytes).unwrap();
    for excluded in [
        "private-",
        "Friend-only",
        "Friend journal",
        "friend-only watch",
        &owner,
        &friend,
        "pending_digest",
    ] {
        assert!(!contents.contains(excluded));
    }
    let other: Value = serde_json::from_slice(
        &to_bytes(get(Some(&friend)).await.into_body(), 2_000_000)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(other["characters"][0]["name"], "Friend-only Blade");
    assert_eq!(other["alert_preferences"][0]["watch_terms"], serde_json::json!(["friend-only watch"]));
    assert!(other["pick_filter"].as_array().unwrap().is_empty());
    assert!(other["pick_rules"].as_array().unwrap().is_empty());
    assert!(other["town_buy"].as_array().unwrap().is_empty());
    assert_eq!(other["bot_notifications"], serde_json::json!([
        {"character":2,"profile":"Default","at":1,"settings":{"notification.Chat Logging":true}}
    ]));
    assert_eq!(other["events"].as_array().unwrap().len(), 1);
    assert_eq!(other["notes"][0]["title"], "Friend journal");
    assert_eq!(other["feedback"][0]["id"], "friend-feedback");
    assert_eq!(other["appearance_preferences"], serde_json::json!([
        {"revision":7,"character_page":"full","icon_style":"soft_color","theme":"dark","locale":null,"alchemy_show_all_items":false}
    ]));
    assert_eq!(other["expiry_warning_preferences"], serde_json::json!([
        {"revision":1,"days":7,"style":"color"}
    ]));
    assert!(other["public_links"].as_array().unwrap().is_empty());
    app.db(|db| {
        db.execute(
            "INSERT INTO dashboard_pins VALUES(1,'fixture-hash',0,0)",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(get(Some(&owner)).await.status(), 423);
}
