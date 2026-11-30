use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

#[test]
fn shifted_days_follow_dst_gaps_and_the_first_repeated_hour() {
    let zone: Tz = "America/New_York".parse().unwrap();
    let time = NaiveTime::from_hms_opt(2, 30, 0).unwrap();
    let now = "2026-03-08T07:00:00Z".parse().unwrap();
    let cal = Calendar::new(now, zone, time, 7).unwrap();
    assert_eq!(cal.bounds[7], now.timestamp());
    assert_eq!(cal.dates[7].to_string(), "2026-03-08");
    let now = "2026-11-01T06:10:00Z".parse().unwrap();
    let cal = Calendar::new(now, zone, NaiveTime::from_hms_opt(1, 30, 0).unwrap(), 7).unwrap();
    assert_eq!(cal.dates[7].to_string(), "2026-11-01");
    assert_eq!(now.timestamp() - cal.bounds[7], 40 * 60);
}

#[tokio::test]
async fn bucketed_balances_have_scoped_day_totals_and_distinguish_missing_days() {
    let (_tmp, app, friend) = fixture().await;
    let group = Uuid::new_v4();
    app.db(move |db| {
        let now: DateTime<Utc> = "2026-11-30T12:00:00Z".parse().unwrap();
        let cal = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let at = cal.bounds[7];
        for (offset, balance) in [
            (-31 * 86400, 300),
            (-3 * 86400, 100),
            (-3 * 86400 + 30, 999),
            (-3 * 86400 + 300, 90),
            (-86400, 75),
            (-86400 + 300, 85),
            (0, 80),
            (300, 85),
        ] {
            sample(db, 1, None, at + offset, balance)?;
        }
        let day = summarize(db, 2, None, &cal, now.timestamp(), Basis::Carried)?;
        let row = &day["characters"][0];
        assert_eq!(row["days"][3]["change"], -10); // opening observed inside day
        assert_eq!(row["days"][3]["samples"], 2);
        assert_eq!(row["days"][4]["change"], Value::Null);
        assert_eq!(row["summary"]["yesterday"], 10);
        assert_eq!(row["summary"]["today"], 0);
        assert_eq!(day["summary"]["average_per_day"], 0.0);
        assert_eq!(row["days"][5]["partial_baseline"], true);
        assert_eq!(row["days"][6]["partial_baseline"], false);
        assert_eq!(row["summary"]["total"], 0);
        prune(db, now.timestamp())?;
        assert_eq!(
            db.query_row("SELECT count(*) FROM gold_samples", [], |r| r
                .get::<_, i64>(0))?,
            6
        );
        let org = json!({"groups":[{"id":group,"members":[1]}]});
        db.execute(
            "INSERT INTO roster_organization VALUES(2,1,?1)",
            [org.to_string()],
        )?;
        assert_eq!(
            summarize(db, 2, Some(group), &cal, now.timestamp(), Basis::Carried)?["characters"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(summarize(db, 1, Some(group), &cal, now.timestamp(), Basis::Carried).is_err());
        db.execute_batch(
            "INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(3,'Legion',7,1);
                          UPDATE sroster_character SET account_id=3 WHERE id=1;",
        )?;
        let reassigned = summarize(db, 2, None, &cal, now.timestamp(), Basis::Carried)?;
        assert_eq!(reassigned["characters"][0]["summary"]["today"], Value::Null);
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        assert!(
            summarize(db, 2, Some(group), &cal, now.timestamp(), Basis::Carried)?["characters"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app);
    for (url, signed, status) in [
        ("/api/history/gold?timezone=UTC", false, 401),
        ("/api/history/gold?timezone=UTC&days=2", true, 400),
        ("/api/history/gold?timezone=UTC&start=24:00", true, 400),
        ("/api/history/gold?timezone=Bad", true, 400),
        (
            "/api/history/gold?timezone=UTC&days=14&start=09:15",
            true,
            200,
        ),
    ] {
        let mut req = Request::get(url);
        if signed {
            req = req.header("cookie", format!("sroster_session={friend}"));
        }
        let reply = api
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(reply.status(), status);
        if status == 200 {
            let body: Value =
                serde_json::from_slice(&to_bytes(reply.into_body(), 20000).await.unwrap()).unwrap();
            assert_eq!(body["days"].as_array().unwrap().len(), 14);
        }
    }
}

#[tokio::test]
async fn upgrades_sample_only_known_balances_and_survive_repeated_imports() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        db.execute_batch(
            "INSERT INTO character_events(character,event_key,at,kind,amount) VALUES
            (1,'a',1200,'gold',100),(1,'b',1250,'gold',90),(1,'c',1580,'gold',105);
            INSERT INTO progress_intervals(character,at,level,gold_change) VALUES
            (1,1320,2,0),(1,1500,2,0),(1,1800,2,0),(1,2100,2,NULL);",
        )?;
        for _ in 0..2 {
            backfill(db, 2200)?;
        }
        let actual = db
            .prepare("SELECT at,balance FROM gold_samples ORDER BY at")?
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(actual, vec![(1200, 100), (1500, 90), (1800, 105)]);
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn confirmed_deposits_correct_only_wallet_changes_between_the_actual_samples() {
    use crate::telemetry::Previous;
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-11-30T12:00:00Z".parse().unwrap();
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let midnight = calendar.bounds[7];
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(3,'Legion',7,1);
            UPDATE sroster_character SET account_id=3 WHERE id=1;")?;
        let old=Previous{at:midnight-20,account:Some(3),gold:Some(700),bank_gold:Some(500),..Default::default()};
        let values=json!({"gold":580,"bank_gold":600});
        let amount=json!({"from_at":old.at,"amount":100});
        sample(db,1,old.account,old.at,700)?;
        for wrong in [json!({"from_at":old.at,"amount":120}),json!({"from_at":old.at-1,"amount":100})] {
            confirm_deposit(db,1,midnight,&old,&values,&wrong)?;
        }
        for bad in [json!({"gold":700,"bank_gold":600}),json!({"gold":580}),json!({"gold":580,"bank_gold":599})] {
            confirm_deposit(db,1,midnight,&old,&bad,&amount)?;
        }
        confirm_deposit(db,1,midnight+100,&old,&values,&amount)?;
        let count=||db.query_row("SELECT count(*) FROM character_events WHERE kind='storage_deposit'",[],|r|r.get::<_,i64>(0));
        assert_eq!(count()?,0);
        for _ in 0..2 {confirm_deposit(db,1,midnight,&old,&values,&amount)?;}
        assert_eq!(count()?,1);
        sample(db,1,old.account,midnight,580)?;
        // A later deposit falls beyond the last sampled closing balance.
        db.execute("INSERT INTO character_events(character,account,at,kind,amount,event_key) VALUES(1,3,?1,'storage_deposit',250,'later')",[midnight+20])?;
        for (basis, expected) in [(Basis::Carried,-120),(Basis::Adjusted,-20)] {
            let result=summarize(db,2,None,&calendar,now.timestamp(),basis)?;
            assert_eq!(result["summary"]["today"],expected);
            assert_eq!(result["characters"][0]["days"][6]["confirmed_deposits"],100);
        }
        Ok(())
    }).await.unwrap();
}
