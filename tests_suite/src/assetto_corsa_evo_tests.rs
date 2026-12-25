//! Tests for Assetto Corsa EVO against pages the game actually wrote.
//!
//! # Where the pages come from
//!
//! Version 0.10.2, shared memory "1.0", on 25 December 2026: **an Abarth 695
//! Biposto on a race weekend at Paul Ricard, layout 3A, with nine cars of the
//! computer's.** Each file is one whole page: its length, then the offset and
//! the bytes of every stretch that is not zeros. The driver is called "Car 0"
//! and their car has a made-up identifier, and nothing else is changed.
//!
//! * **Braking**: into a corner in fourth, on the lap after one of 2:22.494
//!   that did not count.
//! * **Right**: a right-hander in second, a car six metres behind.
//! * **Valid**: over the line after 2:21.915, the first lap that counted, which
//!   is what the game's own screen showed.
//! * **Race**: the first lap of ten.
//!
//! The page that names the session is one and the same file for all four: the
//! game writes it once, in practice, and it says "Practice" in the race.

use ac_core::games::assetto_corsa_evo::reading::reading_of;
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

macro_rules! reading {
    ($name:ident) => {
        pub fn $name() -> Reading {
            let [physics, graphics] = [
                include_str!(concat!(
                    "assetto_corsa_evo_pages/",
                    stringify!($name),
                    ".physics.txt"
                )),
                include_str!(concat!(
                    "assetto_corsa_evo_pages/",
                    stringify!($name),
                    ".graphics.txt"
                )),
            ];
            let weekend = include_str!("assetto_corsa_evo_pages/weekend.static.txt");
            reading_of(&page(physics), &page(graphics), &page(weekend)).expect("a packet")
        }
    };
}

reading!(braking);
reading!(right);
reading!(valid);
reading!(race);

#[test]
fn the_car_the_circuit_and_the_field_are_named() {
    let reading = braking();
    assert_eq!(reading.fixed.car_model, "Abarth 695 Biposto");
    assert_eq!(reading.fixed.track, "Paul Ricard");
    assert_eq!(reading.fixed.track_config, "Layout 3A");
    assert_eq!(reading.fixed.driver_name, "Car 0");
    assert_eq!(reading.fixed.max_fuel_litres, 35.0);
    assert!((reading.fixed.track_length_m - 3_793.0).abs() < 1.0);
    let others = &reading.around.as_ref().expect("cars around").cars;
    assert_eq!(others.len(), 9, "everybody but the driver");
}

#[test]
fn braking_reads_as_braking() {
    let car = braking().car;
    assert!((car.speed_kmh - 129.7).abs() < 0.1);
    assert_eq!(car.gear, 4);
    assert!(car.brake >= 0.3 && car.throttle < 0.05);
    assert!((car.acc_g[2] + 0.307).abs() < 0.001, "{:?}", car.acc_g);
}

/// The page has the left edge and the right one of every tyre. In a
/// right-hander the left one is the outer on the left of the car.
#[test]
fn the_edges_of_the_tread_are_the_inner_and_the_outer() {
    let page = page(include_str!("assetto_corsa_evo_pages/right.graphics.txt"));
    let edge = |wheel: usize, at: usize| {
        let at = 244 + wheel * 256 + at * 4;
        f32::from_le_bytes([page[at], page[at + 1], page[at + 2], page[at + 3]])
    };
    let reading = right();
    assert!(reading.capabilities.tyre_edge_temps);
    let car = reading.car;
    for (wheel, inner, outer) in [(0, 2, 0), (1, 0, 2), (2, 2, 0), (3, 0, 2)] {
        assert_eq!(car.tyre_temp_inner_c[wheel], edge(wheel, inner));
        assert_eq!(car.tyre_temp_outer_c[wheel], edge(wheel, outer));
    }
    assert!((20.0..60.0).contains(&car.tyre_temp_middle_c[0]));
    assert!(
        car.tyre_temp_outer_c[0] > car.tyre_temp_inner_c[0],
        "the loaded one"
    );
}

