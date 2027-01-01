//! rFactor 2's numbers, in the units and conventions the rest of the program
//! expects.
//!
//! Almost every number arrives in a different unit from Assetto Corsa's:
//! Kelvin where AC has Celsius, kilopascals where it has psi, seconds as
//! doubles where it has milliseconds as integers, a fraction of tread left
//! where it has a percentage, a velocity vector where it has a speed. Each is
//! converted here, once, so nothing above this file has to know which game it
//! is reading.
//!
//! Two conventions are not units and are the ones most likely to be wrong:
//!
//! * **Tread temperatures are left, centre, right** as seen from the seat, not
//!   inner, middle, outer. On the left side of the car the inner edge is the
//!   right-hand one. The camber advice is built on inner minus outer, so
//!   getting this backwards inverts it on two corners of four. See
//!   [`tread_of`].
//! * **Sector 0 is the last sector.** rFactor 2 numbers them 1, 2, 0.

use super::layout::{info, scoring_vehicle as sv, vehicle as vt, wheel};
use crate::games::page::PSI_PER_KPA;
use crate::games::reading::{Car, FL, Fixed, Name, RL, Reading, Session, SessionKind, Status};

/// What one tick reads out of the two pages: the session, and the player's
/// car on each of them. Copied out of the mappings, so it is the same bytes
/// for the whole of one conversion.
#[derive(Clone)]
pub struct Snapshot {
    pub info: [u8; info::SIZE],
    pub scoring: [u8; sv::SIZE],
    pub telemetry: [u8; vt::SIZE],
    /// The force-feedback page's one value: what the game is sending the
    /// wheel, −1..1. Zero where the page could not be opened.
    pub force_feedback: f64,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            info: [0; info::SIZE],
            scoring: [0; sv::SIZE],
            telemetry: [0; vt::SIZE],
            force_feedback: 0.0,
        }
    }
}

const KELVIN: f64 = 273.15;
const G: f64 = 9.806_65;

/// Nought kelvin is a wheel nobody measured: under the game's own driver every
/// tyre was drawn at −273 °C.
fn celsius(kelvin: f64) -> f32 {
    if kelvin > 0.0 {
        (kelvin - KELVIN) as f32
    } else {
        0.0
    }
}

fn f64_at(bytes: &[u8], at: usize) -> f64 {
    f64::from_le_bytes(bytes[at..at + 8].try_into().unwrap_or_default())
}

fn i32_at(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or_default())
}

fn i16_at(bytes: &[u8], at: usize) -> i16 {
    i16::from_le_bytes(bytes[at..at + 2].try_into().unwrap_or_default())
}

fn vec3_at(bytes: &[u8], at: usize) -> [f64; 3] {
    [
        f64_at(bytes, at),
        f64_at(bytes, at + 8),
        f64_at(bytes, at + 16),
    ]
}

/// A fixed-size C string, up to its first zero.
fn text_at(bytes: &[u8], at: usize, len: usize) -> String {
    let field = &bytes[at..at + len];
    let end = field.iter().position(|&b| b == 0).unwrap_or(len);
    String::from_utf8_lossy(&field[..end]).trim().to_string()
}

/// Seconds as a double into milliseconds, with rFactor 2's "none yet" — a
/// negative time, usually −1 — as zero, which is what the rest of the program
/// means by no lap.
fn ms_of(seconds: f64) -> i32 {
    if seconds > 0.0 {
        (seconds * 1000.0).round() as i32
    } else {
        0
    }
}

fn wheel_at(i: usize) -> usize {
    vt::WHEELS + i * wheel::SIZE
}

/// Inner, middle and outer tread temperature of wheel `i`, in Celsius.
///
/// The plugin publishes left, centre, right. On the left-hand wheels (front
/// left 0, rear left 2) the inner edge is the right-hand sample; on the right
/// it is the left-hand one. Confirmed on the recording: with negative camber
/// the hotter edge of each tyre is the one this calls inner, on all four.
pub fn tread_of(t: &[u8], i: usize) -> (f32, f32, f32) {
    let at = wheel_at(i) + wheel::TEMPERATURE;
    let [left, centre, right] = vec3_at(t, at).map(celsius);
    let on_left_side = matches!(i, FL | RL);
    if on_left_side {
        (right, centre, left)
    } else {
        (left, centre, right)
    }
}

fn session_kind_of(raw: i32) -> SessionKind {
    match raw {
        0..=4 | 9 => SessionKind::Practice,
        5..=8 => SessionKind::Qualifying,
        10..=13 => SessionKind::Race,
        _ => SessionKind::Unknown,
    }
}

/// Whether the player's car is being driven by the player.
///
/// **Not a formality.** When the driver hands the car to the AI — rFactor 2
/// does that on its own when the driver goes back to the monitor, and on a
/// key — the plugin goes on publishing the car, and every tyre temperature
/// and pressure on it reads zero: the AI drives a simplified model with no
/// tyre thermals. The recording has two and a half minutes of a driver and
/// ten of the AI, and the line between them is exactly this byte.
pub fn driven_by_the_player(s: &Snapshot) -> bool {
    s.scoring[sv::CONTROL] == 0
}

