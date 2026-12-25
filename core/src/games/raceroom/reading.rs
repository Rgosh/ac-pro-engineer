//! RaceRoom's numbers, in the program's units and conventions.

use super::clock::before_the_green;
use super::layout::{self as at, driver, player};
use super::names::Names;
use crate::games::around::{Around, Facing, OtherCar};
use crate::games::page::{G, f32_at, f32s_at, f64_at, i32_at, ms_of, text_at};
use crate::games::reading::{Car, FL, Fixed, Name, RL, Reading, Session, SessionKind, Status};

/// Kilopascals in one PSI.
const KPA_A_PSI: f32 = 6.894_757;

/// What an aid says while it is working.
const WORKING: i32 = 5;

/// Turns a minute out of radians a second.
fn rpm_of(radians: f32) -> i32 {
    (radians.max(0.0) * 30.0 / std::f32::consts::PI).round() as i32
}

/// `r3e_mtrl_type`: grass, dirt and gravel. Rumble strips and concrete are
/// still the road.
fn off_the_road(material: i32) -> bool {
    matches!(material, 2..=4)
}

/// −1 is "none" all through this page, and nought is what the program calls
/// it.
fn known(value: f32) -> f32 {
    value.max(0.0)
}

fn compound_of(raw: i32) -> &'static str {
    match raw {
        0 => "Primary",
        1 => "Alternate",
        2 => "Soft",
        3 => "Medium",
        4 => "Hard",
        _ => "",
    }
}

fn status_of(p: &[u8]) -> Status {
    let said = |offset: usize| i32_at(p, offset) == 1;
    if said(at::IN_REPLAY) {
        Status::Replay
    } else if said(at::PAUSED) {
        Status::Paused
    } else if said(at::IN_MENUS) {
        Status::Off
    } else {
        Status::Live
    }
}

fn session_kind_of(mode: i32, session: i32) -> SessionKind {
    match (mode, session) {
        // The leaderboard challenge: one car, one lap after another.
        (1, _) => SessionKind::TimeAttack,
        // The warm-up with the practice.
        (_, 0 | 3) => SessionKind::Practice,
        (_, 1) => SessionKind::Qualifying,
        (_, 2) => SessionKind::Race,
        _ => SessionKind::Unknown,
    }
}

/// A place in the world, in the axes every map is drawn in: this world's z
/// grows to the north. At the Algarve the car went to the right on this map
/// whenever the wheel was turned to the right.
fn place_of([x, y, north]: [f32; 3]) -> [f32; 3] {
    [x, y, -north]
}

/// Which way the car points, out of its yaw.
///
/// Settled at the Algarve, 25 December 2026: the angle is that of the car's
/// tail, as in Automobilista 2, and the two agreed to a sixtieth of a radian
/// for five cars at speed.
fn facing_of(p: &[u8]) -> Option<Facing> {
    let (sin, cos) = (f64_at(p, player::ORIENTATION + 8) as f32).sin_cos();
    Facing::new([-sin, 0.0, cos], [cos, 0.0, sin])
}

fn doubles<const N: usize>(p: &[u8], offset: usize) -> [f32; N] {
    std::array::from_fn(|i| f64_at(p, offset + i * 8) as f32)
}

