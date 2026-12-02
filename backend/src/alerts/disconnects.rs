use crate::db::Result;
use rusqlite::{Connection, OptionalExtension, params};

const WINDOW_SECONDS: i64 = 8;

pub(super) fn delivery_due(db: &Connection, event: i64) -> Result<Option<i64>> {
    Ok(db.query_row("SELECT opened+?2 FROM alert_disconnect_events WHERE event=?1",
        params![event, WINDOW_SECONDS], |row| row.get(0)).optional()?)
}

/// Attach a newly accepted, login-qualified disconnect within the History transaction.
pub(crate) fn attach(db: &Connection, event: i64, character: i64, at: i64, received: i64) -> Result<()> {
    // Bound the group from its first receipt and native time, even after the anchor is pruned.
    let (batch, opened, anchor_at) = db.query_row(
        "SELECT d.batch,d.opened,d.anchor_at FROM alert_disconnect_events d
         JOIN character_events e ON e.id=d.event JOIN sroster_character c ON c.id=e.character
         WHERE d.opened>?1 AND d.opened<=?2 AND abs(d.anchor_at-?3)<?4
           AND c.owner_id=(SELECT owner_id FROM sroster_character WHERE id=?5)
           AND NOT EXISTS(SELECT 1 FROM alert_disconnect_events other
               JOIN character_events member ON member.id=other.event
               WHERE other.batch=d.batch AND member.character=?5)
         ORDER BY d.opened,d.batch LIMIT 1",
        params![received - WINDOW_SECONDS, received, at, WINDOW_SECONDS, character],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?)),
    ).optional()?.unwrap_or((event, received, at));
    db.execute("INSERT INTO alert_disconnect_events(event,batch,opened,anchor_at) VALUES(?1,?2,?3,?4)",
        params![event, batch, opened, anchor_at])?;
    Ok(())
}
