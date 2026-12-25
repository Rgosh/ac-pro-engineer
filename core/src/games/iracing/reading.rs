//! iRacing's variables, in the program's units and conventions.

use super::session::SessionInfo;
use super::variables::Row;
use crate::games::Capabilities;
use crate::games::around::{Around, Beside, OtherCar};
use crate::games::page::{G, PSI_PER_KPA, ms_of};
use crate::games::reading::{Car, Fixed, Reading, Session, Status};

/// `irsdk_pitSpeedLimiter`, in `EngineWarnings`.
const LIMITER: i32 = 0x10;
/// `irsdk_OffTrack`, in `PlayerTrackSurface`.
const OFF_TRACK: i32 = 0;
/// The sim's "no limit", in laps and in seconds.
const UNLIMITED_LAPS: i32 = 32_767;
const UNLIMITED_SECONDS: f64 = 604_800.0;

/// The four corners, in the program's order.
const CORNERS: [&str; 4] = ["LF", "RF", "LR", "RR"];

/// Half the width between the wheels and how far behind the car's middle the
/// rear axle is, in metres. The sim gives neither. On the two recordings read
/// so far a wheel that rolls free comes out within 0.2 % of the road with the
/// first; the second is worth a hundredth of slip for every 0.3 m it is out.
const HALF_TRACK_M: f64 = 0.8;
const REAR_AXLE_M: f64 = 1.3;
/// Slower than this a wheel has no slip worth a name.
const ROLLING_MS: f64 = 3.0;

fn status_of(row: &Row<'_>) -> Status {
    if row.is("IsReplayPlaying") {
        Status::Replay
    } else if row.is("IsOnTrack") {
        Status::Live
    } else {
        Status::Off
    }
}

fn car_of(row: &Row<'_>) -> Car {
    let each = |what: &str| CORNERS.map(|corner| row.float(&format!("{corner}{what}")));
    let ride = each("rideHeight");
    // Half the lock-to-lock angle, and left is positive.
    let lock = row.float("SteeringWheelAngleMax");
    Car {
        speed_kmh: row.float("Speed") * 3.6,
        rpm: row.float("RPM").round() as i32,
        gear: row.int("Gear"),
        throttle: row.float("Throttle"),
        brake: row.float("Brake"),
        // 1 is the pedal up.
        clutch: row.get("Clutch").map_or(0.0, |up| 1.0 - up as f32),
        steer_angle: match lock > 0.0 {
            true => (-row.float("SteeringWheelAngle") / lock).clamp(-1.0, 1.0),
            false => 0.0,
        },
        fuel_litres: row.float("FuelLevel"),
        acc_g: [
            row.float("LatAccel") / G,
            row.float("VertAccel") / G,
            row.float("LongAccel") / G,
        ],
        // The car's axes here are forwards, left, up.
        local_velocity_ms: [
            row.float("VelocityY"),
            row.float("VelocityZ"),
            row.float("VelocityX"),
        ],
        suspension_travel: each("shockDefl"),
        ride_height_m: [(ride[0] + ride[1]) / 2.0, (ride[2] + ride[3]) / 2.0],
        // A percentage.
        brake_bias: row.float("dcBrakeBias") / 100.0,
        air_temp_c: row.float("AirTemp"),
        road_temp_c: row.float("TrackTempCrew"),
        tc_level: row.int("dcTractionControl"),
        abs_level: row.int("dcABS"),
        abs_in_action: if row.is("BrakeABSactive") { 1.0 } else { 0.0 },
        // The sim says it of the car, not of each wheel.
        tyres_off_track: match row.get("PlayerTrackSurface") {
            Some(surface) if surface as i32 == OFF_TRACK => 4,
            _ => 0,
        },
        reference_delta_s: match row.is("LapDeltaToBestLap_OK") {
            true => row.float("LapDeltaToBestLap"),
            false => 0.0,
        },
        force_feedback: row.float("SteeringWheelPctTorque").abs(),
        pit_limiter: row.int("EngineWarnings") & LIMITER != 0,
        // The wear and the carcass temperatures, `LFwearL` and `LFtempCL`, are
        // the last stop's and not this lap's; left out, with `tyre_wear`
        // false. Zero is what the engineer takes as nobody measuring.
        ..Car::default()
    }
}

