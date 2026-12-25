//! BeamNG.drive's two packets, in the program's units and conventions.

use crate::games::page::{G, f32_at, f32s_at, text_at, u8_at, u32_at};
use crate::games::reading::{Car, Fixed, Reading, Session, Status};

/// OutGauge, without and with the optional id on its end.
const GAUGE: [usize; 2] = [92, 96];
/// The marker and twenty-one floats.
const MOTION: usize = 88;
const MARKER: &[u8] = b"BNG1";

const CAR: usize = 4;
const GEAR: usize = 10;
const SPEED: usize = 12;
const RPM: usize = 16;
const SHOW_LIGHTS: usize = 44;
const THROTTLE: usize = 48;
const BRAKE: usize = 52;
const CLUTCH: usize = 56;

/// `DL_PITSPEED`.
const LIMITER_LIGHT: u32 = 1 << 3;

const POSITION: usize = 4;
const ACCELERATION: usize = 28;

pub fn is_motion(packet: &[u8]) -> bool {
    packet.len() == MOTION && packet.starts_with(MARKER)
}

pub fn is_gauge(packet: &[u8]) -> bool {
    GAUGE.contains(&packet.len())
}

/// One tick, from the dashboard packet and — where the driver switched that
/// one on as well — the motion packet.
pub fn reading_of(gauge: &[u8], motion: Option<&[u8]>) -> Option<Reading> {
    if !is_gauge(gauge) {
        return None;
    }
    let mut car = Car {
        speed_kmh: f32_at(gauge, SPEED) * 3.6,
        rpm: f32_at(gauge, RPM).round() as i32,
        // A signed byte, and a lorry's second reverse goes below its zero.
        gear: (i32::from(u8_at(gauge, GEAR).cast_signed()) - 1).max(-1),
        throttle: f32_at(gauge, THROTTLE),
        brake: f32_at(gauge, BRAKE),
        clutch: f32_at(gauge, CLUTCH),
        pit_limiter: u32_at(gauge, SHOW_LIGHTS) & LIMITER_LIGHT != 0,
        // Fuel is a fraction of a tank whose size is not sent, so there are
        // no litres to give.
        ..Car::default()
    };
    let mut session = Session {
        status: Status::Live,
        ..Session::default()
    };
    if let Some(motion) = motion.filter(|packet| is_motion(packet)) {
        // The world has x to the east, y to the north and z up. The forces are
        // sent as right, down and forwards. Settled against the path of a
        // recorded lap: braking reads negative and a left-hander positive.
        let [x, y, z] = f32s_at::<3>(motion, POSITION);
        session.car_position_m = [x, z, -y];
        let [right, down, forward] = [0, 8, 4].map(|at| f32_at(motion, ACCELERATION + at));
        car.acc_g = [-right / G, -down / G, forward / G];
    }
    Some(Reading {
        car,
        session,
        fixed: Fixed {
            // The same word for every car it has; it is what says one is
            // there at all — see `Reading::car_is_loaded`.
            car_model: text_at(gauge, CAR, 4),
            ..Fixed::default()
        },
        capabilities: super::DASHBOARD,
        around: None,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::games::drafts::testing::put;

    pub fn gauge() -> Vec<u8> {
        let mut packet = vec![0u8; 92];
        packet[4..8].copy_from_slice(b"beam");
        packet[10] = 4;
        put(&mut packet, 12, 50.0f32);
        put(&mut packet, 16, 6099.6f32);
        packet[44..48].copy_from_slice(&0b1000u32.to_le_bytes());
        put(&mut packet, 48, 0.75f32);
        put(&mut packet, 52, 0.25f32);
        put(&mut packet, 56, 0.5f32);
        packet
    }

    pub fn motion() -> Vec<u8> {
        let mut packet = vec![0u8; 88];
        packet[..4].copy_from_slice(b"BNG1");
        for (i, value) in [10.0f32, 20.0, 30.0].into_iter().enumerate() {
            put(&mut packet, 4 + i * 4, value);
            put(&mut packet, 28 + i * 4, value * G);
        }
        packet
    }

    #[test]
    fn the_dashboard_packet_is_read_in_our_units() {
        let reading = reading_of(&gauge(), None).expect("a reading");
        let car = reading.car;
        assert_eq!(car.speed_kmh, 180.0);
        assert_eq!((car.rpm, car.gear), (6100, 3));
        assert_eq!((car.throttle, car.brake, car.clutch), (0.75, 0.25, 0.5));
        assert!(car.pit_limiter);
        assert_eq!(car.acc_g, [0.0; 3], "no motion packet, no forces");
        assert_eq!(reading.fixed.car_model, "beam");
        assert!(reading.car_is_loaded());
        assert_eq!(reading.session.status, Status::Live);
        let nothing_measured = Capabilities {
            windows_unproven: true,
            ..Capabilities::default()
        };
        assert_eq!(reading.capabilities, nothing_measured);
    }

    use crate::games::Capabilities;

    #[test]
    fn reverse_and_neutral_are_ours() {
        let mut packet = gauge();
        packet[10] = 0;
        assert_eq!(reading_of(&packet, None).expect("read").car.gear, -1);
        packet[10] = (-1i8).cast_unsigned();
        let second_reverse = reading_of(&packet, None).expect("read").car.gear;
        assert_eq!(second_reverse, -1, "not the 254th");
        packet[10] = 1;
        packet[44..48].copy_from_slice(&(!0b1000u32).to_le_bytes());
        let car = reading_of(&packet, None).expect("read").car;
        assert_eq!(car.gear, 0);
        assert!(!car.pit_limiter, "the other lights are not the limiter");
    }

    #[test]
    fn the_motion_packet_turns_z_up_into_y_up() {
        let reading = reading_of(&gauge(), Some(&motion())).expect("a reading");
        assert_eq!(reading.session.car_position_m, [10.0, 30.0, -20.0]);
        let [left, up, forwards] = reading.car.acc_g;
        assert!((left + 10.0).abs() < 1e-3);
        assert!((up + 30.0).abs() < 1e-3);
        assert!((forwards - 20.0).abs() < 1e-3);
    }

    #[test]
    fn packets_are_told_apart_by_size_and_marker() {
        assert!(is_gauge(&[0; 92]) && is_gauge(&[0; 96]));
        assert!(!is_gauge(&motion()) && !is_motion(&gauge()));
        assert!(is_motion(&motion()));
        assert!(!is_motion(&[0; 88]), "the size without the marker");
        assert!(!is_motion(b"BNG1"), "the marker without the size");
        assert_eq!(reading_of(&motion(), None), None);
        // Another protocol's packet is not this one's motion.
        let reading = reading_of(&gauge(), Some(&[7; 88])).expect("a reading");
        assert_eq!(reading.session.car_position_m, [0.0; 3]);
    }
}
