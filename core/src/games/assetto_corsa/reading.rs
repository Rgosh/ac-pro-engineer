//! Assetto Corsa's three pages, turned into a [`Reading`].
//!
//! Everything AC-specific about the *meaning* of the numbers lives here: that
//! reverse is gear 0, that the session type is an integer with a table behind
//! it, that the tyre compound arrives as UTF-16 in a fixed array. Above this
//! file none of that is true of anything.

use super::structs::{AcGraphics, AcPhysics, AcStatic};
use crate::games::reading::{
    Car, FL, Fixed, Name, RL, Reading, Session, SessionKind, Status, leaning_in,
};

/// AC's tread temperatures, put on the car's own inner/outer scale.
///
/// **The two sides of the car are mirrored, and only one of them arrives the
/// way the field names read.** `tyreTempI` and `tyreTempO` are filled across
/// the contact patch in the *wheel's* frame, so the array that is the inner
/// edge on the right of the car is the outer edge on the left. Passed through
/// as named, every left-hand tyre had its two shoulders the wrong way round.
///
/// This is the same property of Assetto Corsa that [`leaning_in`] already
/// compensates for — it negates the right-hand corners because the same
/// setting reads -0.023 rad on the left and +0.021 on the right. A quantity that has a direction across the car is
/// mirrored between the sides; the camber reader knew and this one did not.
///
/// What it cost, and it is not a display fault: every camber verdict is inner
/// minus outer, so on the left of the car the advice was the exact opposite of
/// the right thing to do. A driver reported it as "left side tyres have their
/// zones swapped, so inner is outer" and it survived the v0.4.5 fix to the car
/// drawing, which was a second and unrelated mirror.
///
/// The evidence is in the report: on one frame the game's own tyre app read
/// FL 96/98/102 outer-to-inner and FR 71/69/69 inner-to-outer — inner hottest
/// on both, which is what a cambered tyre does — while this read FL as inner
/// 96 and FR as inner 71. One side agreed and one was reversed.
///
/// Competizione needs none of this: it publishes zeros for all three, which
/// `Capabilities::tyre_edge_temps` already says.
fn tread_across_the_car(inner: [f32; 4], outer: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    let (mut inner, mut outer) = (inner, outer);
    for wheel in [FL, RL] {
        std::mem::swap(&mut inner[wheel], &mut outer[wheel]);
    }
    (inner, outer)
}

/// AC's `AC_STATUS`.
fn status_of(raw: i32) -> Status {
    match raw {
        1 => Status::Replay,
        2 => Status::Live,
        3 => Status::Paused,
        // 0 is `AC_OFF`, and so is anything unrecognised: the menus are the
        // safe reading for a value this build has not seen.
        _ => Status::Off,
    }
}

/// AC's `AC_SESSION_TYPE`.
///
/// **The shared page counts from practice at 0; `race.ini` and the server
/// count from booking at 0.** The two are one apart, and this table was the
/// second until a three-lap race at Spa, `TYPE=3` in `race.ini`, was seen to
/// publish 2 here and was called qualifying on screen — so every race was a
/// session with no finish to the fuel calculator. Competizione, which took
/// the page over, numbers it the same way.
///
/// `-1` is AC's own "unknown", which it publishes in the menus.
fn session_kind_of(raw: i32) -> SessionKind {
    match raw {
        0 => SessionKind::Practice,
        1 => SessionKind::Qualifying,
        2 => SessionKind::Race,
        3 => SessionKind::Hotlap,
        4 => SessionKind::TimeAttack,
        5 => SessionKind::Drift,
        6 => SessionKind::Drag,
        _ => SessionKind::Unknown,
    }
}

/// Each tyre's surface speed over the car's own, from the wheel's turning and
/// the radius on the static page. Nothing below walking pace, where the ratio
/// is noise, and nothing from a page without a radius.
fn wheel_turning(p: &AcPhysics, radius: &[f32; 4]) -> Option<[f32; 4]> {
    let ground = p.speed_kmh / 3.6;
    if ground < 3.0 || radius.iter().any(|r| !(0.1..1.0).contains(r)) {
        return None;
    }
    Some(std::array::from_fn(|i| {
        p.wheel_angular_speed[i].abs() * radius[i] / ground
    }))
}

