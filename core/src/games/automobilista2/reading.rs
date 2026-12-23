//! Automobilista 2's numbers, in the program's units and conventions.

use super::layout::{self as at, participant};
use crate::games::around::{Around, OtherCar};
use crate::games::page::{G, KELVIN, f32_at, f32s_at, i32_at, ms_of, text_at, u8_at, u32_at};
use crate::games::reading::{Car, FL, Fixed, Name, RL, Reading, Session, SessionKind, Status};

/// `CAR_SPEED_LIMITER`.
const LIMITER_FLAG: u32 = 1 << 3;

fn status_of(raw: u32) -> Status {
    match raw {
        2 => Status::Live,
        // Paused, and in the in-game menu with the clock still running.
        3 | 4 => Status::Paused,
        6 | 7 => Status::Replay,
        _ => Status::Off,
    }
}

fn session_kind_of(raw: u32) -> SessionKind {
    match raw {
        1 | 2 => SessionKind::Practice,
        3 => SessionKind::Qualifying,
        // The formation lap is the race's.
        4 | 5 => SessionKind::Race,
        6 => SessionKind::TimeAttack,
        _ => SessionKind::Unknown,
    }
}

/// Grass, gravel, sand and dirt out of the header's terrain list. Kerbs,
/// run-off tarmac and marbles are still the road.
fn off_the_road(terrain: u32) -> bool {
    matches!(terrain, 7 | 8 | 9 | 15 | 16 | 17 | 18 | 27 | 28)
}

fn car_of(p: &[u8], version: u32) -> Car {
    let velocity: [f32; 3] = f32s_at(p, at::LOCAL_VELOCITY);
    let accel: [f32; 3] = f32s_at(p, at::LOCAL_ACCELERATION);
    let wear: [f32; 4] = f32s_at(p, at::TYRE_WEAR);
    let carcass: [f32; 4] = f32s_at(p, at::TYRE_CARCASS_TEMP);
    let terrain: [u32; 4] = std::array::from_fn(|i| u32_at(p, at::TERRAIN + i * 4));

    // Left and right are the car's; which of them is inner depends on the
    // side, as in rFactor 2.
    let left: [f32; 4] = f32s_at(p, at::TREAD_LEFT);
    let right: [f32; 4] = f32s_at(p, at::TREAD_RIGHT);
    let has_tread = version >= at::WITH_TREAD;
    let edge = |inner: bool| -> [f32; 4] {
        std::array::from_fn(|i| {
            let on_left_side = matches!(i, FL | RL);
            match (has_tread, inner == on_left_side) {
                (false, _) => 0.0,
                (true, true) => right[i],
                (true, false) => left[i],
            }
        })
    };
    let ride: [f32; 4] = f32s_at(p, at::RIDE_HEIGHT);
    let setting = |offset: usize| match version >= at::WITH_AIDS {
        true => i32_at(p, offset).max(0),
        false => 0,
    };

    Car {
        speed_kmh: f32_at(p, at::SPEED) * 3.6,
        rpm: f32_at(p, at::RPM).round() as i32,
        gear: i32_at(p, at::GEAR),
        throttle: f32_at(p, at::THROTTLE),
        brake: f32_at(p, at::BRAKE),
        clutch: f32_at(p, at::CLUTCH),
        steer_angle: f32_at(p, at::STEERING),
        fuel_litres: f32_at(p, at::FUEL_LEVEL) * f32_at(p, at::FUEL_CAPACITY),
        // **z backwards**, as this engine's family has it. To be confirmed:
        // braking has to read negative.
        acc_g: [accel[0] / G, accel[1] / G, -accel[2] / G],
        local_velocity_ms: [velocity[0], velocity[1], -velocity[2]],
        tyre_pressure_psi: f32s_at(p, at::TYRE_PRESSURE),
        // Worn, rather than left: 0 is a new tyre here.
        tyre_wear: wear.map(|worn| (1.0 - worn) * 100.0),
        // Zero kelvin is a page nobody has filled, not a very cold tyre.
        tyre_core_temp_c: carcass.map(|k| match k > 0.0 {
            true => k - KELVIN as f32,
            false => 0.0,
        }),
        tyre_temp_inner_c: edge(true),
        tyre_temp_middle_c: match has_tread {
            true => f32s_at(p, at::TREAD_CENTRE),
            false => [0.0; 4],
        },
        tyre_temp_outer_c: edge(false),
        brake_temp_c: f32s_at(p, at::BRAKE_TEMP),
        suspension_travel: f32s_at(p, at::SUSPENSION_TRAVEL),
        ride_height_m: match has_tread {
            true => [(ride[0] + ride[1]) / 200.0, (ride[2] + ride[3]) / 200.0],
            false => [0.0; 2],
        },
        brake_bias: f32_at(p, at::BRAKE_BIAS).max(0.0),
        air_temp_c: f32_at(p, at::AIR_TEMP),
        road_temp_c: f32_at(p, at::TRACK_TEMP),
        tc_level: setting(at::TC_SETTING),
        abs_level: setting(at::ABS_SETTING),
        abs_in_action: if u8_at(p, at::ABS_ACTIVE) != 0 {
            1.0
        } else {
            0.0
        },
        tyres_off_track: terrain.iter().filter(|&&t| off_the_road(t)).count() as i32,
        pit_limiter: u32_at(p, at::CAR_FLAGS) & LIMITER_FLAG != 0,
        // Slip, load, camber and force feedback are not published.
        ..Car::default()
    }
}

