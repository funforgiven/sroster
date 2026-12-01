use super::*;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(super) enum Group {
    Armor, Weapons, Hp, Mp, Vigors, Universal, Purification, Elixirs, Materials, Elements, Tablets, Stones, Quest,
}

const GROUPS: [Group; 13] = [
    Group::Armor, Group::Weapons, Group::Hp, Group::Mp, Group::Vigors, Group::Universal,
    Group::Purification, Group::Elixirs, Group::Materials, Group::Elements, Group::Tablets, Group::Stones, Group::Quest,
];
const FLAGS: [RuleKey; 5] = [RuleKey::Pick, RuleKey::PetPick, RuleKey::Sell, RuleKey::Store, RuleKey::StoreGuild];

impl Group {
    fn label(self) -> &'static str {
        match self {
            Self::Armor => "Armor", Self::Weapons => "Weapons", Self::Hp => "HP", Self::Mp => "MP",
            Self::Vigors => "Vigors", Self::Universal => "Universal", Self::Purification => "Purification",
            Self::Elixirs => "Elixirs", Self::Materials => "Materials", Self::Elements => "Elements",
            Self::Tablets => "Tablets", Self::Stones => "Stones", Self::Quest => "Quest",
        }
    }

    pub(super) fn flags(self) -> &'static [RuleKey] {
        if self == Self::Quest { &FLAGS[..3] } else { &FLAGS }
    }
}

#[derive(Serialize)]
pub(super) struct Preview {
    group: Group,
    matched: usize,
    pub(super) changed: usize,
    on: Vec<RuleKey>,
    off: Vec<RuleKey>,
}

pub(super) fn plan(rows: &[Rule], groups: &BTreeMap<Group, Vec<RuleKey>>) -> Option<Vec<Preview>> {
    groups.iter().map(|(&group, on)| {
        let mut matched = 0;
        let mut changed = 0;
        for row in rows.iter().filter(|row| row.ez_group == Some(group)) {
            matched += 1;
            let mut different = false;
            for &flag in group.flags() {
                different |= row.flag(flag)? != on.contains(&flag);
            }
            if different {
                changed += 1;
            }
        }
        (matched > 0).then(|| Preview {
            group, matched, changed, on: on.clone(),
            off: group.flags().iter().copied().filter(|flag| !on.contains(flag)).collect(),
        })
    }).collect()
}

type Snapshot = (bool, bool, Option<String>, Option<String>, Option<String>, Option<String>);

fn snapshot(db: &Connection, viewer: i64, character: i64) -> Result<Snapshot> {
    Ok(db.query_row(&format!(
        "SELECT coalesce(json_extract(c.latest,'$.pick_rules_ez')=1 AND i.id IS NOT NULL
            AND (coalesce(json_extract(c.latest,'$.pick_rules_source'),'personal')<>'locale_shared' OR {SHARED_OWNER}),0),
            unixepoch(c.received_at)>=unixepoch()-90,
            json_extract(c.latest,'$.pick_rules_revision'),f.rules,
            CASE WHEN {edit_scope} AND json_extract(c.latest,'$.pick_rules_edit')=1
                AND json_extract(c.latest,'$.bot_controls')=1 THEN json_extract(c.latest,'$.profile') END,
            CASE WHEN i.id IS NOT NULL THEN json_extract(c.latest,'$.pick_rules_source') END
         FROM sroster_character c
         LEFT JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
         LEFT JOIN pick_rule_frames f ON f.character=c.id AND f.installation=i.id AND f.account IS c.account_id
             AND f.revision=json_extract(c.latest,'$.pick_rules_revision')
             AND {SAME_SOURCE} AND (f.source='personal' OR {SHARED_OWNER})
         WHERE c.id=?2 AND {VISIBLE}", edit_scope=permissions::write_scope(&[permissions::PICK_FILTER])),
        params![viewer, character],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
    )?)
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let (supported, fresh, revision, raw, profile, source) = snapshot(db, viewer, id)?;
        if !supported || raw.is_none() {
            let status = if supported { "waiting" } else { "unavailable" };
            return Ok(Json(json!({"status":status,"fresh":false,"revision":null,"source":source,"edit_profile":null,"groups":[]})));
        }
        let rows = decode_rows(raw.as_deref().unwrap_or_default())?;
        let groups: Vec<_> = GROUPS.iter().map(|&group| {
            let matching = rows.iter().filter(|row| row.ez_group == Some(group));
            let count = matching.clone().count();
            let complete = matching.into_iter().all(|row| group.flags().iter().all(|&flag| row.flag(flag).is_some()));
            json!({"key":group,"label":group.label(),"matched":count,"complete":complete,"flags":group.flags()})
        }).collect();
        Ok(Json(json!({"status":"ready","fresh":fresh,"revision":revision,"source":source,
            "edit_profile":profile.filter(|_| fresh),"groups":groups})))
    }).await
}

pub async fn preview(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Json(value): Json<Value>) -> Result<Json<Value>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let edit = Edit::parse(value)?;
    if edit.groups.is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Select at least one EZ Filter group."));
    }
    app.db(move |db| {
        let (supported, fresh, revision, raw, profile, source) = snapshot(db, viewer, id)?;
        if !supported || !fresh || profile.as_deref() != Some(edit.profile.as_str())
            || revision.as_deref() != Some(edit.expected_revision.as_str())
            || source.as_deref().unwrap_or("personal") != edit.scope.name()
        {
            return Err(ApiError(StatusCode::CONFLICT, "EZ Filter editing is unavailable or the rules changed."));
        }
        let plan = raw.as_deref().map(decode_rows).transpose()?
            .and_then(|rows| plan(&rows, &edit.groups))
            .ok_or(ApiError(StatusCode::CONFLICT, "A selected group has unavailable item rules."))?;
        let changed: usize = plan.iter().map(|group| group.changed).sum();
        Ok(Json(json!({"changed":changed,"groups":plan})))
    }).await
}