fn status_of(s: &Snapshot) -> Status {
    if s.info[info::GAME_PHASE] == 9 {
        Status::Paused
    } else if s.info[info::IN_REALTIME] == 0 || !driven_by_the_player(s) {
        // At the monitor the car sits in the garage and the numbers are the
        // last ones it had; under the AI they are not the driver's. Neither
        // is a lap to learn from.
        Status::Off
    } else {
        Status::Live
    }
}

fn car_of(s: &Snapshot) -> Car {
    let t = &s.telemetry;
    let velocity = vec3_at(t, vt::LOCAL_VEL);
    let accel = vec3_at(t, vt::LOCAL_ACCEL);
    // rFactor 2's car axes: x to the left, y up, **z backwards**. The rest of
    // the program wants sideways, up, forwards, with braking negative.
    let forwards = -velocity[2];
    let speed_ms = (velocity[0].powi(2) + velocity[1].powi(2) + velocity[2].powi(2)).sqrt();

    let per_wheel = |f: &dyn Fn(usize) -> f32| -> [f32; 4] { std::array::from_fn(f) };
    let at = |i: usize, field: usize| f64_at(t, wheel_at(i) + field);

    let tread: [(f32, f32, f32); 4] = std::array::from_fn(|i| tread_of(t, i));

    Car {
        speed_kmh: (speed_ms * 3.6) as f32,
        rpm: f64_at(t, vt::ENGINE_RPM).round() as i32,
        // Already −1 reverse, 0 neutral, 1 first: the program's own
        // convention, unlike Assetto Corsa's.
        gear: i32_at(t, vt::GEAR),
        throttle: f64_at(t, vt::FILTERED_THROTTLE) as f32,
        brake: f64_at(t, vt::FILTERED_BRAKE) as f32,
        clutch: f64_at(t, vt::FILTERED_CLUTCH) as f32,
        // −1..1 of the wheel's travel, left negative — what Assetto Corsa
        // publishes under the same name, whatever the field's comment says,
        // and what every steering threshold was tuned on. Turned into an
        // angle here, a full lock read 4.7 and every corner was understeer.
        steer_angle: f64_at(t, vt::FILTERED_STEERING) as f32,
        fuel_litres: f64_at(t, vt::FUEL) as f32,
        energy: None,

        acc_g: [
            (accel[0] / G) as f32,
            (accel[1] / G) as f32,
            (-accel[2] / G) as f32,
        ],

        // How fast the contact patch slides against how fast the tyre moves
        // over the ground: 0 gripping, 1 locked or spinning in place. Not a
        // number the plugin publishes as such, and close enough to Assetto
        // Corsa's for the lock-up and wheelspin checks.
        wheel_slip: per_wheel(&|i| {
            let patch = at(i, wheel::LATERAL_PATCH_VEL).hypot(at(i, wheel::LONGITUDINAL_PATCH_VEL));
            let ground =
                at(i, wheel::LATERAL_GROUND_VEL).hypot(at(i, wheel::LONGITUDINAL_GROUND_VEL));
            (patch / ground.max(1.0)) as f32
        }),
        // The same along the car alone. A tyre at work in a corner slides
        // sideways by a tenth of its speed or two, and by the number above
        // that was a locked wheel.
        wheel_turning: Some(per_wheel(&|i| {
            let ground = at(i, wheel::LONGITUDINAL_GROUND_VEL);
            match ground.abs() > 1.0 {
                true => (1.0 - at(i, wheel::LONGITUDINAL_PATCH_VEL) / ground) as f32,
                false => 1.0,
            }
        })),
        wheel_load: per_wheel(&|i| at(i, wheel::TIRE_LOAD) as f32),
        tyre_pressure_psi: per_wheel(&|i| (at(i, wheel::PRESSURE) * PSI_PER_KPA) as f32),
        tyre_wear: per_wheel(&|i| (at(i, wheel::WEAR) * 100.0) as f32),
        tyre_core_temp_c: per_wheel(&|i| celsius(at(i, wheel::TIRE_CARCASS_TEMPERATURE))),
        tyre_temp_inner_c: per_wheel(&|i| tread[i].0),
        tyre_temp_middle_c: per_wheel(&|i| tread[i].1),
        tyre_temp_outer_c: per_wheel(&|i| tread[i].2),
        brake_temp_c: per_wheel(&|i| celsius(at(i, wheel::BRAKE_TEMP))),
        // Not published: rFactor 2 has no brake wear. `brake_wear: false`.
        brake_pad_mm: [0.0; 4],
        brake_disc_mm: [0.0; 4],
        camber_rad: per_wheel(&|i| at(i, wheel::CAMBER) as f32),
        suspension_travel: per_wheel(&|i| at(i, wheel::SUSPENSION_DEFLECTION) as f32),
        ride_height_m: [
            f64_at(t, vt::FRONT_RIDE_HEIGHT) as f32,
            f64_at(t, vt::REAR_RIDE_HEIGHT) as f32,
        ],

        // The plugin gives the rear's share; the program means the front's.
        brake_bias: (1.0 - f64_at(t, vt::REAR_BRAKE_BIAS)) as f32,
        air_temp_c: f64_at(&s.info, info::AMBIENT_TEMP) as f32,
        road_temp_c: f64_at(&s.info, info::TRACK_TEMP) as f32,

        // Not published: the telemetry carries no aid levels and no aid
        // activity. Zero is "off", which on these screens reads as nothing.
        tc: 0.0,
        tc_level: 0,
        tc_in_action: 0.0,
        abs: 0.0,
        abs_level: 0,
        abs_in_action: 0.0,

        // rFactor 2 publishes eight dent zones rated 0–2, not Assetto Corsa's
        // five figures, and which zone is where is not written down anywhere
        // this has been checked against. `damage: false` until a recording
        // with a crash says.
        damage: [0.0; 5],
        tyres_off_track: (0..4)
            .filter(|&i| matches!(t[wheel_at(i) + wheel::SURFACE_TYPE], 2..=4))
            .count() as i32,
        local_velocity_ms: [velocity[0] as f32, velocity[1] as f32, forwards as f32],

        // No delta of its own: `lap_delta: false`, and the front ends measure
        // one against the best lap they recorded.
        reference_delta_s: 0.0,
        // Signed, as the torque is; the program's meter is a magnitude. The
        // game clamps it at one, so "clipping" here reads as a full meter
        // rather than as the overshoot Assetto Corsa reports.
        force_feedback: s.force_feedback.abs() as f32,
        pit_limiter: t[vt::SPEED_LIMITER] != 0,
    }
}

