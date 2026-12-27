//! The packet of `assets/frontends/beamng/ac_pro_engineer.lua`, the file this
//! program puts into the game's own folder of protocols at a press.
//!
//! The order is that file's. Everything is an `f32` but the marker and the two
//! names; the axes are the game's: x to the east, y to the north, z up. The
//! sides and signs were checked against the path of a recorded lap, on
//! 25 December 2026.

use super::round::Round;
use crate::games::page::{G, f32_at, f32s_at, text_at};
use crate::games::reading::{Car, Fixed, Reading, Session, SessionKind, Status};

pub const MARKER: &[u8] = b"ACP1";
/// The marker, thirty numbers, seven of each wheel, and the names.
pub const PACKET: usize = CAR + CAR_LONG + MAP_LONG;

const SPEED: usize = 4;
const RPM: usize = 8;
const RPM_MOST: usize = 12;
const GEAR: usize = 16;
const THROTTLE: usize = 20;
const BRAKE: usize = 24;
const CLUTCH: usize = 28;
const STEERING: usize = 32;
const FUEL: usize = 36;
const TANK: usize = 40;
const AIR: usize = 44;
const WHEEL_FORCE: usize = 48;
const ABS: usize = 52;
const TC: usize = 56;
const ACCELERATION: usize = 68;
const VELOCITY: usize = 80;
const POSITION: usize = 92;
const LAP: usize = 104;
const LAP_NOW: usize = 108;
const LAP_LAST: usize = 112;
const LAP_BEST: usize = 116;
const SLIP: usize = 124;
const LOAD: usize = 140;
const PRESSURE: usize = 156;
const CORE: usize = 172;
const BRAKES: usize = 204;
const CAMBER: usize = 220;
const CAR: usize = 236;
const CAR_LONG: usize = 48;
const MAP_LONG: usize = 32;

/// Slower than this there is no share of the speed to speak of, metres a
/// second.
const ROLLING_MS: f32 = 3.0;

pub fn is_ours(packet: &[u8]) -> bool {
    packet.len() == PACKET && packet.starts_with(MARKER)
}