/// Everybody but the car being viewed.
///
/// **No side for the spotter to call.** The page has the driver's heading as
/// an angle, and which way it counts — and so which side of it is left — is
/// not written down. Guessed, "car left" is right half the time. To be
/// settled on the first drive.
fn others_of(p: &[u8], viewed: usize, length: f32) -> Around {
    let count = usize::try_from(i32_at(p, at::NUM_PARTICIPANTS)).unwrap_or_default();
    let cars = (0..count.min(at::MAX_PARTICIPANTS))
        .filter(|&n| n != viewed)
        .map(|n| (n, at::PARTICIPANTS + n * participant::SIZE))
        .filter(|&(_, car)| u8_at(p, car + participant::IS_ACTIVE) != 0)
        .map(|(n, car)| OtherCar {
            id: n as i32,
            name: Name::new(&text_at(p, car + participant::NAME, 64)),
            place: Some(i32_at(p, car + participant::RACE_POSITION)).filter(|&place| place > 0),
            track_position: (length > 0.0)
                .then(|| (f32_at(p, car + participant::LAP_DISTANCE) / length).clamp(0.0, 1.0)),
            position_m: Some(f32s_at(p, car + participant::WORLD_POSITION))
                .filter(|at| *at != [0.0; 3]),
            laps: Some(i32_at(p, car + participant::LAPS_COMPLETED).max(0)),
            ..OtherCar::default()
        })
        .collect();
    Around {
        cars,
        facing: None,
        beside: None,
    }
}

