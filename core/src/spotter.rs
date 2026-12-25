//! The spotter: who is alongside, on which side, and when it is clear again.
//!
//! # Where the answer comes from
//!
//! The driver's position and the other cars', and the two directions the
//! game's reader worked out from the page — forwards and **left**
//! ([`Facing`](crate::games::Facing)). This file never works a side out of a
//! coordinate itself: seen from above, one game's world is another's in a
//! mirror, and a spotter who has that backwards puts a car into somebody.
//! A game that publishes its own answer ([`Beside`]) is taken at its word.
//!
//! # Not chattering
//!
//! Two cars running nose to tail in the next lane cross any one line a dozen
//! times in a straight. So a car is alongside from [`BESIDE_M`] and until
//! [`APART_M`]; a side is called after [`HOLD_MS`] of it, and cleared after
//! [`RELEASE_MS`] without. The two times are not the same on purpose: late to
//! "car left" costs a door, and early to "clear" costs one too.
//!
//! # A faster class
//!
//! Said once a car, when it is within [`FASTER_WITHIN_S`] and has been coming
//! closer. **Faster is measured, not read off a name**: the best lap anybody
//! of that class has done against the best of the driver's own. Where there
//! is no class, no lap time or no gap, nothing is said.

use std::collections::HashMap;

use crate::games::Beside;
use crate::games::reading::{Name, Reading, Status};
use crate::rivals::Picture;

/// Centre to centre along the road, in metres, at which two cars overlap: a
/// car's length.
pub const BESIDE_M: f32 = 5.0;
/// And at which they no longer do.
pub const APART_M: f32 = 6.5;
/// The widest gap across the road that is still alongside: about a lane of
/// air between the doors. Further is another line through the same corner.
const ACROSS_M: f32 = 6.0;
const ACROSS_APART_M: f32 = 7.5;
/// Nearer than this across the road is in front or behind, not beside.
const IN_LINE_M: f32 = 1.0;
/// A car this far above or below is on a bridge.
const ABOVE_M: f32 = 3.0;
/// How long a car has to be there before it is called, in milliseconds.
pub const HOLD_MS: u64 = 120;
/// How long the side has to be empty before it is called clear.
pub const RELEASE_MS: u64 = 450;
/// Slower than this there is nothing to spot: a grid, a pit box, a spin.
const DRIVING_KMH: f32 = 40.0;
/// A car slower than this is parked.
const PARKED_KMH: f32 = 10.0;

/// A faster class is said from this many seconds behind.
pub const FASTER_WITHIN_S: f32 = 3.0;
/// How much of the gap has to have gone since it was first seen, in seconds.
const CAME_CLOSER_S: f32 = 0.3;
/// How much quicker its best lap has to be: two per cent, which is two
/// seconds a lap — more than drivers of one class differ by at the front.
const FASTER_BY: f32 = 0.98;
/// The same car is not said again for this long, and no other for [`BETWEEN_FASTER_MS`].
const SAME_CAR_MS: u64 = 60_000;
const BETWEEN_FASTER_MS: u64 = 15_000;

/// Something for the radio to say now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spotted {
    CarLeft,
    CarRight,
    BothSides,
    /// One of two has gone; the other is still there.
    ClearLeft,
    ClearRight,
    Clear,
    FasterClass {
        class: Name,
        gap_s: f32,
    },
}

/// One side of the car, held and released.
#[derive(Debug, Clone, Copy, Default)]
struct SideOf {
    called: bool,
    /// Since when what is seen differs from what was called.
    since: Option<u64>,
}

impl SideOf {
    fn see(&mut self, there: bool, now: u64) {
        if there == self.called {
            self.since = None;
            return;
        }
        let since = *self.since.get_or_insert(now);
        let wait = if there { HOLD_MS } else { RELEASE_MS };
        if now.saturating_sub(since) >= wait {
            self.called = there;
            self.since = None;
        }
    }
}

/// The spotter's memory between ticks.
#[derive(Debug, Clone, Default)]
pub struct Spotter {
    left: SideOf,
    right: SideOf,
    /// The cars alongside on the last look, and on which side: true is left.
    beside: HashMap<i32, bool>,
    /// The widest gap each car behind has had since it was first seen.
    coming: HashMap<i32, f32>,
    warned: HashMap<i32, u64>,
    warned_last: Option<u64>,
}

impl Spotter {
    /// Whether anybody is alongside, as last called.
    pub fn alongside(&self) -> Beside {
        Beside {
            left: self.left.called,
            right: self.right.called,
        }
    }

