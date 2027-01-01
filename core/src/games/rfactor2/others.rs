//! Everybody else on rFactor 2's two pages.
//!
//! The scoring page says who they are and how far round the lap; the
//! telemetry page says where they are. **Both are needed, because the two are
//! not written together**: scoring comes five times a second and telemetry
//! fifty, and the driver's own position is telemetry's. A rival's from
//! scoring would be up to a fifth of a second old beside it — fourteen metres
//! at 250 km/h, which is a car alongside reported as three lengths behind.
//!
//! Le Mans Ultimate keeps the same entries at other places on one page, so
//! this takes the lists and not the pages.

use super::layout::{MAX_VEHICLES, info, scoring_vehicle as sv, vehicle as vt};
use super::reading::gone_since;
use crate::games::around::{Around, Facing, OtherCar};
use crate::games::page::{f64_at, i32_at, ms_of, text_at, u8_at};
use crate::games::reading::Name;

/// The cars other than `player`, the id of the driver's own.
///
/// `scoring` and `telemetry` begin at the first entry of each list, and the
/// counts are the page's own: an entry past its count is left over from
/// another session.
pub fn cars_of(
    (scoring, scored): (&[u8], i32),
    (telemetry, timed): (&[u8], i32),
    player: i32,
    round: Round,
) -> Vec<OtherCar> {
    let count = |said: i32| said.clamp(0, MAX_VEHICLES as i32) as usize;
    let placed: Vec<&[u8; vt::SIZE]> = telemetry
        .as_chunks::<{ vt::SIZE }>()
        .0
        .iter()
        .take(count(timed))
        .collect();
    scoring
        .as_chunks::<{ sv::SIZE }>()
        .0
        .iter()
        .take(count(scored))
        .filter(|car| i32_at(*car, sv::ID) != player && u8_at(*car, sv::IS_PLAYER) == 0)
        .map(|car| {
            let id = i32_at(car, sv::ID);
            let moving = placed.iter().find(|t| i32_at(**t, vt::ID) == id);
            car_of(car, moving.map(|t| t.as_slice()), round)
        })
        .collect()
}

fn car_of(car: &[u8], moving: Option<&[u8]>, round: Round) -> OtherCar {
    let track_length_m = round.length_m;
    let three = |t: &[u8], at: usize| [0, 8, 16].map(|axis| f64_at(t, at + axis) as f32);
    let some_lap = |at: usize| Some(ms_of(f64_at(car, at))).filter(|&ms| ms > 0);
    OtherCar {
        id: i32_at(car, sv::ID),
        name: Name::new(&text_at(car, sv::DRIVER_NAME, 32)),
        // Only ever written into the car's name, in whatever way its author
        // chose.
        number: Name::default(),
        class: Name::new(&text_at(car, sv::VEHICLE_CLASS, 32)),
        place: Some(u8_at(car, sv::PLACE) as i32).filter(|&place| place > 0),
        class_place: None,
        // Negative before the line on an out lap, as the driver's own is.
        track_position: (track_length_m > 0.0).then(|| {
            // Moved on as the driver's own is, or every gap would be wrong by
            // what one of the two had gone.
            let since = moving.map_or(0.0, |t| gone_since(round.scored_at_s, t));
            let place = (f64_at(car, sv::LAP_DIST) + since).rem_euclid(track_length_m);
            (place / track_length_m).clamp(0.0, 1.0) as f32
        }),
        // Exactly the origin is an entry nobody has filled.
        position_m: moving
            .map(|t| super::turned(three(t, vt::POS)))
            .filter(|at| *at != [0.0; 3]),
        speed_kmh: moving.map(|t| {
            let [x, y, z] = three(t, vt::LOCAL_VEL);
            (x * x + y * y + z * z).sqrt() * 3.6
        }),
        laps: Some(
            i16::from_le_bytes([u8_at(car, sv::TOTAL_LAPS), u8_at(car, sv::TOTAL_LAPS + 1)]) as i32,
        ),
        last_lap_ms: some_lap(sv::LAST_LAP_TIME),
        best_lap_ms: some_lap(sv::BEST_LAP_TIME),
        in_pit_lane: Some(u8_at(car, sv::IN_PITS) != 0),
    }
}

/// Which way the driver's car points, out of its own telemetry.
///
/// **The matrix says which side is left**, and both are then turned into the
/// program's axes with everything else — see [`turned`](super::turned).
/// Checked against the recording — the car's velocity turned through it is
/// where the car went, 1.2 m in 20 ms — and against the circuit: down Monza's
/// pit straight and on through the Curva Grande, a right-hander, the course
/// swings towards the side this calls right.
pub fn facing_of(telemetry: &[u8]) -> Option<Facing> {
    let column = |n: usize| -> [f32; 3] {
        std::array::from_fn(|row| f64_at(telemetry, vt::ORIENTATION + row * 24 + n * 8) as f32)
    };
    Facing::new(
        super::turned(column(2).map(|backwards| -backwards)),
        super::turned(column(0)),
    )
}

/// The lap the distances are of, and when the scoring took them.
#[derive(Debug, Clone, Copy)]
pub struct Round {
    pub length_m: f64,
    pub scored_at_s: f64,
}