/// One tick, or `None` where the page is another version's, or has nobody on
/// it.
pub fn reading_of(p: &[u8]) -> Option<Reading> {
    let version = u32_at(p, at::VERSION);
    // Newer than the newest compared is read as that one: every version so
    // far has only added to the end.
    if version < at::OLDEST {
        return None;
    }
    let viewed = usize::try_from(i32_at(p, at::VIEWED)).ok()?;
    if viewed >= at::MAX_PARTICIPANTS {
        return None;
    }
    let me = at::PARTICIPANTS + viewed * participant::SIZE;

    let length = f32_at(p, at::TRACK_LENGTH);
    let lap_distance = f32_at(p, me + participant::LAP_DISTANCE).max(0.0);
    let completed_laps = u32_at(p, me + participant::LAPS_COMPLETED) as i32;
    let sector = i32_at(p, me + participant::SECTOR).clamp(0, 2);
    // The one before this, and the last where this is the first.
    let finished = (sector as usize + 2) % 3;
    let seconds = |offset: usize| ms_of(f32_at(p, offset) as f64);

    let mut capabilities = super::CAPABILITIES;
    capabilities.tyre_edge_temps = version >= at::WITH_TREAD;
    capabilities.ride_height = version >= at::WITH_TREAD;
    capabilities.aids = version >= at::WITH_AIDS;

    Some(Reading {
        car: car_of(p, version),
        session: Session {
            status: status_of(u32_at(p, at::GAME_STATE)),
            kind: session_kind_of(u32_at(p, at::SESSION_STATE)),
            completed_laps,
            total_laps: u32_at(p, at::LAPS_IN_EVENT) as i32,
            position: u32_at(p, me + participant::RACE_POSITION) as i32,
            current_lap_ms: seconds(at::CURRENT_TIME),
            last_lap_ms: seconds(at::LAST_LAP),
            best_lap_ms: seconds(at::BEST_LAP),
            session_time_left_ms: f32_at(p, at::TIME_REMAINING).max(0.0),
            current_sector: sector,
            last_sector_ms: seconds(at::CURRENT_SECTORS + finished * 4),
            track_position: match length > 0.0 {
                true => (lap_distance / length).clamp(0.0, 1.0),
                false => 0.0,
            },
            distance_travelled_m: completed_laps.max(0) as f32 * length + lap_distance,
            car_position_m: f32s_at(p, me + participant::WORLD_POSITION),
            compound: Name::new(&text_at(p, at::TYRE_COMPOUND, 40)),
            in_pit_lane: u32_at(p, at::PIT_MODE) != 0,
            lap_is_valid: u8_at(p, at::LAP_INVALIDATED) == 0,
            ..Session::default()
        },
        fixed: Fixed {
            car_model: text_at(p, at::CAR_NAME, 64),
            track: text_at(p, at::TRACK, 64),
            track_config: text_at(p, at::TRACK_VARIATION, 64),
            driver_name: text_at(p, me + participant::NAME, 64),
            sector_count: i32_at(p, at::NUM_SECTORS).max(0),
            max_rpm: f32_at(p, at::MAX_RPM).round() as i32,
            max_fuel_litres: f32_at(p, at::FUEL_CAPACITY),
            track_length_m: length,
            car_class: text_at(p, at::CAR_CLASS, 64),
        },
        capabilities,
        around: Some(others_of(p, viewed, length)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(page: &mut [u8], offset: usize, value: f32) {
        page[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn put_u32(page: &mut [u8], offset: usize, value: u32) {
        page[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn a_page(version: u32) -> Vec<u8> {
        let mut p = vec![0u8; at::PAGE.1];
        put_u32(&mut p, at::VERSION, version);
        put_u32(&mut p, at::GAME_STATE, 2);
        put_u32(&mut p, at::SESSION_STATE, 5);
        put_u32(&mut p, at::VIEWED, 1);
        let me = at::PARTICIPANTS + participant::SIZE;
        put(&mut p, me + participant::LAP_DISTANCE, 1000.0);
        put_u32(&mut p, me + participant::LAPS_COMPLETED, 3);
        put_u32(&mut p, me + participant::SECTOR, 1);
        put(&mut p, at::TRACK_LENGTH, 4000.0);
        put(&mut p, at::CURRENT_SECTORS, 31.5);
        put(&mut p, at::FUEL_LEVEL, 0.5);
        put(&mut p, at::FUEL_CAPACITY, 110.0);
        put(&mut p, at::TYRE_WEAR, 0.1);
        for wheel in 0..4 {
            put(&mut p, at::TREAD_LEFT + wheel * 4, 70.0);
            put(&mut p, at::TREAD_RIGHT + wheel * 4, 90.0);
            put(&mut p, at::RIDE_HEIGHT + wheel * 4, 6.0);
        }
        put_u32(&mut p, at::TC_SETTING, 4);
        put_u32(&mut p, at::ABS_SETTING, u32::MAX);
        p
    }

    #[test]
    fn a_racing_car_is_read_in_the_programs_units() {
        let r = reading_of(&a_page(14)).expect("a car");
        assert_eq!(r.session.status, Status::Live);
        assert_eq!(r.session.kind, SessionKind::Race);
        assert_eq!(r.session.track_position, 0.25);
        assert_eq!(r.session.distance_travelled_m, 13_000.0);
        assert_eq!(
            (r.session.current_sector, r.session.last_sector_ms),
            (1, 31_500)
        );
        assert_eq!(r.car.fuel_litres, 55.0);
        assert!((r.car.tyre_wear[0] - 90.0).abs() < 1e-3, "wear counts down");
        assert!((r.car.ride_height_m[0] - 0.06).abs() < 1e-6, "centimetres");
        assert_eq!(r.car.tc_level, 4);
        assert_eq!(r.car.abs_level, 0, "−1 is a car without it");
    }

    #[test]
    fn the_other_participants_are_listed_and_empty_places_are_not() {
        let mut p = a_page(14);
        put_u32(&mut p, at::NUM_PARTICIPANTS, 4);
        for n in [0, 1, 3, 5] {
            let car = at::PARTICIPANTS + n * participant::SIZE;
            p[car] = 1;
            p[car + 1..car + 4].copy_from_slice(b"Ann");
            put(&mut p, car + participant::LAP_DISTANCE, 3000.0);
            put_u32(&mut p, car + participant::RACE_POSITION, n as u32 + 1);
        }
        let around = reading_of(&p).and_then(|r| r.around).expect("a list");
        // One is the driver, two is empty and five is past the count.
        let ids: Vec<i32> = around.cars.iter().map(|car| car.id).collect();
        assert_eq!(ids, [0, 3]);
        assert_eq!(around.cars[1].name.as_str(), "Ann");
        assert_eq!(around.cars[1].track_position, Some(0.75));
        assert_eq!(around.cars[1].place, Some(4));
        assert_eq!(around.cars[1].position_m, None, "nobody is at the origin");
        assert!(around.facing.is_none(), "no side until one is known");
    }

    #[test]
    fn the_inner_edge_is_the_one_nearest_the_car() {
        let car = reading_of(&a_page(14)).expect("a car").car;
        assert_eq!(car.tyre_temp_inner_c, [90.0, 70.0, 90.0, 70.0]);
        assert_eq!(car.tyre_temp_outer_c, [70.0, 90.0, 70.0, 90.0]);
    }

    /// Whatever bytes lie past an older page's end, they are not measurements.
    #[test]
    fn an_older_page_does_not_claim_the_newer_fields() {
        let r = reading_of(&a_page(9)).expect("a car");
        assert!(!r.capabilities.tyre_edge_temps && !r.capabilities.ride_height);
        assert!(!r.capabilities.aids);
        assert_eq!(r.car.tyre_temp_inner_c, [0.0; 4]);
        assert_eq!(r.car.tc_level, 0);
        assert!(
            reading_of(&a_page(10))
                .expect("a car")
                .capabilities
                .ride_height
        );
    }

    #[test]
    fn an_empty_page_and_nobody_viewed_are_no_reading() {
        assert!(reading_of(&vec![0u8; at::PAGE.1]).is_none());
        let mut p = a_page(14);
        put_u32(&mut p, at::VIEWED, u32::MAX);
        assert!(reading_of(&p).is_none());
    }
}