fn car_of(p: &[u8]) -> Car {
    let accel: [f32; 3] = f32s_at(p, at::LOCAL_ACCELERATION);
    let velocity: [f32; 3] = doubles(p, player::LOCAL_VELOCITY);
    let ride: [f32; 4] = doubles(p, player::RIDE_HEIGHT);
    // Left and right are the car's; which of them is inner depends on the
    // side.
    let tread = |inner: bool| -> [f32; 4] {
        std::array::from_fn(|i| {
            let on_left_side = matches!(i, FL | RL);
            let third = if inner == on_left_side { 2 } else { 0 };
            known(f32_at(
                p,
                at::TYRE_TEMP + i * at::TYRE_TEMP_SIZE + third * 4,
            ))
        })
    };
    let working = |aid: usize| match i32_at(p, aid) == WORKING {
        true => 1.0,
        false => 0.0,
    };
    let bias = f32_at(p, at::BRAKE_BIAS);
    let delta = f32_at(p, at::DELTA_TO_BEST);

    Car {
        speed_kmh: f32_at(p, at::SPEED).abs() * 3.6,
        rpm: rpm_of(f32_at(p, at::ENGINE)),
        // −2 is a car nobody is in.
        gear: i32_at(p, at::GEAR).max(-1),
        throttle: known(f32_at(p, at::THROTTLE)),
        brake: known(f32_at(p, at::BRAKE)),
        clutch: known(f32_at(p, at::CLUTCH)),
        steer_angle: f32_at(p, at::STEERING),
        fuel_litres: known(f32_at(p, at::FUEL)),
        // To the left, so a right-hander reads negative, and the last of them
        // back rather than forwards.
        acc_g: [accel[0] / G, accel[1] / G, -accel[2] / G],
        local_velocity_ms: [velocity[0], velocity[1], -velocity[2]],
        wheel_load: f32s_at(p, at::TYRE_LOAD).map(known),
        tyre_pressure_psi: f32s_at(p, at::TYRE_PRESSURE).map(|kpa: f32| known(kpa) / KPA_A_PSI),
        tyre_wear: f32s_at(p, at::TYRE_WEAR).map(|left: f32| known(left) * 100.0),
        tyre_temp_inner_c: tread(true),
        tyre_temp_middle_c: std::array::from_fn(|i| {
            known(f32_at(p, at::TYRE_TEMP + i * at::TYRE_TEMP_SIZE + 4))
        }),
        tyre_temp_outer_c: tread(false),
        brake_temp_c: std::array::from_fn(|i| {
            known(f32_at(p, at::BRAKE_TEMP + i * at::BRAKE_TEMP_SIZE))
        }),
        camber_rad: doubles(p, player::CAMBER),
        suspension_travel: doubles(p, player::SUSPENSION),
        ride_height_m: [(ride[0] + ride[1]) / 2.0, (ride[2] + ride[3]) / 2.0],
        // The front's part, as everywhere else.
        brake_bias: match bias >= 0.0 {
            true => 1.0 - bias,
            false => 0.0,
        },
        tc_level: i32_at(p, at::TC_SETTING).max(0),
        tc_in_action: working(at::TC_AID),
        abs_level: i32_at(p, at::ABS_SETTING).max(0),
        abs_in_action: working(at::ABS_AID),
        tyres_off_track: (0..4)
            .filter(|i| off_the_road(i32_at(p, at::MATERIAL + i * 4)))
            .count() as i32,
        reference_delta_s: if delta > -999.0 { delta } else { 0.0 },
        force_feedback: (f64_at(p, player::FORCE_FEEDBACK) as f32).abs(),
        pit_limiter: i32_at(p, at::PIT_LIMITER) == 1,
        // No air or road temperature, no core of the tyre, no slip.
        ..Car::default()
    }
}

/// A lap's time out of its three sectors, each counted from the line.
fn lap_of(p: &[u8], sectors: usize) -> Option<i32> {
    Some(ms_of(f32_at(p, sectors + 8) as f64)).filter(|&ms| ms > 0)
}

/// Which sector the car is in, counted from nought.
///
/// The game's own count, and not where it says each begins: at the Algarve it
/// timed them two to five metres further on.
fn sector_of(p: &[u8], fraction: f32, starts: [f32; 3]) -> i32 {
    match (i32_at(p, at::TRACK_SECTOR), sector_at(1.0, starts)) {
        (said @ 0..=2, 2) => (said + 2) % 3,
        _ => sector_at(fraction, starts),
    }
}

/// Which sector this part of the lap is in, by where the game says each
/// begins.
fn sector_at(fraction: f32, starts: [f32; 3]) -> i32 {
    let [_, second, third] = starts;
    match fraction {
        // A circuit without them is all one sector.
        _ if second <= 0.0 || third <= second => 0,
        f if f >= third => 2,
        f if f >= second => 1,
        _ => 0,
    }
}

