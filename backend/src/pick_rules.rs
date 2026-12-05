use std::{cmp::Reverse, collections::BTreeMap};

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS, VISIBLE},
    sharing::permissions,
    telemetry::{ReportTarget, hex_revision, installation_hash, label, profile_name},
};

const MAX_ROWS: usize = 40_000;
const LEGACY_EDIT_ITEMS: usize = 100;
const MAX_QUANTITY: u32 = 100_000;
pub(crate) const EDIT_ACTION: &str = "edit_pick_rules";
pub(crate) mod ez;
mod facets;
mod sounds;

const SAME_SOURCE: &str = "f.source=CASE json_extract(c.latest,'$.pick_rules_source')
    WHEN 'locale_shared' THEN 'locale_shared' ELSE 'personal' END";
const SHARED_OWNER: &str = "(c.owner_id=?1 AND i.owner_id=?1)";

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Source {
    #[default]
    Personal,
    LocaleShared,
}

impl Source {
    fn personal(&self) -> bool { *self == Self::Personal }

    fn name(self) -> &'static str {
        match self { Self::Personal => "personal", Self::LocaleShared => "locale_shared" }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    id: u32,
    name: Option<String>,
    code: Option<String>,
    level: Option<u8>,
    tid1: Option<u8>,
    tid2: Option<u8>,
    tid3: Option<u8>,
    rare: Option<bool>,
    pick: Option<bool>,
    pet_pick: Option<bool>,
    sell: Option<bool>,
    store: Option<bool>,
    store_guild: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    drop: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    take_storage: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    take_guild: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    take_quantity: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pick_quantity: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    has_sound: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ez_group: Option<ez::Group>,
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    revision: String,
    rows: Vec<Rule>,
    #[serde(default)]
    source: Source,
    sound_catalog: Option<sounds::Catalog>,
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest_source(app, headers, frame, Source::Personal).await
}

pub async fn ingest_shared(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest_source(app, headers, frame, Source::LocaleShared).await
}

async fn ingest_source(app: App, headers: HeaderMap, frame: Frame, source: Source) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if frame.source != source || !hex_revision(&frame.revision) || frame.rows.len() > MAX_ROWS
        || frame.sound_catalog.as_ref().is_some_and(|catalog| {
            !catalog.valid() || frame.rows.iter().all(|row| row.has_sound.is_none())
        })
        || !frame.rows.windows(2).all(|pair| pair[0].id < pair[1].id)
        || frame.rows.iter().any(|row| {
            row.id == 0 || row.name.as_deref().is_some_and(|name| !label(name, 120))
                || row.code.as_deref().is_some_and(|code| !label(code, 120))
        })
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid pick filter rows."));
    }
    let character = app.db(move |db| {
        let rows = serde_json::to_string(&frame.rows)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid pick filter rows."))?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = frame.target.resolve(&tx, &hash)?;
        let (expected, shared): (Option<String>, bool) = tx.query_row(
            "SELECT json_extract(latest,'$.pick_rules_revision'),
             coalesce(json_extract(latest,'$.pick_rules_source')='locale_shared',0)
             FROM sroster_character WHERE id=?1",
            [character], |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if expected.as_deref() != Some(frame.revision.as_str()) || shared != (frame.source == Source::LocaleShared) {
            return Err(ApiError(StatusCode::CONFLICT, "Pick filter revision or rule source changed."));
        }
        let indexed = tx.prepare("SELECT 1 FROM pick_rule_frames WHERE character=?1 AND installation=?2
            AND account IS ?3 AND revision=?4 AND source=?5")?.exists(
            params![character,installation,account,frame.revision,frame.source.name()])?;
        let written = tx.execute(
            "INSERT INTO pick_rule_frames(character,installation,account,at,revision,rules,source)
             VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(character) DO UPDATE SET
                installation=excluded.installation,account=excluded.account,at=excluded.at,
                revision=excluded.revision,rules=excluded.rules,source=excluded.source
             WHERE pick_rule_frames.installation!=excluded.installation
                OR pick_rule_frames.account IS NOT excluded.account
                OR pick_rule_frames.revision!=excluded.revision
                OR (pick_rule_frames.rules=excluded.rules AND pick_rule_frames.source=excluded.source)",
            params![character,installation,account,frame.target.at,frame.revision,rows,frame.source.name()],
        )?;
        if written == 0 {
            return Err(ApiError(StatusCode::CONFLICT, "Pick filter revision already describes different rules."));
        }
        if !indexed {
            tx.execute("DELETE FROM pick_rule_pickups WHERE character=?1", [character])?;
            index_pickups(&tx, Some(character))?;
        }
        sounds::store(&tx, character, frame.sound_catalog)?;
        tx.commit()?;
        Ok(character)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::PickRuleCatalog(character));
    Ok(StatusCode::NO_CONTENT)
}

struct Catalog {
    revision: Option<String>,
    at: Option<i64>,
    raw: Option<String>,
    fresh: bool,
    edit_profile: Option<String>,
    grouped: bool,
    bulk: bool,
    source: Option<String>,
    game_locale: Option<i64>,
}

impl Catalog {
    fn status(&self) -> &'static str {
        if self.at.is_some() { "ready" }
        else if self.revision.is_some() { "waiting" }
        else { "unavailable" }
    }

    fn ez_status(&self) -> &'static str {
        if !self.grouped { "unavailable" }
        else if self.at.is_some() { "ready" }
        else { "waiting" }
    }

    fn selection_limit(&self) -> Option<usize> {
        self.edit_profile.as_ref().map(|_| if self.bulk { MAX_ROWS } else { LEGACY_EDIT_ITEMS })
    }
}

