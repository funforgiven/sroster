use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::telemetry::label;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedArea {
    name: String,
    enabled: bool,
    region: Option<u16>,
    x: Option<f64>,
    y: Option<f64>,
    z: Option<f64>,
    radius: Option<f64>,
    pick_radius: Option<f64>,
    has_script: Option<bool>,
}

pub(super) fn valid(areas: &[SavedArea]) -> bool {
    if areas.len() > 128 {
        return false;
    }
    let mut names = BTreeSet::new();
    areas.iter().all(|area| {
        label(&area.name, 120)
            && names.insert(area.name.as_str())
            && [area.x, area.y, area.z].into_iter().flatten().all(|n| n.abs() <= 1e6)
            && [area.radius, area.pick_radius].into_iter().flatten().all(|n| (0.0..=1e16).contains(&n))
    })
}
