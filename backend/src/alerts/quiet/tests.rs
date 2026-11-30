use super::*;
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

#[test]
fn overnight_quiet_hours_apply_to_both_dst_occurrences_and_honor_exceptions() {
    let policy = Settings {
        enabled: true,
        timezone: "America/New_York".into(),
        starts: 23 * 60 + 15,
        ends: 2 * 60 + 30,
        exceptions: vec!["death".into()],
        ..Settings::default()
    };
    let utc = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().timestamp();
    assert!(policy.permits("unique", utc("2026-10-31T23:14:59-04:00")).unwrap());
    assert!(!policy.permits("unique", utc("2026-10-31T23:15:00-04:00")).unwrap());
    assert!(!policy.permits("unique", utc("2026-11-01T01:15:00-04:00")).unwrap());
    assert!(!policy.permits("unique", utc("2026-11-01T01:15:00-05:00")).unwrap());
    assert!(policy.permits("death", utc("2026-11-01T01:15:00-05:00")).unwrap());
    assert!(policy.permits("unique", utc("2026-11-01T02:30:00-05:00")).unwrap());

    let daytime = Settings { starts: 10 * 60, ends: 15 * 60, ..policy };
    assert!(!daytime.permits("unique", utc("2026-11-02T12:00:00-05:00")).unwrap());
    assert!(daytime.permits("unique", utc("2026-11-02T15:00:00-05:00")).unwrap());
    let disabled = Settings { enabled:false, ..daytime };
    assert!(disabled.permits("unique", utc("2026-11-02T12:00:00-05:00")).unwrap());
}

#[tokio::test]
async fn quiet_hours_api_validates_rules_and_rejects_stale_updates() {
    let (_temp, app, token) = crate::tests::fixture().await;
    let service = crate::router(app);
    let api = async |input: Option<Value>, csrf: &str| {
        let req = if input.is_some() {
            Request::put("/api/alerts/quiet-hours")
        } else {
            Request::get("/api/alerts/quiet-hours")
        };
        let response = service.clone().oneshot(
            req.header("cookie",format!("sroster_session={token}"))
                .header("x-csrf-token",csrf)
                .header("content-type","application/json")
                .body(input.map_or_else(Body::empty,|v| Body::from(v.to_string()))).unwrap()
        ).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(),5000).await.unwrap()).unwrap();
        (status,body)
    };
    let (status, initial) = api(None, "").await;
    assert_eq!(status,200);
    assert_eq!(initial["settings"]["enabled"],false);
    let edit = json!({"revision":0,"enabled":true,"timezone":"Europe/Istanbul",
        "starts":1320,"ends":420,"exceptions":["death"]});
    assert_eq!(api(Some(edit.clone()), "invalid").await.0,403);
    let (status,saved) = api(Some(edit.clone()), "fixture-csrf").await;
    assert_eq!(status,200);
    assert_eq!(saved["settings"]["revision"],1);
    assert_eq!(api(Some(edit), "fixture-csrf").await.0,409);
    let mut invalid = saved["settings"].clone();
    invalid["exceptions"] = json!(["death","death"]);
    assert_eq!(api(Some(invalid), "fixture-csrf").await.0,400);
    assert_eq!(api(None, "").await.1["settings"],saved["settings"]);
}
