//! Automobilista 2's numbers, in the program's units and conventions.

use super::layout::{self as at, everybody, participant};
use crate::games::around::{Around, Facing, OtherCar};
use crate::games::page::{G, KELVIN, f32_at, f32s_at, i32_at, ms_of, text_at, u8_at, u32_at};
use crate::games::reading::{Car, FL, Fixed, Name, RL, Reading, Session, SessionKind, Status};

/// `CAR_SPEED_LIMITER`.
const LIMITER_FLAG: u32 = 1 << 3;

/// Kilopascals in one PSI.
const KPA_A_PSI: f32 = 6.894_757;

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
        // **z backwards**: over a lap of Interlagos it ran against the change
        // of speed. x is to the left, as in rFactor 2: a right-hander reads
        // negative.
        acc_g: [accel[0] / G, accel[1] / G, -accel[2] / G],
        local_velocity_ms: [velocity[0], velocity[1], -velocity[2]],
        tyre_pressure_psi: f32s_at(p, at::TYRE_PRESSURE).map(|kpa: f32| kpa / KPA_A_PSI),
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
        brake_bias: match f32_at(p, at::BRAKE_BIAS) {
            rear if rear > 0.0 => 1.0 - rear,
            _ => 0.0,
        },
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

/// A place in the world, in the axes every map is drawn in.
///
/// This world's z grows to the north, where the program's grows to the south:
/// drawn as it comes, Interlagos ran clockwise.
fn place_at(p: &[u8], offset: usize) -> [f32; 3] {
    let [x, y, north]: [f32; 3] = f32s_at(p, offset);
    [x, y, -north]
}

/// Which way the car points, out of its heading.
///
/// Settled at Interlagos, 25 December 2026. The angle counts to the right and
/// is that of the car's tail: for every car on the circuit it was half a turn
/// from the way the car was going. The side is from the lap itself, which is
/// driven anticlockwise.
fn facing_of(p: &[u8]) -> Option<Facing> {
    let (sin, cos) = f32_at(p, at::ORIENTATION + 4).sin_cos();
    Facing::new([-sin, 0.0, cos], [cos, 0.0, sin])
}

