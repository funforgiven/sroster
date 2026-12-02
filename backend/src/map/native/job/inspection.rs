use serde::Deserialize;

use super::{Dataset, Destination, Pending, PortalCrossing, gate_point, routes};

#[derive(Deserialize)]
pub(super) struct Route {
    start: Destination,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Station {
    code: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Step {
    Walk {
        point: Destination,
    },
    Teleport {
        source: Station,
        destination: Station,
        arrival: Destination,
    },
    WalkOn {
        source: Station,
        destination: Station,
        approach: Destination,
        trigger: Destination,
        arrival: Destination,
    },
}

fn observed_point(dataset: &Dataset, coord: &Destination, line: usize) -> Option<routes::Point> {
    if !gate_point(coord) || !dataset.supports_region(coord.region) {
        return None;
    }
    Some(routes::Point::inspected(line, coord.region, coord.x, coord.y, coord.z?))
}

impl Route {
    pub(super) fn checked_preview(self, dataset: &Dataset, job: &Pending) -> Option<routes::Preview> {
        if self.steps.len() >= 1024 {
            return None;
        }
        let mut leg = vec![observed_point(dataset, &self.start, 1)?];
        let mut area = self.start.cave_region();
        let mut legs = Vec::new();
        let mut teleports = Vec::new();
        let mut fares = Vec::new();
        for (index, step) in self.steps.into_iter().enumerate() {
            let line = index + 2;
            let (source, destination, arrival, crossing) = match step {
                Step::Walk { point } => {
                    if point.cave_region() != area {
                        return None;
                    }
                    leg.push(observed_point(dataset, &point, line)?);
                    continue;
                }
                Step::Teleport { source, destination, arrival } =>
                    (source, destination, arrival, None),
                Step::WalkOn { source, destination, approach, trigger, arrival } =>
                    (source, destination, arrival, Some(PortalCrossing { approach, trigger, rim: None })),
            };
            let before = leg.last()?;
            let after = observed_point(dataset, &arrival, line)?;
            let (fare, trigger) = if let Some(crossing) = crossing {
                let fare = dataset.walk_on_fare(&source.code, &destination.code, before, &after, &crossing, &job.travel)?;
                (fare, Some(observed_point(dataset, &crossing.trigger, line)?))
            } else {
                (dataset.regional_fare(&source.code, &destination.code, before, &after, &job.travel)?, None)
            };
            let step = routes::TeleportStep::new(line, source.code, destination.code);
            teleports.push(match trigger {
                Some(trigger) => step.with_walk_on(trigger, after.clone()),
                None => step,
            });
            fares.push(Some(fare));
            legs.push(std::mem::replace(&mut leg, vec![after]));
            area = arrival.cave_region();
        }
        legs.push(leg);
        let quote = routes::FareQuote { at: job.dispatched, fares,
            walk_on_steps: Vec::new(), recorded_itinerary: None };
        let source = routes::FareSource::Calculation(job.id.parse().ok()?);
        let result = routes::Preview::inspected(legs, teleports, &quote, source)?;
        result.matches_regional_itinerary(job.start.regional_position(),
            job.stops.iter().map(Destination::regional_position), job.destination.regional_position(),
            |region| dataset.supports_region(region)).then_some(result)
    }
}