/// The time of the sector before this one.
fn last_sector(p: &[u8], sector: i32) -> i32 {
    let since_the_line = |of: usize, sector: usize| f32_at(p, of + sector * 4) as f64;
    let (now, before) = (at::CURRENT_SECTORS, at::LAST_SECTORS);
    let (to, from) = match sector {
        0 => (since_the_line(before, 2), since_the_line(before, 1)),
        1 => (since_the_line(now, 0), 0.0),
        _ => (since_the_line(now, 1), since_the_line(now, 0)),
    };
    // One of the two missing is −1, and a difference with it is no time.
    match to > 0.0 && from >= 0.0 {
        true => ms_of(to - from),
        false => 0,
    }
}

fn others_of(p: &[u8], names: &Names) -> Around {
    let within = |said: i32, least: usize, otherwise: usize| match usize::try_from(said) {
        Ok(said) if (least..at::PAGE.1).contains(&said) => said,
        _ => otherwise,
    };
    let count_at = within(i32_at(p, at::DRIVERS_OFFSET), 1, at::NUM_CARS);
    // Longer in a later version, and never shorter than what is read here.
    let size = within(i32_at(p, at::DRIVER_SIZE), driver::SPEED + 4, driver::SIZE);
    let me = i32_at(p, at::VEHICLE + driver::SLOT);
    let count = usize::try_from(i32_at(p, count_at)).unwrap_or_default();
    let cars = (0..count.min(driver::MOST))
        .map(|n| count_at + 4 + n * size)
        .filter(|car| car + driver::SPEED < p.len())
        .filter(|car| i32_at(p, car + driver::SLOT) != me)
        .map(|car| {
            let whole = |offset: usize| i32_at(p, car + offset);
            let fraction = f32_at(p, car + driver::LAP_FRACTION);
            OtherCar {
                id: whole(driver::SLOT),
                name: Name::new(&text_at(p, car + driver::NAME, 64)),
                number: match whole(driver::NUMBER) {
                    number if number > 0 => Name::new(&number.to_string()),
                    _ => Name::default(),
                },
                class: Name::new(names.class(whole(driver::CLASS))),
                place: Some(whole(driver::PLACE)).filter(|&place| place > 0),
                class_place: Some(whole(driver::CLASS_PLACE)).filter(|&place| place > 0),
                track_position: (fraction >= 0.0).then(|| fraction.min(1.0)),
                position_m: Some(place_of(f32s_at(p, car + driver::POSITION)))
                    .filter(|[x, y, z]| (*x, *y, *z) != (0.0, 0.0, 0.0)),
                speed_kmh: Some(known(f32_at(p, car + driver::SPEED)) * 3.6),
                laps: Some(whole(driver::COMPLETED_LAPS)).filter(|&laps| laps >= 0),
                last_lap_ms: lap_of(p, car + driver::LAST_SECTORS),
                best_lap_ms: lap_of(p, car + driver::BEST_SECTORS),
                in_pit_lane: Some(whole(driver::IN_PIT_LANE)).and_then(|said| match said {
                    0 => Some(false),
                    1 => Some(true),
                    _ => None,
                }),
            }
        })
        .collect();
    Around {
        cars,
        facing: facing_of(p),
        beside: None,
    }
}

