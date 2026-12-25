//! Tests for Automobilista 2 against pages the game actually wrote.
//!
//! # Where the pages come from
//!
//! Version 1.7.0.25, shared memory version 14, on 25 December 2026: **a
//! Chevrolet Cruze Stock Car 2024 at Interlagos with eighteen cars of the
//! computer's.** Each file is one whole page: its length, then the offset and
//! the bytes of every stretch that is not zeros. The names of the drivers are
//! "Car 0" to "Car 18", and nothing else in them is changed.
//!
//! * **Braking**: into the first corner in fourth, on the lap after one of
//!   2:27.794, which is what the game's own screen showed.
//! * **Right**: a right-hander in second, off both pedals' extremes.
//! * **Race**: the first lap of ten, with no lap finished and no time left to
//!   count down.
//!
//! The game's header says pounds per square inch and milliseconds where the
//! page has kilopascals and seconds, so the numbers here are the ones the
//! game showed its driver.

use ac_core::games::automobilista2::reading::reading_of;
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

fn braking() -> Reading {
    reading_of(&page(include_str!("automobilista2_pages/braking.txt"))).expect("a page")
}

fn right() -> Reading {
    reading_of(&page(include_str!("automobilista2_pages/right.txt"))).expect("a page")
}

fn race() -> Reading {
    reading_of(&page(include_str!("automobilista2_pages/race.txt"))).expect("a page")
}

#[test]
fn the_car_the_circuit_and_the_field_are_named() {
    let reading = braking();
    assert_eq!(reading.fixed.car_model, "Chevrolet Cruze Stock Car 2024");
    assert_eq!(reading.fixed.track, "Interlagos");
    assert_eq!(reading.fixed.driver_name, "Car 0");
    assert_eq!(reading.fixed.sector_count, 3);
    assert!((4_200.0..4_400.0).contains(&reading.fixed.track_length_m));
    let others = &reading.around.as_ref().expect("cars around").cars;
    assert_eq!(others.len(), 18, "everybody but the driver");
    assert!(others.iter().all(|car| car.class == others[0].class));
}

#[test]
fn braking_reads_as_braking() {
    let car = braking().car;
    assert!((car.speed_kmh - 174.4).abs() < 0.1);
    assert_eq!(car.gear, 4);
    assert!(car.brake > 0.3 && car.throttle < 0.05);
    assert!((car.acc_g[2] + 0.44).abs() < 0.01, "{:?}", car.acc_g);
}

/// Both to the same side as in rFactor 2.
#[test]
fn a_right_hander_reads_as_one() {
    let car = right().car;
    assert!(car.steer_angle > 0.12);
    assert!((car.acc_g[0] + 0.66).abs() < 0.01, "{:?}", car.acc_g);
}

#[test]
fn the_units_are_the_programs() {
    let reading = braking();
    let psi = reading.car.tyre_pressure_psi;
    assert!((psi[0] - 28.56).abs() < 0.05, "{psi:?}");
    assert!(psi.iter().all(|psi| (27.0..29.5).contains(psi)));
    assert!((reading.car.fuel_litres - 24.71).abs() < 0.01);
    assert!((reading.session.session_time_left_ms - 3_088_666.0).abs() < 1.0);
    let brakes = reading.car.brake_temp_c;
    assert!((brakes[0] - 176.0).abs() < 1.0 && brakes[2] < 120.0);
    let carcass = reading.car.tyre_core_temp_c;
    assert!((carcass[0] - 71.0).abs() < 1.0, "{carcass:?}");
}

#[test]
fn the_lap_is_the_one_the_game_showed() {
    let session = braking().session;
    assert_eq!(session.status, Status::Live);
    assert_eq!(session.kind, SessionKind::Practice);
    assert_eq!(session.last_lap_ms, 147_794);
    assert_eq!(session.best_lap_ms, 147_794);
    assert_eq!(session.completed_laps, 1);
    assert_eq!(session.position, 19);
    assert_eq!(session.current_sector, 0);
    assert!(session.lap_is_valid && !session.in_pit_lane);
}

/// Every time not yet set is −1 or −123 on the page, and never a lap.
#[test]
fn the_first_lap_of_a_race_has_no_times() {
    let reading = race();
    assert_eq!(reading.session.kind, SessionKind::Race);
    assert_eq!(reading.session.total_laps, 10);
    assert_eq!(reading.session.completed_laps, 0);
    assert_eq!(reading.session.last_lap_ms, 0);
    assert_eq!(reading.session.best_lap_ms, 0);
    assert_eq!(reading.session.session_time_left_ms, 0.0);
    let others = &reading.around.as_ref().expect("cars around").cars;
    assert!(others.iter().all(|car| car.last_lap_ms.is_none()));
    let mut places: Vec<_> = others.iter().filter_map(|car| car.place).collect();
    places.sort_unstable();
    assert_eq!(places, (1..=18).collect::<Vec<_>>());
}

/// The car goes the way it points, and what is on the left of a map is what
/// the reading calls left.
#[test]
fn the_cars_world_is_the_maps() {
    for reading in [braking(), right(), race()] {
        let facing = reading
            .around
            .as_ref()
            .expect("cars around")
            .facing
            .expect("a direction");
        assert!((facing.left[0] - facing.forward[2]).abs() < 1e-3);
        assert!((facing.left[2] + facing.forward[0]).abs() < 1e-3);
        assert!(reading.car.local_velocity_ms[2] > 15.0, "forwards");
    }
}
