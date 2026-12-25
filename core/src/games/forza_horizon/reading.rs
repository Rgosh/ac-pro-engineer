//! Forza Horizon's packet, in the program's units and conventions.

use crate::games::page::{G, f32_at, f32s_at, i32_at, ms_of, u8_at};
use crate::games::reading::{Car, Fixed, Reading, Session, Status};

pub const PACKET: usize = 324;

const IS_RACE_ON: usize = 0;
const MAX_RPM: usize = 8;
const RPM: usize = 16;
const ACCELERATION: usize = 20;
const VELOCITY: usize = 32;
const SUSPENSION_TRAVEL: usize = 196;
const CAR_ORDINAL: usize = 212;
// Past here is the dashboard block, twelve bytes later than in Motorsport 7.
const POSITION: usize = 244;
const SPEED: usize = 256;
const TYRE_TEMP: usize = 268;
const DISTANCE: usize = 292;
const BEST_LAP: usize = 296;
const LAST_LAP: usize = 300;
const CURRENT_LAP: usize = 304;
const LAP_NUMBER: usize = 312;
const RACE_POSITION: usize = 314;
const THROTTLE: usize = 315;
const BRAKE: usize = 316;
const CLUTCH: usize = 317;
const GEAR: usize = 319;

/// Reverse is 0 and neutral is one past the tenth gear.
fn gear_of(raw: u8) -> i32 {
    match raw {
        0 => -1,
        11 => 0,
        forward => i32::from(forward),
    }
}

/// Fahrenheit, whatever the driver's own units are. Zero is a packet nobody
/// has filled and not a tyre at -18 °C.
fn celsius(fahrenheit: f32) -> f32 {
    match fahrenheit > 0.0 {
        true => (fahrenheit - 32.0) / 1.8,
        false => 0.0,
    }
}

