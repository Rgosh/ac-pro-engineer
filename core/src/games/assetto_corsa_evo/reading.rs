//! Assetto Corsa EVO's numbers, in the program's units and conventions.

use super::layout::{fixed as fx, graphics as gx, physics as ph};
use crate::games::around::{Around, OtherCar};
use crate::games::page::{f32_at, f32s_at, i32_at, text_at, u8_at, u32_at};
use crate::games::reading::{Car, Fixed, Name, Reading, Session, SessionKind, Status};

/// Every name on these pages is 33 bytes, terminator included.
const NAME: usize = 33;

fn status_of(raw: i32) -> Status {
    match raw {
        1 => Status::Replay,
        2 => Status::Live,
        3 => Status::Paused,
        _ => Status::Off,
    }
}

fn session_kind_of(raw: i32) -> SessionKind {
    match raw {
        0 => SessionKind::TimeAttack,
        1 => SessionKind::Race,
        2 => SessionKind::HotStint,
        // Driving about with no clock.
        3 => SessionKind::Practice,
        _ => SessionKind::Unknown,
    }
}

/// Where the player is, out of a list that names every car by its id.
fn position_of(g: &[u8]) -> [f32; 3] {
    let id = |at: usize| g.get(at..at + 16);
    let me = id(gx::PLAYER_ID).filter(|bytes| bytes.iter().any(|&b| b != 0));
    let mine = me.and_then(|me| (0..gx::MAX_CARS).find(|n| id(gx::CAR_IDS + n * 16) == Some(me)));
    mine.map(|n| f32s_at(g, gx::CAR_COORDINATES + n * 12))
        .unwrap_or_default()
}

fn car_of(p: &[u8], g: &[u8]) -> Car {
    let on = |at: usize| if i32_at(p, at) != 0 { 1.0 } else { 0.0 };
    // A signed byte; negative is a car without the system.
    let level = |at: usize| (u8_at(g, at) as i8).max(0) as i32;
    Car {
        speed_kmh: f32_at(p, ph::SPEED_KMH),
        rpm: i32_at(p, ph::RPM),
        gear: i32_at(p, ph::GEAR) - 1,
        throttle: f32_at(p, ph::THROTTLE),
        brake: f32_at(p, ph::BRAKE),
        clutch: f32_at(p, ph::CLUTCH),
        steer_angle: f32_at(p, ph::STEER),
        fuel_litres: f32_at(p, ph::FUEL),
        acc_g: f32s_at(p, ph::ACC_G),
        wheel_slip: f32s_at(p, ph::WHEEL_SLIP),
        wheel_load: f32s_at(p, ph::WHEEL_LOAD),
        tyre_pressure_psi: f32s_at(p, ph::TYRE_PRESSURE),
        tyre_core_temp_c: f32s_at(p, ph::TYRE_CORE_TEMP),
        tyre_temp_inner_c: f32s_at(p, ph::TREAD_INNER),
        tyre_temp_middle_c: f32s_at(p, ph::TREAD_MIDDLE),
        tyre_temp_outer_c: f32s_at(p, ph::TREAD_OUTER),
        brake_temp_c: f32s_at(p, ph::BRAKE_TEMP),
        camber_rad: f32s_at(p, ph::CAMBER),
        suspension_travel: f32s_at(p, ph::SUSPENSION_TRAVEL),
        ride_height_m: f32s_at(p, ph::RIDE_HEIGHT),
        brake_bias: f32_at(p, ph::BRAKE_BIAS),
        air_temp_c: f32_at(p, ph::AIR_TEMP),
        road_temp_c: f32_at(p, ph::ROAD_TEMP),
        tc: f32_at(p, ph::TC),
        tc_level: level(gx::TC_LEVEL),
        tc_in_action: on(ph::TC_IN_ACTION),
        abs: f32_at(p, ph::ABS),
        abs_level: level(gx::ABS_LEVEL),
        abs_in_action: on(ph::ABS_IN_ACTION),
        tyres_off_track: i32_at(p, ph::TYRES_OUT),
        local_velocity_ms: f32s_at(p, ph::LOCAL_VELOCITY),
        reference_delta_s: i32_at(g, gx::DELTA_MS) as f32 / 1000.0,
        pit_limiter: i32_at(p, ph::PIT_LIMITER) != 0,
        // Tyre wear, pad life and damage wait for a recording to say which way
        // they count. So does the force feedback: said to be newton metres
        // here and a fraction in the games before it, and newton metres read
        // as a fraction is a wheel clipping on every frame.
        ..Car::default()
    }
}

