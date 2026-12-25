//! The force a wheel was sent over a lap, and how much of it never arrived.
//!
//! **A wheel at its limit feels strong and not wrong**, which is why nobody
//! notices it: every force past the ceiling arrives as the same force, and
//! what the front tyres were saying there is gone. So it is measured over a
//! whole lap: how much of it was at the ceiling, in which corners, and how
//! much less gain would have let it through.
//!
//! # How much less
//!
//! A gain multiplies everything it lets through, so where the game publishes
//! the force it *asked* for, past one as well as under it, the change that
//! brings the lap under the ceiling is a division. Where a game stops
//! publishing at one there is no knowing how far past it the force went, and
//! [`Lap::lower_by`] is `None` rather than a guess. It is a share of the gain
//! the driver has and never a setting: the setting itself is in software this
//! program does not read.

use crate::analyzer::TelemetryPoint;
use crate::corners::Corner;
use crate::i18n::{Translate, tr_fmt};

/// Where a force counts as cut. The ceiling is one; a signal held a hair under
/// it is the same signal.
pub const CEILING: f32 = 0.98;
/// The share of the driving at the ceiling that is too much. Under it are the
/// kerbs and the one big compression a lap has, which every setting cuts.
pub const TOO_OFTEN: f32 = 0.05;
/// What may stay over the ceiling once the gain is lowered, as a share of the
/// lap. Bringing the single hardest hit under it would cost the feel of all
/// the rest.
const LEFT_OVER: f32 = 0.01;
/// A step longer than this is a hole in the recording and not driving, ms.
const HOLE_MS: i32 = 500;

/// Whether one reading of the force is at the ceiling.
pub fn is_cut(force: f32) -> bool {
    force.abs() > CEILING
}

/// Where on the lap the force was cut.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// The corner it happened in, by its number on this lap. `None` between
    /// corners.
    pub corner: Option<usize>,
    /// How far round the lap the hardest of it was, 0 to 1.
    pub at: f32,
    pub ms: i32,
    /// The hardest force there, where 1 is the ceiling.
    pub peak: f32,
}

/// One lap of force.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lap {
    /// The share of the lap's time spent at the ceiling, 0 to 1.
    pub share: f32,
    pub ms: i32,
    /// The hardest force of the lap, where 1 is the ceiling.
    pub peak: f32,
    /// How many per cent less gain lets the lap through. `None` where nothing
    /// needs changing, and where the game does not say how far over it went.
    pub lower_by: Option<u32>,
    /// Where it was cut, the longest first: once per corner.
    pub places: Vec<Place>,
}

impl Lap {
    /// The force over a lap, or nothing where nobody measured one: a lap saved
    /// before the channel was kept, or a game that publishes no force.
    pub fn of(trace: &[TelemetryPoint], corners: &[Corner]) -> Option<Self> {
        let mut found = Self::default();
        let mut whole = 0;
        let mut forces: Vec<(f32, i32)> = Vec::with_capacity(trace.len());
        for pair in trace.windows(2) {
            let (one, next) = (&pair[0], &pair[1]);
            let ms = next.time_ms - one.time_ms;
            if !one.detail.measured || !(1..=HOLE_MS).contains(&ms) {
                continue;
            }
            let force = one.detail.force_feedback.abs();
            if !force.is_finite() {
                continue;
            }
            whole += ms;
            found.peak = found.peak.max(force);
            forces.push((force, ms));
            if is_cut(force) {
                found.ms += ms;
                found.add(one.distance, force, ms, corners);
            }
        }
        // Not one reading above nothing is a game that does not say.
        if whole == 0 || found.peak <= 0.0 {
            return None;
        }
        found.share = found.ms as f32 / whole as f32;
        found
            .places
            .sort_by_key(|place| std::cmp::Reverse(place.ms));
        if found.is_too_strong() {
            found.lower_by = enough_less(forces, whole);
        }
        Some(found)
    }

    fn add(&mut self, at: f32, force: f32, ms: i32, corners: &[Corner]) {
        let corner = corners
            .iter()
            .find(|one| (one.brake_point.unwrap_or(one.entry)..=one.exit).contains(&at))
            .map(|one| one.number);
        match self.places.iter_mut().find(|one| one.corner == corner) {
            Some(place) => {
                place.ms += ms;
                if force > place.peak {
                    (place.peak, place.at) = (force, at);
                }
            }
            None => self.places.push(Place {
                corner,
                at,
                ms,
                peak: force,
            }),
        }
    }

    /// Whether the gain is too high, by the engineer's own rule.
    pub fn is_too_strong(&self) -> bool {
        self.share > TOO_OFTEN
    }

    /// What to do, in one line.
    pub fn answer(&self, ru: bool) -> String {
        match (self.is_too_strong(), self.lower_by) {
            (true, Some(percent)) => tr_fmt(
                "Lower the wheel's gain by {0} %",
                ru,
                &[&percent.to_string()],
            ),
            (true, None) => "Lower the wheel's gain a little".tr(ru).to_string(),
            (false, _) => "The wheel's gain is right".tr(ru).to_string(),
        }
    }

    /// What was measured that says so.
    pub fn why(&self, ru: bool) -> String {
        let share = format!("{:.1}", self.share * 100.0);
        if self.is_too_strong() {
            return tr_fmt(
                "For {0} % of the lap the wheel was at its limit, and every hard force felt the same",
                ru,
                &[&share],
            );
        }
        if self.ms > 0 {
            return tr_fmt(
                "Only {0} % of the lap was over the limit: the hardest hits, as it should be",
                ru,
                &[&share],
            );
        }
        tr_fmt(
            "Nothing was cut: the strongest force of the lap was {0} % of the limit",
            ru,
            &[&format!("{:.0}", self.peak * 100.0)],
        )
    }