pub fn reading_of(p: &[u8]) -> Option<Reading> {
    if p.len() != PACKET {
        return None;
    }
    // In a menu every field is zero, the car's number too.
    let ordinal = i32_at(p, CAR_ORDINAL);
    let driving = i32_at(p, IS_RACE_ON) != 0;
    let pedal = |at: usize| f32::from(u8_at(p, at)) / 255.0;
    let seconds = |at: usize| ms_of(f64::from(f32_at(p, at)));
    // The game's axes are right, up and forwards, the car's and the world's
    // alike, which is a mirror of ours: the side is turned in the one and the
    // north in the other. **Worked out from the packet's description**, and
    // not yet seen beside the game.
    let [right, up, forward] = f32s_at::<3>(p, ACCELERATION).map(|a| a / G);
    let [slides_right, rises, rolls] = f32s_at::<3>(p, VELOCITY);
    let [east, height, north] = f32s_at::<3>(p, POSITION);
    Some(Reading {
        car: Car {
            speed_kmh: f32_at(p, SPEED) * 3.6,
            rpm: f32_at(p, RPM).round() as i32,
            gear: gear_of(u8_at(p, GEAR)),
            throttle: pedal(THROTTLE),
            brake: pedal(BRAKE),
            clutch: pedal(CLUTCH),
            acc_g: [-right, up, forward],
            local_velocity_ms: [-slides_right, rises, rolls],
            suspension_travel: f32s_at(p, SUSPENSION_TRAVEL),
            tyre_core_temp_c: f32s_at::<4>(p, TYRE_TEMP).map(celsius),
            // Steering is a share of full lock with no lock given, fuel a
            // share of a tank with no size given, and slip is normalised to
            // the tyre's limit: none of the three is the unit asked for here.
            ..Car::default()
        },
        session: Session {
            status: match driving {
                true => Status::Live,
                false => Status::Off,
            },
            completed_laps: i32::from(u8_at(p, LAP_NUMBER))
                + i32::from(u8_at(p, LAP_NUMBER + 1)) * 256,
            position: i32::from(u8_at(p, RACE_POSITION)),
            current_lap_ms: seconds(CURRENT_LAP),
            last_lap_ms: seconds(LAST_LAP),
            best_lap_ms: seconds(BEST_LAP),
            distance_travelled_m: f32_at(p, DISTANCE),
            car_position_m: [east, height, -north],
            ..Session::default()
        },
        fixed: Fixed {
            car_model: match ordinal {
                0 => String::new(),
                number => format!("Car {number}"),
            },
            max_rpm: f32_at(p, MAX_RPM).round() as i32,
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
        let mut p = vec![0u8; PACKET];
        p[0] = 1;
        put(&mut p, 8, 7999.7f32);
        put(&mut p, 16, 5400.2f32);
        for i in 0..3 {
            put(&mut p, 20 + i * 4, (i + 1) as f32 * G);
            put(&mut p, 32 + i * 4, (i + 4) as f32);
            put(&mut p, 244 + i * 4, (i + 7) as f32);
        }
        for i in 0..4 {
            put(&mut p, 196 + i * 4, (i + 1) as f32 / 8.0);
            put(&mut p, 268 + i * 4, 212.0 + 18.0 * i as f32);
        }
        p[212..216].copy_from_slice(&1234i32.to_le_bytes());
        put(&mut p, 256, 50.0f32);
        put(&mut p, 292, 900.0f32);
        put(&mut p, 296, 61.5f32);
        put(&mut p, 300, 62.5f32);
        put(&mut p, 304, 3.25f32);
        p[312..314].copy_from_slice(&258u16.to_le_bytes());
        p[314] = 5;
        p[315] = 255;
        p[316] = 51;
        p[317] = 102;
        p[319] = 3;
        p
    }

    #[test]
    fn the_car_is_read_in_our_units() {
        let car = reading_of(&packet()).expect("a reading").car;
        assert_eq!((car.speed_kmh, car.rpm, car.gear), (180.0, 5400, 3));
        assert_eq!((car.throttle, car.brake, car.clutch), (1.0, 0.2, 0.4));
        assert_eq!(car.acc_g, [-1.0, 2.0, 3.0]);
        assert_eq!(car.local_velocity_ms, [-4.0, 5.0, 6.0]);
        assert_eq!(car.suspension_travel, [0.125, 0.25, 0.375, 0.5]);
        for (read, wanted) in car
            .tyre_core_temp_c
            .iter()
            .zip([100.0, 110.0, 120.0, 130.0])
        {
            assert!((read - wanted).abs() < 1e-3, "{read} and not {wanted}");
        }
    }

    #[test]
    fn the_session_and_the_car_are_named_as_far_as_the_game_names_them() {
        let reading = reading_of(&packet()).expect("a reading");
        let session = reading.session;
        assert_eq!(session.status, Status::Live);
        assert_eq!((session.completed_laps, session.position), (258, 5));
        assert_eq!(
            (
                session.current_lap_ms,
                session.last_lap_ms,
                session.best_lap_ms
            ),
            (3250, 62_500, 61_500)
        );
        assert_eq!(session.distance_travelled_m, 900.0);
        assert_eq!(session.car_position_m, [7.0, 8.0, -9.0]);
        assert_eq!(reading.fixed.car_model, "Car 1234");
        assert_eq!(reading.fixed.max_rpm, 8000);
        assert_eq!(reading.capabilities, super::super::CAPABILITIES);
    }

    #[test]
    fn a_menu_is_no_car_and_not_four_frozen_tyres() {
        let reading = reading_of(&[0; PACKET]).expect("a packet of this game's");
        assert!(!reading.car_is_loaded());
        assert_eq!(reading.session.status, Status::Off);
        assert_eq!(reading.car.tyre_core_temp_c, [0.0; 4]);
    }

    #[test]
    fn gears_and_lengths() {
        assert_eq!([0, 1, 10, 11].map(gear_of), [-1, 1, 10, 0]);
        assert_eq!(reading_of(&[1; 311]), None, "Motorsport 7's");
        assert_eq!(reading_of(&[1; 331]), None, "Motorsport's");
    }
}
