use crate::{
    auth,
    containers,
    db::{ApiError, App, Result},
    roster::VISIBLE,
};
use std::collections::{BTreeMap, BTreeSet};

use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

// For queries joining character_events e to drop_items d. The native
// callback remains stored on the event, with model rarity in its facts.
pub(crate) const DROP_EVENT_KIND: &str = "CASE WHEN e.kind='drop' AND d.source='equipment'
    AND json_type(d.facts,'$.rare')='true' THEN 'rare_drop' ELSE e.kind END";

#[derive(Deserialize)]
pub struct Search {
    cache_scope: Option<String>,
    #[serde(default)]
    q: String,
    source: Option<String>,
    #[serde(default)]
    offset: usize,
}

pub(crate) mod live;

pub(crate) const CATEGORIES: &[&str] = &["weapons", "armor", "shields", "accessories", "other"];
pub(crate) fn equipment_category(tid1: Option<u8>, tid2: Option<u8>) -> Option<&'static str> {
    if tid1 != Some(1) {
        return None;
    }
    match tid2? {
        6 => Some("weapons"),
        4 => Some("shields"),
        1..=3 | 9..=11 => Some("armor"),
        5 | 12 => Some("accessories"),
        7 | 13 | 14 => Some("other"),
        _ => None,
    }
}

const PAGE_SIZE: usize = 50;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BlueAttribute {
    pub id: std::num::NonZeroU32,
    pub label: String,
}

pub(crate) fn valid_blue_attributes(count: Option<u8>, attributes: &[BlueAttribute]) -> bool {
    attributes.len() <= 32
        && count.is_some_and(|count| attributes.len() <= usize::from(count))
        && attributes.iter().all(|attribute| crate::telemetry::label(&attribute.label, 120))
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EquipmentStat {
    PhysicalAttack,
    MagicalAttack,
    PhysicalDefense,
    MagicalDefense,
    PhysicalReinforcement,
    MagicalReinforcement,
    PhysicalAbsorption,
    MagicalAbsorption,
    AttackRate,
    ParryRate,
    BlockRate,
    Critical,
    DurabilityCapacity,
    AttackDistance,
}

impl EquipmentStat {
    pub(crate) fn unit(self) -> &'static str {
        match self {
            Self::PhysicalReinforcement | Self::MagicalReinforcement
            | Self::PhysicalAbsorption | Self::MagicalAbsorption => " %",
            Self::AttackDistance => " m",
            _ => "",
        }
    }
}

pub(crate) type EquipmentRolls = BTreeMap<EquipmentStat, u8>;
pub(crate) type EquipmentRanges = BTreeMap<EquipmentStat, [f64; 2]>;

fn equipment_ranges(value: &Value) -> EquipmentRanges {
    value.as_object().into_iter().flatten().filter_map(|(key, range)| {
        let key = EquipmentStat::deserialize(Value::String(key.clone())).ok()?;
        let [low, high] = range.as_array()?.as_slice() else { return None; };
        let (low, high) = (low.as_f64()?, high.as_f64()?);
        (0.0 <= low && low <= high && 0.0 < high && high <= 1_000_000_000.0).then_some((key, [low, high]))
    }).collect()
}

pub(crate) fn instance_stat_values(value: &Value, rolls: &EquipmentRolls) -> EquipmentRanges {
    let mut values = equipment_ranges(value);
    values.retain(|key, _| rolls.contains_key(key));
    values
}

pub(crate) fn equipment_rolls(family: Option<u8>, variance: u64) -> EquipmentRolls {
    use EquipmentStat::*;
    let fields: &[EquipmentStat] = match family {
        Some(6) => &[DurabilityCapacity, PhysicalReinforcement, MagicalReinforcement, AttackRate,
            PhysicalAttack, MagicalAttack, Critical],
        Some(1..=3 | 9..=11) => &[DurabilityCapacity, PhysicalReinforcement, MagicalReinforcement,
            PhysicalDefense, MagicalDefense, ParryRate],
        Some(4) => &[DurabilityCapacity, PhysicalReinforcement, MagicalReinforcement, BlockRate,
            PhysicalDefense, MagicalDefense],
        Some(5 | 12) => &[PhysicalAbsorption, MagicalAbsorption],
        _ => return BTreeMap::new(),
    };
    if variance >> (5 * fields.len()) != 0 {
        return BTreeMap::new();
    }
    fields.iter().copied().enumerate().map(|(index, stat)| {
        let roll = (variance >> (5 * index)) & 31;
        (stat, (100 * roll / 31) as u8)
    }).collect()
}

#[derive(Default, Serialize)]
pub(crate) struct EquipmentInstance {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stat_rolls: EquipmentRolls,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stat_values: EquipmentRanges,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blue_options: Option<u8>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blue_attributes: Vec<BlueAttribute>,
}

