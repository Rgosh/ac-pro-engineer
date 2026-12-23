//! DiRT Rally's packet, in the program's units and conventions.

use crate::games::page::{f32_at, f32s_at, ms_of};
use crate::games::reading::{Car, Fixed, Reading, Session, Status};

/// Sixty-four floats. Some versions add two more after them.
pub const SHORTEST: usize = 256;

const LAP_TIME: usize = 4;
const LAP_DISTANCE: usize = 8;
const DISTANCE: usize = 12;
const POSITION: usize = 16;
const SPEED: usize = 28;
const SUSPENSION: usize = 68;
const THROTTLE: usize = 116;
const BRAKE: usize = 124;
const CLUTCH: usize = 128;
const GEAR: usize = 132;
const G_LATERAL: usize = 136;
const G_LONGITUDINAL: usize = 140;
const LAP: usize = 144;
const RPM: usize = 148;
const RACE_POSITION: usize = 156;
const BRAKE_TEMP: usize = 204;
const TOTAL_LAPS: usize = 240;
const TRACK_LENGTH: usize = 244;
const LAST_LAP: usize = 248;
const MAX_RPM: usize = 252;

/// Codemasters count the rear axle first.
fn ours([rl, rr, fl, fr]: [f32; 4]) -> [f32; 4] {
    [fl, fr, rl, rr]
}

/// Reverse is below zero here and ten in the older games of the family.
fn gear_of(raw: f32) -> i32 {
    match raw.round() as i32 {
        10 => -1,
        gear => gear.max(-1),
    }
}

pub fn reading_of(p: &[u8]) -> Option<Reading> {
    if p.len() < SHORTEST {
        return None;
    }
    let whole = |at: usize| f32_at(p, at).round() as i32;
    let seconds = |at: usize| ms_of(f64::from(f32_at(p, at)));
    // The engine turns are sent in tens.
    let turns = |at: usize| (f32_at(p, at) * 10.0).round() as i32;
    let length = f32_at(p, TRACK_LENGTH);
    let along = f32_at(p, LAP_DISTANCE);
    Some(Reading {
        car: Car {
            speed_kmh: f32_at(p, SPEED) * 3.6,
            rpm: turns(RPM),
            gear: gear_of(f32_at(p, GEAR)),
            throttle: f32_at(p, THROTTLE),
            brake: f32_at(p, BRAKE),
            clutch: f32_at(p, CLUTCH),
            // In g already. The signs are for the first drive to confirm.
            acc_g: [f32_at(p, G_LATERAL), 0.0, f32_at(p, G_LONGITUDINAL)],
            // Millimetres, to metres.
            suspension_travel: ours(f32s_at(p, SUSPENSION)).map(|mm| mm / 1000.0),
            brake_temp_c: ours(f32s_at(p, BRAKE_TEMP)),
            // Steering is a share of full lock with no lock given.
            ..Car::default()
        },
        session: Session {
            status: Status::Live,
            completed_laps: whole(LAP),
            total_laps: whole(TOTAL_LAPS),
            position: whole(RACE_POSITION),
            current_lap_ms: seconds(LAP_TIME),
            last_lap_ms: seconds(LAST_LAP),
            // On a stage this is how much of it is behind, which is what a lap
            // is here.
            track_position: match length > 0.0 {
                true => (along / length).clamp(0.0, 1.0),
                false => 0.0,
            },
            distance_travelled_m: f32_at(p, DISTANCE),
            car_position_m: f32s_at(p, POSITION),
            ..Session::default()
        },
        // Neither the car nor the stage is named; the rev limit is what says
        // that there is a car.
        fixed: Fixed {
            max_rpm: turns(MAX_RPM),
            track_length_m: length,
            ..Fixed::default()
        },
        capabilities: super::CAPABILITIES,
        around: None,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::games::drafts::testing::put;

    pub fn packet() -> Vec<u8> {
        let mut p = vec![0u8; 264];
        for (at, value) in [
            (4, 12.5f32),
            (8, 2500.0),
            (12, 2600.0),
            (16, 1.0),
            (20, 2.0),
            (24, 3.0),
            (28, 25.0),
            (116, 0.5),
            (124, 0.25),
            (128, 0.75),
            (132, 4.0),
            (136, 1.5),
            (140, -0.5),
            (144, 1.0),
            (148, 650.0),
            (156, 2.0),
            (240, 3.0),
            (244, 10_000.0),
            (248, 95.25),
            (252, 800.0),
        ] {
            put(&mut p, at, value);
        }
        for i in 0..4 {
            put(&mut p, 68 + i * 4, (i + 1) as f32 * 1000.0);
            put(&mut p, 204 + i * 4, (i + 1) as f32 * 100.0);
        }
        p
    }

    #[test]
    fn the_car_is_read_in_our_units_and_our_wheel_order() {
        let car = reading_of(&packet()).expect("a reading").car;
        assert_eq!((car.speed_kmh, car.rpm, car.gear), (90.0, 6500, 4));
        assert_eq!((car.throttle, car.brake, car.clutch), (0.5, 0.25, 0.75));
        assert_eq!(car.acc_g, [1.5, 0.0, -0.5]);
        assert_eq!(car.suspension_travel, [3.0, 4.0, 1.0, 2.0]);
        assert_eq!(car.brake_temp_c, [300.0, 400.0, 100.0, 200.0]);
    }

    #[test]
    fn the_stage_is_read() {
        let reading = reading_of(&packet()).expect("a reading");
        let session = reading.session;
        assert_eq!(session.status, Status::Live);
        assert_eq!(
            (session.completed_laps, session.total_laps, session.position),
            (1, 3, 2)
        );
        assert_eq!(
            (session.current_lap_ms, session.last_lap_ms),
            (12_500, 95_250)
        );
        assert_eq!(
            (session.track_position, session.distance_travelled_m),
            (0.25, 2600.0)
        );
        assert_eq!(session.car_position_m, [1.0, 2.0, 3.0]);
        assert_eq!(
            (reading.fixed.max_rpm, reading.fixed.track_length_m),
            (8000, 10_000.0)
        );
        assert!(reading.car_is_loaded());
        assert_eq!(reading.capabilities, super::super::CAPABILITIES);
    }

    #[test]
    fn no_length_is_no_place_on_the_stage() {
        let mut p = packet();
        put(&mut p, 244, 0.0f32);
        assert_eq!(reading_of(&p).expect("read").session.track_position, 0.0);
    }

    #[test]
    fn gears_and_lengths() {
        assert_eq!([-1.0, 0.0, 6.0, 10.0].map(gear_of), [-1, 0, 6, -1]);
        assert!(reading_of(&packet()[..256]).is_some());
        assert_eq!(reading_of(&packet()[..255]), None);
    }
}