/// What the sim measures of the tyres on the move, and **writes only into its
/// recording**: the tread's temperature, the pressure and each wheel's speed.
/// Whichever of them the row has is put on the car and said to be measured, so
/// a live page, which has none, is left as it was.
pub fn put_tyres(row: &Row<'_>, car: &mut Car, can: &mut Capabilities) {
    if tread_is_in(row) {
        // `L`, `M` and `R` across the tread as the driver sees it, so the left
        // tyres' outer edge is the left one and the right tyres' the right.
        // The sim's own text says so too: `OMI` on the left, `IMO` on the
        // right.
        let across = |edge: &str| CORNERS.map(|corner| row.float(&format!("{corner}temp{edge}")));
        let (left, middle, right) = (across("L"), across("M"), across("R"));
        car.tyre_temp_middle_c = middle;
        for wheel in 0..4 {
            let (outer, inner) = match wheel % 2 {
                0 => (left[wheel], right[wheel]),
                _ => (right[wheel], left[wheel]),
            };
            car.tyre_temp_outer_c[wheel] = outer;
            car.tyre_temp_inner_c[wheel] = inner;
        }
        can.tyre_edge_temps = true;
    }
    if row.has("LFpressure") {
        car.tyre_pressure_psi = CORNERS.map(|corner| {
            (f64::from(row.float(&format!("{corner}pressure"))) * PSI_PER_KPA) as f32
        });
    }
    if let Some(slip) = slip_of(row) {
        car.wheel_slip = slip;
        can.wheel_slip = true;
    }
}

fn tread_is_in(row: &Row<'_>) -> bool {
    CORNERS.iter().all(|corner| {
        ["L", "M", "R"]
            .iter()
            .all(|edge| row.has(&format!("{corner}temp{edge}")))
    })
}

/// How fast each tyre slides over the road, against how fast the road goes by:
/// 0 gripping, 1 locked — what rFactor 2's reader works out of its patches.
///
/// From each wheel's own speed against the speed of the car at that corner.
/// The rear axle's sideways slide is in it. The front's is not: it needs the
/// angle the wheels stand at, and a steering ratio learnt out of the driving
/// itself fitted a GT4 to a hundredth and a Formula 4 not at all.
fn slip_of(row: &Row<'_>) -> Option<[f32; 4]> {
    let forwards = row.get("VelocityX")?;
    let sideways = row.get("VelocityY")?;
    let turning = row.get("YawRate")?;
    let mut slip = [0.0; 4];
    for (wheel, slip) in slip.iter_mut().enumerate() {
        let rolls = row.get(&format!("{}speed", CORNERS[wheel]))?;
        // Turning left, the left side goes slower than the middle.
        let side = if wheel % 2 == 0 { -1.0 } else { 1.0 };
        let along = forwards + side * turning * HALF_TRACK_M;
        let across = match wheel {
            0 | 1 => 0.0,
            _ => sideways - turning * REAR_AXLE_M,
        };
        let road = along.hypot(across);
        if road >= ROLLING_MS {
            *slip = ((rolls - along).hypot(across) / road) as f32;
        }
    }
    Some(slip)
}

/// `CarLeftRight`, the sim's own spotter: off, clear, left, right, both, two
/// on the left, two on the right — `irsdk_CarLeftRight`, in that order.
/// **Unconfirmed**, as everything in this draft is.
fn beside_of(row: &Row<'_>) -> Option<Beside> {
    let (left, right) = match row.get("CarLeftRight")? as i32 {
        1 => (false, false),
        2 | 5 => (true, false),
        3 | 6 => (false, true),
        4 => (true, true),
        // Off: the sim is not looking, which is not a clear road.
        _ => return None,
    };
    Some(Beside { left, right })
}