    /// One reading, with the gaps worked out from it.
    pub fn update(&mut self, now_ms: u64, reading: &Reading, gaps: &Picture) -> Option<Spotted> {
        let driving = reading.session.status == Status::Live
            && !reading.session.in_pit_lane
            && reading.car.speed_kmh >= DRIVING_KMH
            && reading.around.is_some();
        if !driving {
            // Without a "clear": nobody said it is, and nobody is racing.
            self.left = SideOf::default();
            self.right = SideOf::default();
            self.beside.clear();
            self.coming.clear();
            return None;
        }
        self.beside_now(reading)
            .and_then(|there| self.call(there, now_ms))
            .or_else(|| self.faster_class(now_ms, reading, gaps))
    }

    fn call(&mut self, there: Beside, now: u64) -> Option<Spotted> {
        let was = self.alongside();
        self.left.see(there.left, now);
        self.right.see(there.right, now);
        let is = self.alongside();
        if was == is {
            return None;
        }
        Some(match (is.left, is.right) {
            (true, true) => Spotted::BothSides,
            (false, false) => Spotted::Clear,
            (true, false) if was.left => Spotted::ClearRight,
            (true, false) => Spotted::CarLeft,
            (false, true) if was.right => Spotted::ClearLeft,
            (false, true) => Spotted::CarRight,
        })
    }

    /// Who overlaps the driver's car on this reading, or `None` where the
    /// game does not say enough to know.
    fn beside_now(&mut self, reading: &Reading) -> Option<Beside> {
        let around = reading.around.as_ref()?;
        if around.beside.is_some() {
            return around.beside;
        }
        let facing = around.facing?;
        let here = reading.session.car_position_m;
        if here == [0.0; 3] {
            return None;
        }
        let was = std::mem::take(&mut self.beside);
        for car in &around.cars {
            let parked = car.speed_kmh.is_some_and(|kmh| kmh < PARKED_KMH);
            let Some(there) = car
                .position_m
                .filter(|_| !parked && car.in_pit_lane != Some(true))
            else {
                continue;
            };
            let [along, left, up] = facing.seen_from(here, there);
            let before = was.get(&car.id).copied();
            let (length, width) = match before {
                Some(_) => (APART_M, ACROSS_APART_M),
                None => (BESIDE_M, ACROSS_M),
            };
            if along.abs() > length || left.abs() > width || up.abs() > ABOVE_M {
                continue;
            }
            // Touching, or slipping across the nose: still where it was.
            let side = match left.abs() < IN_LINE_M {
                true => before,
                false => Some(left > 0.0),
            };
            if let Some(side) = side {
                self.beside.insert(car.id, side);
            }
        }
        Some(Beside {
            left: self.beside.values().any(|&left| left),
            right: self.beside.values().any(|&left| !left),
        })
    }