impl Round {
    pub fn of(info: &[u8]) -> Self {
        Self {
            length_m: f64_at(info, info::LAP_DIST),
            scored_at_s: f64_at(info, info::CURRENT_ET),
        }
    }
}

/// Both of the above.
pub fn around_of(
    scoring: (&[u8], i32),
    telemetry: (&[u8], i32),
    player: &[u8],
    round: Round,
) -> Around {
    Around {
        cars: cars_of(scoring, telemetry, i32_at(player, vt::ID), round),
        facing: facing_of(player),
        beside: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put<const N: usize>(list: &mut [u8], at: usize, bytes: [u8; N]) {
        list[at..at + N].copy_from_slice(&bytes);
    }

    fn lap_of(length_m: f64) -> Round {
        Round {
            length_m,
            scored_at_s: 0.0,
        }
    }

    /// The scoring's place is a fifth of a second old, and the driver's own is
    /// moved on by it.
    #[test]
    fn a_rival_is_moved_on_to_now() {
        let (scoring, mut telemetry) = lists(5);
        for t in 0..5 {
            put(&mut telemetry, t * 1888 + 12, 60.2f64.to_le_bytes());
        }
        let round = Round {
            length_m: 1000.0,
            scored_at_s: 60.0,
        };
        let cars = cars_of((&scoring, 5), (&telemetry, 5), 12, round);
        let car = cars.iter().find(|car| car.id == 13).expect("the fourth");
        let place = car.track_position.expect("a place");
        assert!((place - 0.31).abs() < 1e-5, "{place}");
    }

    /// `count` cars on both lists with ids from 10, the telemetry in the
    /// opposite order, the driver third.
    fn lists(count: usize) -> (Vec<u8>, Vec<u8>) {
        let mut scoring = vec![0u8; MAX_VEHICLES * 584];
        let mut telemetry = vec![0u8; MAX_VEHICLES * 1888];
        for n in 0..count {
            let id = (10 + n as i32).to_le_bytes();
            let s = n * 584;
            put(&mut scoring, s, id);
            put(&mut scoring, s + 4, *b"Driver");
            put(&mut scoring, s + 100, (n as i16).to_le_bytes());
            put(&mut scoring, s + 104, (n as f64 * 100.0).to_le_bytes());
            put(&mut scoring, s + 144, 95.5f64.to_le_bytes());
            put(&mut scoring, s + 168, (-1.0f64).to_le_bytes());
            scoring[s + 196] = u8::from(n == 2);
            scoring[s + 198] = u8::from(n == 1);
            scoring[s + 199] = n as u8 + 1;
            put(&mut scoring, s + 200, *b"LMP2");
            let t = (count - 1 - n) * 1888;
            put(&mut telemetry, t, id);
            put(&mut telemetry, t + 160, (n as f64).to_le_bytes());
            put(&mut telemetry, t + 184 + 16, (-50.0f64).to_le_bytes());
        }
        (scoring, telemetry)
    }

    #[test]
    fn a_full_page_is_every_car_but_the_drivers() {
        let (scoring, telemetry) = lists(MAX_VEHICLES);
        for said in [MAX_VEHICLES as i32, i32::MAX] {
            let cars = cars_of((&scoring, said), (&telemetry, said), 12, lap_of(5000.0));
            assert_eq!(cars.len(), MAX_VEHICLES - 1);
            assert!(cars.iter().all(|car| car.id != 12));
        }
        assert!(cars_of((&scoring, -1), (&telemetry, -1), 12, lap_of(5000.0)).is_empty());
    }

    #[test]
    fn one_car_is_put_together_from_both_lists_by_its_id() {
        let (scoring, telemetry) = lists(5);
        let cars = cars_of((&scoring, 5), (&telemetry, 5), 12, lap_of(1000.0));
        let car = cars.iter().find(|car| car.id == 13).expect("the fourth");
        assert_eq!(car.name.as_str(), "Driver");
        assert_eq!(car.class.as_str(), "LMP2");
        assert_eq!(car.place, Some(4));
        assert_eq!(car.laps, Some(3));
        assert_eq!(car.track_position, Some(0.3));
        assert_eq!(car.position_m, Some([3.0, 0.0, 0.0]));
        assert_eq!(car.speed_kmh, Some(180.0));
        assert_eq!(car.best_lap_ms, Some(95_500));
        assert_eq!(car.last_lap_ms, None, "none yet is not a time");
        assert_eq!(car.in_pit_lane, Some(false));
        assert_eq!(cars[1].in_pit_lane, Some(true));
    }

    /// A car the scoring lists and the telemetry does not has a lap distance
    /// and no place in space — not the place of nobody at the origin.
    #[test]
    fn a_car_only_one_page_has_is_not_at_the_origin() {
        let (scoring, telemetry) = lists(5);
        let cars = cars_of((&scoring, 5), (&telemetry, 0), 12, lap_of(0.0));
        assert_eq!(cars.len(), 4);
        assert!(cars.iter().all(|car| car.position_m.is_none()
            && car.speed_kmh.is_none()
            && car.track_position.is_none()));
    }
}