/// One tick, or `None` where the page is another version's or nobody's.
pub fn reading_of(p: &[u8], names: &Names) -> Option<Reading> {
    if i32_at(p, at::VERSION_MAJOR) != at::MAJOR {
        return None;
    }
    let length = known(f32_at(p, at::LAYOUT_LENGTH));
    let fraction = f32_at(p, at::LAP_FRACTION).clamp(0.0, 1.0);
    let completed_laps = i32_at(p, at::COMPLETED_LAPS).max(0);
    let starts = f32s_at(p, at::SECTOR_STARTS);
    let sector = sector_of(p, fraction, starts);
    let seconds = |offset: usize| ms_of(f32_at(p, offset) as f64);

    Some(Reading {
        car: car_of(p),
        session: Session {
            status: status_of(p),
            kind: session_kind_of(i32_at(p, at::GAME_MODE), i32_at(p, at::SESSION)),
            completed_laps,
            total_laps: i32_at(p, at::TOTAL_LAPS).max(0),
            position: i32_at(p, at::PLACE).max(0),
            current_lap_ms: seconds(at::CURRENT_LAP),
            last_lap_ms: seconds(at::LAST_LAP),
            best_lap_ms: seconds(at::BEST_LAP),
            session_time_left_ms: known(f32_at(p, at::TIME_REMAINING)) * 1000.0,
            current_sector: sector,
            last_sector_ms: last_sector(p, sector),
            track_position: fraction,
            distance_travelled_m: (completed_laps as f32 + fraction) * length,
            car_position_m: place_of(doubles(p, player::POSITION)),
            fuel_per_lap: known(f32_at(p, at::FUEL_PER_LAP)),
            compound: Name::new(compound_of(i32_at(p, at::COMPOUND))),
            in_pit_lane: i32_at(p, at::IN_PIT_LANE) == 1,
            engine_map: i32_at(p, at::ENGINE_MAP).max(0),
            // −1 is a lap nobody judges, and nought until the lights go green:
            // the first lap of every race would be a spoilt one.
            lap_is_valid: i32_at(p, at::LAP_VALID) != 0 || before_the_green(p),
            ..Session::default()
        },
        fixed: Fixed {
            car_model: names.car(i32_at(p, at::VEHICLE + driver::MODEL)),
            track: text_at(p, at::TRACK, 64),
            track_config: text_at(p, at::LAYOUT, 64),
            driver_name: text_at(p, at::PLAYER_NAME, 64),
            sector_count: if sector_at(1.0, starts) == 2 { 3 } else { 0 },
            max_rpm: rpm_of(f32_at(p, at::ENGINE_MAX)),
            max_fuel_litres: known(f32_at(p, at::FUEL_CAPACITY)),
            track_length_m: length,
            car_class: names
                .class(i32_at(p, at::VEHICLE + driver::CLASS))
                .to_string(),
        },
        capabilities: super::CAPABILITIES,
        around: Some(others_of(p, names)),
    })
}

#[cfg(test)]
pub mod tests {
    use super::super::names::tests::some;
    use super::*;

