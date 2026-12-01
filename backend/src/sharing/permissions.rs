pub(crate) const RUN_BOT: &str = "run_bot";
pub(crate) const TRAINING: &str = "training_area";
pub(crate) const ATTACK: &str = "attack";
pub(crate) const PROTECTION: &str = "protection";
pub(crate) const TOWN: &str = "town";
pub(crate) const PICK_FILTER: &str = "pick_filter";
pub(crate) const CONDITIONS: &str = "conditions";
pub(crate) const NOTIFICATIONS: &str = "notifications";
pub(crate) const SOCIAL: &str = "social";
pub(crate) const ECONOMY: &str = "economy_settings";
pub(crate) const OTHER: &str = "other_settings";
pub(crate) const USE_ITEMS: &str = "use_items";

pub(crate) const ALL: &[&str] = &[
    RUN_BOT, TRAINING, ATTACK, PROTECTION, TOWN, PICK_FILTER, CONDITIONS, NOTIFICATIONS,
    SOCIAL, ECONOMY, OTHER, USE_ITEMS,
];

pub(crate) const PLAY: &str = "(c.owner_id=?1 OR EXISTS(SELECT 1 FROM active_character_grants g
    WHERE g.grantee_id=?1 AND g.access='play' AND g.character_id=c.id))";

// The ordered union is also the access fingerprint used by the roster socket.
pub(crate) const EFFECTIVE: &str = "(SELECT json_group_array(permission) FROM (
    SELECT DISTINCT entry.value AS permission FROM active_character_grants t
    JOIN sroster_friendgrant g ON g.id=t.grant_id JOIN json_each(g.permissions) entry
    WHERE t.grantee_id=?1 AND t.character_id=c.id ORDER BY permission))";

// Callers pass fixed capability codes. The actor and target still bind as SQL parameters.
pub(crate) fn write_scope(required: &[&'static str]) -> String {
    if required.is_empty() {
        return PLAY.to_owned();
    }
    let values = required
        .iter()
        .map(|permission| format!("'{permission}'"))
        .collect::<Vec<_>>()
        .join(",");
    let count = required.len();
    format!("({PLAY} OR (SELECT count(*) FROM json_each({EFFECTIVE}) WHERE value IN ({values}))={count})")
}