    /// How to know that the change worked. Nothing where there was none.
    pub fn check(&self, ru: bool) -> Option<String> {
        self.is_too_strong().then(|| {
            tr_fmt(
                "Drive a lap and look here again: less than {0} % of it should be at the limit",
                ru,
                &[&format!("{:.0}", TOO_OFTEN * 100.0)],
            )
        })
    }
}

/// How many per cent less gain leaves only [`LEFT_OVER`] of the lap cut.
fn enough_less(mut forces: Vec<(f32, i32)>, whole: i32) -> Option<u32> {
    forces.sort_by(|a, b| b.0.total_cmp(&a.0));
    let allowed = whole as f32 * LEFT_OVER;
    let mut over = 0.0;
    let (force, _) = forces.into_iter().find(|(_, ms)| {
        over += *ms as f32;
        over > allowed
    })?;
    // At one and no further is a game that stops counting there.
    (force > 1.001).then(|| ((1.0 - CEILING / force) * 100.0).ceil() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyzer::Detail;
    use crate::corners::Direction;

    /// A lap of a hundred seconds, a reading every tenth, and this force.
    fn lap(force: impl Fn(f32) -> f32) -> Vec<TelemetryPoint> {
        (0..=1_000)
            .map(|step| {
                let distance = step as f32 / 1_000.0;
                TelemetryPoint {
                    distance,
                    time_ms: step * 100,
                    speed: 150.0,
                    gas: 1.0,
                    brake: 0.0,
                    gear: 4,
                    steer: 0.0,
                    lat_g: 0.0,
                    lon_g: 0.0,
                    slip_avg: 0.0,
                    x: 0.0,
                    y: 0.0,
                    rpms: 0,
                    detail: Detail {
                        measured: true,
                        force_feedback: force(distance),
                        ..Detail::default()
                    },
                }
            })
            .collect()
    }

    fn corner(number: usize, entry: f32, exit: f32) -> Corner {
        Corner {
            number,
            direction: Direction::Left,
            entry,
            apex: (entry + exit) / 2.0,
            exit,
            entry_speed: 200.0,
            min_speed: 100.0,
            exit_speed: 150.0,
            peak_lat_g: 1.5,
            brake_point: None,
            braking: None,
            throttle_point: None,
            throttle_delay_ms: None,
            entry_time_ms: 0,
            exit_time_ms: 0,
        }
    }

    /// A tenth of the lap a quarter over the ceiling: the corner is named, and
    /// the gain asked for is the one that brings it under.
    #[test]
    fn a_wheel_at_its_limit_is_told_by_how_much() {
        let trace = lap(|at| match (0.40..0.50).contains(&at) {
            true => -1.25,
            false => 0.5,
        });
        let corners = [corner(3, 0.1, 0.2), corner(4, 0.39, 0.52)];
        let found = Lap::of(&trace, &corners).expect("measured");
        assert!((found.share - 0.10).abs() < 0.002, "{found:?}");
        assert!(found.is_too_strong());
        assert_eq!(found.places.len(), 1);
        assert_eq!(found.places[0].corner, Some(4));
        let less = found.lower_by.expect("the game says how far over");
        assert_eq!(less, 22);
        assert!(!is_cut(1.25 * (1.0 - less as f32 / 100.0)));
        assert!(found.answer(false).contains("22 %"));
        assert!(found.check(false).is_some());
    }

    /// **A game that stops at one is not asked how far past it went.**
    #[test]
    fn a_signal_that_ends_at_the_ceiling_gives_no_amount() {
        let trace = lap(|at| if at < 0.2 { 1.0 } else { 0.4 });
        let found = Lap::of(&trace, &[]).expect("measured");
        assert!(found.is_too_strong());
        assert_eq!(found.lower_by, None);
        assert_eq!(found.places[0].corner, None);
        assert!(!found.answer(false).contains('%'));
    }

    #[test]
    fn a_few_hard_hits_are_left_alone() {
        let trace = lap(|at| if at < 0.02 { 1.3 } else { 0.4 });
        let found = Lap::of(&trace, &[]).expect("measured");
        assert!(found.ms > 0 && !found.is_too_strong());
        assert_eq!((found.lower_by, found.check(false)), (None, None));
        let gentle = Lap::of(&lap(|_| 0.6), &[]).expect("measured");
        assert!(gentle.places.is_empty());
        assert!(gentle.why(false).contains("60 %"), "{}", gentle.why(false));
    }

    #[test]
    fn a_lap_nobody_measured_has_no_answer() {
        assert_eq!(Lap::of(&lap(|_| 0.0), &[]), None);
        assert_eq!(Lap::of(&[], &[]), None);
        let mut old = lap(|_| 1.2);
        for point in &mut old {
            point.detail = Detail::default();
        }
        assert_eq!(Lap::of(&old, &[]), None);
    }

    /// A pause in the recording is not force held for as long as it lasted.
    #[test]
    fn a_hole_in_the_recording_is_not_counted() {
        let mut trace = lap(|at| if at < 0.001 { 1.2 } else { 0.4 });
        for point in trace.iter_mut().skip(1) {
            point.time_ms += 60_000;
        }
        let found = Lap::of(&trace, &[]).expect("measured");
        assert_eq!(found.ms, 0);
    }
}