    fn put(page: &mut [u8], offset: usize, value: f32) {
        page[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn put_i32(page: &mut [u8], offset: usize, value: i32) {
        page[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn put_f64(page: &mut [u8], offset: usize, value: f64) {
        page[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    fn put_text(page: &mut [u8], offset: usize, value: &str) {
        page[offset..offset + value.len()].copy_from_slice(value.as_bytes());
    }

    /// In a race at three laps and a half of twelve, four kilometres each, with
    /// three on the page: the driver, one car, and an empty place past them.
    pub fn a_page() -> Vec<u8> {
        let mut p = vec![0u8; at::PAGE.1];
        for (offset, value) in [
            (0, 3),
            (4, 6),
            (8, 2_008),
            (12, 328),
            (16, 3),
            (780, 2),
            (812, 12),
            (988, 4),
            (1_028, 3),
            (1_032, 1),
            (1_036, 2),
            (1_196 + 68, 3),
            (1_196 + 72, 7),
            (1_196 + 92, 11),
            (1_408, 4),
            (1_848, 2),
            (2_008, 2),
        ] {
            put_i32(&mut p, offset, value);
        }
        put_text(&mut p, 600, "A Circuit");
        put_text(&mut p, 664, "Grand Prix");
        put_text(&mut p, 1_324, "The Driver");
        for (offset, value) in [
            (736, 4_000.0),
            (740, 0.0),
            (744, 0.3),
            (748, 0.7),
            (820, -1.0),
            (1_044, 0.5),
            (1_068, 88.5),
            (1_084, 89.25),
            (1_088, 30.0),
            (1_092, 61.5),
            (1_096, 89.25),
            (1_100, 45.0),
            (1_104, 31.5),
            (1_108, -1.0),
            (1_132, -0.25),
        ] {
            put(&mut p, offset, value);
        }
        for (n, slot) in [(0, 11), (1, 12)] {
            let car = 2_012 + n * 328;
            put_text(&mut p, car, ["The Driver", "Ann"][n]);
            put_i32(&mut p, car + 64, 40 + n as i32);
            put_i32(&mut p, car + 68, 3);
            put_i32(&mut p, car + 92, slot);
            put_i32(&mut p, car + 132, 4 + n as i32);
            put_i32(&mut p, car + 136, 2 + n as i32);
            put(&mut p, car + 144, 0.25);
            put(&mut p, car + 148, 10.0);
            put(&mut p, car + 152, 5.0);
            put(&mut p, car + 156, 20.0);
            put_i32(&mut p, car + 164, 3);
            put(&mut p, car + 196, 90.0);
            put(&mut p, car + 208, -1.0);
            put_i32(&mut p, car + 224, 1);
            put(&mut p, car + 252, 50.0);
        }
        p
    }

    #[test]
    fn every_field_of_the_session_is_its_own() {
        let mut p = a_page();
        for (offset, value) in [(56, 11.0), (64, 12.0), (72, 13.0)] {
            put_f64(&mut p, offset, value);
        }
        put(&mut p, 820, 600.0);
        put(&mut p, 1_464, 2.5);
        put_i32(&mut p, 848, 1);
        put_i32(&mut p, 1_940, 6);
        let r = reading_of(&p, &some()).expect("a car");
        assert_eq!(
            r.session,
            Session {
                status: Status::Live,
                kind: SessionKind::Race,
                completed_laps: 3,
                total_laps: 12,
                position: 4,
                current_lap_ms: 45_000,
                last_lap_ms: 89_250,
                best_lap_ms: 88_500,
                session_time_left_ms: 600_000.0,
                current_sector: 1,
                last_sector_ms: 31_500,
                track_position: 0.5,
                distance_travelled_m: 14_000.0,
                car_position_m: [11.0, 12.0, -13.0],
                fuel_per_lap: 2.5,
                compound: Name::new("Soft"),
                in_pit_lane: true,
                engine_map: 6,
                lap_is_valid: true,
                ..Session::default()
            }
        );
        for (phase, counts) in [(3, true), (5, false)] {
            put_i32(&mut p, at::LAP_VALID, 0);
            put_i32(&mut p, at::PHASE, phase);
            let session = reading_of(&p, &some()).expect("a car").session;
            assert_eq!(session.lap_is_valid, counts, "phase {phase}");
        }
        put(&mut p, 1_400, 100.0 * std::f32::consts::PI);
        put(&mut p, 1_460, 110.0);
        assert_eq!(
            reading_of(&p, &some()).expect("a car").fixed,
            Fixed {
                car_model: "A Car".into(),
                track: "A Circuit".into(),
                track_config: "Grand Prix".into(),
                driver_name: "The Driver".into(),
                sector_count: 3,
                max_rpm: 3_000,
                max_fuel_litres: 110.0,
                track_length_m: 4_000.0,
                car_class: "GTR 3".into(),
            }
        );
    }

    #[test]
    fn every_field_of_the_car_is_its_own() {
        let mut p = vec![0u8; at::PAGE.1];
        for (offset, value) in [
            (1_132, 0.75),
            (1_392, 50.0),
            (1_396, 200.0 * std::f32::consts::PI),
            (1_440, 2.0 * G),
            (1_444, G),
            (1_448, 4.0 * G),
            (1_456, 25.0),
            (1_500, 0.75),
            (1_508, 0.5),
            (1_516, 0.875),
            (1_524, -0.125),
            (1_596, 0.4375),
        ] {
            put(&mut p, offset, value);
        }
        for (offset, value) in [(104, 1.0), (112, 2.0), (120, -40.0), (328, -1.25)] {
            put_f64(&mut p, offset, value);
        }
        for wheel in 0..4 {
            let n = wheel as f32;
            put_f64(&mut p, 392 + wheel * 8, 0.25 + n as f64);
            put_f64(&mut p, 456 + wheel * 8, -0.5 - n as f64);
            put_f64(&mut p, 488 + wheel * 8, 1.0 + n as f64);
            put(&mut p, 1_680 + wheel * 4, 1.0 - 0.125 * n);
            put(&mut p, 1_712 + wheel * 4, (26.0 + n) * KPA_A_PSI);
            for (third, value) in [70.0, 80.0, 90.0].into_iter().enumerate() {
                put(&mut p, 1_744 + wheel * 24 + third * 4, value + n);
            }
            put(&mut p, 1_856 + wheel * 16, 300.0 + n);
            put(&mut p, 1_968 + wheel * 4, 3_000.0 + n);
        }
        for (offset, value) in [
            (1_408, -1),
            (1_536, 5),
            (1_540, 5),
            (1_572, 1),
            (1_616, 6),
            (1_936, 7),
            (1_952, 1),
            (1_956, 2),
            (1_960, 4),
            (1_964, 5),
        ] {
            put_i32(&mut p, offset, value);
        }
        assert_eq!(
            car_of(&p),
            Car {
                speed_kmh: 180.0,
                rpm: 6_000,
                gear: -1,
                throttle: 0.75,
                brake: 0.5,
                clutch: 0.875,
                steer_angle: -0.125,
                fuel_litres: 25.0,
                acc_g: [2.0, 1.0, -4.0],
                local_velocity_ms: [1.0, 2.0, 40.0],
                wheel_load: [3_000.0, 3_001.0, 3_002.0, 3_003.0],
                tyre_pressure_psi: [26.0, 27.0, 28.0, 29.0],
                tyre_wear: [100.0, 87.5, 75.0, 62.5],
                tyre_temp_inner_c: [90.0, 71.0, 92.0, 73.0],
                tyre_temp_middle_c: [80.0, 81.0, 82.0, 83.0],
                tyre_temp_outer_c: [70.0, 91.0, 72.0, 93.0],
                brake_temp_c: [300.0, 301.0, 302.0, 303.0],
                camber_rad: [-0.5, -1.5, -2.5, -3.5],
                suspension_travel: [0.25, 1.25, 2.25, 3.25],
                ride_height_m: [1.5, 3.5],
                brake_bias: 0.5625,
                tc_level: 7,
                tc_in_action: 1.0,
                abs_level: 6,
                abs_in_action: 1.0,
                tyres_off_track: 2,
                reference_delta_s: 0.75,
                force_feedback: 1.25,
                pit_limiter: true,
                ..Car::default()
            }
        );
    }

    /// Everything the game has nothing to say about, which it writes as −1.
    #[test]
    fn what_the_game_does_not_know_is_not_a_measurement() {
        let mut p = vec![0u8; at::PAGE.1];
        for four in (at::BEST_LAP..at::NUM_CARS).step_by(4) {
            put(&mut p, four, -1.0);
        }
        for whole in [at::GEAR, at::ABS_SETTING, at::TC_SETTING, at::PIT_LIMITER] {
            put_i32(&mut p, whole, -1);
        }
        put(&mut p, at::DELTA_TO_BEST, -1_000.0);
        put(&mut p, at::STEERING, 0.0);
        put(&mut p, at::SPEED, 0.0);
        for axis in 0..3 {
            put(&mut p, at::LOCAL_ACCELERATION + axis * 4, 0.0);
        }
        assert_eq!(
            car_of(&p),
            Car {
                gear: -1,
                acc_g: [0.0, 0.0, -0.0],
                ..Car::default()
            }
        );
    }

    #[test]
    fn a_sector_is_the_one_the_car_is_in_and_its_time_the_one_before() {
        let mut p = a_page();
        put(&mut p, at::CURRENT_SECTORS + 4, 62.75);
        let mut finished = |fraction: f32, said: i32| {
            put(&mut p, at::LAP_FRACTION, fraction);
            put_i32(&mut p, at::TRACK_SECTOR, said);
            let session = reading_of(&p, &some()).expect("a car").session;
            (session.current_sector, session.last_sector_ms)
        };
        assert_eq!(finished(0.1, 1), (0, 27_750), "the last of the lap before");
        assert_eq!(finished(0.3, 2), (1, 31_500));
        assert_eq!(finished(0.9, 0), (2, 31_250));
        assert_eq!(finished(0.3001, 1).0, 0, "by the game's own count");
        assert_eq!(finished(0.9, -1).0, 2, "and by the place without it");
        put(&mut p, at::CURRENT_SECTORS, -1.0);
        put_i32(&mut p, at::TRACK_SECTOR, 2);
        let session = reading_of(&p, &some()).expect("a car").session;
        assert_eq!(session.last_sector_ms, 0, "nobody timed the first");
        assert_eq!(sector_at(0.9, [0.0; 3]), 0, "a circuit without sectors");
    }

    #[test]
    fn the_games_own_numbers_for_status_and_session() {
        use SessionKind::{Practice, Qualifying, Race, TimeAttack, Unknown};
        assert_eq!(
            [-1, 0, 1, 2, 3].map(|session| session_kind_of(3, session)),
            [Unknown, Practice, Qualifying, Race, Practice]
        );
        assert_eq!(session_kind_of(1, 0), TimeAttack);
        let mut p = a_page();
        for (offset, status) in [
            (at::IN_MENUS, Status::Off),
            (at::PAUSED, Status::Paused),
            (at::IN_REPLAY, Status::Replay),
        ] {
            put_i32(&mut p, offset, 1);
            assert_eq!(status_of(&p), status);
        }
        assert_eq!(
            (-1..8).filter(|&m| off_the_road(m)).collect::<Vec<_>>(),
            [2, 3, 4]
        );
    }

    #[test]
    fn the_others_are_listed_and_the_driver_is_not() {
        let around = reading_of(&a_page(), &some())
            .and_then(|r| r.around)
            .expect("a list");
        assert_eq!(
            around.cars,
            [OtherCar {
                id: 12,
                name: Name::new("Ann"),
                number: Name::new("41"),
                class: Name::new("GTR 3"),
                place: Some(5),
                class_place: Some(3),
                track_position: Some(0.25),
                position_m: Some([10.0, 5.0, -20.0]),
                speed_kmh: Some(180.0),
                laps: Some(3),
                last_lap_ms: Some(90_000),
                best_lap_ms: None,
                in_pit_lane: Some(true),
            }]
        );
    }

    /// At a yaw of −1.536 the car was doing over 140 km/h to the east, and
    /// 0.035 of it to the south.
    #[test]
    fn a_car_faces_away_from_its_yaw_and_its_left_is_on_the_left() {
        let mut p = a_page();
        put_f64(&mut p, player::ORIENTATION + 8, std::f64::consts::PI);
        let facing = facing_of(&p).expect("a direction");
        // North, with the east to the right of it.
        let seen = facing.seen_from([0.0; 3], [3.0, 0.0, -10.0]);
        assert!((seen[0] - 10.0).abs() < 1e-4, "ahead");
        assert!((seen[1] + 3.0).abs() < 1e-4, "to the right");

        put_f64(&mut p, player::ORIENTATION + 8, -1.536);
        let ahead = facing_of(&p).expect("a direction").forward;
        assert!((ahead[0] - 0.999).abs() < 1e-3);
        assert!((ahead[2] - 0.035).abs() < 1e-3);
    }

    /// A later minor version may make a driver longer, or begin them further
    /// on, and says so itself. One that says nonsense is read as this one.
    #[test]
    fn the_page_says_where_its_drivers_are() {
        let old = a_page();
        let mut p = old.clone();
        p[2_008..].fill(0);
        put_i32(&mut p, 8, 2_108);
        put_i32(&mut p, 12, 400);
        put_i32(&mut p, 2_108, 2);
        for n in 0..2 {
            let (from, to) = (2_012 + n * 328, 2_112 + n * 400);
            p[to..to + 328].copy_from_slice(&old[from..from + 328]);
        }
        assert_eq!(others_of(&p, &some()), others_of(&old, &some()));

        for (at_offset, size) in [(-1, -1), (i32::MAX, i32::MAX), (0, 4)] {
            let mut p = old.clone();
            put_i32(&mut p, 8, at_offset);
            put_i32(&mut p, 12, size);
            assert_eq!(others_of(&p, &some()), others_of(&old, &some()));
        }
        let mut p = old.clone();
        put_i32(&mut p, 2_008, i32::MAX);
        assert!(others_of(&p, &some()).cars.len() <= driver::MOST);
    }

    #[test]
    fn another_major_version_and_an_empty_page_are_no_reading() {
        assert!(reading_of(&vec![0u8; at::PAGE.1], &some()).is_none());
        let mut p = a_page();
        put_i32(&mut p, 0, 4);
        assert!(reading_of(&p, &some()).is_none());
    }
}
