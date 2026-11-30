use crate::{auth, db::App, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

async fn call(app: &App, method: &str, path: &str, session: Option<&str>, payload: Value) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path)
        .header("origin", "http://localhost:8000").header("content-type", "application/json");
    if let Some(session) = session {
        request = request.header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf");
    }
    let response = router(app.clone()).oneshot(request.body(Body::from(payload.to_string())).unwrap()).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 256_000).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn owner_session(app: &App) -> String {
    let session = auth::random();
    let hash = auth::digest(&session);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [hash])?;
        Ok(())
    }).await.unwrap();
    session
}

const GALLERY: &str = "/api/layout-gallery";
const OVERVIEW: &str = "/api/preferences/overview-layouts";
const ROSTER: &str = "/api/roster/layouts";

#[tokio::test]
async fn overview_publication_follows_the_author_without_exposing_other_settings() {
    let (_tmp, app, friend) = fixture().await;
    let owner = owner_session(&app).await;
    let original = call(&app, "GET", OVERVIEW, Some(&owner), Value::Null).await.1;
    let source = Uuid::new_v4();
    let personal = Uuid::new_v4();
    let mut author = json!({"revision":0,"defaults":{"computer":source,"phone":null},"overrides":[],
        "layouts":[{"id":source,"name":"Private arrangement title","devices":original["preset"]["devices"]}]});
    let other = json!({"revision":0,"defaults":{"computer":personal,"phone":personal},
        "layouts":[{"id":personal,"name":"Personal","devices":original["preset"]["devices"]}],
        "overrides":[{"character_id":1,"device":"phone","layout":personal}]});
    assert_eq!(call(&app,"PUT",OVERVIEW,Some(&owner),author.clone()).await.0, 200);
    assert_eq!(call(&app,"PUT",OVERVIEW,Some(&friend),other).await.0, 200);
    let proposal = json!({"source":source,"surface":"overview","device":"computer","title":"Field layout",
        "author":"Blade fan","visibility":"link"});
    assert_eq!(call(&app,"POST",GALLERY,None,proposal.clone()).await.0, 401);
    assert_eq!(call(&app,"POST",GALLERY,Some(&friend),proposal.clone()).await.0, 404);
    let (status, shared) = call(&app,"POST",GALLERY,Some(&owner),proposal.clone()).await;
    assert_eq!(status, 201);
    let detail = format!("{GALLERY}/{}", shared["id"].as_str().unwrap());
    let use_path = format!("{detail}/use");
    let like_path = format!("{detail}/like");
    assert_eq!(call(&app,"POST",GALLERY,Some(&owner),proposal.clone()).await.0, 409);
    assert_eq!(call(&app,"GET",GALLERY,None,Value::Null).await.1["entries"],json!([]));
    let preview = call(&app,"GET",&detail,None,Value::Null).await.1;
    assert_eq!(preview["board"],json!({"blocks":author["layouts"][0]["devices"]["computer"]}));
    assert!(preview["source"].is_null());
    assert!(!preview.to_string().contains("Private arrangement title"));
    assert_eq!(preview["author"], "Blade fan");
    assert_eq!(preview["mine"], false);
    assert_eq!(call(&app,"GET","/api/layout-gallery/mine",Some(&friend),Value::Null).await.1["entries"],json!([]));
    let change = json!({"revision":shared["revision"],"title":"Field layout","author":"Blade fan","visibility":"public"});
    assert_eq!(call(&app,"PUT",&detail,Some(&friend),change.clone()).await.0, 404);
    assert_eq!(call(&app,"DELETE",&detail,Some(&friend),Value::Null).await.0, 404);
    assert_eq!(call(&app,"PUT",&detail,Some(&owner),change.clone()).await.0, 200);
    assert_eq!(call(&app,"PUT",&detail,Some(&owner),change).await.0, 409);
    let list = call(&app,"GET","/api/layout-gallery?device=computer&sort=newest",None,Value::Null).await.1;
    assert_eq!(list["entries"][0]["id"], shared["id"]);
    assert_eq!(call(&app,"GET","/api/layout-gallery?device=phone",None,Value::Null).await.1["entries"],json!([]));
    assert_eq!(call(&app,"PUT",&use_path,Some(&owner),Value::Null).await.0, 400);
    let missing_csrf = Request::put(like_path.as_str()).header("cookie",format!("sroster_session={friend}"))
        .header("content-type","application/json").body(Body::from(r#"{"liked":true}"#)).unwrap();
    assert_eq!(router(app.clone()).oneshot(missing_csrf).await.unwrap().status(),403);
    for _ in 0..2 {
        let state = call(&app,"PUT",&use_path,Some(&friend),Value::Null).await.1;
        assert_eq!((state["uses"].as_i64(),state["in_use"].as_bool()),(Some(1),Some(true)));
        let state = call(&app,"PUT",&like_path,Some(&friend),json!({"liked":true})).await.1;
        assert_eq!((state["likes"].as_i64(),state["liked"].as_bool()),(Some(1),Some(true)));
    }
    let friend_layout = call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1;
    assert_eq!(friend_layout["settings"]["defaults"],json!({"computer":null,"phone":personal}));
    assert_eq!(friend_layout["settings"]["overrides"],json!([{"character_id":1,"device":"phone","layout":personal}]));
    assert_eq!(friend_layout["adoptions"]["computer"]["id"],shared["id"]);
    assert!(friend_layout["adoptions"]["phone"].is_null());
    assert_eq!(friend_layout["settings"]["layouts"].as_array().unwrap().len(),1);
    assert_eq!(call(&app,"POST",GALLERY,Some(&friend),json!({
        "source":shared["id"],"surface":"overview","device":"computer","title":"Clone","author":"Peer","visibility":"public",
    })).await.0,404);

    author["revision"] = json!(1);
    author["layouts"][0]["devices"]["computer"][0]["tiles"][0]["visible"] = json!(false);
    assert_eq!(call(&app,"PUT",OVERVIEW,Some(&owner),author.clone()).await.0,200);
    let incoming = call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1;
    assert_eq!(incoming["adoptions"]["computer"]["board"]["blocks"][0]["tiles"][0]["visible"],false);
    assert_eq!(incoming["adoptions"]["computer"]["revision"],3);
    assert_eq!(incoming["settings"]["revision"],friend_layout["settings"]["revision"]);
    assert_eq!(call(&app,"PUT",&detail,Some(&owner),json!({
        "revision":3,"title":"Field layout","author":"Blade fan","visibility":"link",
    })).await.0,200);
    assert_eq!(call(&app,"GET",GALLERY,None,Value::Null).await.1["entries"],json!([]));
    assert_eq!(call(&app,"GET",&detail,None,Value::Null).await.1["id"],shared["id"]);
    assert_eq!(call(&app,"PUT",&like_path,Some(&friend),json!({"liked":false})).await.1["likes"],0);
    assert_eq!(call(&app,"DELETE",&use_path,Some(&friend),Value::Null).await.0,204);
    let stopped = call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1;
    assert!(stopped["adoptions"]["computer"].is_null());
    assert!(stopped["settings"]["defaults"]["computer"].is_null());
    assert_eq!(call(&app,"PUT",&use_path,Some(&friend),Value::Null).await.0,200);
    assert_eq!(call(&app,"PUT",&like_path,Some(&friend),json!({"liked":true})).await.0,200);
    author["revision"] = json!(2);
    author["layouts"] = json!([]);
    author["defaults"]["computer"] = Value::Null;
    assert_eq!(call(&app,"PUT",OVERVIEW,Some(&owner),author).await.0,200);
    assert_eq!(call(&app,"GET",&detail,None,Value::Null).await.0,404);
    assert!(call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1["adoptions"]["computer"].is_null());
    app.db(|db| {
        let count: i64 = db.query_row("SELECT count(*) FROM layout_gallery_likes", [], |row| row.get(0))?;
        assert_eq!(count,0);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn publishing_and_selecting_a_roster_phone_board_has_independent_scope() {
    let (_tmp, app, friend) = fixture().await;
    let owner = owner_session(&app).await;
    let preset = call(&app,"GET",ROSTER,Some(&owner),Value::Null).await.1["preset"].clone();
    let id = Uuid::new_v4();
    let mut owned = json!({"revision":0,"selected":id,"defaults":{"computer":id,"phone":id},
        "live_hidden":{"computer":false,"phone":true},"layouts":[{"id":id,"name":"Personal layout",
        "devices":preset["devices"],"grid":preset["grid"]}]});
    owned["layouts"][0]["grid"]["phone"]["mode"] = json!("advanced");
    assert_eq!(call(&app,"PUT",ROSTER,Some(&owner),owned.clone()).await.0,200);
    let (status, entry) = call(&app,"POST",GALLERY,Some(&owner),json!({
        "source":id,"surface":"roster","device":"phone","title":"Wide roster","author":"Peer","visibility":"public",
    })).await;
    assert_eq!(status,201);
    assert_eq!(entry["board"],json!({"blocks":owned["layouts"][0]["devices"]["phone"],"grid":owned["layouts"][0]["grid"]["phone"]}));
    assert!(entry["board"]["live_hidden"].is_null());
    let detail = format!("{GALLERY}/{}",entry["id"].as_str().unwrap());
    assert_eq!(call(&app,"PUT",&format!("{detail}/use"),Some(&friend),Value::Null).await.0,200);
    assert_eq!(call(&app,"GET","/api/layout-gallery?surface=roster&device=phone&sort=used",None,Value::Null)
        .await.1["entries"][0]["uses"],1);
    let receiving = call(&app,"GET",ROSTER,Some(&friend),Value::Null).await.1;
    assert_eq!(receiving["adoptions"]["phone"]["id"],entry["id"]);
    assert!(receiving["adoptions"]["computer"].is_null());
    assert!(call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1["adoptions"]["phone"].is_null());
    let mut replace = receiving["settings"].clone();
    replace["layouts"] = json!([{"id":id,"name":"Peer's own board","devices":preset["devices"],"grid":preset["grid"]}]);
    replace["defaults"]["phone"] = json!(id);
    let replaced = call(&app,"PUT",ROSTER,Some(&friend),replace).await;
    assert_eq!(replaced.0,200);
    assert!(replaced.1["adoptions"]["phone"].is_null());
    assert_eq!(call(&app,"GET",&detail,None,Value::Null).await.1["uses"],0);
    assert_eq!(call(&app,"DELETE",&detail,Some(&owner),Value::Null).await.0,204);
    assert_eq!(call(&app,"GET",&detail,None,Value::Null).await.0,404);
}
