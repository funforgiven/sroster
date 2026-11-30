use crate::{
    db::App,
    history::{Previous, record_report},
};
use serde_json::json;

#[tokio::test]
async fn adjacent_level_durations_require_uninterrupted_observations_in_the_same_progression() {
    let temp = tempfile::tempdir().unwrap();
    let app = App::new(
        temp.path().join("levels.db"),
        "http://localhost:8000".into(),
    )
    .await
    .unwrap();
    app.db(|db|{
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'test','owner','Owner','owner');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'Server','Name',0,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);")?;
        let mut old=None;
        let mut record=|at,level,job_level,job:&str|{
            let value=json!({"level":level,"job_level":job_level,"job_type":job});
            record_report(db,1,None,at,at,old.as_ref(),&value)?;
            old=Some(Previous{at,received:at,level:Some(level),job_level:Some(job_level),job_type:Some(job.to_owned()),..Default::default()});
            Ok::<_,crate::db::ApiError>(())
        };
        record(100,20,2,"Hunter")?;
        record(120,21,3,"Hunter")?;
        record(140,22,3,"Hunter")?;
        record(160,22,4,"Hunter")?;
        record(180,21,4,"Hunter")?;
        record(200,22,5,"Trader")?;
        record(300,23,6,"Trader")?;
        record(320,24,7,"Trader")?;
        record(340,25,8,"Trader")?;
        let results=db.prepare("SELECT e.at,e.kind,t.elapsed FROM character_events e JOIN character_level_times t ON t.event=e.id ORDER BY e.at,e.kind")?
            .query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(results,vec![(140,"level_up".into(),20),(160,"job_level_up".into(),40),
            (340,"job_level_up".into(),20),(340,"level_up".into(),20)]);
        Ok(())
    }).await.unwrap();
}