/// The entry list against the `CarIdx` variables. No positions in space:
/// iRacing publishes none, and answers the one question they would be for.
fn around_of(row: &Row<'_>, info: &SessionInfo) -> Around {
    let me = row
        .get("PlayerCarIdx")
        .map(|car| car as usize)
        .or(info.driver_car);
    let cars = info
        .entries
        .iter()
        .filter(|entry| Some(entry.car) != me && !entry.pace_car)
        .filter_map(|entry| {
            let of = |name: &str| row.nth(name, entry.car);
            // −1 is a car that is not in the world: in the garage, or gone.
            let track_position = of("CarIdxLapDistPct").filter(|round| *round >= 0.0)?;
            let count = |name: &str| of(name).map(|n| n as i32);
            let lap = |name: &str| of(name).map(ms_of).filter(|&ms| ms > 0);
            Some(OtherCar {
                id: entry.car as i32,
                name: entry.name,
                number: entry.number,
                class: entry.class,
                place: count("CarIdxPosition").filter(|&place| place > 0),
                class_place: count("CarIdxClassPosition").filter(|&place| place > 0),
                track_position: Some(track_position.min(1.0) as f32),
                position_m: None,
                speed_kmh: None,
                laps: count("CarIdxLapCompleted").map(|laps| laps.max(0)),
                last_lap_ms: lap("CarIdxLastLapTime"),
                best_lap_ms: lap("CarIdxBestLapTime"),
                in_pit_lane: of("CarIdxOnPitRoad").map(|on| on != 0.0),
            })
        })
        .collect();
    Around {
        cars,
        facing: None,
        beside: beside_of(row),
    }
}

