use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    db::Result,
    native_labels,
    roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS, VISIBLE},
    sharing::permissions,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Catalog {
    TownBuy,
    TradeItems,
    StallRules,
}

pub(crate) struct Frame {
    pub revision: Option<String>,
    pub at: Option<i64>,
    pub raw: Option<String>,
    pub fresh: bool,
    pub editable: bool,
    pub game_locale: Option<i64>,
}

impl Frame {
    pub(crate) fn status(&self) -> &'static str {
        if self.at.is_some() { "ready" }
        else if self.revision.is_some() { "waiting" }
        else { "unavailable" }
    }
}

impl Catalog {
    pub(crate) fn read(self, db: &Connection, viewer: i64, character: i64, include_rows: bool) -> Result<Frame> {
        let (table, rows, revision_key, edit_key, permission) = match self {
            Self::TownBuy => ("town_buy_frames", "f.items", "town_buy_revision", "town_buy_edit", permissions::TOWN),
            Self::TradeItems => ("trade_item_frames", "f.items", "trade_items_revision", "trade_items_edit", permissions::ECONOMY),
            Self::StallRules => ("stall_rule_frames", "f.rules", "stall_rules_revision", "stall_rules_edit", permissions::ECONOMY),
        };
        let rows = if include_rows { rows } else { "NULL" };
        let edit_scope = permissions::write_scope(&[permission]);
        Ok(db.query_row(&format!("SELECT i.id IS NOT NULL, c.latest->>'{revision_key}', f.at, {rows},
            f.at IS NOT NULL AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS} AND {GAME_DISCONNECTED_AT} IS NULL,
            {edit_scope} AND coalesce(c.latest->>'{edit_key}',0),c.latest->>'game_locale'
          FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
          LEFT JOIN {table} f ON f.character=c.id AND f.installation=i.id AND f.account IS c.account_id
            AND f.revision=c.latest->>'{revision_key}'
          WHERE c.id=?2 AND {VISIBLE}"), params![viewer, character], |row| {
            let active: bool = row.get(0)?;
            let revision: Option<String> = row.get(1)?;
            let fresh: bool = row.get(4)?;
            Ok(Frame { revision: revision.filter(|_| active), at: row.get(2)?, raw: row.get(3)?, fresh,
                editable: fresh && row.get::<_, bool>(5)?, game_locale: row.get(6)? })
        })?)
    }

    pub(crate) fn marker(self, db: &Connection, viewer: i64, character: i64) -> Result<Value> {
        let frame = self.read(db, viewer, character, false)?;
        Ok(json!({"status":frame.status(),"revision":frame.revision,"fresh":frame.fresh,"editable":frame.editable,
            "search_locale":native_labels::search_locale(frame.game_locale)}))
    }
}

#[cfg(test)]
mod tests;