/// The game has minus on the left and plus on the right for the same lean.
#[test]
fn the_camber_is_on_one_scale() {
    let page = page(include_str!("assetto_corsa_evo_pages/braking.physics.txt"));
    let raw: [f32; 4] = std::array::from_fn(|wheel| {
        let at = 168 + wheel * 4;
        f32::from_le_bytes([page[at], page[at + 1], page[at + 2], page[at + 3]])
    });
    let read = braking().car.camber_rad;
    assert_eq!(read, [raw[0], -raw[1], raw[2], -raw[3]]);
    assert!(read[0] < 0.0 && read[1] < 0.0, "{read:?}");
}

/// Both to the same side as in rFactor 2.
#[test]
fn a_right_hander_reads_as_one() {
    let car = right().car;
    assert!(car.steer_angle > 0.08);
    assert!((car.acc_g[0] + 0.592).abs() < 0.001, "{:?}", car.acc_g);
}

#[test]
fn the_wheels_are_in_the_programs_units() {
    let reading = braking();
    let car = &reading.car;
    assert!((car.tyre_pressure_psi[0] - 26.49).abs() < 0.01);
    assert!((car.tyre_core_temp_c[0] - 44.9).abs() < 0.1);
    assert!(car.brake_temp_c[0] > 180.0 && car.brake_temp_c[2] < 60.0);
    assert!((car.fuel_litres - 27.0).abs() < 0.01);
    // Three laps on: the fronts have lost the more, and none is a fraction.
    let pads = car.brake_pad_mm;
    assert!(
        (pads[0] - 29.79).abs() < 0.01 && pads[2] > pads[0],
        "{pads:?}"
    );
    assert!((race().car.brake_pad_mm[0] - 30.0).abs() < 0.01);
    assert!(reading.capabilities.brake_wear && reading.capabilities.ride_height);
    assert!(!reading.capabilities.tyre_wear);
}

#[test]
fn the_lap_is_the_one_the_game_showed() {
    let session = valid().session;
    assert_eq!(session.status, Status::Live);
    assert_eq!(session.kind, SessionKind::Practice);
    assert_eq!(
        (session.last_lap_ms, session.best_lap_ms),
        (141_915, 141_915)
    );
    assert_eq!(session.completed_laps, 4);
    assert_eq!(session.position, 10, "last of ten");
    assert!(session.lap_is_valid && !session.in_pit_lane);
    assert!((session.fuel_per_lap - 0.65).abs() < 0.01);
    assert_eq!(session.session_time_left_ms, 3_216_487.0);

    let before = braking().session;
    assert_eq!(before.last_lap_ms, 142_494);
    assert_eq!(before.best_lap_ms, 0, "the laps before it did not count");
}

/// The page still says "Practice", and counts half an hour down.
#[test]
fn a_race_after_a_practice_is_a_race() {
    let session = race().session;
    assert_eq!(session.kind, SessionKind::Race);
    assert_eq!((session.total_laps, session.completed_laps), (10, 0));
    assert_eq!((session.last_lap_ms, session.best_lap_ms), (0, 0));
    assert_eq!(session.session_time_left_ms, 0.0);
    assert_eq!(session.position, 10);
}

/// The car goes the way it points, and what is on the left of a map is what
/// the reading calls left.
#[test]
fn the_cars_world_is_the_maps() {
    for reading in [braking(), right(), valid(), race()] {
        let around = reading.around.as_ref().expect("cars around");
        let facing = around.facing.expect("a direction");
        assert!((facing.left[0] - facing.forward[2]).abs() < 0.02);
        assert!((facing.left[2] + facing.forward[0]).abs() < 0.02);
        assert!(reading.car.local_velocity_ms[2] > 15.0, "forwards");
    }
}

/// Which the game's own mirror showed in the middle.
#[test]
fn the_car_behind_is_behind() {
    let reading = right();
    let around = reading.around.as_ref().expect("cars around");
    let facing = around.facing.expect("a direction");
    let me = reading.session.car_position_m;
    let near = around
        .cars
        .iter()
        .filter_map(|car| car.position_m)
        .map(|there| facing.seen_from(me, there))
        .min_by(|a, b| a[0].abs().total_cmp(&b[0].abs()))
        .expect("somebody");
    assert!(
        (near[0] + 5.9).abs() < 0.2 && near[1].abs() < 0.5,
        "{near:?}"
    );
}