impl From<&AcPhysics> for Car {
    fn from(p: &AcPhysics) -> Self {
        let (tread_inner, tread_outer) = tread_across_the_car(p.tyre_temp_i, p.tyre_temp_o);
        Self {
            speed_kmh: p.speed_kmh,
            rpm: p.rpms,
            // AC counts reverse as 0 and neutral as 1.
            gear: p.gear - 1,
            throttle: p.gas,
            brake: p.brake,
            clutch: p.clutch,
            steer_angle: p.steer_angle,
            fuel_litres: p.fuel,
            energy: None,

            acc_g: p.acc_g,

            wheel_slip: p.wheel_slip,
            // Needs the tyre's radius, which is on the static page.
            wheel_turning: None,
            wheel_load: p.wheel_load,
            tyre_pressure_psi: p.wheels_pressure,
            tyre_wear: p.tyre_wear,
            tyre_core_temp_c: p.tyre_core_temp,
            tyre_temp_inner_c: tread_inner,
            tyre_temp_middle_c: p.tyre_temp_m,
            tyre_temp_outer_c: tread_outer,
            brake_temp_c: p.brake_temp,
            // Not published by this game; `brake_wear` says so.
            brake_pad_mm: [0.0; 4],
            brake_disc_mm: [0.0; 4],
            camber_rad: leaning_in(p.camber_rad),
            suspension_travel: p.suspension_travel,
            ride_height_m: p.ride_height,

            brake_bias: p.brake_bias,
            air_temp_c: p.air_temp,
            road_temp_c: p.road_temp,

            tc: p.tc,
            tc_level: p.tc_level,
            tc_in_action: p.tc_in_action,
            abs: p.abs,
            abs_level: p.abs_level,
            abs_in_action: p.abs_in_action,

            damage: p.car_damage,
            tyres_off_track: p.number_of_tyres_out,
            local_velocity_ms: p.local_velocity,
            reference_delta_s: p.performance_meter,
            force_feedback: p.final_ff,
            pit_limiter: p.pit_limiter_on != 0,
        }
    }
}

impl From<&AcGraphics> for Session {
    fn from(g: &AcGraphics) -> Self {
        Self {
            status: status_of(g.status),
            kind: session_kind_of(g.session),

            completed_laps: g.completed_laps,
            total_laps: g.number_of_laps,
            position: g.position,

            current_lap_ms: g.i_current_time,
            last_lap_ms: g.i_last_time,
            best_lap_ms: g.i_best_time,
            session_time_left_ms: g.session_time_left,

            current_sector: g.current_sector_index,
            last_sector_ms: g.last_sector_time,

            track_position: g.normalized_car_position,
            distance_travelled_m: g.distance_traveled,
            car_position_m: g.car_coordinates,

            surface_grip: g.surface_grip,
            wind_speed_kmh: g.wind_speed,
            wind_direction_deg: g.wind_direction,

            fuel_per_lap: g.fuel_x_lap,
            compound: Name::new(&g.tyre_compound.to_string()),

            in_pit_lane: g.is_in_pit_lane != 0,
            tc_cut: g.tccut,
            engine_map: g.engine_map,
            // AC has no field for it, and the default is what that means:
            // valid because nothing said otherwise. `lap_validity: false` is
            // what stops that reading as a verdict.
            lap_is_valid: true,
        }
    }
}

impl From<&AcStatic> for Fixed {
    fn from(s: &AcStatic) -> Self {
        Self {
            car_model: s.car_model.to_string(),
            track: s.track.to_string(),
            track_config: s.track_configuration.to_string(),
            driver_name: s.player_nick.to_string(),
            sector_count: s.sector_count,
            max_rpm: s.max_rpm,
            max_fuel_litres: s.max_fuel,
            track_length_m: s.track_spline_length,
            // Not published: the class is in the car's own `ui_car.json`.
            car_class: String::new(),
        }
    }
}