/// Everybody but the car being viewed.
fn others_of(p: &[u8], viewed: usize, length: f32) -> Around {
    let count = usize::try_from(i32_at(p, at::NUM_PARTICIPANTS)).unwrap_or_default();
    // −1 for a lap nobody has driven.
    let lap_of = |offset: usize| Some(ms_of(f32_at(p, offset) as f64)).filter(|&ms| ms > 0);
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
            position_m: Some(place_at(p, car + participant::WORLD_POSITION))
                .filter(|at| *at != [0.0; 3]),
            laps: Some(i32_at(p, car + participant::LAPS_COMPLETED).max(0)),
            class: Name::new(&text_at(p, everybody::CLASS + n * 64, 64)),
            speed_kmh: Some(f32_at(p, everybody::SPEED + n * 4) * 3.6),
            last_lap_ms: lap_of(everybody::LAST_LAP + n * 4),
            best_lap_ms: lap_of(everybody::BEST_LAP + n * 4),
            in_pit_lane: Some(u32_at(p, everybody::PIT_MODE + n * 4) != 0),
            ..OtherCar::default()
        })
        .collect();
    Around {
        cars,
        facing: facing_of(p),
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
            session_time_left_ms: f32_at(p, at::TIME_REMAINING).max(0.0) * 1000.0,
            current_sector: sector,
            last_sector_ms: seconds(at::CURRENT_SECTORS + finished * 4),
            track_position: match length > 0.0 {
                true => (lap_distance / length).clamp(0.0, 1.0),
                false => 0.0,
            },
            distance_travelled_m: completed_laps.max(0) as f32 * length + lap_distance,
            car_position_m: place_at(p, me + participant::WORLD_POSITION),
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
pub mod tests {
    use super::*;

    fn put(page: &mut [u8], offset: usize, value: f32) {
        page[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn put_u32(page: &mut [u8], offset: usize, value: u32) {
        page[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    pub fn a_page(version: u32) -> Vec<u8> {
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

    /// Every field where the header puts it, and nothing beside it.
    #[test]
    fn every_field_of_the_car_is_its_own() {
        let mut p = vec![0u8; at::PAGE.1];
        for (offset, value) in [
            (6840, 0.25),
            (6844, 100.0),
            (6848, 50.0),
            (6852, 6499.6),
            (6860, 0.5),
            (6864, 0.75),
            (6868, 0.875),
            (6872, -0.125),
            (7292, 22.0),
            (7296, 33.0),
            (19_380, 0.4375),
        ] {
            put(&mut p, offset, value);
        }
        for (offset, axes) in [(6920, [1.0, 2.0, -40.0]), (6956, [2.0 * G, G, 4.0 * G])] {
            for (i, value) in axes.into_iter().enumerate() {
                put(&mut p, offset + i * 4, value);
            }
        }
        for wheel in 0..4 {
            let n = wheel as f32;
            put(&mut p, 7136 + wheel * 4, 0.125 * n);
            put(&mut p, 7184 + wheel * 4, 300.0 + n);
            put(&mut p, 7340 + wheel * 4, 0.25 + n);
            put(&mut p, 7372 + wheel * 4, (26.0 + n) * KPA_A_PSI);
            put(&mut p, 20_584 + wheel * 4, 70.0 + n);
            put(&mut p, 20_600 + wheel * 4, 80.0 + n);
            put(&mut p, 20_616 + wheel * 4, 90.0 + n);
            put(&mut p, 20_636 + wheel * 4, 5.0 + n);
        }
        // One tyre nobody has filled among three that are hot.
        for wheel in 1..4 {
            put(&mut p, 7232 + wheel * 4, 353.15);
        }
        put_u32(&mut p, 6816, 0b1000);
        put_u32(&mut p, 6876, u32::MAX);
        p[6888] = 1;
        put_u32(&mut p, 7008, 7);
        put_u32(&mut p, 7020, 18);
        put_u32(&mut p, 20_660, 6);
        put_u32(&mut p, 20_664, 7);

        let hot = 353.15f32 - 273.15f32;
        assert_eq!(
            car_of(&p, 14),
            Car {
                speed_kmh: 180.0,
                rpm: 6500,
                gear: -1,
                throttle: 0.75,
                brake: 0.5,
                clutch: 0.875,
                steer_angle: -0.125,
                fuel_litres: 25.0,
                acc_g: [2.0, 1.0, -4.0],
                local_velocity_ms: [1.0, 2.0, 40.0],
                tyre_pressure_psi: [26.0, 27.0, 28.0, 29.0],
                tyre_wear: [100.0, 87.5, 75.0, 62.5],
                tyre_core_temp_c: [0.0, hot, hot, hot],
                tyre_temp_inner_c: [90.0, 71.0, 92.0, 73.0],
                tyre_temp_middle_c: [80.0, 81.0, 82.0, 83.0],
                tyre_temp_outer_c: [70.0, 91.0, 72.0, 93.0],
                brake_temp_c: [300.0, 301.0, 302.0, 303.0],
                suspension_travel: [0.25, 1.25, 2.25, 3.25],
                ride_height_m: [0.055, 0.075],
                brake_bias: 0.5625,
                air_temp_c: 22.0,
                road_temp_c: 33.0,
                tc_level: 7,
                abs_level: 6,
                abs_in_action: 1.0,
                tyres_off_track: 2,
                pit_limiter: true,
                ..Car::default()
            }
        );
        // Every other flag, and none of them the limiter's.
        put_u32(&mut p, 6816, !0b1000);
        p[6888] = 0;
        let car = car_of(&p, 14);
        assert!(!car.pit_limiter);
        assert_eq!(car.abs_in_action, 0.0);
    }

    #[test]
    fn every_field_of_the_session_is_its_own() {
        let mut p = a_page(14);
        // The second of the list, which is who is being watched.
        let me = 128;
        for (offset, value) in [
            (me + 68, 11.0),
            (me + 72, 12.0),
            (me + 76, 13.0),
            (6716, 88.5),
            (6720, 89.25),
            (6724, 12.125),
            (6740, 600.0),
            (6856, 7999.6),
        ] {
            put(&mut p, offset, value);
        }
        put_u32(&mut p, me + 84, 4);
        put_u32(&mut p, 6572, 20);
        put_u32(&mut p, 6708, 3);
        put_u32(&mut p, 6808, 2);
        p[6712] = 1;
        for (offset, name) in [
            (me + 1, &b"The Driver"[..]),
            (6444, b"A Car"),
            (6508, b"GT3"),
            (6576, b"Interlagos"),
            (6640, b"Grand Prix"),
            (19_388, b"Slick"),
        ] {
            p[offset..offset + name.len()].copy_from_slice(name);
        }

        let r = reading_of(&p).expect("a car");
        assert_eq!(
            r.session,
            Session {
                status: Status::Live,
                kind: SessionKind::Race,
                completed_laps: 3,
                total_laps: 20,
                position: 4,
                current_lap_ms: 12_125,
                last_lap_ms: 89_250,
                best_lap_ms: 88_500,
                session_time_left_ms: 600_000.0,
                current_sector: 1,
                last_sector_ms: 31_500,
                track_position: 0.25,
                distance_travelled_m: 13_000.0,
                car_position_m: [11.0, 12.0, -13.0],
                compound: Name::new("Slick"),
                in_pit_lane: true,
                lap_is_valid: false,
                ..Session::default()
            }
        );
        assert_eq!(
            r.fixed,
            Fixed {
                car_model: "A Car".into(),
                track: "Interlagos".into(),
                track_config: "Grand Prix".into(),
                driver_name: "The Driver".into(),
                sector_count: 3,
                max_rpm: 8000,
                max_fuel_litres: 110.0,
                track_length_m: 4000.0,
                car_class: "GT3".into(),
            }
        );
        let r = reading_of(&a_page(14)).expect("a car");
        assert!(r.session.lap_is_valid && !r.session.in_pit_lane);
    }

    #[test]
    fn the_sector_just_finished_is_the_one_before_this() {
        let mut p = a_page(14);
        for (sector, time) in [31.5, 41.5, 51.5].into_iter().enumerate() {
            put(&mut p, at::CURRENT_SECTORS + sector * 4, time);
        }
        let mut finished = |sector: i32| {
            put_u32(&mut p, 128 + participant::SECTOR, sector as u32);
            reading_of(&p).expect("a car").session.last_sector_ms
        };
        assert_eq!([0, 1, 2].map(&mut finished), [51_500, 31_500, 41_500]);
        assert_eq!(
            finished(-1),
            51_500,
            "the game's word for none is the first"
        );
    }

    #[test]
    fn no_track_length_is_no_place_on_the_lap() {
        let mut p = a_page(14);
        put(&mut p, at::TRACK_LENGTH, 0.0);
        let session = reading_of(&p).expect("a car").session;
        assert_eq!(session.track_position, 0.0);
        assert_eq!(session.distance_travelled_m, 1000.0);
    }

    #[test]
    fn the_games_own_numbers_for_status_and_session() {
        use SessionKind::{Practice, Qualifying, Race, TimeAttack, Unknown};
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6, 7, 8].map(status_of),
            [
                Status::Off,
                Status::Off,
                Status::Live,
                Status::Paused,
                Status::Paused,
                Status::Off,
                Status::Replay,
                Status::Replay,
                Status::Off
            ]
        );
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6, 7].map(session_kind_of),
            [
                Unknown, Practice, Practice, Qualifying, Race, Race, TimeAttack, Unknown
            ]
        );
    }

    /// The numbers of grass, gravel, sand and dirt in the header's list.
    #[test]
    fn a_kerb_is_still_the_road() {
        let off: Vec<u32> = (0..64).filter(|&terrain| off_the_road(terrain)).collect();
        assert_eq!(off, [7, 8, 9, 15, 16, 17, 18, 27, 28]);
    }

    /// Each version adds to the end, and the fields are claimed from the one
    /// that brought them.
    #[test]
    fn what_is_claimed_follows_the_version() {
        assert_eq!(reading_of(&a_page(8)), None, "older than any compared");
        let claims = [9, 10, 11].map(|version| {
            let r = reading_of(&a_page(version)).expect("a car");
            let c = r.capabilities;
            (c.tyre_edge_temps, c.ride_height, c.aids, r.car.tc_level)
        });
        assert_eq!(
            claims,
            [
                (false, false, false, 0),
                (true, true, false, 0),
                (true, true, true, 4)
            ]
        );
        let car = reading_of(&a_page(9)).expect("a car").car;
        assert_eq!(car.tyre_temp_middle_c, [0.0; 4]);
        assert_eq!(car.ride_height_m, [0.0; 2]);
    }

    #[test]
    fn the_last_of_the_list_is_somebody_and_the_one_after_is_not() {
        let mut p = a_page(14);
        put_u32(&mut p, at::VIEWED, 63);
        put_u32(&mut p, 28 + 63 * 100 + 84, 9);
        assert_eq!(reading_of(&p).expect("a car").session.position, 9);
        put_u32(&mut p, at::VIEWED, 64);
        assert_eq!(reading_of(&p), None);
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
        put(&mut p, everybody::LAST_LAP + 12, -1.0);
        put(&mut p, everybody::BEST_LAP + 12, 108.318);
        put(&mut p, everybody::SPEED + 12, 50.0);
        put_u32(&mut p, everybody::PIT_MODE + 12, 3);
        p[everybody::CLASS + 192..everybody::CLASS + 195].copy_from_slice(b"GT3");
        let around = reading_of(&p).and_then(|r| r.around).expect("a list");
        // One is the driver, two is empty and five is past the count.
        let ids: Vec<i32> = around.cars.iter().map(|car| car.id).collect();
        assert_eq!(ids, [0, 3]);
        assert_eq!(around.cars[1].name.as_str(), "Ann");
        assert_eq!(around.cars[1].track_position, Some(0.75));
        assert_eq!(around.cars[1].place, Some(4));
        assert_eq!(around.cars[1].position_m, None, "nobody is at the origin");
        assert_eq!(around.cars[1].last_lap_ms, None, "−1 is no lap");
        assert_eq!(around.cars[1].best_lap_ms, Some(108_318));
        assert_eq!(around.cars[1].class.as_str(), "GT3");
        assert_eq!(around.cars[1].in_pit_lane, Some(true));
        assert_eq!(around.cars[0].in_pit_lane, Some(false));
        assert!((around.cars[1].speed_kmh.expect("a speed") - 180.0).abs() < 1e-3);
    }

    /// The heading 0.81 was measured going 2.36 the other way.
    #[test]
    fn a_car_faces_away_from_its_heading_and_its_left_is_on_the_left() {
        let mut p = a_page(14);
        put(&mut p, at::ORIENTATION + 4, std::f32::consts::PI);
        let facing = facing_of(&p).expect("a direction");
        // North, with the east to the right of it.
        let seen = facing.seen_from([0.0; 3], [3.0, 0.0, -10.0]);
        assert!((seen[0] - 10.0).abs() < 1e-4, "ahead");
        assert!((seen[1] + 3.0).abs() < 1e-4, "to the right");

        put(&mut p, at::ORIENTATION + 4, -2.36);
        let facing = facing_of(&p).expect("a direction");
        let ahead = facing.forward;
        // What a map with x across and z down it calls left.
        assert!((facing.left[0] - ahead[2]).abs() < 1e-4);
        assert!((facing.left[2] + ahead[0]).abs() < 1e-4);
        assert!((ahead[0].atan2(-ahead[2]) - 0.78).abs() < 0.01);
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
