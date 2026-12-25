//! Tests for RaceRoom against pages the game actually wrote.
//!
//! # Where the pages come from
//!
//! Shared memory 3.6, on 25 December 2026: **an Alpine A110 Cup in a race of ten
//! minutes at the Algarve, Grand Prix, with five cars of the computer's.** Each
//! file is the whole page: its length, then the offset and the bytes of every
//! stretch that is not zeros. The drivers are called "Car 0" to "Car 5" and
//! their numbers with the game's own service are nought; nothing else is
//! changed.
//!
//! * **Rolling**: behind the leader to a rolling start, a car fifteen metres
//!   ahead on the left, as the game's own window showed it.
//! * **Right**: a right-hander in third, on the lap that is spoilt a second later.
//! * **Spoilt**: the same lap once it no longer counts, side by side with a car.
//! * **Line**: over the line after it, 2:48.060 on the game's own screen.
//! * **Clean**: in another race, the lap after one of 3:06.805 that counted.

use ac_core::games::page::{f32_at, f64_at};
use ac_core::games::raceroom::clock::LapClock;
use ac_core::games::raceroom::layout::{self, player};
use ac_core::games::raceroom::names::Names;
use ac_core::games::raceroom::reading::reading_of;
use ac_core::games::reading::{Reading, SessionKind, Status};

fn page(text: &str) -> Vec<u8> {
    let mut lines = text.lines();
    let mut page = vec![0; lines.next().and_then(|n| n.parse().ok()).expect("a length")];
    for line in lines {
        let (offset, hex) = line.split_once(' ').expect("offset and bytes");
        let offset: usize = offset.parse().expect("an offset");
        for (n, pair) in hex.as_bytes().chunks(2).enumerate() {
            let pair = std::str::from_utf8(pair).expect("ascii");
            page[offset + n] = u8::from_str_radix(pair, 16).expect("hex");
        }
    }
    page
}

fn rolling_page() -> Vec<u8> {
    page(include_str!("raceroom_pages/rolling.txt"))
}
fn right_page() -> Vec<u8> {
    page(include_str!("raceroom_pages/right.txt"))
}
fn spoilt_page() -> Vec<u8> {
    page(include_str!("raceroom_pages/spoilt.txt"))
}
fn line_page() -> Vec<u8> {
    page(include_str!("raceroom_pages/line.txt"))
}

fn clean_page() -> Vec<u8> {
    page(include_str!("raceroom_pages/clean.txt"))
}

fn read(page: &[u8]) -> Reading {
    reading_of(page, &Names::default()).expect("a car")
}

pub fn right() -> Reading {
    read(&right_page())
}

/// The others as the driver sees them: metres ahead and to the left.
fn seen(reading: &Reading) -> Vec<[f32; 2]> {
    let around = reading.around.as_ref().expect("cars around");
    let facing = around.facing.expect("a direction");
    let mut seen: Vec<_> = around
        .cars
        .iter()
        .filter_map(|car| car.position_m)
        .map(|there| facing.seen_from(reading.session.car_position_m, there))
        .map(|[ahead, left, _]| [ahead, left])
        .collect();
    seen.sort_by(|a, b| a[0].abs().total_cmp(&b[0].abs()));
    seen
}

#[test]
fn the_circuit_and_the_field_are_there() {
    let reading = right();
    assert_eq!(reading.fixed.track, "Autodromo Internacional do Algarve");
    assert_eq!(reading.fixed.track_config, "Grand Prix");
    assert_eq!(reading.fixed.driver_name, "Car 0");
    assert_eq!(reading.fixed.max_fuel_litres, 95.0);
    assert_eq!(
        (reading.fixed.max_rpm, reading.fixed.sector_count),
        (7_000, 3)
    );
    assert!((reading.fixed.track_length_m - 4_628.3).abs() < 0.1);
    assert_eq!(seen(&reading).len(), 5, "everybody but the driver");
}

