//! Where a lap left the road.
//!
//! **A lap marked invalid says that, and not where.** The game counts the
//! wheels off the track at every instant and the trace keeps the count
//! (`Detail::tyres_off`); this turns it into stretches of road, so a map can
//! show the place a lap was thrown away instead of only that it was.

use crate::analyzer::TelemetryPoint;

/// More wheels than this off the track is off it — Assetto Corsa's own rule
/// for a cut: two wheels over the line is on the kerb, three is off.
pub const OFF_AT: u8 = 3;

/// One stretch of road the car left, as fractions of the lap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Excursion {
    pub from: f32,
    pub to: f32,
    /// The most wheels off at once, three or four.
    pub wheels: u8,
}

/// Every stretch of `lap` with at least [`OFF_AT`] wheels off. Nothing for a
/// lap whose samples did not carry the count — "not measured" is not "never
/// left the road", and a map with no marks is the honest picture of both.
pub fn off_track(lap: &[TelemetryPoint]) -> Vec<Excursion> {
    let mut found: Vec<Excursion> = Vec::new();
    let mut open: Option<Excursion> = None;
    for point in lap.iter().filter(|point| point.detail.measured) {
        let wheels = point.detail.tyres_off;
        match (&mut open, wheels >= OFF_AT) {
            (Some(stretch), true) => {
                stretch.to = point.distance;
                stretch.wheels = stretch.wheels.max(wheels);
            }
            (None, true) => {
                open = Some(Excursion {
                    from: point.distance,
                    to: point.distance,
                    wheels,
                });
            }
            (Some(_), false) => found.extend(open.take()),
            (None, false) => {}
        }
    }
    found.extend(open);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyzer::Detail;

    fn at(distance: f32, off: u8, measured: bool) -> TelemetryPoint {
        TelemetryPoint {
            distance,
            time_ms: 0,
            speed: 100.0,
            gas: 1.0,
            brake: 0.0,
            gear: 4,
            steer: 0.0,
            lat_g: 0.0,
            lon_g: 0.0,
            slip_avg: 0.0,
            x: 0.0,
            y: 0.0,
            rpms: 7_000,
            detail: Detail {
                measured,
                tyres_off: off,
                ..Default::default()
            },
        }
    }

    #[test]
    fn two_wheels_over_is_a_kerb_and_three_is_off() {
        let lap: Vec<_> = [0, 2, 2, 0, 3, 4, 3, 0, 0, 4]
            .iter()
            .enumerate()
            .map(|(i, off)| at(i as f32 / 10.0, *off, true))
            .collect();
        let found = off_track(&lap);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((found[0].from, found[0].to, found[0].wheels), (0.4, 0.6, 4));
        assert_eq!((found[1].from, found[1].to), (0.9, 0.9));
    }

    #[test]
    fn a_lap_that_never_carried_the_count_has_nothing_to_say() {
        let lap: Vec<_> = (0..10).map(|i| at(i as f32 / 10.0, 4, false)).collect();
        assert!(off_track(&lap).is_empty());
    }
}