impl EquipmentInstance {
    fn read(source: &Value, stat_rolls: EquipmentRolls, include_expiry: bool) -> Self {
        let stat_values = instance_stat_values(&source["stat_values"], &stat_rolls);
        let blue_options = source["blue_options"].as_u64().and_then(|count| u8::try_from(count).ok());
        let blue_attributes: Vec<BlueAttribute> = source["blue_attributes"].as_array()
            .filter(|entries| entries.len() <= 32)
            .and_then(|entries| serde_json::from_value(Value::Array(entries.clone())).ok())
            .filter(|entries: &Vec<BlueAttribute>| valid_blue_attributes(blue_options, entries))
            .unwrap_or_default();
        let expires_at = source["expires_at"].as_u64()
            .filter(|&time| include_expiry && time <= u64::from(u32::MAX));
        Self { expires_at, stat_rolls, stat_values, blue_options, blue_attributes }
    }

    pub(crate) fn reported(source: &Value) -> Self {
        let family = source["family"].as_u64().and_then(|value| u8::try_from(value).ok());
        let stat_rolls = source["variance"].as_u64()
            .map(|variance| equipment_rolls(family, variance))
            .unwrap_or_default();
        Self::read(source, stat_rolls, family == Some(14))
    }

    pub(crate) fn stored(item: &Value) -> Self {
        let stat_rolls = item["stat_rolls"].as_object().into_iter().flatten().filter_map(|(key, value)| {
            let key = serde_json::from_value(Value::String(key.clone())).ok()?;
            let percent = value.as_u64().filter(|percent| *percent <= 100)?;
            Some((key, percent as u8))
        }).collect();
        Self::read(item, stat_rolls, true)
    }
}