    fn faster_class(&mut self, now: u64, reading: &Reading, gaps: &Picture) -> Option<Spotted> {
        let around = reading.around.as_ref()?;
        self.coming
            .retain(|id, _| gaps.behind.iter().any(|rival| rival.id == *id));
        let best_of = |class: Name| {
            around
                .cars
                .iter()
                .filter(|car| car.class == class)
                .filter_map(|car| car.best_lap_ms)
                .min()
        };
        let own = Some(reading.session.best_lap_ms).filter(|&ms| ms > 0);
        for rival in &gaps.behind {
            let (Some(gap), Some(false)) = (rival.gap_s, rival.same_class) else {
                continue;
            };
            let widest = self.coming.entry(rival.id).or_insert(gap);
            *widest = widest.max(gap);
            let coming = *widest - gap >= CAME_CLOSER_S;
            let rested =
                |last: Option<u64>, wait: u64| last.is_none_or(|at| now.saturating_sub(at) >= wait);
            if gap > FASTER_WITHIN_S
                || !coming
                || !rested(self.warned.get(&rival.id).copied(), SAME_CAR_MS)
                || !rested(self.warned_last, BETWEEN_FASTER_MS)
            {
                continue;
            }
            let ours = match (own, best_of(Name::new(&reading.fixed.car_class))) {
                (Some(mine), Some(theirs)) => Some(mine.min(theirs)),
                (mine, theirs) => mine.or(theirs),
            };
            let faster = best_of(rival.class)
                .zip(ours)
                .is_some_and(|(theirs, ours)| (theirs as f32) < ours as f32 * FASTER_BY);
            if faster {
                // Bounded by the ids a page can hold, and those long past
                // are of no use.
                self.warned
                    .retain(|_, at| now.saturating_sub(*at) < SAME_CAR_MS);
                self.warned.insert(rival.id, now);
                self.warned_last = Some(now);
                return Some(Spotted::FasterClass {
                    class: rival.class,
                    gap_s: gap,
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::{Around, Facing, OtherCar};
    use crate::rivals::Rival;

    const ME: [f32; 3] = [100.0, 10.0, 200.0];

    /// A car at so many metres forwards and to the left, on a car pointing
    /// down +z with left on the side given: the program's own world, and one in
    /// a mirror.
    fn beside(left_is: f32, cars: &[(i32, f32, f32)]) -> Reading {
        let mut reading = Reading::default();
        reading.session.status = Status::Live;
        reading.session.car_position_m = ME;
        reading.car.speed_kmh = 180.0;
        reading.around = Some(Around {
            cars: cars
                .iter()
                .map(|(id, along, left)| OtherCar {
                    id: *id,
                    position_m: Some([ME[0] + left * left_is, ME[1], ME[2] + along]),
                    ..OtherCar::default()
                })
                .collect(),
            facing: Facing::new([0.0, 0.0, 1.0], [left_is, 0.0, 0.0]),
            beside: None,
        });
        reading
    }

    /// The same reading for `ms`, and everything called.
    fn hold(spotter: &mut Spotter, from: &mut u64, ms: u64, reading: &Reading) -> Vec<Spotted> {
        let until = *from + ms;
        let mut said = Vec::new();
        while *from < until {
            said.extend(spotter.update(*from, reading, &Picture::default()));
            *from += 20;
        }
        said
    }

    /// Both sides, in a world where left is −x and in one where it is +x.
    #[test]
    fn left_is_left_in_either_world() {
        for left_is in [-1.0, 1.0] {
            let (mut spotter, mut now) = (Spotter::default(), 0);
            let mut see = |cars: &[(i32, f32, f32)]| {
                hold(&mut spotter, &mut now, 1_000, &beside(left_is, cars))
            };
            assert_eq!(see(&[(1, 1.0, 2.5)]), [Spotted::CarLeft]);
            assert_eq!(see(&[(1, 1.0, 2.5), (2, -2.0, -2.5)]), [Spotted::BothSides]);
            assert_eq!(see(&[(2, -2.0, -2.5)]), [Spotted::ClearLeft]);
            assert_eq!(see(&[]), [Spotted::Clear]);
            assert_eq!(see(&[(2, -2.0, -2.5)]), [Spotted::CarRight]);
            assert_eq!(see(&[(1, 0.0, 3.0), (2, 0.0, -3.0)]), [Spotted::BothSides]);
            assert_eq!(see(&[(1, 0.0, 3.0)]), [Spotted::ClearRight]);
        }
    }

    #[test]
    fn a_car_ahead_behind_far_across_or_on_a_bridge_is_not_alongside() {
        let (mut spotter, mut now) = (Spotter::default(), 0);
        for car in [(1, 6.0, 0.5), (1, -8.0, 2.0), (1, 0.0, 9.0), (1, 4.8, 0.2)] {
            let said = hold(&mut spotter, &mut now, 1_000, &beside(1.0, &[car]));
            assert!(said.is_empty(), "{car:?}: {said:?}");
        }
        let mut bridge = beside(1.0, &[(1, 0.0, 2.5)]);
        if let Some(car) = bridge.around.as_mut().and_then(|a| a.cars.first_mut()) {
            car.position_m = car.position_m.map(|[x, y, z]| [x, y + 6.0, z]);
        }
        assert!(hold(&mut spotter, &mut now, 1_000, &bridge).is_empty());
    }

    /// Nose to tail in the next lane, over the line and back ten times a
    /// second: one "car left", and one "clear" when it has really gone.
    #[test]
    fn a_car_on_the_edge_is_called_once() {
        let (mut spotter, mut now) = (Spotter::default(), 0);
        let mut said = Vec::new();
        for n in 0..100 {
            let along = if n % 2 == 0 { 4.6 } else { 5.9 };
            let edge = beside(1.0, &[(1, along, 2.5)]);
            said.extend(hold(&mut spotter, &mut now, 60, &edge));
            // Gone from the page altogether for less than the release.
            let gone = beside(1.0, &[]);
            said.extend(hold(&mut spotter, &mut now, 40, &gone));
        }
        // Never there long enough, or once and for good; not both by turns.
        assert!(said.len() <= 1, "{said:?}");
        let there = beside(1.0, &[(1, 0.0, 2.5)]);
        said.extend(hold(&mut spotter, &mut now, 500, &there));
        assert_eq!(said, [Spotted::CarLeft]);
        let gone = beside(1.0, &[]);
        assert!(hold(&mut spotter, &mut now, RELEASE_MS - 40, &gone).is_empty());
        assert_eq!(hold(&mut spotter, &mut now, 200, &gone), [Spotted::Clear]);
    }

    #[test]
    fn a_flash_of_a_car_is_not_called() {
        let (mut spotter, mut now) = (Spotter::default(), 0);
        let there = beside(1.0, &[(1, 0.0, 2.5)]);
        assert!(hold(&mut spotter, &mut now, HOLD_MS - 40, &there).is_empty());
        assert!(hold(&mut spotter, &mut now, 1_000, &beside(1.0, &[])).is_empty());
    }

    /// The pit lane, a crawl, a pause and a game that does not say which side
    /// is left: silence, and no "clear" for having gone quiet.
    #[test]
    fn it_is_silent_where_there_is_nothing_to_spot() {
        type Change = fn(&mut Reading);
        let changes: [Change; 4] = [
            |r| r.session.in_pit_lane = true,
            |r| r.car.speed_kmh = 20.0,
            |r| r.session.status = Status::Paused,
            |r| r.around = None,
        ];
        for change in changes {
            let (mut spotter, mut now) = (Spotter::default(), 0);
            let mut reading = beside(1.0, &[(1, 0.0, 2.5)]);
            assert_eq!(hold(&mut spotter, &mut now, 500, &reading).len(), 1);
            change(&mut reading);
            assert!(hold(&mut spotter, &mut now, 2_000, &reading).is_empty());
            assert_eq!(spotter.alongside(), Beside::default());
        }
        let mut unknown = beside(1.0, &[(1, 0.0, 2.5)]);
        if let Some(around) = &mut unknown.around {
            around.facing = None;
        }
        let (mut spotter, mut now) = (Spotter::default(), 0);
        assert!(hold(&mut spotter, &mut now, 1_000, &unknown).is_empty());
    }

    #[test]
    fn the_games_own_answer_is_taken_as_it_is() {
        let (mut spotter, mut now) = (Spotter::default(), 0);
        let mut reading = beside(1.0, &[]);
        reading.around = Some(Around {
            beside: Some(Beside {
                left: false,
                right: true,
            }),
            ..Around::default()
        });
        let said = hold(&mut spotter, &mut now, 1_000, &reading);
        assert_eq!(said, [Spotted::CarRight]);
    }

    /// A prototype behind a GT, coming; the same car not coming; one of the
    /// driver's own class; and one whose class has done no lap yet.
    #[test]
    fn a_faster_class_is_said_once_and_only_when_it_is_known_to_be() {
        let run = |class: &str, best: Option<i32>, closing: f32| {
            let mut reading = beside(1.0, &[(1, -60.0, 0.0)]);
            reading.fixed.car_class = "GT3".to_string();
            reading.session.best_lap_ms = 100_000;
            if let Some(car) = reading.around.as_mut().and_then(|a| a.cars.first_mut()) {
                car.class = Name::new(class);
                car.best_lap_ms = best;
            }
            let mut spotter = Spotter::default();
            let mut said = Vec::new();
            for tick in 0..500u64 {
                let gap = (4.0 - closing * tick as f32 * 0.02).max(0.5);
                let gaps = Picture {
                    silence: None,
                    ahead: Vec::new(),
                    behind: vec![Rival {
                        id: 1,
                        name: Name::default(),
                        number: Name::default(),
                        class: Name::new(class),
                        same_class: Some(class == "GT3"),
                        place: None,
                        class_place: None,
                        gap_s: Some(gap),
                        method: None,
                        trend: Default::default(),
                        per_lap_s: None,
                        laps_to_catch: None,
                        laps_ahead: None,
                    }],
                };
                said.extend(spotter.update(tick * 20, &reading, &gaps));
            }
            said
        };
        let said = run("LMP2", Some(90_000), 0.5);
        assert!(
            matches!(said[..], [Spotted::FasterClass { class, gap_s }]
                if class.as_str() == "LMP2" && gap_s <= FASTER_WITHIN_S),
            "{said:?}"
        );
        assert!(run("LMP2", Some(90_000), 0.0).is_empty(), "not coming");
        assert!(run("GT3", Some(90_000), 0.5).is_empty(), "the same class");
        assert!(run("GT4", Some(110_000), 0.5).is_empty(), "a slower one");
        assert!(run("LMP2", None, 0.5).is_empty(), "no lap to know by");
    }
}
