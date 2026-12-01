use serde::Deserialize;

use super::{Dataset, Destination, Pending, PortalCrossing, gate_point, outdoor_region, routes};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Replay {
    crossing: PortalCrossing,
    start: Destination,
    enter: Destination,
    waits: Vec<u32>,
    arrival: Destination,
}

pub(super) fn same_point(a: &Destination, b: &Destination) -> bool {
    a.region == b.region && (a.x - b.x).abs() <= 0.001 && (a.y - b.y).abs() <= 0.001
        && a.z.zip(b.z).is_some_and(|(a, b)| (a - b).abs() <= 0.001)
}

impl Replay {
    pub(super) fn verified_entry(&self, events: &[PortalCrossing], expected: &Destination) -> Option<Destination> {
        let [a, b] = self.crossing.rim.as_ref()?;
        let outside = &self.crossing.approach;
        if ![a, b, &self.start, &self.enter, &self.arrival].into_iter().all(gate_point)
            || [a, b, &self.start, &self.enter].into_iter().any(|point| point.cave_region() != outside.cave_region())
            || !events.iter().any(|event| self.crossing.same_points(event) && event.rim.as_ref()
                .is_some_and(|[first, second]| same_point(a, first) && same_point(b, second)))
            || self.arrival.region != expected.region || (self.arrival.x - expected.x).abs() > 1.001
            || (self.arrival.y - expected.y).abs() > 1.001
            || (self.arrival.z? - expected.z?).abs() > 2.
            || self.waits.len() > 1021 || !self.waits.iter().any(|&ms| ms > 0) {
            return None;
        }
        let cross = |point: &Destination|
            (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x);
        let (start_side, enter_side) = (cross(&self.start), cross(&self.enter));
        if start_side * enter_side >= 0. || start_side * cross(outside) <= 0. {
            return None;
        }
        let motion = start_side / (start_side - enter_side);
        let x = self.start.x + motion * (self.enter.x - self.start.x);
        let y = self.start.y + motion * (self.enter.y - self.start.y);
        let rim = if (b.x - a.x).abs() > (b.y - a.y).abs() {
            (x - a.x) / (b.x - a.x)
        } else {
            (y - a.y) / (b.y - a.y)
        };
        let z = a.z? + rim * (b.z? - a.z?);
        let motion_z = self.start.z? + motion * (self.enter.z? - self.start.z?);
        if !(0.0..=1.0).contains(&rim) || (z - motion_z).abs() > 2. {
            return None;
        }
        let region = outside.cave_region().or_else(|| outdoor_region(x, y))?;
        Some(Destination { region, x, y, z: Some(z) })
    }

    fn matches_motion(&self, approach: &routes::Point, entry: &routes::Point) -> bool {
        matches_point(approach, &self.start) && matches_point(entry, &self.enter)
    }

    fn matches_clip(&self, clip: &routes::WalkOnClip) -> bool {
        clip.waits == self.waits && self.matches_motion(&clip.approach, &clip.entry)
            && matches_point(&clip.arrival, &self.arrival)
    }
}

fn matches_point(point: &routes::Point, recorded: &Destination) -> bool {
    recorded.z.is_some_and(|z| point.matches_recorded(recorded.region, recorded.xy(), z))
}

pub(super) fn verified_steps(
    dataset: &Dataset,
    job: &Pending,
    script: &str,
    steps: Vec<routes::WalkOnLines>,
) -> Option<Vec<(routes::WalkOnStep, routes::TeleportFare)>> {
    if !job.regional || job.mode != super::ANY {
        return steps.is_empty().then(Vec::new);
    }
    if steps.len() > 256 || script.len() > 64 * 1024 || script.lines().count() > 1024 {
        return None;
    }
    let catalog = dataset.cave_teleports.as_ref()?;
    let replays = catalog.quotes.values().flat_map(super::BTreeMap::values)
        .flat_map(|quote| &quote.restriction.replays).collect::<Vec<_>>();
    if replays.is_empty() {
        return steps.is_empty().then(Vec::new);
    }
    let lines: Vec<_> = script.lines().collect();
    let verified = steps.into_iter().map(|step| {
        let clip = step.clip(&lines)?;
        let quote = catalog.link(&step.source, &step.destination, &job.travel)?;
        let entry = quote.restriction.replays.iter().filter(|replay| replay.matches_clip(&clip))
            .find_map(|replay| replay.verified_entry(&quote.crossings, quote.arrival.as_ref()?))?;
        if !dataset.supports_region(entry.region) || !clip.entry.native_region()
            .is_some_and(|region| dataset.supports_region(region)) {
            return None;
        }
        let trigger = routes::Point::inspected(step.entry_line, entry.region, entry.x, entry.y, entry.z?);
        Some((routes::WalkOnStep { lines: step, trigger }, quote.fare.clone()))
    }).collect::<Option<Vec<_>>>()?;
    for (index, window) in lines.windows(2).enumerate() {
        let approach_line = index + 1;
        let entry_line = index + 2;
        let Some(approach) = routes::recorded_walk(window[0], approach_line) else { continue };
        let Some(entry) = routes::recorded_walk(window[1], entry_line) else { continue };
        if replays.iter().any(|clip| clip.matches_motion(&approach, &entry))
            && !verified.iter().any(|(step, _)| step.lines.entry_line == entry_line) {
            return None;
        }
    }
    Some(verified)
}