/// The other cars: two halves of an id and a point in space. Which way the
/// driver's car points is not read, so the spotter has no side to call.
fn others_of(g: &[u8]) -> Around {
    let me = u128_at(g, gx::PLAYER_ID);
    let cars = (0..gx::MAX_CARS)
        .map(|n| (u128_at(g, gx::CAR_IDS + n * 16), n))
        .filter(|&(id, _)| id != 0 && id != me)
        .map(|(id, n)| (id, f32s_at(g, gx::CAR_COORDINATES + n * 12)))
        .filter(|(_, at)| *at != [0.0; 3])
        .map(|(id, at)| OtherCar {
            // Folded down: it has to tell sixty cars apart and no more.
            id: (id ^ (id >> 32) ^ (id >> 64) ^ (id >> 96)) as u32 as i32,
            position_m: Some(at),
            ..OtherCar::default()
        })
        .collect();
    Around {
        cars,
        ..Around::default()
    }
}

fn u128_at(g: &[u8], at: usize) -> u128 {
    (0..4).fold(0, |id, n| {
        id | u128::from(u32_at(g, at + n * 4)) << (32 * n)
    })
}

/// One tick, or `None` before the game has written its first packet.
pub fn reading_of(p: &[u8], g: &[u8], s: &[u8]) -> Option<Reading> {
    if i32_at(g, 0) == 0 && i32_at(p, 0) == 0 {
        return None;
    }
    let car = car_of(p, g);
    let length = f32_at(s, fx::TRACK_LENGTH);
    let track_position = f32_at(g, gx::POSITION_ON_LAP).clamp(0.0, 1.0);
    let completed_laps = i32_at(g, gx::COMPLETED_LAPS);
    let name = |at: usize| text_at(g, at, NAME);

    let mut capabilities = super::CAPABILITIES;
    let measured = |values: &[f32]| values.iter().any(|&v| v != 0.0);
    capabilities.tyre_edge_temps =
        measured(&car.tyre_temp_inner_c) && measured(&car.tyre_temp_outer_c);
    capabilities.ride_height = measured(&car.ride_height_m);

    Some(Reading {
        session: Session {
            status: status_of(i32_at(g, gx::STATUS)),
            kind: session_kind_of(i32_at(s, fx::SESSION)),
            completed_laps,
            total_laps: i32_at(g, gx::TOTAL_LAPS).max(0),
            position: i32_at(g, gx::PLACE),
            current_lap_ms: i32_at(g, gx::CURRENT_LAP_MS).max(0),
            last_lap_ms: lap_ms(i32_at(g, gx::LAST_LAP_MS)),
            best_lap_ms: lap_ms(i32_at(g, gx::BEST_LAP_MS)),
            session_time_left_ms: i32_at(g, gx::TIME_LEFT_MS).max(0) as f32,
            track_position,
            distance_travelled_m: (completed_laps.max(0) as f32 + track_position) * length,
            car_position_m: position_of(g),
            fuel_per_lap: f32_at(g, gx::FUEL_PER_LAP),
            compound: Name::new(&name(gx::COMPOUND)),
            in_pit_lane: u8_at(g, gx::IN_PIT_LANE) != 0,
            tc_cut: (u8_at(g, gx::TC_CUT) as i8).max(0) as i32,
            engine_map: (u8_at(g, gx::ENGINE_MAP) as i8).max(0) as i32,
            lap_is_valid: u8_at(g, gx::VALID_LAP) != 0,
            ..Session::default()
        },
        fixed: Fixed {
            car_model: name(gx::CAR_MODEL),
            track: text_at(s, fx::TRACK, NAME),
            track_config: text_at(s, fx::TRACK_CONFIG, NAME),
            driver_name: format!("{} {}", name(gx::DRIVER_NAME), name(gx::DRIVER_SURNAME))
                .trim()
                .to_string(),
            max_rpm: i32_at(p, ph::MAX_RPM),
            max_fuel_litres: f32_at(g, gx::MAX_FUEL),
            track_length_m: length,
            ..Fixed::default()
        },
        car,
        capabilities,
        around: Some(others_of(g)),
    })
}

