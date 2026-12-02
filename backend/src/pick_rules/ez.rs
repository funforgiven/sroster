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

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let catalog = current_catalog(db, viewer, id, true)?;
        let status = catalog.ez_status();
        let Some(raw) = catalog.raw.as_deref().filter(|_| catalog.grouped) else {
            return Ok(Json(json!({"status":status,"fresh":false,"revision":null,"source":catalog.source,"edit_profile":null,"groups":[]})));
        };
        let rows = decode_rows(raw)?;
        let groups: Vec<_> = GROUPS.iter().map(|&group| {
            let matching = rows.iter().filter(|row| row.ez_group == Some(group));
            let count = matching.clone().count();
            let complete = matching.into_iter().all(|row| group.flags().iter().all(|&flag| row.flag(flag).is_some()));
            json!({"key":group,"label":group.label(),"matched":count,"complete":complete,"flags":group.flags()})
        }).collect();
        Ok(Json(json!({"status":status,"fresh":catalog.fresh,"revision":catalog.revision,"source":catalog.source,
            "edit_profile":catalog.edit_profile,"groups":groups})))
    }).await
}

pub async fn preview(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Json(value): Json<Value>) -> Result<Json<Value>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let edit = Edit::parse(value)?;
    if edit.groups.is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Select at least one EZ Filter group."));
    }
    app.db(move |db| {
        let catalog = current_catalog(db, viewer, id, true)?;
        if !catalog.grouped || !catalog.fresh || catalog.edit_profile.as_deref() != Some(edit.profile.as_str())
            || catalog.revision.as_deref() != Some(edit.expected_revision.as_str())
            || catalog.source.as_deref().unwrap_or("personal") != edit.scope.name()
        {
            return Err(ApiError(StatusCode::CONFLICT, "EZ Filter editing is unavailable or the rules changed."));
        }
        let plan = catalog.raw.as_deref().map(decode_rows).transpose()?
            .and_then(|rows| plan(&rows, &edit.groups))
            .ok_or(ApiError(StatusCode::CONFLICT, "A selected group has unavailable item rules."))?;
        let changed: usize = plan.iter().map(|group| group.changed).sum();
        Ok(Json(json!({"changed":changed,"groups":plan})))
    }).await
}