impl<'de> Deserialize<'de> for EquipmentInstance {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        Value::deserialize(deserializer).map(|value| Self::stored(&value))
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ItemRace {
    Chinese,
    European,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ItemGender {
    Female,
    Male,
}

#[derive(Clone, Serialize)]
pub(crate) struct RequiredMastery {
    pub id: u16,
    pub name: String,
    pub level: u8,
}

#[derive(Clone, Serialize)]
pub(crate) struct EquipmentRequirements {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub race: Option<ItemRace>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gender: Option<ItemGender>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub masteries: Vec<RequiredMastery>,
}

impl EquipmentRequirements {
    fn read(value: &Value) -> Option<Self> {
        let race = serde_json::from_value::<ItemRace>(value["race"].clone()).ok();
        let gender = serde_json::from_value::<ItemGender>(value["gender"].clone()).ok();
        let level = requirement_level(&value["level"]);
        let mut masteries = value["masteries"].as_array().filter(|rows| rows.len() <= 4).into_iter().flatten()
            .filter_map(|row| {
                let id = u16::try_from(row["id"].as_u64()?).ok().filter(|id| *id > 1)?;
                let name = row["name"].as_str()?.trim();
                let level = requirement_level(&row["level"])?;
                crate::telemetry::label(name, 120).then(|| RequiredMastery { id, name: name.to_owned(), level })
            })
            .collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        if !masteries.iter().all(|row| seen.insert(row.id)) {
            masteries.clear();
        }
        (race.is_some() || gender.is_some() || level.is_some() || !masteries.is_empty())
            .then_some(Self { race, gender, level, masteries })
    }
}

fn requirement_level(value: &Value) -> Option<u8> {
    value.as_u64().and_then(|level| u8::try_from(level).ok()).filter(|level| *level > 0)
}

#[derive(Clone, Serialize)]
pub(crate) struct Facts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_stack: Option<std::num::NonZeroU32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cash_item: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rare: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seal_grade: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub degree: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirements: Option<EquipmentRequirements>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub base_stats: EquipmentRanges,
}

impl Facts {
    pub(crate) fn read(value: &Value) -> Option<Self> {
        let level = value["level"].as_u64().and_then(|n| u8::try_from(n).ok());
        let max_stack = value["max_stack"].as_u64().and_then(|n| u32::try_from(n).ok())
            .and_then(std::num::NonZeroU32::new);
        let cash_item = value["cash_item"].as_bool();
        let rare = value["rare"].as_bool();
        let seal_grade = value["seal_grade"].as_str().filter(|grade| rare == Some(true)
            && crate::telemetry::label(grade, 48)).map(|grade| grade.trim().to_owned());
        let degree = requirement_level(&value["degree"]).filter(|degree| *degree <= 30);
        let requirements = EquipmentRequirements::read(&value["requirements"]);
        let base_stats = equipment_ranges(&value["base_stats"]);
        (level.is_some() || max_stack.is_some() || cash_item.is_some() || rare.is_some() || !base_stats.is_empty()
            || degree.is_some() || requirements.is_some())
            .then_some(Self { level, max_stack, cash_item, rare, seal_grade, degree, requirements, base_stats })
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Self>, D::Error> {
        Ok(Self::read(&Value::deserialize(d)?))
    }
}

pub async fn search(
    State(app): State<App>,
    headers: HeaderMap,
    Query(input): Query<Search>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let filter = SearchFilter::new(input)?;
    app.db(move |db| search_snapshot(db, user.id, &filter).map(Json)).await
}

#[derive(Clone)]
struct SearchFilter {
    words: Vec<String>,
    turkish_words: Vec<String>,
    source: String,
    offset: usize,
}

impl SearchFilter {
    fn new(input: Search) -> Result<Self> {
        let source = input.source.unwrap_or_else(|| "all".to_owned());
        if input.q.chars().count() > 120
            || input.q.chars().any(char::is_control)
            || !(matches!(source.as_str(), "all" | "carried" | "on_character" | "stall")
                || containers::is_kind(&source))
            || input.offset > 1_000_000
        {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid item search."));
        }
        let words = input.q.to_lowercase().split_whitespace().map(str::to_owned).collect();
        let turkish_words = crate::native_labels::lower_label(&input.q, true).split_whitespace().map(str::to_owned).collect();
        Ok(Self { words, turkish_words, source, offset: input.offset })
    }
}

fn search_snapshot(db: &Connection, viewer: i64, filter: &SearchFilter) -> Result<Value> {
    let sql = format!("WITH visible AS (
        SELECT c.id,c.server,c.name,c.installation_id,c.account_id,c.latest->>'game_locale' AS game_locale
        FROM sroster_character c WHERE {VISIBLE}
    ), containers AS (
        SELECT c.id,c.server,c.name,'carried' AS source,bag.at,bag.items,c.game_locale
        FROM visible c JOIN current_carried_inventory bag ON bag.character=c.id
        WHERE ?2 IN ('all','carried','on_character')
        UNION ALL
        SELECT c.id,c.server,c.name,s.kind,s.at,json_extract(s.contents,'$.items'),c.game_locale
        FROM visible c JOIN inventory_display_containers s ON s.character=c.id AND s.installation=c.installation_id AND s.account IS c.account_id
        WHERE s.kind!='carried' AND (?2='all' OR ?2=s.kind OR (?2='on_character' AND s.kind IN ('equipment','job_equipment','job_pouch','avatar','pickup_pet','transport')))
    ), slots AS (
        SELECT c.id,c.server,c.name,c.source,c.at,j.value AS item,c.game_locale FROM containers c,json_each(c.items) j
        UNION ALL
        SELECT c.id,c.server,c.name,'stall',s.at,
               {},c.game_locale
        FROM visible c JOIN character_stalls s ON s.character=c.id AND s.account IS c.account_id AND s.installation=c.installation_id
        JOIN stall_items i ON i.character=s.character WHERE ?2 IN ('all','stall') AND s.open=1
    ) SELECT id,server,name,source,at,item,game_locale FROM slots
      ORDER BY server,name,id,source,CAST(item->>'slot' AS INTEGER)", crate::market::private_item());
    let mut stmt = db.prepare(&sql)?;
    let mut rows = stmt.query(params![viewer, filter.source])?;
    let mut items = Vec::new();
    let mut places = 0;
    let mut quantity_total: u128 = 0;
    let mut unknown_quantity_places = 0;
    while let Some(row) = rows.next()? {
        let raw: String = row.get(5)?;
        let item: Value = serde_json::from_str(&raw).map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Invalid item data."))?;
        let Some(name) = item["name"].as_str() else { continue };
        let turkish = crate::native_labels::search_locale(row.get(6)?).is_some();
        let words = if turkish { &filter.turkish_words } else { &filter.words };
        if !words.is_empty() && {
            let name = crate::native_labels::lower_label(name, turkish);
            !words.iter().all(|word| name.contains(word.as_str()))
        } {
            continue;
        }
        if places >= filter.offset && items.len() < PAGE_SIZE {
            items.push(json!({
                "character_id":row.get::<_,i64>(0)?,"server":row.get::<_,String>(1)?,
                "character":row.get::<_,String>(2)?,"source":row.get::<_,String>(3)?,"at":row.get::<_,i64>(4)?,"item":item,
            }));
        }
        places += 1;
        match item["quantity"].as_u64() {
            Some(quantity) => quantity_total += u128::from(quantity),
            None => unknown_quantity_places += 1,
        }
    }
    let next = (places > filter.offset + PAGE_SIZE).then_some(filter.offset + PAGE_SIZE);
    let previous = (filter.offset > 0).then(|| {
        if filter.offset < places {
            filter.offset.saturating_sub(PAGE_SIZE)
        } else {
            places.saturating_sub(1) / PAGE_SIZE * PAGE_SIZE
        }
    });
    Ok(json!({"items":items,"next_offset":next,"previous_offset":previous,"places":places,
        "quantity_total":quantity_total.to_string(),"unknown_quantity_places":unknown_quantity_places}))
}