/// The wheel to the right, the car pushed to the right, the outer wheels
/// pressed.
#[test]
fn a_right_hander_reads_as_one() {
    let car = right().car;
    assert!((car.speed_kmh - 130.5).abs() < 0.1);
    assert_eq!(car.gear, 3);
    assert!(car.steer_angle > 0.19);
    assert!((car.acc_g[0] + 0.711).abs() < 0.001, "{:?}", car.acc_g);
    assert!(car.acc_g[2] > 0.17, "on the throttle: {:?}", car.acc_g);
    assert!(car.local_velocity_ms[2] > 35.0, "forwards");
    assert!(car.wheel_load[0] > car.wheel_load[1] && car.wheel_load[2] > car.wheel_load[3]);
    assert!(
        car.suspension_travel[0] > car.suspension_travel[1]
            && car.suspension_travel[2] > car.suspension_travel[3]
    );
}

#[test]
fn the_wheels_are_in_the_programs_units() {
    let reading = read(&line_page());
    let car = &reading.car;
    // 170 kPa on the game's own tyre display.
    assert!((car.tyre_pressure_psi[0] - 24.7).abs() < 0.05);
    assert!(
        (car.tyre_wear[0] - 99.14).abs() < 0.01,
        "what is left of it"
    );
    assert!(
        car.camber_rad.iter().all(|&lean| lean < -0.04),
        "leaning in"
    );
    // The inner thirds run hotter with so much camber.
    for wheel in 0..4 {
        assert!(car.tyre_temp_inner_c[wheel] > car.tyre_temp_outer_c[wheel] + 1.0);
    }
    assert!((car.brake_bias - 0.55).abs() < 0.001, "55% to the front");
    assert!((car.fuel_litres - 28.09).abs() < 0.01);
}

#[test]
fn the_lap_is_the_one_the_game_showed() {
    let session = read(&line_page()).session;
    assert_eq!(
        (session.status, session.kind),
        (Status::Live, SessionKind::Race)
    );
    assert_eq!((session.last_lap_ms, session.best_lap_ms), (168_060, 0));
    assert_eq!((session.completed_laps, session.position), (1, 6));
    assert_eq!(session.current_sector, 0);
    assert_eq!(session.last_sector_ms, 75_811, "of the lap before");
    assert_eq!(session.total_laps, 0, "against the clock");
    assert!((session.session_time_left_ms - 431_489.0).abs() < 1.0);
}

/// Below nought is faster than the best lap: the same place was passed 3.9
/// seconds sooner than on it, by the recording of both.
#[test]
fn the_games_delta_is_minus_when_faster() {
    let reading = read(&clean_page());
    let session = &reading.session;
    assert!(session.lap_is_valid);
    assert_eq!(
        (session.best_lap_ms, session.last_lap_ms),
        (186_805, 186_805)
    );
    assert!((reading.car.reference_delta_s - -3.913).abs() < 0.001);
}

/// Behind the leader the page calls the lap one that does not count.
#[test]
fn a_rolling_start_spoils_nothing() {
    let reading = read(&rolling_page());
    assert!(reading.session.lap_is_valid);
    let near = seen(&reading)[0];
    assert!(
        (near[0] - 14.86).abs() < 0.1 && (near[1] - 4.9).abs() < 0.1,
        "{near:?}"
    );
    assert!(right().session.lap_is_valid);
    assert!(!read(&spoilt_page()).session.lap_is_valid);
}

/// The whole time the game gave at the line says when the lap began, and the
/// time kept for it in the middle has to agree.
#[test]
fn a_spoilt_lap_keeps_its_time() {
    let mut clock = LapClock::default();
    let mut timed = |page: &[u8]| {
        let mut session = read(page).session;
        clock.keep(page, &mut session);
        session.current_lap_ms
    };
    assert_eq!(timed(&right_page()), 17_505);
    let (spoilt, line) = (spoilt_page(), line_page());
    assert_eq!(
        read(&spoilt).session.current_lap_ms,
        0,
        "the game says none"
    );
    let kept = timed(&spoilt);
    let since = |page: &[u8]| f64_at(page, player::SECONDS);
    let whole = 168.060 + f64::from(f32_at(&line, layout::CURRENT_LAP));
    let expected = (whole - (since(&line) - since(&spoilt))) * 1_000.0;
    assert!(
        (f64::from(kept) - expected).abs() < 20.0,
        "{kept} {expected}"
    );
    assert!((29_000..30_000).contains(&kept));
}

#[test]
fn a_car_alongside_is_on_its_side() {
    let near = seen(&read(&spoilt_page()))[0];
    assert!(
        (near[0] + 2.4).abs() < 0.1 && (near[1] - 2.2).abs() < 0.1,
        "{near:?}"
    );
}