/// How far a car has gone since the scoring last looked, in metres.
///
/// The place on the lap is the scoring's, five times a second, and the speed
/// the telemetry's, fifty: read together, half of a lap's points were up to
/// eight metres behind where the car was going that fast. Moved on by this
/// they are within three centimetres on a recorded lap of Monza.
pub(super) fn gone_since(scored_at_s: f64, telemetry: &[u8]) -> f64 {
    let since = f64_at(telemetry, vt::ELAPSED_TIME) - scored_at_s;
    // Anything else is not the same clock: another session's, or a page that
    // has stopped.
    match (0.0..=0.5).contains(&since) {
        true => -f64_at(telemetry, vt::LOCAL_VEL + 16) * since,
        false => 0.0,
    }
}

fn session_of(s: &Snapshot) -> Session {
    let (i, v, t) = (&s.info, &s.scoring, &s.telemetry);
    let track_length = f64_at(i, info::LAP_DIST);
    let completed_laps = i16_at(v, sv::TOTAL_LAPS) as i32;
    // **Negative until the line is crossed.** Out of the garage, rFactor 2
    // counts down to the start line — −1571 m and rising, on the owner's out
    // lap at Monza — so a car halfway round its out lap is wrapped back onto
    // the lap rather than parked at the line.
    let scored_dist = f64_at(v, sv::LAP_DIST);
    let raw_dist = scored_dist + gone_since(f64_at(i, info::CURRENT_ET), t);
    // **Not over the line before the scoring is.** The count of laps and
    // whether this one is valid are the old lap's until then: taken over with
    // them, the best lap of a stint began with two readings of the out lap's
    // flag and was thrown away as a cut.
    let raw_dist = match scored_dist < track_length {
        true => raw_dist.min(track_length - 0.01),
        false => raw_dist,
    };
    let lap_dist = if track_length > 0.0 {
        raw_dist.rem_euclid(track_length)
    } else {
        raw_dist.max(0.0)
    };

    // rFactor 2 numbers the sectors 1, 2, 0; the program counts 0, 1, 2.
    let raw_sector = v[sv::SECTOR] as i32;
    let current_sector = (raw_sector + 2) % 3;
    let s1 = f64_at(v, sv::CUR_SECTOR1);
    let s2 = f64_at(v, sv::CUR_SECTOR2);
    let last_sector_ms = match current_sector {
        1 => ms_of(s1),
        2 if s1 > 0.0 && s2 > 0.0 => ms_of(s2 - s1),
        0 => {
            let last = f64_at(v, sv::LAST_LAP_TIME);
            let last_s2 = f64_at(v, sv::LAST_SECTOR2);
            if last > 0.0 && last_s2 > 0.0 {
                ms_of(last - last_s2)
            } else {
                0
            }
        }
        _ => 0,
    };

    let max_laps = i32_at(i, info::MAX_LAPS);
    let wind = vec3_at(i, info::WIND);
    let left = f64_at(i, info::END_ET) - f64_at(i, info::CURRENT_ET);

    Session {
        status: status_of(s),
        kind: session_kind_of(i32_at(i, info::SESSION)),

        completed_laps,
        // A timed session publishes `i32::MAX` here.
        total_laps: if (1..100_000).contains(&max_laps) {
            max_laps
        } else {
            0
        },
        position: v[sv::PLACE] as i32,

        current_lap_ms: ms_of(f64_at(t, vt::ELAPSED_TIME) - f64_at(t, vt::LAP_START_ET)),
        last_lap_ms: ms_of(f64_at(v, sv::LAST_LAP_TIME)),
        best_lap_ms: ms_of(f64_at(v, sv::BEST_LAP_TIME)),
        session_time_left_ms: (left.max(0.0) * 1000.0) as f32,

        current_sector,
        last_sector_ms,

        track_position: if track_length > 0.0 {
            (lap_dist / track_length).clamp(0.0, 1.0) as f32
        } else {
            0.0
        },
        distance_travelled_m: (completed_laps.max(0) as f64 * track_length + lap_dist) as f32,
        car_position_m: super::turned(vec3_at(t, vt::POS).map(|x| x as f32)),

        // Not published as a fraction: rFactor 2 says how wet the track is
        // and how much rubber is down only through its own weather, which
        // this does not read yet. `track_grip: false`.
        surface_grip: 0.0,
        wind_speed_kmh: (wind[0].hypot(wind[2]) * 3.6) as f32,
        wind_direction_deg: wind[0].atan2(wind[2]).to_degrees().rem_euclid(360.0) as f32,

        // The game keeps no burn figure; the program's own fuel tracking
        // measures it from laps.
        fuel_per_lap: 0.0,
        compound: Name::new(&text_at(t, vt::FRONT_TIRE_COMPOUND_NAME, 18)),

        in_pit_lane: v[sv::IN_PITS] != 0,
        tc_cut: 0,
        engine_map: 0,

        // 2 is "the lap and its time count"; 1 counts the lap and not the
        // time, which is what a cut does to it.
        lap_is_valid: v[sv::COUNT_LAP_FLAG] == 2,
    }
}

