use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Rule;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Category {
    Gold, Wearable, Potion, Alchemy, Pet, Quest, Event, Trade, ForgottenWorld, Other,
    Weapons, Shields, Armor, Accessories,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Subcategory {
    ChArmor, ChHeavy, ChLight, ChClothes, EuArmor, EuHeavy, EuLight, EuClothes,
    ChWeapon, Sword, Blade, Bow, Spear, Glaive, ChShield, ChJewelry,
    EuWeapon, OneHandSword, TwoHandSword, Dagger, Axe, Staff, Harp, ClericRod,
    Crossbow, WarlockRod, EuShield, EuJewelry, Avatar, WearableTrade, JobSet, Rare, Devil,
    Hp, Mp, Grains, Vigor, Universal, Purification, Abnormal, RecoveryKit, PetPotion,
    Elixir, Material, Element, Tablet, Stone, Recipe, Schematics,
    Scroll, Equipment, Buff, Job, EventItems, Goods, Suit, Teleport, Talisman, Mall,
}

#[derive(Clone, Copy, Deserialize, Serialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub(super) enum Gender { Male, Female }

use Category::*;
use Subcategory::*;

type CategoryChoice = (Category, &'static str, &'static [(Subcategory, &'static str)]);
const POTIONS: &[(Subcategory, &str)] = &[(Hp, "HP"), (Mp, "MP"), (Grains, "Grains"), (Vigor, "Vigor"),
    (Universal, "Universal"), (Purification, "Purification"), (Abnormal, "Abnormal"),
    (RecoveryKit, "Recovery Kit"), (PetPotion, "Pet")];

const ADVANCED: &[CategoryChoice] = &[
    (Gold, "Gold", &[]),
    (Wearable, "Wearable", &[
        (ChArmor, "CH Armor"), (ChHeavy, "CH Heavy"), (ChLight, "CH Light"), (ChClothes, "CH Clothes"),
        (EuArmor, "EU Armor"), (EuHeavy, "EU Heavy"), (EuLight, "EU Light"), (EuClothes, "EU Clothes"),
        (ChWeapon, "CH Weapon"), (Sword, "Sword"), (Blade, "Blade"), (Bow, "Bow"),
        (Spear, "Spear"), (Glaive, "Glaive"), (ChShield, "CH Shield"), (ChJewelry, "CH Jewelry"),
        (EuWeapon, "EU Weapon"), (OneHandSword, "1H Sword"), (TwoHandSword, "2H Sword"),
        (Dagger, "Dagger"), (Axe, "Axe"), (Staff, "2H Staff"), (Harp, "Harp"), (ClericRod, "Cleric Rod"),
        (Crossbow, "Crossbow"), (WarlockRod, "Warlock Rod"), (EuShield, "EU Shield"), (EuJewelry, "EU Jewelry"),
        (Avatar, "Avatar"), (WearableTrade, "Trade"), (JobSet, "Job Set"), (Rare, "Rare"), (Devil, "Devil"),
    ]),
    (Potion, "Potion", POTIONS),
    (Alchemy, "Alchemy", &[(Elixir, "Elixir"), (Material, "Material"), (Element, "Element"),
        (Tablet, "Tablet"), (Stone, "Stone"), (Recipe, "Recipe"), (Schematics, "Schematics")]),
    (Pet, "Pet", &[(Scroll, "Scroll"), (Equipment, "Equipment"), (PetPotion, "Potion"), (Buff, "Buff")]),
    (Quest, "Quest", &[(Job, "Job")]),
    (Event, "Event", &[(EventItems, "Items")]),
    (Trade, "Trade", &[(Goods, "Goods"), (Suit, "Suit")]),
    (ForgottenWorld, "Forgotten World", &[(Teleport, "Teleport"), (Talisman, "Talisman")]),
    (Other, "Other", &[(Mall, "Mall")]),
];

const LEGACY: &[CategoryChoice] = &[
    (Weapons, "Weapons", &[]), (Shields, "Shields", &[]),
    (Armor, "Armor", &[]), (Accessories, "Accessories", &[]), (Other, "Other items", &[]),
];

pub(super) fn supported(category: Category, subcategory: Option<Subcategory>, advanced: bool) -> bool {
    let definitions = if advanced { ADVANCED } else { LEGACY };
    definitions.iter().chain(LEGACY.iter()).any(|(key, _, allowed)| {
        *key == category && subcategory.is_none_or(|value| allowed.iter().any(|(sub, _)| *sub == value))
    })
}

pub(super) fn requires_subcategory(category: Category) -> bool {
    matches!(category, Trade | ForgottenWorld)
}

pub(super) fn options(rows: &[Rule], advanced: bool) -> Value {
    let mut degrees = BTreeSet::new();
    let mut genders = BTreeSet::new();
    if advanced {
        for row in rows {
            let (degree, gender) = wearable_metadata(row);
            degrees.extend(degree);
            genders.extend(gender);
        }
    }
    let categories: Vec<_> = (if advanced { ADVANCED } else { LEGACY }).iter().map(|&(key, label, subcategories)| {
        let subcategories: Vec<_> = subcategories.iter().map(|&(key, label)| json!({"key":key,"label":label})).collect();
        json!({"key":key,"label":label,"subcategories":subcategories,"requires_subcategory":requires_subcategory(key)})
    }).collect();
    json!({"categories":categories,"degrees":degrees,"genders":genders})
}

fn types(row: &Rule) -> (u8, u8, u8) {
    (row.tid1.unwrap_or_default(), row.tid2.unwrap_or_default(), row.tid3.unwrap_or(u8::MAX))
}

fn legacy_category(row: &Rule) -> Category {
    match types(row) {
        (1, 6, _) => Weapons,
        (1, 4, _) => Shields,
        (1, 1..=3 | 9..=11, _) => Armor,
        (1, 5 | 12, _) => Accessories,
        _ => Other,
    }
}

fn wearable_metadata(row: &Rule) -> (Option<u8>, Option<Gender>) {
    let code = row.code.as_deref().unwrap_or_default();
    let Some(body) = code.strip_prefix("ITEM_EVENT_").or_else(|| code.strip_prefix("ITEM_")) else {
        return (None, None);
    };
    let mut parts = body.split('_');
    let race = parts.next();
    let kind = parts.next();
    let family = match types(row) {
        (1, 1, _) => Some(("CH", "CLOTHES")), (1, 2, _) => Some(("CH", "LIGHT")),
        (1, 3, _) => Some(("CH", "HEAVY")), (1, 9, _) => Some(("EU", "CLOTHES")),
        (1, 10, _) => Some(("EU", "LIGHT")), (1, 11, _) => Some(("EU", "HEAVY")),
        _ => None,
    };
    let (degree, gender) = if let Some((expected_race, expected_kind)) = family {
        let gender = match kind { Some("M") => Some(Gender::Male), Some("W") => Some(Gender::Female), _ => None };
        if race != Some(expected_race) || gender.is_none() || parts.next() != Some(expected_kind) {
            return (None, None);
        }
        (parts.next(), gender)
    } else {
        let expected = match types(row) {
            (1, 4, 1) => ("CH", "SHIELD"), (1, 4, 2) => ("EU", "SHIELD"),
            (1, 5, 1) => ("CH", "EARRING"), (1, 5, 2) => ("CH", "NECKLACE"), (1, 5, 3) => ("CH", "RING"),
            (1, 12, 1) => ("EU", "EARRING"), (1, 12, 2) => ("EU", "NECKLACE"), (1, 12, 3) => ("EU", "RING"),
            (1, 6, 2) => ("CH", "SWORD"), (1, 6, 3) => ("CH", "BLADE"), (1, 6, 4) => ("CH", "SPEAR"),
            (1, 6, 5) => ("CH", "TBLADE"), (1, 6, 6) => ("CH", "BOW"), (1, 6, 7) => ("EU", "SWORD"),
            (1, 6, 8) => ("EU", "TSWORD"), (1, 6, 9) => ("EU", "AXE"), (1, 6, 10) => ("EU", "DARKSTAFF"),
            (1, 6, 11) => ("EU", "TSTAFF"), (1, 6, 12) => ("EU", "CROSSBOW"),
            (1, 6, 13) => ("EU", "DAGGER"), (1, 6, 14) => ("EU", "HARP"), (1, 6, 15) => ("EU", "STAFF"),
            _ => return (None, None),
        };
        if race.zip(kind) != Some(expected) { return (None, None); }
        (parts.next(), None)
    };
    let degree = degree.filter(|part| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|part| part.parse::<u8>().ok()).filter(|value| (1..=30).contains(value));
    (degree, gender)
}

pub(super) fn matches(row: &Rule, category: Category, subcategory: Option<Subcategory>,
    degree: Option<u8>, gender: Option<Gender>, advanced: bool) -> bool {
    if !advanced || matches!(category, Weapons | Shields | Armor | Accessories) {
        return legacy_category(row) == category;
    }
    let kind = types(row);
    let code = row.code.as_deref().unwrap_or_default();
    if category == Wearable && (degree.is_some() || gender.is_some()) {
        let (saved_degree, saved_gender) = wearable_metadata(row);
        if degree.is_some_and(|value| saved_degree != Some(value)) || gender.is_some_and(|value| saved_gender != Some(value)) {
            return false;
        }
    }
    match subcategory {
        Some(value) => matches_subcategory(row, kind, code, value),
        None => match category {
            Gold => kind == (3, 5, 0) || (kind == (3, 3, 1) && code == "ITEM_ETC_GOLDENGLOW"),
            Wearable => matches!(kind, (1, 1..=6 | 9..=14, _)) || matches_subcategory(row, kind, code, WearableTrade),
            Potion => POTIONS.iter().any(|&(sub, _)| matches_subcategory(row, kind, code, sub)),
            Alchemy => matches!(kind, (3, 10 | 11, _)),
            Pet => kind.0 == 2 && kind.1 == 1 || matches_subcategory(row, kind, code, PetPotion)
                || matches_subcategory(row, kind, code, Buff),
            Quest => matches!(kind, (3, 9, 0)) && code.starts_with("ITEM_Q"),
            Event => code.starts_with("ITEM_EVENT_"),
            Trade => matches_subcategory(row, kind, code, Goods),
            ForgottenWorld => matches_subcategory(row, kind, code, Teleport),
            Other => [Gold, Wearable, Potion, Alchemy, Pet, Quest, Event].into_iter()
                .all(|group| !matches(row, group, None, None, None, true))
                && ![Goods, Talisman, Teleport].into_iter().any(|sub| matches_subcategory(row, kind, code, sub)),
            _ => unreachable!("legacy categories handled above"),
        },
    }
}

fn matches_subcategory(row: &Rule, kind: (u8, u8, u8), code: &str, subcategory: Subcategory) -> bool {
    match subcategory {
        ChArmor => matches!(kind, (1, 1..=3, _)), ChClothes => matches!(kind, (1, 1, _)),
        ChLight => matches!(kind, (1, 2, _)), ChHeavy => matches!(kind, (1, 3, _)),
        EuArmor => matches!(kind, (1, 9..=11, _)), EuClothes => matches!(kind, (1, 9, _)),
        EuLight => matches!(kind, (1, 10, _)), EuHeavy => matches!(kind, (1, 11, _)),
        ChShield => kind == (1, 4, 1), EuShield => kind == (1, 4, 2),
        ChJewelry => matches!(kind, (1, 5, _)), EuJewelry => matches!(kind, (1, 12, _)),
        ChWeapon => matches!(kind, (1, 6, 2..=6)), EuWeapon => matches!(kind, (1, 6, 7..=15)),
        Sword => kind == (1, 6, 2), Blade => kind == (1, 6, 3), Spear => kind == (1, 6, 4),
        Glaive => kind == (1, 6, 5), Bow => kind == (1, 6, 6), OneHandSword => kind == (1, 6, 7),
        TwoHandSword => kind == (1, 6, 8), Axe => kind == (1, 6, 9), WarlockRod => kind == (1, 6, 10),
        Staff => kind == (1, 6, 11), Crossbow => kind == (1, 6, 12), Dagger => kind == (1, 6, 13),
        Harp => kind == (1, 6, 14), ClericRod => kind == (1, 6, 15),
        Avatar => matches!(kind, (1, 13, _)), WearableTrade | Suit => matches!(kind, (1, 7, 1..=3 | 6 | 7)),
        JobSet => kind.0 == 1 && code.starts_with("ITEM_") && code.contains("_JOB_SET_"),
        Rare => kind.0 == 1 && row.rare == Some(true),
        Devil => kind == (1, 14, 1) && row.name.as_deref() != Some(code),
        Hp => (kind == (3, 1, 1) && code.starts_with("ITEM_ETC_HP_POTION_")) || kind == (3, 1, 4),
        Mp => kind == (3, 1, 2) && code.starts_with("ITEM_ETC_MP_POTION_"),
        Grains => matches!(kind, (3, 1, 1..=3)) && code.starts_with("ITEM_ETC_") && code.contains("_SPOTION_"),
        Vigor => kind == (3, 1, 3) && code.starts_with("ITEM_ETC_ALL_POTION_"),
        Universal => kind == (3, 2, 6) && code.starts_with("ITEM_ETC_CURE_ALL_"),
        Purification => kind == (3, 2, 1) && code.starts_with("ITEM_ETC_CURE_RANDOM_"),
        Abnormal => kind == (3, 2, 8) && code.starts_with("ITEM_ETC_CURE_"),
        RecoveryKit => kind == (3, 1, 4),
        PetPotion => matches!(kind, (3, 1, 4 | 6 | 9) | (3, 2, 7)),
        Elixir => matches!(kind, (3, 10, 1 | 4)),
        Material => kind == (3, 11, 4),
        Element => kind == (3, 11, 5) && !code.starts_with("ITEM_MALL_DSTAB_ELEMENT_"),
        Tablet => kind == (3, 11, 3) && (code.contains("TABLET_") || code.starts_with("ITEM_MALL_DSTAB_")),
        Stone => matches!(kind, (3, 11, 1 | 2 | 7)),
        Recipe => matches!(kind, (3, 11, _)) && code.starts_with("ITEM_ETC_ARCHEMY_RECIPE_"),
        Schematics => kind.0 == 3 && code.starts_with("ITEM_") && code.contains("_SCHEMATIC_"),
        Scroll => matches!(kind, (2, 1, 1 | 2)) && code.ends_with("_SCROLL"),
        Equipment => kind.0 == 1 && code.starts_with("ITEM_COS_") && code.contains("_EQUIP_"),
        Buff => kind.0 == 3 && code.starts_with("ITEM_COS_P_BUFF_"),
        Job => kind == (3, 9, 0) && code.starts_with("ITEM_QNO_TRADE_"),
        EventItems => code.strip_prefix("ITEM_ETC_E").is_some_and(|stem| {
            let Some((date, _)) = stem.split_once('_') else { return false };
            date.len() == 6 && date.bytes().all(|byte| byte.is_ascii_digit())
        }),
        Goods => matches!(kind, (3, 8, 1 | 2)) && code.starts_with("ITEM_ETC_TRADE_"),
        Teleport => kind == (3, 12, 7) && code.starts_with("ITEM_ETC_TELEPORT_HOLE_"),
        Talisman => kind == (3, 12, 5) && code.starts_with("ITEM_TALISMAN_"),
        Mall => code.starts_with("ITEM_MALL_") || code.starts_with("ITEM_PRE_MALL_"),
    }
}