fn current_catalog(db: &Connection, viewer: i64, character: i64, include_rows: bool) -> Result<Catalog> {
    let rows = if include_rows { "f.rules" } else { "NULL" };
    let allowed_source = format!("(coalesce(c.latest->>'pick_rules_source','personal')<>'locale_shared' OR {SHARED_OWNER})");
    let edit_scope = permissions::write_scope(&[permissions::PICK_FILTER]);
    Ok(db.query_row(&format!("SELECT CASE WHEN i.id IS NOT NULL AND {allowed_source}
                THEN c.latest->>'pick_rules_revision' END,
            f.at,{rows},f.at IS NOT NULL AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS} AND {GAME_DISCONNECTED_AT} IS NULL,
            CASE WHEN {edit_scope} AND c.latest->>'pick_rules_edit'=1 THEN c.latest->>'profile' END,
            coalesce(c.latest->>'pick_rules_ez'=1 AND i.id IS NOT NULL AND {allowed_source},0),
            coalesce(c.latest->>'pick_rules_bulk_edit'=1,0),
            CASE WHEN i.id IS NOT NULL THEN c.latest->>'pick_rules_source' END,c.latest->>'game_locale'
         FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
         LEFT JOIN pick_rule_frames f ON f.character=c.id AND f.installation=i.id AND f.account IS c.account_id
             AND f.revision=c.latest->>'pick_rules_revision' AND {SAME_SOURCE} AND (f.source='personal' OR {SHARED_OWNER})
         WHERE c.id=?2 AND {VISIBLE}"), params![viewer, character], |row| {
        let fresh: bool = row.get(3)?;
        let edit_profile: Option<String> = row.get(4)?;
        Ok(Catalog { revision: row.get(0)?, at: row.get(1)?, raw: row.get(2)?, fresh,
            edit_profile: edit_profile.filter(|_| fresh), grouped: row.get(5)?, bulk: row.get(6)?, source: row.get(7)?,
            game_locale: row.get(8)? })
    })?)
}

