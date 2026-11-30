use crate::{db::Result, telemetry::Previous};
use rusqlite::{Connection, TransactionBehavior, params};

/// Record the last accepted report. A reconnect re-arms one offline alert.
pub fn report(
    db: &Connection,
    character: i64,
    installation: i64,
    account: Option<i64>,
    at: i64,
    now: i64,
    previous: Option<&Previous>,
    botting: Option<bool>,
) -> Result<()> {
    db.execute(
        "INSERT INTO alert_presence(character,due) VALUES(?1,?2)
        ON CONFLICT(character) DO UPDATE SET due=excluded.due",
        params![character, now + 91],
    )?;
    let Some(prior) = previous.filter(|p| {
        p.installation == Some(installation)
            && p.botting == Some(true)
            && botting == Some(false)
            && at - p.at <= 90
            && now - p.received <= 90
    }) else {
        return Ok(());
    };
    // At the first stopped sample, a successful or still-unconfirmed Sroster
    // stop spanning this observation interval makes the source ambiguous.
    let ours:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM gameplay_commands WHERE target=?1 AND installation=?2 AND action='stop_bot'
        AND ((status='done' AND completed BETWEEN ?3 AND ?4)
          OR (status='dispatched' AND created<=?4 AND expires>=?3)))",params![character,installation,prior.received,now],|r|r.get(0))?;
    if !ours {
        record(db, character, account, at, "observed_bot_stop")?;
    }
    Ok(())
}

fn record(
    db: &Connection,
    character: i64,
    account: Option<i64>,
    at: i64,
    kind: &str,
) -> Result<()> {
    let added = db.execute(
        "INSERT INTO character_events(character,account,event_key,at,kind) VALUES(?1,?2,?3,?4,?5)
        ON CONFLICT(character,event_key) DO NOTHING",
        params![
            character,
            account,
            format!("presence:{kind}:{at}"),
            at,
            kind
        ],
    )?;
    if added == 1 {
        super::event(db, db.last_insert_rowid(), kind)?;
    }
    Ok(())
}

pub fn tick(db: &mut Connection, now: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let due=tx.prepare("SELECT c.id,c.account_id,p.due FROM alert_presence p JOIN sroster_character c ON c.id=p.character
        JOIN sroster_installation i ON i.id=c.installation_id WHERE p.due<=?1 AND i.revoked_at IS NULL")?
        .query_map([now],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,i64>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
    for (character, account, at) in due {
        record(&tx, character, account, at, "offline")?;
    }
    tx.execute("DELETE FROM alert_presence WHERE due<=?1", [now])?;
    tx.commit()?;
    Ok(())
}