pub fn reading_of(row: &Row<'_>, info: &SessionInfo) -> Reading {
    let track_position = row.float("LapDistPct").clamp(0.0, 1.0);
    let laps = row.int("SessionLapsTotal");
    let left = row.get("SessionTimeRemain").unwrap_or_default();
    let ms = |name: &str| ms_of(row.get(name).unwrap_or_default());
    let completed_laps = row.int("LapCompleted").max(0);

    let mut capabilities = super::CAPABILITIES;
    // Timed here, between two rows; a lap has room for three.
    capabilities.sectors = (2..=3).contains(&info.sector_starts.len());
    capabilities.wind = row.has("WindVel");
    capabilities.ride_height = row.has("LFrideHeight");
    capabilities.aids = row.has("dcTractionControl") || row.has("dcABS");
    capabilities.lap_delta = row.has("LapDeltaToBestLap");
    let mut car = car_of(row);
    put_tyres(row, &mut car, &mut capabilities);

    Reading {
        car,
        session: Session {
            status: status_of(row),
            kind: info.kind(row.int("SessionNum")),
            completed_laps,
            total_laps: match (1..UNLIMITED_LAPS).contains(&laps) {
                true => laps,
                false => 0,
            },
            position: row.int("PlayerCarPosition"),
            current_lap_ms: ms("LapCurrentLapTime"),
            last_lap_ms: ms("LapLastLapTime"),
            best_lap_ms: ms("LapBestLapTime"),
            session_time_left_ms: match left < UNLIMITED_SECONDS {
                true => (left.max(0.0) * 1000.0) as f32,
                false => 0.0,
            },
            current_sector: info.sector_at(track_position),
            track_position,
            distance_travelled_m: (completed_laps as f32 + track_position) * info.track_length_m,
            wind_speed_kmh: row.float("WindVel") * 3.6,
            wind_direction_deg: row.float("WindDir").to_degrees().rem_euclid(360.0),
            in_pit_lane: row.is("OnPitRoad"),
            ..Session::default()
        },
        fixed: Fixed {
            car_model: info.car.clone(),
            track: info.track.clone(),
            track_config: info.track_config.clone(),
            driver_name: info.driver.clone(),
            sector_count: info.sector_starts.len() as i32,
            max_rpm: info.redline.round() as i32,
            max_fuel_litres: info.tank_litres,
            track_length_m: info.track_length_m,
            car_class: info.car_class.clone(),
        },
        capabilities,
        around: Some(around_of(row, info)),
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::session;
    use super::super::variables::{Table, header};
    use super::*;
    use crate::games::SessionKind;

    const FLOAT: i32 = 4;
    const INT: i32 = 2;
    const BOOL: i32 = 1;

    fn put(page: &mut [u8], at: usize, value: i32) {
        page[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// A page the way the sim lays one out: header, table, then two rows, the
    /// second newer.
    pub fn page_with(vars: &[(&str, i32, f32)]) -> Vec<u8> {
        let (table, row_length) = (200usize, vars.len() * 4);
        let rows = table + vars.len() * 144;
        let mut page = vec![0u8; rows + row_length * 2];
        put(&mut page, header::STATUS, 1);
        put(&mut page, header::NUM_VARS, vars.len() as i32);
        put(&mut page, header::VARS_OFFSET, table as i32);
        put(&mut page, header::NUM_ROWS, 2);
        put(&mut page, header::ROW_LENGTH, row_length as i32);
        for (n, tick) in [100, 101].into_iter().enumerate() {
            put(&mut page, header::ROWS + n * header::ROW_SIZE, tick);
            put(
                &mut page,
                header::ROWS + n * header::ROW_SIZE + 4,
                (rows + n * row_length) as i32,
            );
        }
        for (n, (name, kind, value)) in vars.iter().enumerate() {
            let entry = table + n * 144;
            put(&mut page, entry, *kind);
            put(&mut page, entry + 4, (n * 4) as i32);
            put(&mut page, entry + 8, 1);
            let at = rows + row_length + n * 4;
            match *kind {
                FLOAT => put(&mut page, at, value.to_bits() as i32),
                _ => put(&mut page, at, *value as i32),
            }
            page[entry + 16..entry + 16 + name.len()].copy_from_slice(name.as_bytes());
        }
        page
    }

    fn read(vars: &[(&str, i32, f32)]) -> Reading {
        let page = page_with(vars);
        let table = Table::read(&page);
        let row = table.latest(&page).expect("a row");
        reading_of(&row, &SessionInfo::default())
    }

    #[test]
    fn the_newest_row_is_read_by_name() {
        let r = read(&[
            ("IsOnTrack", BOOL, 1.0),
            ("Speed", FLOAT, 50.0),
            ("Gear", INT, 4.0),
            ("Clutch", FLOAT, 1.0),
            ("SteeringWheelAngle", FLOAT, 2.0),
            ("SteeringWheelAngleMax", FLOAT, 8.0),
            ("EngineWarnings", 3, 16.0),
            ("LapLastLapTime", FLOAT, -1.0),
            ("SessionLapsTotal", INT, 32_767.0),
        ]);
        assert_eq!(r.session.status, Status::Live);
        assert_eq!(r.car.speed_kmh, 180.0);
        assert_eq!(r.car.gear, 4);
        assert_eq!(r.car.clutch, 0.0, "the pedal is up");
        assert_eq!(r.car.steer_angle, -0.25, "left is negative");
        assert!(r.car.pit_limiter);
        assert_eq!(r.session.last_lap_ms, 0);
        assert_eq!(r.session.total_laps, 0, "unlimited is no lap count");
    }

    /// Everything the reader asks for by name, each under its own.
    const EVERYTHING: &[(&str, i32, f32)] = &[
        ("IsOnTrack", BOOL, 1.0),
        ("Speed", FLOAT, 50.0),
        ("RPM", FLOAT, 6499.6),
        ("Gear", INT, -1.0),
        ("Throttle", FLOAT, 0.5),
        ("Brake", FLOAT, 0.625),
        ("Clutch", FLOAT, 0.25),
        ("SteeringWheelAngle", FLOAT, -2.0),
        ("SteeringWheelAngleMax", FLOAT, 8.0),
        ("FuelLevel", FLOAT, 42.5),
        ("LatAccel", FLOAT, 2.0 * G),
        ("VertAccel", FLOAT, G),
        ("LongAccel", FLOAT, -4.0 * G),
        ("VelocityX", FLOAT, 60.0),
        ("VelocityY", FLOAT, 2.0),
        ("VelocityZ", FLOAT, 0.5),
        ("LFshockDefl", FLOAT, 0.125),
        ("RFshockDefl", FLOAT, 0.25),
        ("LRshockDefl", FLOAT, 0.375),
        ("RRshockDefl", FLOAT, 0.5),
        ("LFrideHeight", FLOAT, 0.25),
        ("RFrideHeight", FLOAT, 0.5),
        ("LRrideHeight", FLOAT, 0.75),
        ("RRrideHeight", FLOAT, 1.0),
        ("dcBrakeBias", FLOAT, 52.5),
        ("AirTemp", FLOAT, 21.0),
        ("TrackTempCrew", FLOAT, 31.0),
        ("dcTractionControl", FLOAT, 3.0),
        ("dcABS", FLOAT, 4.0),
        ("BrakeABSactive", BOOL, 1.0),
        ("PlayerTrackSurface", INT, 0.0),
        ("LapDeltaToBestLap", FLOAT, -0.75),
        ("LapDeltaToBestLap_OK", BOOL, 1.0),
        ("SteeringWheelPctTorque", FLOAT, -0.875),
        ("EngineWarnings", 3, 16.0),
        ("LapDistPct", FLOAT, 0.5),
        ("SessionNum", INT, 2.0),
        ("SessionLapsTotal", INT, 20.0),
        ("SessionTimeRemain", FLOAT, 600.0),
        ("LapCompleted", INT, 3.0),
        ("PlayerCarPosition", INT, 7.0),
        ("LapCurrentLapTime", FLOAT, 12.5),
        ("LapLastLapTime", FLOAT, 89.25),
        ("LapBestLapTime", FLOAT, 88.5),
        ("WindVel", FLOAT, 10.0),
        ("WindDir", FLOAT, -std::f32::consts::FRAC_PI_2),
        ("OnPitRoad", BOOL, 1.0),
    ];

    #[test]
    fn every_variable_of_the_car_is_its_own() {
        assert_eq!(
            read(EVERYTHING).car,
            Car {
                speed_kmh: 180.0,
                rpm: 6500,
                gear: -1,
                throttle: 0.5,
                brake: 0.625,
                clutch: 0.75,
                steer_angle: 0.25,
                fuel_litres: 42.5,
                acc_g: [2.0, 1.0, -4.0],
                local_velocity_ms: [2.0, 0.5, 60.0],
                suspension_travel: [0.125, 0.25, 0.375, 0.5],
                ride_height_m: [0.375, 0.875],
                brake_bias: 0.525,
                air_temp_c: 21.0,
                road_temp_c: 31.0,
                tc_level: 3,
                abs_level: 4,
                abs_in_action: 1.0,
                tyres_off_track: 4,
                reference_delta_s: -0.75,
                force_feedback: 0.875,
                pit_limiter: true,
                ..Car::default()
            }
        );
    }

    #[test]
    fn every_variable_of_the_session_is_its_own() {
        let page = page_with(EVERYTHING);
        let table = Table::read(&page);
        let info = SessionInfo::parse(session::tests::TEXT);
        let r = reading_of(&table.latest(&page).expect("a row"), &info);
        let wind = r.session.wind_direction_deg;
        assert!((wind - 270.0).abs() < 1e-3, "{wind} is not a compass");
        assert_eq!(
            r.session,
            Session {
                status: Status::Live,
                kind: SessionKind::Race,
                completed_laps: 3,
                total_laps: 20,
                position: 7,
                current_lap_ms: 12_500,
                last_lap_ms: 89_250,
                best_lap_ms: 88_500,
                session_time_left_ms: 600_000.0,
                current_sector: 1,
                track_position: 0.5,
                distance_travelled_m: 3.5 * 6930.0,
                wind_speed_kmh: 36.0,
                wind_direction_deg: wind,
                in_pit_lane: true,
                ..Session::default()
            }
        );
        assert_eq!(
            r.fixed,
            Fixed {
                car_model: "A GT3".into(),
                track: "Circuit de Spa-Francorchamps".into(),
                track_config: "Grand Prix Pits".into(),
                driver_name: "The Driver".into(),
                sector_count: 3,
                max_rpm: 7400,
                max_fuel_litres: 52.0,
                track_length_m: 6930.0,
                car_class: "GT3 Class".into(),
            }
        );
    }

    #[test]
    fn a_replay_is_not_the_driver_and_the_garage_is_not_the_track() {
        let status = |vars: &[(&str, i32, f32)]| read(vars).session.status;
        let on_track = ("IsOnTrack", BOOL, 1.0);
        assert_eq!(
            status(&[on_track, ("IsReplayPlaying", BOOL, 1.0)]),
            Status::Replay
        );
        assert_eq!(status(&[("IsOnTrack", BOOL, 0.0)]), Status::Off);
    }

    /// What the sim marks as not worth reading, and what it says of a car that
    /// is on the road or has no such thing.
    #[test]
    fn a_number_the_sim_disowns_is_not_passed_on() {
        let car = read(&[
            ("LapDeltaToBestLap", FLOAT, 0.5),
            ("LapDeltaToBestLap_OK", BOOL, 0.0),
            ("SteeringWheelAngle", FLOAT, 1.0),
            ("SteeringWheelAngleMax", FLOAT, 0.0),
            ("PlayerTrackSurface", INT, 3.0),
            // Every warning but the limiter's.
            ("EngineWarnings", 3, 15.0),
        ])
        .car;
        assert_eq!((car.reference_delta_s, car.steer_angle), (0.0, 0.0));
        assert_eq!((car.tyres_off_track, car.clutch), (0, 0.0));
        assert_eq!(car.abs_in_action, 0.0);
        assert!(!car.pit_limiter);
        assert_eq!(read(&[]).car.tyres_off_track, 0, "not said is not off");
    }

    #[test]
    fn no_limit_is_no_number() {
        let session = |laps: f32, left: f32| {
            let r = read(&[
                ("SessionLapsTotal", INT, laps),
                ("SessionTimeRemain", FLOAT, left),
            ]);
            (r.session.total_laps, r.session.session_time_left_ms)
        };
        assert_eq!(session(32_767.0, 604_800.0), (0, 0.0));
        assert_eq!(session(1.0, 1.0), (1, 1000.0));
        assert_eq!(session(-1.0, -1.0), (0, 0.0));
    }

    /// Either system is something for the driver to turn.
    #[test]
    fn one_aid_is_enough_to_have_aids() {
        for aid in ["dcTractionControl", "dcABS"] {
            assert!(read(&[(aid, FLOAT, 0.0)]).capabilities.aids, "{aid}");
        }
    }

    /// The plan's own condition for this game being done: a variable that is
    /// not there is not measured, and not zero.
    #[test]
    fn a_missing_variable_is_not_measured() {
        let bare = read(&[("IsOnTrack", BOOL, 1.0)]).capabilities;
        assert!(!bare.wind && !bare.ride_height && !bare.aids && !bare.lap_delta);

        let full = read(&[
            ("WindVel", FLOAT, 0.0),
            ("LFrideHeight", FLOAT, 0.05),
            ("dcABS", FLOAT, 0.0),
            ("LapDeltaToBestLap", FLOAT, 0.0),
        ]);
        let c = full.capabilities;
        assert!(c.wind && c.ride_height && c.aids && c.lap_delta);
        assert!(!c.tyre_wear && !c.tyre_edge_temps, "not on the page");
    }

    /// Each corner's own numbers, and the two sides of the car turned the same
    /// way: the sim counts across every tread from the driver's left.
    #[test]
    fn the_tyres_of_a_recording_are_read_edge_by_edge() {
        let mut names = Vec::new();
        for (corner, from) in [("LF", 60.0), ("RF", 70.0), ("LR", 80.0), ("RR", 90.0)] {
            for (n, edge) in ["tempL", "tempM", "tempR"].into_iter().enumerate() {
                names.push((format!("{corner}{edge}"), from + n as f32));
            }
            names.push((format!("{corner}pressure"), from * 2.0));
        }
        let vars: Vec<_> = names.iter().map(|(n, v)| (n.as_str(), FLOAT, *v)).collect();
        let r = read(&vars);
        assert!(r.capabilities.tyre_edge_temps && !r.capabilities.tyre_wear);
        assert_eq!(r.car.tyre_temp_outer_c, [60.0, 72.0, 80.0, 92.0]);
        assert_eq!(r.car.tyre_temp_middle_c, [61.0, 71.0, 81.0, 91.0]);
        assert_eq!(r.car.tyre_temp_inner_c, [62.0, 70.0, 82.0, 90.0]);
        assert!((r.car.tyre_pressure_psi[0] - 17.4).abs() < 0.01);
        assert!((r.car.tyre_pressure_psi[3] - 26.1).abs() < 0.01);

        // One edge short is not a tread.
        let r = read(&vars[1..]);
        assert!(!r.capabilities.tyre_edge_temps);
        assert_eq!(r.car.tyre_temp_middle_c, [0.0; 4]);
    }

    #[test]
    fn slip_is_each_wheel_against_the_road_under_it() {
        let slips = |vx, vy, yaw, wheels: [f32; 4]| {
            let r = read(&[
                ("VelocityX", FLOAT, vx),
                ("VelocityY", FLOAT, vy),
                ("YawRate", FLOAT, yaw),
                ("LFspeed", FLOAT, wheels[0]),
                ("RFspeed", FLOAT, wheels[1]),
                ("LRspeed", FLOAT, wheels[2]),
                ("RRspeed", FLOAT, wheels[3]),
            ]);
            assert!(r.capabilities.wheel_slip && !r.capabilities.front_slide);
            r.car.wheel_slip
        };
        let near = |got: [f32; 4], want: [f32; 4]| {
            let close = got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-4);
            assert!(close, "{got:?} is not {want:?}");
        };
        // One locked, one half gone, one spinning.
        near(
            slips(40.0, 0.0, 0.0, [0.0, 20.0, 40.0, 50.0]),
            [1.0, 0.5, 0.0, 0.25],
        );
        // Turning left at half a radian a second and rolling free: the left
        // wheels go slower and nothing slips. The rear follows round.
        near(slips(40.0, 0.65, 0.5, [39.6, 40.4, 39.6, 40.4]), [0.0; 4]);
        // The rear stepping out, with every wheel rolling: seen at the rear.
        let out = slips(40.0, -20.0, 0.0, [40.0; 4]);
        assert_eq!(&out[..2], [0.0; 2]);
        assert!(out[2] > 0.4 && out[3] > 0.4, "{out:?}");
        // Pushed about the garage.
        near(slips(1.0, 0.0, 0.0, [0.0; 4]), [0.0; 4]);
        assert!(!read(&[("LFspeed", FLOAT, 1.0)]).capabilities.wheel_slip);
    }

    /// A list is one name with a place per car, and the entry list says whose
    /// place is whose.
    #[test]
    fn the_field_is_the_entry_list_against_the_car_lists() {
        let mut page = page_with(&[
            ("PlayerCarIdx", INT, 1.0),
            ("CarLeftRight", INT, 5.0),
            ("CarIdxLapDistPct", FLOAT, 0.25),
            // The places after the first, laid out where the list runs on.
            ("a", FLOAT, 0.5),
            ("b", FLOAT, -1.0),
            ("c", FLOAT, 0.75),
        ]);
        let list = 200 + 2 * 144 + 8;
        put(&mut page, list, 4);
        let info = SessionInfo::parse(
            "Drivers:\n- CarIdx: 0\n  UserName: Ann\n  CarNumber: \"07\"\n- CarIdx: 1\n  \
             UserName: Me\n- CarIdx: 2\n- CarIdx: 3\n  CarIsPaceCar: 1\n- CarIdx: 63\n",
        );
        let table = Table::read(&page);
        let row = table.latest(&page).expect("a row");
        assert_eq!(row.nth("CarIdxLapDistPct", 4), None, "past the end");
        let around = reading_of(&row, &info).around.expect("a list");
        // The driver, one in the garage, the pace car and one with no place.
        assert_eq!(around.cars.len(), 1);
        let car = around.cars[0];
        assert_eq!((car.name.as_str(), car.number.as_str()), ("Ann", "07"));
        assert_eq!(car.track_position, Some(0.25));
        assert_eq!(car.place, None, "a variable that is not there");
        let left = Beside {
            left: true,
            right: false,
        };
        assert_eq!(around.beside, Some(left));
        assert_eq!(
            read(&[("CarLeftRight", INT, 0.0)])
                .around
                .and_then(|a| a.beside),
            None
        );
    }

    /// What a torn header or another program's page would look like.
    #[test]
    fn a_nonsense_header_is_no_row_and_no_panic() {
        let mut page = page_with(&[("Speed", FLOAT, 1.0)]);
        page[header::NUM_VARS..header::NUM_VARS + 4].copy_from_slice(&i32::MAX.to_le_bytes());
        page[header::ROW_LENGTH..header::ROW_LENGTH + 4].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(Table::read(&page).latest(&page).is_none());
        let empty = vec![0u8; 512];
        assert!(Table::read(&empty).latest(&empty).is_none());
    }
}
