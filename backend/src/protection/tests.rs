use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

#[tokio::test]
async fn protection_fields_follow_the_active_profile_and_current_grants() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let now = chrono::Utc::now().timestamp();
    app.db(move|db|{
        db.execute("UPDATE sroster_installation SET credential_digest=?1",[hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=json_set(latest,'$.profile','Hunt')",[now])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let submit = |name: &str, profile: &str, values: Value| {
        Request::post("/v1/protection")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"name":name,"server":"Legion","at":now,"profile":profile,"values":values})
                    .to_string(),
            ))
            .unwrap()
    };
    let path = "/api/characters/1/protection";
    let read = || {
        Request::get(path)
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty())
            .unwrap()
    };
    let sample = json!({"UseHP":true,"HPUsePercent":80.5,"HPUseDelay":1000,"stat.Add":true,"stat.Str":2,"return.Inventory":false,"return.ReturnPartyLessThanAmount":8});
    assert_eq!(
        api.clone()
            .oneshot(submit("Blade", "Other", sample.clone()))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        api.clone()
            .oneshot(submit("Bard", "Hunt", sample.clone()))
            .await
            .unwrap()
            .status(),
        409
    );
    for bad in [
        json!({"password":"sensitive"}),
        json!({"UseHP":1}),
        json!({"HPUsePercent":101}),
        json!({"HPUseDelay":0.5}),
        json!({"return.ReturnPartyLessThanAmount":9}),
        json!({"return.Reset Play Time Ratio":50.5}),
        json!({"stat.Int":-1}),
        json!({"stat.Str":true}),
    ] {
        assert_eq!(
            api.clone()
                .oneshot(submit("Blade", "Hunt", bad))
                .await
                .unwrap()
                .status(),
            400
        );
    }
    assert_eq!(
        api.clone()
            .oneshot(submit("Blade", "Hunt", sample.clone()))
            .await
            .unwrap()
            .status(),
        204
    );
    let get = async || {
        let response = api.clone().oneshot(read()).await.unwrap();
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16000).await.unwrap())
            .unwrap()
    };
    assert_eq!(get().await["values"], sample);
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET latest=json_set(latest,'$.profile','Other')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert!(get().await["values"].is_null());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(api.clone().oneshot(read()).await.unwrap().status(), 404);
    assert_eq!(
        api.oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status(),
        401
    );
}