/// The three pages as one reading.
///
/// The capabilities are left at their default — nothing measured — and filled
/// in by [`Source::poll`](crate::games::Source::poll), which is the only place
/// that speaks for the game as a whole.
pub fn reading_of(physics: &AcPhysics, graphics: &AcGraphics, stat: &AcStatic) -> Reading {
    Reading {
        car: Car {
            wheel_turning: wheel_turning(physics, &stat.tyre_radius),
            ..physics.into()
        },
        session: graphics.into(),
        fixed: stat.into(),
        capabilities: Default::default(),
        around: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::reading::{FL, FR, RL, RR};

    /// Two stops from 219 km/h at Laguna Seca, the GT-R GT3 without ABS, as the
    /// game published them. The slip number is past 0.2 on nearly every wheel
    /// in both; only in the first is one of them standing still.
    #[test]
    fn a_locked_wheel_is_told_from_a_hard_braked_one() {
        use crate::engineer::locking;
        let stat = AcStatic {
            tyre_radius: [0.355; 4],
            ..Default::default()
        };
        let stop = |speed_kmh, wheel_slip, wheel_angular_speed| {
            let page = AcPhysics {
                brake: 0.52,
                speed_kmh,
                wheel_slip,
                wheel_angular_speed,
                ..Default::default()
            };
            let car = reading_of(&page, &AcGraphics::default(), &stat).car;
            [FL, FR, RL, RR].map(|wheel| locking(&car, wheel))
        };
        let bias_forward = stop(
            158.0,
            [31463.7, 0.61, 0.11, 0.23],
            [0.0, 117.0, 122.0, 122.0],
        );
        assert_eq!(bias_forward, [true, false, false, false]);
        let bias_moved_back = stop(
            153.0,
            [0.38, 0.55, 0.22, 0.25],
            [115.3, 113.6, 117.0, 117.0],
        );
        assert_eq!(bias_moved_back, [false; 4]);
    }

    /// A page without a radius, or a car standing still, says nothing of it.
    #[test]
    fn wheels_are_not_judged_by_a_speed_that_is_not_there() {
        let page = AcPhysics {
            speed_kmh: 150.0,
            ..Default::default()
        };
        assert_eq!(wheel_turning(&page, &[0.0; 4]), None);
        assert_eq!(wheel_turning(&AcPhysics::default(), &[0.355; 4]), None);
    }

    /// The same fault, a second time, from a different car and a different
    /// circuit — and the reason this test exists beside the one below it.
    ///
    /// **One report can be a coincidence of one car's setup.** The first frame
    /// came off a GT3 whose left tyres happened to read one way; somebody could
    /// reasonably ask whether the swap was fitting a single lap rather than the
    /// game's layout. This one is a Cupra TCR at Shanghai, a front-wheel-drive
    /// touring car with a different camber regime, and it shows the identical
    /// signature: the two left corners disagreeing with the two right ones
    /// about which shoulder is hotter.
    ///
    /// ```text
    ///   FL  I  97  M 101  O 106   Δ -9      FR  I 96  M 90  O 85   Δ +11
    ///   RL  I  68  M  73  O  78   Δ -10     RR  I 64  M 60  O 56   Δ  +8
    /// ```
    ///
    /// Every Δ on the left is negative and every Δ on the right is positive,
    /// which no real car does: a tyre does not change which edge it overheats
    /// depending on which side of the car it is bolted to. Corrected, all four
    /// read inner-hotter — +9, +11, +10, +8 — which is what a cambered tyre
    /// does and what the driver's own screenshot of the game's tyre app showed.
    #[test]
    fn a_second_car_on_a_second_circuit_shows_the_same_mirror() {
        let car = Car::from(&AcPhysics {
            tyre_temp_i: [97.0, 96.0, 68.0, 64.0],
            tyre_temp_m: [101.0, 90.0, 73.0, 60.0],
            tyre_temp_o: [106.0, 85.0, 78.0, 56.0],
            ..Default::default()
        });

        // The front left is the corner the report named, and the one the
        // numbers are quoted for: 106 inner, 97 outer, not the other way round.
        assert_eq!(car.tyre_temp_inner_c[FL], 106.0);
        assert_eq!(car.tyre_temp_outer_c[FL], 97.0);
        assert_eq!(car.tyre_temp_middle_c[FL], 101.0);

        // And the whole car agrees with itself afterwards. The spread on each
        // corner is preserved in size and only its sign is put right — a swap
        // that also changed a number would be a different bug wearing this
        // one's clothes.
        for corner in [FL, FR, RL, RR] {
            let inner = car.tyre_temp_inner_c[corner];
            let outer = car.tyre_temp_outer_c[corner];
            assert!(
                inner > outer,
                "corner {corner} still reads outer-hotter: inner {inner}, \
                 outer {outer}"
            );
            assert!(
                (8.0..=12.0).contains(&(inner - outer)),
                "corner {corner}'s spread changed size: {}",
                inner - outer
            );
        }
    }

    /// The left of the car has its shoulders the right way round.
    ///
    /// **The frame is a real one**, from the report that found this: the
    /// game's own tyre app, on the same lap, printed the left tyres
    /// outer-to-inner and the right ones inner-to-outer, and read
    ///
    /// ```text
    ///   FL  O 96  M 98  I 102        FR  I 71  M 69  O 69
    ///   RL  O 82  M 82  I 83         RR  I 70  M 69  O 68
    /// ```
    ///
    /// so the arrays AC had filled were `tyre_temp_i = [96, 71, 82, 70]` and
    /// `tyre_temp_o = [102, 69, 83, 68]`. Passed through as named, this made
    /// the front-left's inner edge 96 °C and its outer 102 — the opposite of
    /// what the game was showing beside it, and the opposite of the
    /// front-right on the same car on the same lap.
    ///
    /// The assertion that matters is the last one: a tyre with negative camber
    /// runs its **inner** edge hotter, and it does so on both sides of the
    /// car. One side saying otherwise is the signature of this bug and the
    /// only thing here that would survive the numbers being replaced.
    #[test]
    fn the_left_of_the_car_has_its_shoulders_the_right_way_round() {
        let car = Car::from(&AcPhysics {
            tyre_temp_i: [96.0, 71.0, 82.0, 70.0],
            tyre_temp_m: [98.0, 69.0, 82.0, 69.0],
            tyre_temp_o: [102.0, 69.0, 83.0, 68.0],
            ..Default::default()
        });

        assert_eq!(car.tyre_temp_inner_c, [102.0, 71.0, 83.0, 70.0]);
        assert_eq!(car.tyre_temp_outer_c, [96.0, 69.0, 82.0, 68.0]);
        // The middle is the middle whichever way round the shoulders are.
        assert_eq!(car.tyre_temp_middle_c, [98.0, 69.0, 82.0, 69.0]);

        for corner in [FL, FR, RL, RR] {
            assert!(
                car.tyre_temp_inner_c[corner] > car.tyre_temp_outer_c[corner],
                "corner {corner} came out with its outer edge hotter, which is \
                 what a mirrored side looks like: inner {}, outer {}",
                car.tyre_temp_inner_c[corner],
                car.tyre_temp_outer_c[corner]
            );
        }
    }

    /// The swap is the two left-hand corners and nothing else.
    #[test]
    fn only_the_left_hand_corners_are_turned_round() {
        let (inner, outer) = tread_across_the_car([1.0, 2.0, 3.0, 4.0], [10.0, 20.0, 30.0, 40.0]);
        assert_eq!(inner, [10.0, 2.0, 30.0, 4.0]);
        assert_eq!(outer, [1.0, 20.0, 3.0, 40.0]);
    }

    /// The one translation a reader is most likely to forget, and the one that
    /// puts a wrong number on the screen rather than crashing: AC's neutral is
    /// 1 and its reverse is 0.
    #[test]
    fn reverse_and_neutral_come_out_the_way_a_driver_means_them() {
        let gear = |raw| {
            Car::from(&AcPhysics {
                gear: raw,
                ..Default::default()
            })
            .gear
        };
        assert_eq!(gear(0), -1, "reverse");
        assert_eq!(gear(1), 0, "neutral");
        assert_eq!(gear(2), 1, "first");
        assert_eq!(gear(8), 7);
    }

    /// A flag arrives as an integer and leaves as a yes or no.
    #[test]
    fn the_pit_limiter_stops_being_an_integer() {
        let limiter = |raw| {
            Car::from(&AcPhysics {
                pit_limiter_on: raw,
                ..Default::default()
            })
            .pit_limiter
        };
        assert!(!limiter(0));
        assert!(limiter(1));
    }

    /// Values are carried across without being reinterpreted — the point of
    /// the conversion is the naming, not arithmetic.
    #[test]
    fn the_numbers_arrive_where_their_names_say() {
        let car = Car::from(&AcPhysics {
            speed_kmh: 214.0,
            gas: 0.75,
            wheels_pressure: [26.8, 27.0, 26.1, 26.3],
            tyre_temp_i: [90.0; 4],
            tyre_temp_m: [80.0; 4],
            tyre_temp_o: [70.0; 4],
            final_ff: 0.62,
            performance_meter: -0.34,
            car_damage: [12.5, 0.0, 3.25, 0.0, 1.0],
            number_of_tyres_out: 2,
            ..Default::default()
        });
        assert_eq!(car.speed_kmh, 214.0);
        assert_eq!(car.throttle, 0.75);
        assert_eq!(car.tyre_pressure_psi[FL], 26.8);
        assert_eq!(car.avg_tyre_temp_c(FL), 80.0);
        assert_eq!(car.force_feedback, 0.62);
        assert_eq!(car.reference_delta_s, -0.34);
        // Five zones in the order the game publishes them, carried through
        // rather than stopping at the reader — which is where they stopped
        // until now, on both games.
        assert_eq!(car.damage, [12.5, 0.0, 3.25, 0.0, 1.0]);
        assert_eq!(car.tyres_off_track, 2);
    }

    /// A race has a finish to fuel for, and it is number 2 on this page.
    /// "Unknown" — which AC publishes in the menus as −1 — must stay a session
    /// with no finish, or the fuel calculator changes what it says in the
    /// garage.
    #[test]
    fn a_race_is_number_two_and_unknown_has_no_finish() {
        let kind = |raw| {
            Session::from(&AcGraphics {
                session: raw,
                ..Default::default()
            })
            .kind
        };
        assert_eq!(kind(0), SessionKind::Practice);
        assert_eq!(kind(2), SessionKind::Race);
        assert_eq!(kind(4).label(), "Time Attack");
        assert_eq!(kind(-1), SessionKind::Unknown);

        for raw in -1..2 {
            assert!(kind(raw).has_no_finish(), "session {raw} has no finish");
        }
        for raw in 2..7 {
            assert!(!kind(raw).has_no_finish(), "session {raw} finishes");
        }
    }

    /// `AC_OFF` is the reading for the menus and for anything unrecognised.
    #[test]
    fn the_status_says_whether_there_is_a_car() {
        let status = |raw| {
            Session::from(&AcGraphics {
                status: raw,
                ..Default::default()
            })
            .status
        };
        assert!(!status(0).is_on_track());
        assert_eq!(status(2), Status::Live);
        assert!(status(1).is_on_track(), "a replay is still a car on track");
        assert!(!status(99).is_on_track());
    }

    /// The compound arrives as UTF-16 in a fixed array and leaves as something
    /// that can be compared and printed.
    #[test]
    fn the_compound_becomes_a_name() {
        let session = Session::from(&AcGraphics {
            tyre_compound: "Semislick".into(),
            ..Default::default()
        });
        assert_eq!(session.compound.as_str(), "Semislick");
    }

    #[test]
    fn every_session_and_status_has_its_own_name() {
        for (raw, kind) in [
            (0, SessionKind::Practice),
            (1, SessionKind::Qualifying),
            (2, SessionKind::Race),
            (3, SessionKind::Hotlap),
            (4, SessionKind::TimeAttack),
            (5, SessionKind::Drift),
            (6, SessionKind::Drag),
            (7, SessionKind::Unknown),
        ] {
            assert_eq!(session_kind_of(raw), kind, "session {raw}");
        }
        assert_eq!(status_of(1), Status::Replay);
        assert_eq!(status_of(3), Status::Paused);
    }

    #[test]
    fn the_three_pages_are_one_reading() {
        let reading = reading_of(
            &AcPhysics {
                rpms: 7100,
                ..Default::default()
            },
            &AcGraphics {
                is_in_pit_lane: 1,
                completed_laps: 4,
                ..Default::default()
            },
            &AcStatic {
                car_model: "ks_mazda_mx5_cup".into(),
                track: "ks_nurburgring".into(),
                track_configuration: "layout_gp_a".into(),
                player_nick: "Driver".into(),
                track_spline_length: 5137.0,
                ..Default::default()
            },
        );
        assert_eq!(reading.car.rpm, 7100);
        assert!(reading.session.in_pit_lane);
        assert!(!Session::from(&AcGraphics::default()).in_pit_lane);
        assert_eq!(reading.session.completed_laps, 4);
        assert_eq!(reading.fixed.car_model, "ks_mazda_mx5_cup");
        assert_eq!(reading.fixed.track, "ks_nurburgring");
        assert_eq!(reading.fixed.track_config, "layout_gp_a");
        assert_eq!(reading.fixed.driver_name, "Driver");
        assert_eq!(reading.fixed.track_length_m, 5137.0);
    }
}