fn fixed_of(s: &Snapshot) -> Fixed {
    let (i, v, t) = (&s.info, &s.scoring, &s.telemetry);
    Fixed {
        car_model: text_at(v, sv::VEHICLE_NAME, 64),
        track: text_at(i, info::TRACK_NAME, 64),
        track_config: String::new(),
        driver_name: text_at(v, sv::DRIVER_NAME, 32),
        sector_count: 3,
        max_rpm: f64_at(t, vt::ENGINE_MAX_RPM).round() as i32,
        max_fuel_litres: f64_at(t, vt::FUEL_CAPACITY) as f32,
        track_length_m: f64_at(i, info::LAP_DIST) as f32,
        car_class: text_at(v, sv::VEHICLE_CLASS, 32),
    }
}

/// One tick of rFactor 2, as the program's own reading.
///
/// The capabilities are left at their default for the caller to fill, as for
/// the other games — except that a car the AI is driving measures no tyre
/// temperatures, and that is said here, where it is known.
pub fn reading_of(s: &Snapshot) -> Reading {
    let mut reading = Reading {
        car: car_of(s),
        session: session_of(s),
        fixed: fixed_of(s),
        ..Reading::default()
    };
    reading.capabilities = super::CAPABILITIES;
    if !driven_by_the_player(s) {
        reading.capabilities.tyre_edge_temps = false;
    }
    reading
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_f64(bytes: &mut [u8], at: usize, value: f64) {
        bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn the_inner_edge_is_on_the_cars_centre_line_on_both_sides() {
        let mut s = Snapshot::default();
        for i in 0..4 {
            let at = wheel_at(i) + wheel::TEMPERATURE;
            put_f64(&mut s.telemetry, at, KELVIN + 70.0); // left
            put_f64(&mut s.telemetry, at + 8, KELVIN + 80.0); // centre
            put_f64(&mut s.telemetry, at + 16, KELVIN + 90.0); // right
        }
        let car = car_of(&s);
        // Left-hand wheels: the right-hand sample is the inner edge.
        assert_eq!(car.tyre_temp_inner_c[0].round(), 90.0);
        assert_eq!(car.tyre_temp_outer_c[2].round(), 70.0);
        // Right-hand wheels: the left-hand sample is.
        assert_eq!(car.tyre_temp_inner_c[1].round(), 70.0);
        assert_eq!(car.tyre_temp_outer_c[3].round(), 90.0);
    }

    #[test]
    fn the_sectors_are_counted_from_zero_with_the_last_one_last() {
        let mut s = Snapshot::default();
        for (raw, ours) in [(1u8, 0), (2, 1), (0, 2)] {
            s.scoring[sv::SECTOR] = raw;
            assert_eq!(session_of(&s).current_sector, ours);
        }
    }

    #[test]
    fn no_lap_yet_is_zero_and_not_minus_a_millisecond() {
        let mut s = Snapshot::default();
        put_f64(&mut s.scoring, sv::LAST_LAP_TIME, -1.0);
        put_f64(&mut s.scoring, sv::BEST_LAP_TIME, 122.112);
        let session = session_of(&s);
        assert_eq!(session.last_lap_ms, 0);
        assert_eq!(session.best_lap_ms, 122_112);
    }

    #[test]
    fn a_car_the_ai_drives_is_not_a_session_and_has_no_tread_temperatures() {
        let mut s = Snapshot::default();
        s.info[info::IN_REALTIME] = 1;
        s.scoring[sv::CONTROL] = 1;
        let reading = reading_of(&s);
        assert_eq!(reading.session.status, Status::Off);
        assert!(!reading.capabilities.tyre_edge_temps);
        assert_eq!(reading.car.tyre_core_temp_c, [0.0; 4], "nought kelvin");

        s.scoring[sv::CONTROL] = 0;
        let reading = reading_of(&s);
        assert_eq!(reading.session.status, Status::Live);
        assert!(reading.capabilities.tyre_edge_temps);
    }

    #[test]
    fn an_out_lap_is_on_the_lap_and_not_at_the_line() {
        let mut s = Snapshot::default();
        put_f64(&mut s.info, info::LAP_DIST, 5804.0);
        put_f64(&mut s.scoring, sv::LAP_DIST, -1571.0);
        let position = session_of(&s).track_position;
        assert!((position - 4233.0 / 5804.0).abs() < 1e-4, "{position}");
    }

    #[test]
    fn a_timed_session_has_no_lap_count() {
        let mut s = Snapshot::default();
        s.info[info::MAX_LAPS..info::MAX_LAPS + 4].copy_from_slice(&i32::MAX.to_le_bytes());
        assert_eq!(session_of(&s).total_laps, 0);
    }

    fn put_i32(bytes: &mut [u8], at: usize, value: i32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_text(bytes: &mut [u8], at: usize, value: &str) {
        bytes[at..at + value.len()].copy_from_slice(value.as_bytes());
    }

    /// One field of one wheel. The start of the wheels and the stride are
    /// written out rather than asked of `wheel_at`, so that a wheel read from
    /// the wrong place is not also written there.
    fn put_wheel(s: &mut Snapshot, i: usize, field: usize, value: f64) {
        put_f64(&mut s.telemetry, 848 + 260 * i + field, value);
    }

    #[track_caller]
    fn near(got: f32, wanted: f32) {
        assert!((got - wanted).abs() < 2e-3, "{got} and not {wanted}");
    }

    /// Four wheels with four different numbers in every field, so a wheel out
    /// of order, a unit left as the game has it and a neighbouring field all
    /// read as something else.
    #[test]
    fn each_wheel_is_its_own_and_in_the_programs_units() {
        let mut s = Snapshot::default();
        for i in 0..4 {
            let n = i as f64;
            put_wheel(&mut s, i, wheel::SUSPENSION_DEFLECTION, 0.01 + n * 0.02);
            put_wheel(&mut s, i, wheel::BRAKE_TEMP, 673.15 + n * 10.0);
            put_wheel(&mut s, i, wheel::CAMBER, -0.05 + n * 0.02);
            put_wheel(&mut s, i, wheel::TIRE_LOAD, 3000.0 + n * 250.0);
            put_wheel(&mut s, i, wheel::PRESSURE, 170.0 + n * 10.0);
            put_wheel(&mut s, i, wheel::WEAR, 1.0 - n * 0.125);
            put_wheel(&mut s, i, wheel::TIRE_CARCASS_TEMPERATURE, 353.15 + n * 5.0);
        }
        let car = car_of(&s);
        // kPa to psi: 170 is 24.66, and ten more is 1.45 more.
        for (got, wanted) in car
            .tyre_pressure_psi
            .iter()
            .zip([24.656, 26.107, 27.557, 29.008])
        {
            near(*got, wanted);
        }
        for i in 0..4 {
            let n = i as f32;
            near(car.suspension_travel[i], 0.01 + n * 0.02);
            near(car.brake_temp_c[i], 400.0 + n * 10.0);
            near(car.camber_rad[i], -0.05 + n * 0.02);
            near(car.wheel_load[i], 3000.0 + n * 250.0);
            // A fraction of tread left, as the percentage the program uses.
            near(car.tyre_wear[i], 100.0 - n * 12.5);
            near(car.tyre_core_temp_c[i], 80.0 + n * 5.0);
        }
    }

    #[test]
    fn slip_is_the_patch_against_the_ground_it_covers() {
        let mut s = Snapshot::default();
        // Sliding at 5 m/s over ground passing at 10: half gripping.
        put_wheel(&mut s, 0, wheel::LATERAL_PATCH_VEL, 3.0);
        put_wheel(&mut s, 0, wheel::LONGITUDINAL_PATCH_VEL, -4.0);
        put_wheel(&mut s, 0, wheel::LATERAL_GROUND_VEL, 6.0);
        put_wheel(&mut s, 0, wheel::LONGITUDINAL_GROUND_VEL, -8.0);
        // Locked: the patch slides as fast as the ground goes by.
        put_wheel(&mut s, 1, wheel::LONGITUDINAL_PATCH_VEL, 40.0);
        put_wheel(&mut s, 1, wheel::LONGITUDINAL_GROUND_VEL, 40.0);
        // Barely moving: a tenth of a metre a second is not a tyre spinning
        // ten times over.
        put_wheel(&mut s, 3, wheel::LONGITUDINAL_PATCH_VEL, 0.1);
        put_wheel(&mut s, 3, wheel::LONGITUDINAL_GROUND_VEL, 0.01);
        let slip = car_of(&s).wheel_slip;
        near(slip[0], 0.5);
        near(slip[1], 1.0);
        near(slip[2], 0.0);
        near(slip[3], 0.1);
    }

    #[test]
    fn grass_dirt_and_gravel_are_off_the_track_and_a_kerb_is_not() {
        let off = |surfaces: [u8; 4]| {
            let mut s = Snapshot::default();
            for (i, surface) in surfaces.into_iter().enumerate() {
                s.telemetry[848 + 260 * i + wheel::SURFACE_TYPE] = surface;
            }
            car_of(&s).tyres_off_track
        };
        assert_eq!(off([0, 1, 5, 6]), 0, "dry, wet, kerb, special");
        assert_eq!(off([2, 3, 4, 0]), 3, "grass, dirt, gravel");
        assert_eq!(off([0, 0, 0, 2]), 1, "the rear right alone");
    }

    /// rFactor 2's axes are x left, y up, z backwards.
    #[test]
    fn going_forwards_is_positive_and_braking_is_negative() {
        let mut s = Snapshot::default();
        for (axis, value) in [-2.0, 1.0, -30.0].into_iter().enumerate() {
            put_f64(&mut s.telemetry, vt::LOCAL_VEL + axis * 8, value);
        }
        // Slowing down pushes z, which points backwards, positive.
        for (axis, g) in [0.5, 0.25, 1.5].into_iter().enumerate() {
            put_f64(&mut s.telemetry, vt::LOCAL_ACCEL + axis * 8, g * 9.80665);
        }
        let car = car_of(&s);
        assert_eq!(car.local_velocity_ms, [-2.0, 1.0, 30.0]);
        // √(4 + 1 + 900) m/s.
        near(car.speed_kmh, 108.2996);
        near(car.acc_g[0], 0.5);
        near(car.acc_g[1], 0.25);
        near(car.acc_g[2], -1.5);
    }

    #[test]
    fn the_cars_own_numbers_arrive_where_their_names_say() {
        let mut s = Snapshot {
            force_feedback: -0.625,
            ..Snapshot::default()
        };
        let t = &mut s.telemetry;
        put_i32(t, vt::GEAR, -1);
        put_f64(t, vt::ENGINE_RPM, 7249.6);
        put_f64(t, vt::FILTERED_THROTTLE, 0.75);
        put_f64(t, vt::FILTERED_BRAKE, 0.5);
        put_f64(t, vt::FILTERED_STEERING, -0.375);
        put_f64(t, vt::FILTERED_CLUTCH, 0.125);
        put_f64(t, vt::FRONT_RIDE_HEIGHT, 0.0625);
        put_f64(t, vt::REAR_RIDE_HEIGHT, 0.09375);
        put_f64(t, vt::FUEL, 41.5);
        put_f64(t, vt::REAR_BRAKE_BIAS, 0.375);
        put_f64(&mut s.info, info::AMBIENT_TEMP, 21.5);
        put_f64(&mut s.info, info::TRACK_TEMP, 23.75);
        let car = car_of(&s);
        assert_eq!(car.gear, -1, "reverse, and no shift to make it so");
        assert_eq!(car.rpm, 7250);
        assert_eq!(car.throttle, 0.75);
        assert_eq!(car.brake, 0.5);
        assert_eq!(car.steer_angle, -0.375, "left stays negative");
        assert_eq!(car.clutch, 0.125);
        assert_eq!(car.ride_height_m, [0.0625, 0.09375]);
        assert_eq!(car.fuel_litres, 41.5);
        assert_eq!(car.brake_bias, 0.625, "the front's share, not the rear's");
        assert_eq!(car.air_temp_c, 21.5);
        assert_eq!(car.road_temp_c, 23.75);
        assert_eq!(car.force_feedback, 0.625, "a magnitude");
        assert!(!car.pit_limiter);
        s.telemetry[vt::SPEED_LIMITER] = 1;
        assert!(car_of(&s).pit_limiter);
    }

    #[test]
    fn the_session_numbers_are_rfactor_2s_own() {
        for (raw, kind) in [
            (0, SessionKind::Practice),
            (4, SessionKind::Practice),
            (5, SessionKind::Qualifying),
            (8, SessionKind::Qualifying),
            (9, SessionKind::Practice),
            (10, SessionKind::Race),
            (13, SessionKind::Race),
            (14, SessionKind::Unknown),
            (-1, SessionKind::Unknown),
        ] {
            let mut s = Snapshot::default();
            put_i32(&mut s.info, info::SESSION, raw);
            assert_eq!(session_of(&s).kind, kind, "session {raw}");
        }
    }

    #[test]
    fn a_paused_game_is_paused_and_the_monitor_is_not_a_lap() {
        let mut s = Snapshot::default();
        s.info[info::GAME_PHASE] = 5;
        assert_eq!(status_of(&s), Status::Off, "at the monitor");
        s.info[info::IN_REALTIME] = 1;
        assert_eq!(status_of(&s), Status::Live);
        s.info[info::GAME_PHASE] = 9;
        assert_eq!(status_of(&s), Status::Paused);
    }

    #[test]
    fn the_clocks_are_differences_in_milliseconds() {
        let mut s = Snapshot::default();
        put_f64(&mut s.telemetry, vt::ELAPSED_TIME, 500.25);
        put_f64(&mut s.telemetry, vt::LAP_START_ET, 416.794);
        put_f64(&mut s.info, info::CURRENT_ET, 500.25);
        put_f64(&mut s.info, info::END_ET, 1800.0);
        let session = session_of(&s);
        assert_eq!(session.current_lap_ms, 83_456);
        assert_eq!(session.session_time_left_ms, 1_299_750.0);

        // The flag is out: no time left, rather than a negative one.
        put_f64(&mut s.info, info::END_ET, 480.0);
        assert_eq!(session_of(&s).session_time_left_ms, 0.0);
    }

    /// The last sector finished is the one before the sector being driven,
    /// and the game keeps splits from the start of the lap.
    #[test]
    fn the_last_sector_is_the_one_before_this_one() {
        let mut s = Snapshot::default();
        put_f64(&mut s.scoring, sv::CUR_SECTOR1, 39.5);
        put_f64(&mut s.scoring, sv::CUR_SECTOR2, 82.25);
        put_f64(&mut s.scoring, sv::LAST_SECTOR2, 80.0);
        put_f64(&mut s.scoring, sv::LAST_LAP_TIME, 122.125);
        let last = |s: &mut Snapshot, raw| {
            s.scoring[sv::SECTOR] = raw;
            session_of(s).last_sector_ms
        };
        assert_eq!(last(&mut s, 2), 39_500, "in the second, the first");
        assert_eq!(last(&mut s, 0), 42_750, "in the third, the second");
        assert_eq!(
            last(&mut s, 1),
            42_125,
            "in the first, the last lap's third"
        );
    }

    /// A split the game has not got is −1 or zero, and the difference with
    /// one of those is a sector nobody drove.
    #[test]
    fn a_sector_missing_either_split_has_no_time() {
        for missing in [-1.0, 0.0] {
            for (raw, first, second) in [
                (0, sv::CUR_SECTOR1, sv::CUR_SECTOR2),
                (1, sv::LAST_SECTOR2, sv::LAST_LAP_TIME),
            ] {
                let mut s = Snapshot::default();
                s.scoring[sv::SECTOR] = raw;
                put_f64(&mut s.scoring, first, missing);
                put_f64(&mut s.scoring, second, 50.0);
                assert_eq!(session_of(&s).last_sector_ms, 0, "{raw}, {missing}");
                put_f64(&mut s.scoring, first, 40.0);
                put_f64(&mut s.scoring, second, missing);
                assert_eq!(session_of(&s).last_sector_ms, 0, "{raw}, {missing}");
            }
        }
    }

    #[test]
    fn a_race_of_laps_says_how_many() {
        let laps = |raw| {
            let mut s = Snapshot::default();
            put_i32(&mut s.info, info::MAX_LAPS, raw);
            session_of(&s).total_laps
        };
        assert_eq!(laps(1), 1);
        assert_eq!(laps(44), 44);
        assert_eq!(laps(0), 0);
        assert_eq!(laps(-1), 0);
    }

    /// The scoring is a fifth of a second old, and the car has gone on.
    #[test]
    fn the_place_on_the_lap_is_moved_on_to_now() {
        let mut s = Snapshot::default();
        put_f64(&mut s.info, info::LAP_DIST, 5000.0);
        put_f64(&mut s.info, info::CURRENT_ET, 300.0);
        put_f64(&mut s.scoring, sv::LAP_DIST, 4990.0);
        put_f64(&mut s.telemetry, vt::ELAPSED_TIME, 300.1);
        put_f64(&mut s.telemetry, vt::LOCAL_VEL + 16, -50.0);
        let at = session_of(&s);
        assert!((at.track_position - 0.999).abs() < 1e-5);

        // Up to the line and not over it while the lap is not counted yet.
        put_f64(&mut s.telemetry, vt::ELAPSED_TIME, 300.4);
        let over = session_of(&s);
        assert!((0.9999..1.0).contains(&over.track_position));
        assert!(over.distance_travelled_m > at.distance_travelled_m);

        // Counted, a little before the line as the scoring has it.
        put_f64(&mut s.scoring, sv::LAP_DIST, -2.0);
        assert!((session_of(&s).track_position - 0.0036).abs() < 1e-5);
        put_f64(&mut s.scoring, sv::LAP_DIST, 4990.0);

        // A clock that is not the scoring's moves nothing.
        put_f64(&mut s.telemetry, vt::ELAPSED_TIME, 900.0);
        assert!((session_of(&s).track_position - 0.998).abs() < 1e-5);
    }

    #[test]
    fn distance_is_the_laps_driven_and_this_one() {
        let mut s = Snapshot::default();
        put_f64(&mut s.info, info::LAP_DIST, 5800.0);
        put_f64(&mut s.scoring, sv::LAP_DIST, 1450.0);
        s.scoring[sv::TOTAL_LAPS..sv::TOTAL_LAPS + 2].copy_from_slice(&3i16.to_le_bytes());
        s.scoring[sv::PLACE] = 7;
        for (axis, value) in [-590.5, 3.25, 1200.75].into_iter().enumerate() {
            put_f64(&mut s.telemetry, vt::POS + axis * 8, value);
        }
        let session = session_of(&s);
        assert_eq!(session.completed_laps, 3);
        assert_eq!(session.position, 7);
        assert_eq!(session.track_position, 0.25);
        assert_eq!(session.distance_travelled_m, 18_850.0);
        assert_eq!(session.car_position_m, [-590.5, 3.25, -1200.75]);
    }

    /// While a track loads its length is zero, and a remainder of zero is not
    /// a number.
    #[test]
    fn a_track_with_no_length_yet_has_no_position_on_it() {
        let mut s = Snapshot::default();
        put_f64(&mut s.scoring, sv::LAP_DIST, 120.0);
        let session = session_of(&s);
        assert_eq!(session.track_position, 0.0);
        assert_eq!(session.distance_travelled_m, 120.0);
        put_f64(&mut s.scoring, sv::LAP_DIST, -120.0);
        assert_eq!(session_of(&s).distance_travelled_m, 0.0);
    }

    #[test]
    fn the_wind_is_a_speed_and_a_bearing_out_of_a_vector() {
        let wind = |x, z| {
            let mut s = Snapshot::default();
            put_f64(&mut s.info, info::WIND, x);
            // Up and down is not wind anybody drives into.
            put_f64(&mut s.info, info::WIND + 8, 9.0);
            put_f64(&mut s.info, info::WIND + 16, z);
            let session = session_of(&s);
            (session.wind_speed_kmh, session.wind_direction_deg)
        };
        let (speed, direction) = wind(3.0, 4.0);
        near(speed, 18.0);
        near(direction, 36.8699);
        // A bearing, so never negative.
        near(wind(-3.0, 4.0).1, 323.1301);
    }

    /// Two is the only value that keeps the time: one is what a cut leaves.
    #[test]
    fn a_lap_whose_time_does_not_count_is_not_valid() {
        let mut s = Snapshot::default();
        for (flag, valid) in [(0, false), (1, false), (2, true)] {
            s.scoring[sv::COUNT_LAP_FLAG] = flag;
            assert_eq!(session_of(&s).lap_is_valid, valid, "flag {flag}");
        }
        assert!(!session_of(&s).in_pit_lane);
        s.scoring[sv::IN_PITS] = 1;
        assert!(session_of(&s).in_pit_lane);
    }

    #[test]
    fn the_names_stop_where_the_game_stops_them() {
        let mut s = Snapshot::default();
        put_text(
            &mut s.scoring,
            sv::VEHICLE_NAME,
            "Corvette C6 #4 \0left over",
        );
        put_text(&mut s.scoring, sv::DRIVER_NAME, "Your Name");
        // Thirty-two characters and no room for a zero after them; the byte
        // behind it belongs to the next field.
        put_text(
            &mut s.scoring,
            sv::VEHICLE_CLASS,
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ012345!",
        );
        put_text(&mut s.info, info::TRACK_NAME, "Monza");
        put_text(&mut s.telemetry, vt::FRONT_TIRE_COMPOUND_NAME, "Soft\0Wet");
        put_f64(&mut s.telemetry, vt::ENGINE_MAX_RPM, 7499.7);
        put_f64(&mut s.telemetry, vt::FUEL_CAPACITY, 90.5);
        put_f64(&mut s.info, info::LAP_DIST, 5804.0);
        let reading = reading_of(&s);
        assert_eq!(reading.fixed.car_model, "Corvette C6 #4");
        assert_eq!(reading.fixed.driver_name, "Your Name");
        assert_eq!(reading.fixed.car_class, "ABCDEFGHIJKLMNOPQRSTUVWXYZ012345");
        assert_eq!(reading.fixed.track, "Monza");
        assert_eq!(reading.fixed.sector_count, 3);
        assert_eq!(reading.fixed.max_rpm, 7500);
        assert_eq!(reading.fixed.max_fuel_litres, 90.5);
        assert_eq!(reading.fixed.track_length_m, 5804.0);
        assert_eq!(reading.session.compound.as_str(), "Soft");
    }
}
