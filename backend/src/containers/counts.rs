use std::{collections::BTreeMap, num::NonZeroU32};

use serde::Serialize;

use super::Slot;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum ItemIdentity<'a> {
    Native(NonZeroU32, Option<&'a str>, Option<u16>),
    UnidentifiedSlot(u16),
}

#[derive(Serialize)]
pub(super) struct Count {
    slots: Vec<u16>,
    quantity_total: String,
    unknown_quantity_places: usize,
}

pub(super) fn summarize(items: &[Slot]) -> Vec<Count> {
    let mut items_by_identity = BTreeMap::<_, Vec<&Slot>>::new();
    for item in items {
        let identity = match item.model {
            Some(model) => ItemIdentity::Native(model, item.code.as_deref(), item.plus),
            None => ItemIdentity::UnidentifiedSlot(item.slot),
        };
        items_by_identity.entry(identity).or_default().push(item);
    }
    let mut groups: Vec<_> = items_by_identity.into_values().map(|mut items| {
        items.sort_unstable_by_key(|item| item.slot);
        let mut quantity = 0_u128;
        let mut unknown_quantity_places = 0;
        for item in &items {
            match item.quantity {
                Some(value) => quantity += u128::from(value),
                None => unknown_quantity_places += 1,
            }
        }
        let display_name = items[0].name.to_lowercase();
        let count = Count {
            slots: items.iter().map(|item| item.slot).collect(),
            quantity_total: quantity.to_string(),
            unknown_quantity_places,
        };
        (quantity, display_name, count)
    }).collect();
    groups.sort_unstable_by(|(left, left_name, left_count), (right, right_name, right_count)| {
        right.cmp(left).then_with(|| left_name.cmp(right_name))
            .then_with(|| left_count.slots[0].cmp(&right_count.slots[0]))
    });
    groups.into_iter().map(|(_, _, count)| count).collect()
}