/// No lap yet is zero here; Kunos's own games say `i32::MAX`.
fn lap_ms(raw: i32) -> i32 {
    if (1..i32::MAX).contains(&raw) { raw } else { 0 }
}

#[cfg(test)]
pub mod tests {
    use super::super::layout;
    use super::*;

    fn put<const N: usize>(page: &mut [u8], at: usize, bytes: [u8; N]) {
        page[at..at + N].copy_from_slice(&bytes);
    }

    pub fn pages() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut p = vec![0u8; layout::PHYSICS.1];
        let mut g = vec![0u8; layout::GRAPHICS.1];
        let mut s = vec![0u8; layout::STATIC.1];
        put(&mut p, 0, 9i32.to_le_bytes());
        put(&mut p, ph::GEAR, 4i32.to_le_bytes());
        put(&mut p, ph::SPEED_KMH, 181.5f32.to_le_bytes());
        put(&mut p, ph::TYRE_CORE_TEMP, 84f32.to_le_bytes());
        put(&mut g, 0, 5i32.to_le_bytes());
        put(&mut g, gx::STATUS, 2i32.to_le_bytes());
        put(&mut g, gx::BEST_LAP_MS, i32::MAX.to_le_bytes());
        put(&mut g, gx::POSITION_ON_LAP, 0.5f32.to_le_bytes());
        put(&mut g, gx::COMPLETED_LAPS, 2i32.to_le_bytes());
        g[gx::VALID_LAP] = 1;
        g[gx::ABS_LEVEL] = 0xff;
        // The player is the third car on the list.
        put(&mut g, gx::PLAYER_ID, 77u64.to_le_bytes());
        put(&mut g, gx::CAR_IDS + 2 * 16, 77u64.to_le_bytes());
        put(&mut g, gx::CAR_COORDINATES + 2 * 12, 123f32.to_le_bytes());
        put(&mut s, fx::SESSION, 1i32.to_le_bytes());
        put(&mut s, fx::TRACK_LENGTH, 5000f32.to_le_bytes());
        s[fx::TRACK..fx::TRACK + 6].copy_from_slice(b"Imola\0");
        (p, g, s)
    }

    #[test]
    fn a_live_lap_is_read() {
        let (p, g, s) = pages();
        let r = reading_of(&p, &g, &s).expect("a packet");
        assert_eq!(r.session.status, Status::Live);
        assert_eq!(r.session.kind, SessionKind::Race);
        assert_eq!(r.car.gear, 3, "neutral is 1 on the page");
        assert_eq!(r.car.speed_kmh, 181.5);
        assert_eq!(r.session.distance_travelled_m, 12_500.0);
        assert_eq!(r.session.best_lap_ms, 0, "no lap is not a very long one");
        assert_eq!(r.session.car_position_m[0], 123.0);
        assert_eq!(r.car.abs_level, 0);
        assert_eq!(r.fixed.track, "Imola");
    }

    #[test]
    fn the_others_are_the_filled_places_and_not_the_drivers() {
        let (p, mut g, s) = pages();
        put(&mut g, gx::CAR_IDS + 16, 41u64.to_le_bytes());
        put(&mut g, gx::CAR_COORDINATES + 12, 9f32.to_le_bytes());
        // An id with no place yet.
        put(&mut g, gx::CAR_IDS + 4 * 16, 43u64.to_le_bytes());
        let around = reading_of(&p, &g, &s)
            .and_then(|r| r.around)
            .expect("a list");
        assert_eq!(around.cars.len(), 1);
        assert_eq!(around.cars[0].position_m, Some([9.0, 0.0, 0.0]));
    }

    /// Competizione has these fields and never fills them.
    #[test]
    fn a_field_nobody_fills_is_not_measured() {
        let (mut p, g, s) = pages();
        let r = reading_of(&p, &g, &s).expect("a packet");
        assert!(!r.capabilities.tyre_edge_temps && !r.capabilities.ride_height);

        for at in [ph::TREAD_INNER, ph::TREAD_OUTER, ph::RIDE_HEIGHT] {
            put(&mut p, at, 0.09f32.to_le_bytes());
        }
        let r = reading_of(&p, &g, &s).expect("a packet");
        assert!(r.capabilities.tyre_edge_temps && r.capabilities.ride_height);
    }

    #[test]
    fn pages_nobody_has_written_are_no_reading() {
        let (_, _, s) = pages();
        let empty = vec![0u8; layout::GRAPHICS.1];
        assert!(reading_of(&vec![0u8; layout::PHYSICS.1], &empty, &s).is_none());
    }

    fn floats(page: &mut [u8], at: usize, values: &[f32]) {
        for (i, value) in values.iter().enumerate() {
            put(page, at + i * 4, value.to_le_bytes());
        }
    }

    /// Every field where the header puts it, and nothing beside it.
    #[test]
    fn every_field_of_the_car_is_its_own() {
        let mut p = vec![0u8; layout::PHYSICS.1];
        let mut g = vec![0u8; layout::GRAPHICS.1];
        for (at, first) in [
            (4, 0.5),
            (8, 0.25),
            (12, 40.0),
            (24, -0.125),
            (28, 200.0),
            (204, 0.75),
            (252, 0.625),
            (288, 21.0),
            (292, 31.0),
            (364, 0.875),
            (564, 0.5625),
        ] {
            floats(&mut p, at, &[first]);
        }
        // Three axes, four wheels, two axles.
        floats(&mut p, 44, &[1.5, 1.0, -2.0]);
        floats(&mut p, 268, &[0.05, 0.06]);
        floats(&mut p, 568, &[0.5, 0.25, 55.0]);
        for (at, first) in [
            (56, 1.0),
            (72, 11.0),
            (88, 21.0),
            (152, 31.0),
            (168, 41.0),
            (184, 51.0),
            (348, 61.0),
            (368, 71.0),
            (384, 81.0),
            (400, 91.0),
        ] {
            floats(&mut p, at, &[first, first + 1.0, first + 2.0, first + 3.0]);
        }
        for (at, value) in [(16, 0), (20, 7200), (244, 2), (248, 1), (672, 1), (676, 1)] {
            put(&mut p, at, i32::to_le_bytes(value));
        }
        put(&mut g, 184, (-250i32).to_le_bytes());
        g[1872] = 3;
        g[1874] = 4;

        let wheels = |first: f32| [first, first + 1.0, first + 2.0, first + 3.0];
        assert_eq!(
            car_of(&p, &g),
            Car {
                speed_kmh: 200.0,
                rpm: 7200,
                gear: -1,
                throttle: 0.5,
                brake: 0.25,
                clutch: 0.875,
                steer_angle: -0.125,
                fuel_litres: 40.0,
                acc_g: [1.5, 1.0, -2.0],
                wheel_slip: wheels(1.0),
                wheel_load: wheels(11.0),
                tyre_pressure_psi: wheels(21.0),
                tyre_core_temp_c: wheels(31.0),
                camber_rad: wheels(41.0),
                suspension_travel: wheels(51.0),
                brake_temp_c: wheels(61.0),
                tyre_temp_inner_c: wheels(71.0),
                tyre_temp_middle_c: wheels(81.0),
                tyre_temp_outer_c: wheels(91.0),
                ride_height_m: [0.05, 0.06],
                brake_bias: 0.5625,
                air_temp_c: 21.0,
                road_temp_c: 31.0,
                tc: 0.75,
                tc_level: 3,
                tc_in_action: 1.0,
                abs: 0.625,
                abs_level: 4,
                abs_in_action: 1.0,
                tyres_off_track: 2,
                local_velocity_ms: [0.5, 0.25, 55.0],
                reference_delta_s: -0.25,
                pit_limiter: true,
                ..Car::default()
            }
        );
        let still = car_of(&vec![0; layout::PHYSICS.1], &g);
        assert_eq!((still.tc_in_action, still.abs_in_action), (0.0, 0.0));
        assert!(!still.pit_limiter);
    }

    #[test]
    fn every_field_of_the_session_is_its_own() {
        let (p, mut g, mut s) = pages();
        let mut p = p;
        for (at, value) in [
            (188, 45_000),
            (2388, 6),
            (2396, 101_000),
            (2400, 99_000),
            (2524, 600_000),
            (2544, 12),
        ] {
            put(&mut g, at, i32::to_le_bytes(value));
        }
        floats(&mut g, 1460, &[2.5]);
        floats(&mut g, 3928, &[110.0]);
        g[1873] = 2;
        g[1884] = 5;
        g[3120] = 1;
        for (at, name) in [
            (256, &b"Medium"[..]),
            (3020, b"Ann"),
            (3053, b"Other"),
            (3086, b"a_car"),
        ] {
            g[at..at + name.len()].copy_from_slice(name);
        }
        s[169..171].copy_from_slice(b"GP");
        put(&mut p, 588, 8500i32.to_le_bytes());

        let r = reading_of(&p, &g, &s).expect("a packet");
        assert_eq!(
            r.session,
            Session {
                status: Status::Live,
                kind: SessionKind::Race,
                completed_laps: 2,
                total_laps: 12,
                position: 6,
                current_lap_ms: 45_000,
                last_lap_ms: 101_000,
                best_lap_ms: 99_000,
                session_time_left_ms: 600_000.0,
                track_position: 0.5,
                distance_travelled_m: 12_500.0,
                car_position_m: [123.0, 0.0, 0.0],
                fuel_per_lap: 2.5,
                compound: Name::new("Medium"),
                in_pit_lane: true,
                tc_cut: 2,
                engine_map: 5,
                lap_is_valid: true,
                ..Session::default()
            }
        );
        assert_eq!(
            r.fixed,
            Fixed {
                car_model: "a_car".into(),
                track: "Imola".into(),
                track_config: "GP".into(),
                driver_name: "Ann Other".into(),
                max_rpm: 8500,
                max_fuel_litres: 110.0,
                track_length_m: 5000.0,
                ..Fixed::default()
            }
        );

        g[gx::VALID_LAP] = 0;
        g[3120] = 0;
        let r = reading_of(&p, &g, &s).expect("a packet");
        assert!(!r.session.lap_is_valid && !r.session.in_pit_lane);
    }

    #[test]
    fn the_games_own_numbers_for_status_and_session() {
        assert_eq!(
            [0, 1, 2, 3, 4].map(status_of),
            [
                Status::Off,
                Status::Replay,
                Status::Live,
                Status::Paused,
                Status::Off
            ]
        );
        assert_eq!(
            [-1, 0, 1, 2, 3].map(session_kind_of),
            [
                SessionKind::Unknown,
                SessionKind::TimeAttack,
                SessionKind::Race,
                SessionKind::HotStint,
                SessionKind::Practice
            ]
        );
        assert_eq!([-1, 0, 1, i32::MAX].map(lap_ms), [0, 0, 1, 0]);
    }

    /// An empty slot in the list has the id of a player who is not in it.
    #[test]
    fn a_player_with_no_id_is_nowhere_and_not_in_the_first_empty_slot() {
        let mut g = vec![0u8; layout::GRAPHICS.1];
        floats(&mut g, gx::CAR_COORDINATES, &[1.0, 2.0, 3.0]);
        assert_eq!(position_of(&g), [0.0; 3]);
    }

    /// The two pages are written apart, so one has a packet before the other.
    #[test]
    fn either_page_written_is_a_reading() {
        let (p, g, s) = pages();
        assert!(reading_of(&vec![0u8; layout::PHYSICS.1], &g, &s).is_some());
        assert!(reading_of(&p, &vec![0u8; layout::GRAPHICS.1], &s).is_some());
    }

    /// Inner minus outer needs both.
    #[test]
    fn one_edge_of_a_tyre_is_no_spread_across_it() {
        for only in [ph::TREAD_INNER, ph::TREAD_OUTER] {
            let (mut p, g, s) = pages();
            floats(&mut p, only, &[80.0; 4]);
            let r = reading_of(&p, &g, &s).expect("a packet");
            assert!(!r.capabilities.tyre_edge_temps);
        }
    }

    /// The last field of the graphics page ends where the page does.
    #[test]
    fn the_car_list_ends_the_graphics_page() {
        assert_eq!(gx::CAR_IDS + gx::MAX_CARS * 16, layout::GRAPHICS.1);
    }
}