pub fn reading_of(p: &[u8], round: &mut Round) -> Option<Reading> {
    if !is_ours(p) {
        return None;
    }
    let speed_ms = f32_at(p, SPEED);
    let air_temp_c = f32_at(p, AIR);
    // Their upright axis grows downwards: a car pressed into the road by a dip
    // read as one thrown off it.
    let [left, down, forward] = f32s_at::<3>(p, ACCELERATION);
    let [x, y, z] = f32s_at::<3>(p, POSITION);
    let place = [x, z, -y];
    let map = text_at(p, CAR + CAR_LONG, MAP_LONG);
    // Counted from one while a lap is being timed, and nought where none is.
    let lap = f32_at(p, LAP) as i32;
    let track_position = round.follow(&map, lap, place);
    // Most of the game's tyres have no heat worked out: they stand at the
    // temperature of the air for ever, which is not a measurement.
    let core = f32s_at::<4>(p, CORE);
    let heat = core.iter().any(|core| (core - air_temp_c).abs() > 1.0);
    let ms = |at: usize| f32_at(p, at).round() as i32;
    Some(Reading {
        car: Car {
            speed_kmh: speed_ms * 3.6,
            rpm: f32_at(p, RPM).round() as i32,
            gear: (f32_at(p, GEAR) as i32).max(-1),
            throttle: f32_at(p, THROTTLE),
            brake: f32_at(p, BRAKE),
            clutch: f32_at(p, CLUTCH),
            // Degrees, and theirs grow to the left.
            steer_angle: -f32_at(p, STEERING).to_radians(),
            fuel_litres: f32_at(p, FUEL),
            acc_g: [left / G, -down / G, forward / G],
            local_velocity_ms: f32s_at(p, VELOCITY),
            // How fast the rubber slides, against how fast the road goes by.
            wheel_slip: f32s_at::<4>(p, SLIP).map(|ms| ms.abs() / speed_ms.abs().max(ROLLING_MS)),
            wheel_load: f32s_at(p, LOAD),
            tyre_pressure_psi: f32s_at(p, PRESSURE),
            tyre_core_temp_c: if heat { core } else { [0.0; 4] },
            brake_temp_c: f32s_at(p, BRAKES),
            camber_rad: f32s_at::<4>(p, CAMBER).map(f32::to_radians),
            air_temp_c,
            abs_in_action: f32_at(p, ABS),
            tc_in_action: f32_at(p, TC),
            force_feedback: f32_at(p, WHEEL_FORCE).abs(),
            ..Car::default()
        },
        session: Session {
            status: Status::Live,
            kind: match lap > 0 {
                true => SessionKind::Hotlap,
                false => SessionKind::Practice,
            },
            completed_laps: (lap - 1).max(0),
            current_lap_ms: ms(LAP_NOW),
            last_lap_ms: ms(LAP_LAST),
            best_lap_ms: ms(LAP_BEST),
            track_position,
            distance_travelled_m: round.travelled_m(),
            car_position_m: place,
            ..Session::default()
        },
        fixed: Fixed {
            car_model: text_at(p, CAR, CAR_LONG),
            track: map,
            max_rpm: f32_at(p, RPM_MOST).round() as i32,
            max_fuel_litres: f32_at(p, TANK),
            track_length_m: round.length_m(),
            ..Fixed::default()
        },
        capabilities: super::CAPABILITIES,
        around: None,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A drive in the game: see `core/tests/recordings/README.md`.
    pub fn drive() -> Vec<(u32, Vec<u8>)> {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/recordings/beamng_hirochi.acp1"
        );
        std::fs::read(file)
            .expect("a recording")
            .as_chunks::<{ 4 + PACKET }>()
            .0
            .iter()
            .map(|row| (crate::games::page::u32_at(row, 0), row[4..].to_vec()))
            .collect()
    }

    fn readings() -> Vec<(f32, Reading)> {
        let mut round = Round::default();
        drive()
            .iter()
            .map(|(ms, packet)| {
                let reading = reading_of(packet, &mut round).expect("ours");
                (*ms as f32 / 1000.0, reading)
            })
            .collect()
    }

    #[test]
    fn a_real_car_is_read_in_our_units() {
        let readings = readings();
        let (_, first) = &readings[0];
        assert_eq!(first.fixed.car_model, "ETK K-Series GT-IV (DCT)");
        assert_eq!(first.fixed.track, "Hirochi Raceway");
        assert_eq!(
            (first.fixed.max_rpm, first.fixed.max_fuel_litres),
            (8500, 50.0)
        );
        assert_eq!(first.session.status, Status::Live);
        for (_, reading) in &readings {
            let car = &reading.car;
            assert!((26.0..31.0).contains(&car.tyre_pressure_psi[0]));
            assert_eq!(car.tyre_core_temp_c, [0.0; 4], "they never warm");
            assert!((40.0..=50.0).contains(&car.fuel_litres));
            assert!((-5.0..0.0).contains(&car.camber_rad[1].to_degrees()));
            assert!(car.acc_g.iter().all(|g| g.abs() < 4.0), "{:?}", car.acc_g);
        }
        // What pushes the car up is what the tyres carry.
        let pushed = |up: bool| {
            let of = readings.iter().map(|(_, r)| &r.car);
            let some = of.filter(|car| (car.acc_g[1] > 0.0) == up);
            let loads: Vec<f32> = some.map(|car| car.wheel_load.iter().sum()).collect();
            loads.iter().sum::<f32>() / loads.len() as f32
        };
        assert!(pushed(true) > pushed(false) * 1.05);
        let hot = |wheel: usize| {
            let all = readings.iter().map(|(_, r)| r.car.brake_temp_c[wheel]);
            all.fold(0.0, f32::max)
        };
        assert!(hot(0) > 200.0 && hot(0) > hot(2), "the fronts work harder");
    }

    /// Everything that has a side, against the path the car took.
    #[test]
    fn a_left_hander_is_a_left_hander_everywhere() {
        let readings = readings();
        let (mut lefts, mut rights) = (0, 0);
        for look in readings.windows(9) {
            let at = |i: usize| look[i].1.session.car_position_m;
            let ([ax, _, az], [bx, _, bz], [cx, _, cz]) = (at(0), at(4), at(8));
            let (from, to) = ([bx - ax, bz - az], [cx - bx, cz - bz]);
            // East and south: a positive turn is clockwise, to the right.
            let turn = (from[0] * to[1] - from[1] * to[0]).atan2(from[0] * to[0] + from[1] * to[1]);
            let car = &look[4].1.car;
            if car.speed_kmh < 60.0 || turn.abs() < 0.12 {
                continue;
            }
            assert_eq!(car.acc_g[0] < 0.0, turn > 0.0, "{turn} and {:?}", car.acc_g);
            assert_eq!(car.steer_angle > 0.0, turn > 0.0, "{turn}");
            let left_side = car.wheel_load[0] + car.wheel_load[2];
            let right_side = car.wheel_load[1] + car.wheel_load[3];
            assert_eq!(left_side > right_side, turn > 0.0, "the outside carries");
            if turn > 0.0 { rights += 1 } else { lefts += 1 }
        }
        // The circuit goes clockwise.
        assert!(lefts >= 3 && rights > 20, "{lefts} and {rights}");
    }

    #[test]
    fn braking_reads_backwards() {
        for look in readings().windows(5) {
            let (car, seconds) = (&look[2].1.car, look[4].0 - look[0].0);
            let gained = (look[4].1.car.speed_kmh - look[0].1.car.speed_kmh) / 3.6 / seconds / G;
            if gained.abs() > 0.5 {
                assert_eq!(car.acc_g[2] > 0.0, gained > 0.0, "{gained} {:?}", car.acc_g);
            }
        }
    }

    /// A whole lap teaches the road, and the next has places on it.
    #[test]
    fn a_lap_is_counted_timed_and_placed() {
        let readings = readings();
        let on = |lap: i32| {
            let rows = readings.iter();
            rows.filter(move |(_, r)| r.session.completed_laps == lap)
        };
        assert!(on(1).all(|(_, r)| r.session.track_position == 0.0));
        let placed: Vec<_> = on(2).collect();
        assert!(placed.len() > 200, "{}", placed.len());
        for (_, reading) in &placed {
            let session = &reading.session;
            assert_eq!((session.last_lap_ms, session.best_lap_ms), (77_605, 77_605));
            assert_eq!(session.kind, SessionKind::Hotlap);
            assert!((1500.0..3000.0).contains(&reading.fixed.track_length_m));
        }
        let places: Vec<f32> = placed
            .iter()
            .map(|(_, r)| r.session.track_position)
            .collect();
        assert!(places[0] < 0.02, "{}", places[0]);
        assert!(places.windows(2).all(|two| two[1] >= two[0] - 0.002));
        assert!(
            (0.3..0.6).contains(places.last().expect("some")),
            "{places:?}"
        );
    }

    #[test]
    fn another_packet_is_not_ours() {
        let (_, packet) = drive().remove(0);
        assert!(is_ours(&packet));
        assert!(!is_ours(&packet[1..]) && !is_ours(&[0; PACKET]));
        assert!(!super::super::reading::is_gauge(&packet));
        let nothing = packet[..4].iter().copied().chain([0; PACKET - 4]);
        let reading = reading_of(&nothing.collect::<Vec<_>>(), &mut Round::default());
        assert_eq!(reading.expect("read").session.track_position, 0.0);
    }

    /// The file's own list of fields adds up to the packet this reads.
    #[test]
    fn the_file_and_this_reader_agree_on_the_order() {
        let file = include_str!("../../../../assets/frontends/beamng/ac_pro_engineer.lua");
        let (_, fields) = file.split_once("return [[").expect("a list");
        let (fields, _) = fields.split_once("]]").expect("its end");
        let mut at = 0;
        let mut places = std::collections::HashMap::new();
        for line in fields.split(';').map(str::trim).filter(|it| !it.is_empty()) {
            let (kind, names) = line.split_once(' ').expect("a type and names");
            for name in names.split(',').map(str::trim) {
                let (name, many) = match name.split_once('[') {
                    Some((name, many)) => {
                        (name, many.trim_end_matches(']').parse().expect("a number"))
                    }
                    None => (name, 1),
                };
                places.insert(name, at);
                at += many * if kind == "char" { 1 } else { 4 };
            }
        }
        assert_eq!(at, PACKET);
        let ours = [
            ("speed", SPEED),
            ("rpmMax", RPM_MOST),
            ("steering", STEERING),
            ("fuel", FUEL),
            ("tank", TANK),
            ("air", AIR),
            ("wheelForce", WHEEL_FORCE),
            ("abs", ABS),
            ("tc", TC),
            ("accLeft", ACCELERATION),
            ("velLeft", VELOCITY),
            ("x", POSITION),
            ("laps", LAP),
            ("lapNow", LAP_NOW),
            ("lapLast", LAP_LAST),
            ("lapBest", LAP_BEST),
            ("slip", SLIP),
            ("load", LOAD),
            ("pressure", PRESSURE),
            ("core", CORE),
            ("brakes", BRAKES),
            ("camber", CAMBER),
            ("car", CAR),
            ("map", CAR + CAR_LONG),
        ];
        for (name, place) in ours {
            assert_eq!(places[name], place, "{name}");
        }
    }
}
