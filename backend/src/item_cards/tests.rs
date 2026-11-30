use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::Value;
use tower::ServiceExt;

#[tokio::test]
async fn pictures_use_the_current_scoped_item_and_render_both_themes_without_gameplay() {
    let (_tmp, app, friend) = fixture().await;
    app.db(|db| {
        db.execute_batch(r#"UPDATE sroster_character SET latest='{"inventory":[{"slot":13,"name":"Ébène & jade","model":108,"quantity":1,"plus":7,"private":"private-tag"}]}' WHERE id=1;
            INSERT INTO inventory_containers(character,kind,installation,at,contents)
              VALUES(1,'storage',1,10,'{"size":12,"items":[{"slot":1,"name":"Jade <ring>","plus":4}]}');
            INSERT INTO character_events(id,character,event_key,at,kind,label,amount) VALUES(10,1,'drop',100,'rare_drop','Mirage Bow',4188),(11,1,'level',100,'level_up','Level up',45);
            INSERT INTO drop_items VALUES(10,'equipment','weapons');"#)?;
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
    assert_eq!(card["can_share"], false);
    assert_eq!(
        as_json(&get("storage/1", &friend).await.2)["item"]["name"],
        "Jade <ring>"
    );
    let drop = as_json(&get("drop/10", &friend).await.2);
    assert_eq!(drop["item"]["rare"], true);
    assert_eq!(drop["item"]["category"], "weapons");
    assert_eq!(get("drop/11", &friend).await.0, 404);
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
    let light = get(&picture("light", false), &friend).await.2;
    let named = get(&picture("dark", true), &friend).await.2;
    assert_eq!(&dark[..8], b"\x89PNG\r\n\x1a\n");
    assert_ne!(dark, light);
    assert_ne!(dark, named);
    let decode = |bytes: &[u8]| resvg::tiny_skia::Pixmap::decode_png(bytes).unwrap();
    assert_eq!(decode(&dark).width(), 720);
    assert!(decode(&named).height() > decode(&dark).height());
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET latest=json_set(latest,'$.inventory[0].plus',8)",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(get(&picture("dark", false), &friend).await.0, 409);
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