// Only affirmative or ambiguous flags need an index entry. An absent model has
// no enabled pickup rule. The index is rebuilt with its frame in one transaction.
pub(crate) fn index_pickups(db: &Connection, character: Option<i64>) -> Result<()> {
    let scope = if character.is_some() { "WHERE f.character=?1" } else { "" };
    let sql = format!("INSERT INTO pick_rule_pickups(character,model,enabled)
        SELECT character,model,enabled FROM (
            SELECT f.character,r.value->>'id' AS model,
                ((r.value->>'pick') OR (r.value->>'pet_pick')) AS enabled
            FROM pick_rule_frames f JOIN json_each(f.rules) r {scope}
        ) WHERE enabled IS NOT 0");
    if let Some(id) = character { db.execute(&sql, [id])?; } else { db.execute(&sql, [])?; }
    Ok(())
}

pub(crate) fn pickup_locale(db: &Connection, viewer: i64, character: i64) -> Result<Option<i64>> {
    let catalog = current_catalog(db, viewer, character, false)?;
    Ok(if catalog.at.is_some() && matches!(catalog.source.as_deref(), Some("personal" | "locale_shared")) {
        catalog.game_locale
    } else { None })
}

pub(crate) fn marker(db: &Connection, viewer: i64, character: i64) -> Result<Value> {
    let catalog = current_catalog(db, viewer, character, false)?;
    let sound_version = match catalog.edit_profile.as_deref() {
        Some(profile) => sounds::raw_choices(db, character, profile)?.map(|choices| auth::digest(&choices)),
        None => None,
    };
    Ok(json!({"status":catalog.status(),"ez_status":catalog.ez_status(),"revision":catalog.revision,
        "source":catalog.source,"fresh":catalog.fresh,"editable":catalog.edit_profile.is_some(),
        "edit_profile":catalog.edit_profile,"selection_limit":catalog.selection_limit(),"sound_version":sound_version,
        "search_locale":crate::native_labels::search_locale(catalog.game_locale)}))
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum RuleKey { Configured, Pick, PetPick, Sell, Store, StoreGuild, Drop, TakeStorage, TakeGuild, TakeQuantity, PickQuantity }

impl RuleKey {
    fn is_quantity(self) -> bool {
        matches!(self, Self::TakeQuantity | Self::PickQuantity)
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(untagged)]
enum RuleValue { Flag(bool), Quantity(u32) }

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Sort {
    #[default]
    Id,
    Name,
    Level,
    Pick,
    PetPick,
    Sell,
    Store,
    Drop,
    StoreGuild,
    TakeStorage,
    TakeGuild,
    TakeQuantity,
    PickQuantity,
    HasSound,
}

impl Sort {
    fn number(self, row: &Rule) -> Option<u32> {
        let key = match self {
            Self::Id => return Some(row.id),
            Self::Level => return row.level.map(u32::from),
            Self::HasSound => return row.has_sound.map(u32::from),
            Self::Pick => RuleKey::Pick,
            Self::PetPick => RuleKey::PetPick,
            Self::Sell => RuleKey::Sell,
            Self::Store => RuleKey::Store,
            Self::Drop => RuleKey::Drop,
            Self::StoreGuild => RuleKey::StoreGuild,
            Self::TakeStorage => RuleKey::TakeStorage,
            Self::TakeGuild => RuleKey::TakeGuild,
            Self::TakeQuantity => RuleKey::TakeQuantity,
            Self::PickQuantity => RuleKey::PickQuantity,
            Self::Name => unreachable!("Name uses its own sort key"),
        };
        row.value(key).map(|value| match value {
            RuleValue::Flag(value) => u32::from(value),
            RuleValue::Quantity(value) => value,
        })
    }

    fn apply(self, rows: &mut [Rule], descending: bool) {
        let name = |row: &Rule| row.name.as_deref().or(row.code.as_deref()).map(str::to_lowercase);
        match (self, descending) {
            (Self::Id, false) => (),
            (Self::Id, true) => rows.reverse(),
            (Self::Name, false) => rows.sort_by_cached_key(|row| {
                let value = name(row);
                (value.is_none(), value, row.id)
            }),
            (Self::Name, true) => rows.sort_by_cached_key(|row| {
                let value = name(row);
                (value.is_none(), Reverse(value), row.id)
            }),
            (_, false) => rows.sort_unstable_by_key(|row| {
                let value = self.number(row);
                (value.is_none(), value, row.id)
            }),
            (_, true) => rows.sort_unstable_by_key(|row| {
                let value = self.number(row);
                (value.is_none(), Reverse(value), row.id)
            }),
        }
    }
}

#[derive(Deserialize)]
pub struct Filter {
    q: Option<String>,
    category: Option<facets::Category>,
    subcategory: Option<facets::Subcategory>,
    degree: Option<u8>,
    gender: Option<facets::Gender>,
    flag: Option<RuleKey>,
    ez_group: Option<ez::Group>,
    sort: Option<Sort>,
    descending: Option<bool>,
    offset: Option<usize>,
    limit: Option<usize>,
    selection: Option<bool>,
    range_start: Option<u32>,
    range_end: Option<u32>,
}

impl Rule {
    fn flag(&self, flag: RuleKey) -> Option<bool> {
        match flag {
            RuleKey::Configured => Some([self.pick, self.pet_pick, self.sell, self.store, self.store_guild,
                self.drop, self.take_storage, self.take_guild].contains(&Some(true))),
            RuleKey::Pick => self.pick,
            RuleKey::PetPick => self.pet_pick,
            RuleKey::Sell => self.sell,
            RuleKey::Store => self.store,
            RuleKey::StoreGuild => self.store_guild,
            RuleKey::Drop => self.drop,
            RuleKey::TakeStorage => self.take_storage,
            RuleKey::TakeGuild => self.take_guild,
            RuleKey::TakeQuantity | RuleKey::PickQuantity => None,
        }
    }

    fn value(&self, key: RuleKey) -> Option<RuleValue> {
        match key {
            RuleKey::TakeQuantity => self.take_quantity.map(RuleValue::Quantity),
            RuleKey::PickQuantity => self.pick_quantity.map(RuleValue::Quantity),
            _ => self.flag(key).map(RuleValue::Flag),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Edit {
    profile: String,
    expected_revision: String,
    #[serde(default, skip_serializing_if = "Source::personal")]
    scope: Source,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    item_ids: Vec<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    changes: BTreeMap<RuleKey, RuleValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    groups: BTreeMap<ez::Group, Vec<RuleKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sound: Option<sounds::Edit>,
}

impl Edit {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid item rules, IDs or revision.");
        let by_group = value.get("groups").is_some();
        if by_group && (value.get("item_ids").is_some() || value.get("changes").is_some() || value.get("sound").is_some()) {
            return Err(invalid());
        }
        let mut edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        edit.item_ids.sort_unstable();
        let valid = if by_group {
            !edit.groups.is_empty() && edit.groups.iter_mut().all(|(group, flags)| {
                flags.sort_unstable();
                !flags.is_empty() && flags.iter().all(|flag| group.flags().contains(flag))
                    && flags.windows(2).all(|pair| pair[0] != pair[1])
            })
        } else {
            !edit.item_ids.is_empty() && edit.item_ids.len() <= MAX_ROWS
                && edit.item_ids[0] != 0 && edit.item_ids.windows(2).all(|pair| pair[0] != pair[1])
                && (!edit.changes.is_empty() || edit.sound.is_some())
                && edit.sound.as_ref().is_none_or(sounds::Edit::valid)
                && edit.changes.iter().all(|(&key, &value)| match value {
                    RuleValue::Flag(_) => !key.is_quantity() && key != RuleKey::Configured,
                    RuleValue::Quantity(amount) => key.is_quantity() && amount <= MAX_QUANTITY,
                })
        };
        if !valid || !profile_name(&edit.profile) || !hex_revision(&edit.expected_revision) {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["pick_rules_edit"] == true
            && report["pick_rules_source"].as_str().unwrap_or("personal") == self.scope.name()
            && report["pick_rules_revision"].as_str() == Some(self.expected_revision.as_str())
            && report["profile"].as_str() == Some(self.profile.as_str())
            && (self.item_ids.len() <= LEGACY_EDIT_ITEMS || report["pick_rules_bulk_edit"] == true)
            && (self.groups.is_empty() || report["pick_rules_ez"] == true)
            && (self.sound.is_none() || report["pick_rules_sound_edit"] == true)
    }
}

pub(crate) fn matches_saved_edit(db: &Connection, actor: i64, character: i64, parameters: &Value) -> Result<bool> {
    let edit = Edit::parse(parameters.clone())?;
    let raw: Option<String> = db.query_row(
        &format!("SELECT f.rules FROM pick_rule_frames f JOIN sroster_character c ON c.id=f.character
         AND c.installation_id=f.installation AND c.account_id IS f.account
         JOIN sroster_installation i ON i.id=f.installation AND i.revoked_at IS NULL
         WHERE c.id=?2 AND f.revision=?3 AND f.source=?4 AND {SAME_SOURCE}
             AND (f.source='personal' OR {SHARED_OWNER})"),
        params![actor, character, edit.expected_revision, edit.scope.name()],
        |row| row.get(0),
    ).optional()?;
    let Some(raw) = raw else { return Ok(false) };
    let rows = decode_rows(&raw)?;
    if !edit.groups.is_empty() {
        return Ok(ez::plan(&rows, &edit.groups).is_some_and(|plan| plan.iter().any(|row| row.changed > 0)));
    }
    if let Some(sound) = edit.sound.as_ref()
        && !sounds::choices(db, character, &edit.profile)?.is_some_and(|choices| sound.known_choice(&choices))
    {
        return Ok(false);
    }
    let mut different = false;
    for id in edit.item_ids {
        let Ok(index) = rows.binary_search_by_key(&id, |row| row.id) else { return Ok(false) };
        if let Some(sound) = edit.sound.as_ref() {
            let Some(has_sound) = rows[index].has_sound else { return Ok(false) };
            different |= has_sound || matches!(sound, sounds::Edit::Assign { .. });
        }
        for (&key, &value) in &edit.changes {
            let Some(previous) = rows[index].value(key) else { return Ok(false) };
            different |= previous != value;
        }
    }
    Ok(different)
}

fn decode_rows(raw: &str) -> Result<Vec<Rule>> {
    serde_json::from_str(raw)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Pick filter unavailable."))
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(filter): Query<Filter>) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let term = filter.q.as_deref().unwrap_or_default().trim();
    let limit = filter.limit.unwrap_or(50);
    let offset = filter.offset.unwrap_or_default();
    let selection = filter.selection == Some(true);
    let range = filter.range_start.zip(filter.range_end);
    if term.chars().count() > 120 || term.chars().any(char::is_control)
        || !(1..=100).contains(&limit) || offset > MAX_ROWS
        || filter.flag.is_some_and(RuleKey::is_quantity)
        || (filter.range_start.is_some() || filter.range_end.is_some()) && (!selection || range.is_none())
        || filter.subcategory.is_some() && filter.category.is_none()
        || (filter.degree.is_some() || filter.gender.is_some()) && filter.category != Some(facets::Category::Wearable)
        || filter.degree.is_some_and(|degree| !(1..=30).contains(&degree))
        || filter.category.is_some_and(|category| !facets::supported(category, filter.subcategory, true))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid pick filter search."));
    }
    let numeric = !term.is_empty() && term.bytes().all(|byte| byte.is_ascii_digit());
    let model = term.parse::<u32>().ok();
    let term = term.to_owned();
    app.db(move |db| {
        let tx = db.transaction()?;
        let catalog = current_catalog(&tx, viewer, id, true)?;
        let selection_limit = catalog.selection_limit();
        let status = catalog.status();
        let Catalog { revision: expected, at, raw, fresh, edit_profile, grouped, source, game_locale, .. } = catalog;
        let search_locale = crate::native_labels::search_locale(game_locale);
        if selection && selection_limit.is_none() {
            return Err(ApiError(StatusCode::CONFLICT, "Item selection requires a current editable catalog."));
        }
        let Some(raw) = raw else {
            return Ok(Json(json!({"status":status,"at":null,"fresh":false,"revision":expected,"source":source,
                "edit_profile":null,"selection_limit":null,"sound_choices":null,"facets":null,"total":0,"rows":[],"next_offset":null,
                "search_locale":search_locale})));
        };
        if filter.ez_group.is_some() && !grouped {
            return Err(ApiError(StatusCode::CONFLICT, "EZ item groups are unavailable."));
        }
        if filter.category.is_some_and(|category| !facets::supported(category, filter.subcategory, grouped)) {
            return Err(ApiError(StatusCode::CONFLICT, "Native item categories are unavailable from the current publisher."));
        }
        let search = crate::native_labels::Search::new(&term, game_locale);
        let mut rows = decode_rows(&raw)?;
        let options = (!selection).then(|| facets::options(&rows, grouped));
        rows.retain(|row| {
            filter.category.is_none_or(|category| facets::matches(row, category, filter.subcategory, filter.degree, filter.gender, grouped))
                && filter.flag.is_none_or(|flag| row.flag(flag) == Some(true))
                && filter.ez_group.is_none_or(|group| row.ez_group == Some(group))
                && if numeric {
                    model == Some(row.id)
                } else {
                    search.matches(row.name.as_deref(), row.code.as_deref())
                }
        });
        filter.sort.unwrap_or_default().apply(&mut rows, filter.descending == Some(true));
        if !grouped {
            for row in &mut rows { row.ez_group = None; }
        }
        if let Some(selection_limit) = selection_limit.filter(|_| selection) {
            let selected = if let Some((start, end)) = range {
                let start = rows.iter().position(|row| row.id == start);
                let end = rows.iter().position(|row| row.id == end);
                let Some((start, end)) = start.zip(end) else {
                    return Err(ApiError(StatusCode::CONFLICT, "The selected item range is no longer available."));
                };
                &rows[start.min(end)..=start.max(end)]
            } else { &rows };
            if selected.len() > selection_limit {
                return Err(ApiError(StatusCode::CONFLICT, "The selection exceeds the publisher's current edit limit."));
            }
            return Ok(Json(json!({"revision":expected,"rows":selected,"search_locale":search_locale})));
        }
        let total = rows.len();
        let next_offset = (offset + limit < total).then_some(offset + limit);
        let page: Vec<_> = rows.into_iter().skip(offset).take(limit).collect();
        let sound_choices = match edit_profile.as_deref() {
            Some(profile) => sounds::choices(&tx, id, profile)?,
            None => None,
        };
        Ok(Json(json!({"status":"ready","at":at,"fresh":fresh,"revision":expected,"source":source,"total":total,
            "edit_profile":edit_profile,"selection_limit":selection_limit,"sound_choices":sound_choices,"facets":options,
            "rows":page,"next_offset":next_offset,"search_locale":search_locale})))
    }).await
}

#[cfg(test)]
mod tests;
