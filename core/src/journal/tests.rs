//! A made-up circuit whose answers are known, and what the pages say of it.

use super::plan;
use super::progress::{self, Speed, Trend, trend};
use super::store::Journal;
use super::*;
use crate::analyzer::TelemetryPoint;
use crate::i18n::Translate;

/// How one corner was driven, against how it should be.
#[derive(Debug, Clone, Copy, Default)]
pub struct Driven {
    /// Metres before the right braking point.
    pub early_m: f32,
    /// km/h short at the slowest point.
    pub slow_kmh: f32,
}

const TRACK_M: f32 = 5_000.0;
/// Where the corners are, and how quick each is at its slowest.
pub const CORNERS: [(f32, f32); 3] = [(0.2, 80.0), (0.5, 130.0), (0.8, 180.0)];
const TOP: f32 = 220.0;

/// A lap of it, from what each corner was driven like: brake at 1.2 g to the
/// corner's speed, hold it to the apex, and accelerate at 0.6 g.
pub fn lap(number: i32, driven: [Driven; 3]) -> LapData {
    let ms = |kmh: f32| kmh / 3.6;
    let steps = 2_000;
    let mut trace = Vec::with_capacity(steps + 1);
    let mut clock = 0.0_f32;
    let mut before = ms(TOP);
    for step in 0..=steps {
        let at = step as f32 / steps as f32;
        let mut speed = ms(TOP);
        let (mut brake, mut lat) = (0.0, 0.0);
        for ((apex, slowest), driven) in CORNERS.iter().zip(driven) {
            let away = (at - apex) * TRACK_M;
            if away.abs() < 90.0 {
                lat = 1.5;
            }
            let held = ms(slowest - driven.slow_kmh);
            // Where the braking would end for a perfect lap: 20 m short.
            let done = -20.0 - driven.early_m;
            // Still easing down to the apex, as a car on a trailing throttle
            // does: the slowest point is the apex and not where the braking
            // ended.
            let eased = |away: f32| held - 0.02 * away;
            let limit = if away < done {
                (eased(done).powi(2) + 2.0 * 1.2 * 9.81 * (done - away)).sqrt()
            } else if away < 0.0 {
                eased(away)
            } else {
                (held * held + 2.0 * 0.6 * 9.81 * away).sqrt()
            };
            if limit < speed {
                speed = limit;
                brake = if away < done { 0.9 } else { 0.0 };
            }
        }
        if step > 0 {
            clock += TRACK_M / steps as f32 / ((speed + before) / 2.0);
        }
        before = speed;
        trace.push(TelemetryPoint {
            distance: at,
            time_ms: (clock * 1000.0) as i32,
            speed: speed * 3.6,
            gas: if brake > 0.0 { 0.0 } else { 1.0 },
            brake,
            gear: 4,
            steer: 0.0,
            lat_g: lat,
            lon_g: if brake > 0.0 { -1.2 } else { 0.2 },
            slip_avg: 0.0,
            x: 0.0,
            y: 0.0,
            rpms: 6_000,
            detail: Default::default(),
        });
    }
    LapData {
        lap_number: number,
        lap_time_ms: (clock * 1000.0) as i32,
        valid: true,
        track_length_m: TRACK_M,
        telemetry_trace: trace,
        ..Default::default()
    }
}

#[test]
fn a_layout_that_says_its_circuit_is_said_once() {
    let named = |circuit: &str, layout: &str| {
        let place = Place {
            circuit: circuit.to_string(),
            layout: layout.to_string(),
            ..Place::default()
        };
        place.circuit_name()
    };
    assert_eq!(named("Interlagos", "Interlagos GP"), "Interlagos GP");
    assert_eq!(named("spa", "spa"), "spa");
    assert_eq!(
        named("ks_nurburgring", "layout_gp"),
        "nurburgring · layout gp"
    );
    assert_eq!(named("monza", "monza66"), "monza · monza66", "another word");
    assert_eq!(named("imola", " "), "imola");
    assert_eq!(named("", ""), "—");
}

pub fn place() -> Place {
    Place {
        game: "acc".into(),
        car: "a_car".into(),
        circuit: "a_circuit".into(),
        layout: String::new(),
    }
}

/// Five laps, the first of them right and the rest a dozen metres early into
/// the first corner.
fn early_into_one() -> Vec<LapData> {
    let early = Driven {
        early_m: 12.0,
        ..Default::default()
    };
    (1..=5)
        .map(|number| {
            let first = if number == 1 {
                Driven::default()
            } else {
                early
            };
            lap(number, [first, Driven::default(), Driven::default()])
        })
        .collect()
}

/// A lap whose trace cannot be read is left out, and the laps after it keep
/// their own numbers.
#[test]
fn a_time_through_a_corner_names_the_lap_it_was_driven_on() {
    let mut laps = early_into_one();
    laps[1].telemetry_trace.clear();
    let found = crate::repeatability::of_session(&laps).expect("four laps can be read");
    assert_eq!(found.lap_numbers, [1, 3, 4, 5]);
    let first = &found.sections[0];
    assert!((first.apex - CORNERS[0].0).abs() < 0.01, "{}", first.apex);
    assert_eq!(first.times.len(), 4);
    let (on, ms) = first.times[first.best_on];
    assert_eq!((found.lap_numbers[on], ms), (1, first.best_ms));
}

fn page(laps: &[LapData]) -> Session {
    summarise(&place(), laps, Capabilities::default()).expect("laps were timed")
}

#[test]
fn a_corner_braked_early_is_on_the_page_with_its_reason() {
    let page = page(&early_into_one());
    assert_eq!(page.corners.len(), 3, "{:?}", page.corners);
    let (first, right) = page.corners.split_first().expect("three corners");
    assert!(first.lost_ms >= 100, "{first:?}");
    let cause = first.cause.expect("every lap agreed on it");
    assert_eq!(cause.what, What::BrakeLater);
    assert!(
        (cause.by.expect("measured") - 12.0).abs() < 4.0,
        "{cause:?}"
    );
    for right in right {
        assert!(right.lost_ms < 20, "{right:?}");
        assert_eq!(right.cause, None);
    }
    assert!((first.min_speed - 80.0).abs() < 2.0);
}

/// The one that matters most: whatever the coach says at a corner, the plan
/// says too.
#[test]
fn the_plan_asks_for_what_the_coach_asks_for() {
    let laps = early_into_one();
    let mut coach = crate::coach::Coach::default();
    let journal = Journal::of(vec![page(&laps); 3]);
    for ru in [false, true] {
        let said = coach
            .after_lap(&laps[4], &laps[0], ru)
            .expect("the coach has something to say");
        let (_, _, plan) = plan::read(&journal, &place(), ru);
        let task = plan.tasks.first().expect("a corner that keeps coming back");
        assert_eq!(task.corner, Some(said.corner));
        assert_eq!(task.what, said.instruction);
        // Shorter, and still the same instruction.
        assert_eq!(task.title, said.instruction);
        assert!(task.short.chars().count() < task.title.chars().count());
        assert_eq!(task.seen, Some((3, 3)));
    }
}

#[test]
fn an_out_lap_and_a_cut_lap_are_listed_and_not_counted() {
    let mut laps = early_into_one();
    let mut out = lap(6, [Driven::default(); 3]);
    out.lap_time_ms = laps[0].lap_time_ms * 2;
    laps.push(out);
    let mut cut = lap(7, [Driven::default(); 3]);
    cut.lap_time_ms -= 3_000;
    cut.valid = false;
    laps.push(cut);
    let mut loaded = lap(8, [Driven::default(); 3]);
    loaded.from_file = true;
    loaded.lap_time_ms -= 5_000;
    laps.push(loaded);

    let page = page(&laps);
    assert_eq!((page.laps, page.racing_laps), (7, 5));
    assert_eq!(page.times.len(), 7);
    let counted = page.times.iter().filter(|lap| page.counts(lap)).count();
    assert_eq!(counted, page.racing_laps);
    assert_eq!(page.best_ms, Some(laps[0].lap_time_ms));
    assert_eq!(page.typical_ms, Some(laps[1].lap_time_ms));
}

/// Not measured is never zero.
#[test]
fn what_the_game_does_not_say_is_not_on_the_page() {
    let mut laps = early_into_one();
    let silent = page(&laps);
    assert_eq!(silent.conditions, Conditions::default());
    assert_eq!(silent.fuel_per_lap, None);
    assert_eq!(silent.best_sectors, [None; 3]);

    for lap in &mut laps {
        lap.fuel_used = 2.5;
        lap.air_temp = 21.0;
        lap.road_temp = 30.0;
        lap.track_grip = 98.0;
        lap.sectors = [20_000, 30_000, 25_000];
    }
    let measured = summarise(
        &place(),
        &laps,
        Capabilities {
            sectors: true,
            track_grip: true,
            ..Capabilities::default()
        },
    )
    .expect("timed");
    assert_eq!(measured.fuel_per_lap, Some(2.5));
    assert_eq!(measured.conditions.road_c, Some(30.0));
    assert_eq!(measured.conditions.grip, Some(98.0));
    assert_eq!(measured.best_sectors[0], Some(20_000));
}

#[test]
fn a_watched_lap_is_the_friends_whatever_else_is_running() {
    assert_eq!(Whose::of(true, false), Whose::Driver);
    assert_eq!(Whose::of(false, false), Whose::Demo);
    assert_eq!(Whose::of(true, true), Whose::Watched);
    assert_eq!(Whose::of(false, true), Whose::Watched);
}

// ---- The arithmetic, on series whose answer is known.

const EXACT: [f64; 12] = [0.0; 12];

/// A hundred milliseconds a session with a five-millisecond wobble on it. The
/// wobble tilts the line by -30/35 of a millisecond a session — Σdx·dy over
/// Σdx², -15 over 17.5 — so five steps come to 504 and not to 500.
#[test]
fn a_steady_fall_is_an_improvement_of_the_right_size() {
    let falling: Vec<f64> = (0..6)
        .map(|at| 90_000.0 - 100.0 * at as f64 + if at % 2 == 0 { 5.0 } else { -5.0 })
        .collect();
    assert_eq!(
        trend(&falling, &EXACT[..6]),
        Trend::Better {
            by_ms: 504,
            spread_ms: 19,
            over: 6
        }
    );

    let rising: Vec<f64> = falling.iter().map(|ms| 180_000.0 - ms).collect();
    assert_eq!(
        trend(&rising, &EXACT[..6]),
        Trend::Worse {
            by_ms: 504,
            spread_ms: 19,
            over: 6
        }
    );
}

/// The first three went down and it means nothing — the case the module is
/// for.
#[test]
fn a_few_good_evenings_are_not_an_improvement() {
    assert_eq!(
        trend(&[90_300.0, 90_200.0, 90_100.0], &EXACT[..3]),
        Trend::TooFew { have: 3 }
    );
    let wandering = [90_300.0, 90_100.0, 90_350.0, 90_050.0, 90_200.0];
    assert!(matches!(
        trend(&wandering, &EXACT[..5]),
        Trend::WithinTheSpread { over: 5, .. }
    ));
}

/// Sessions that agree with a line to the millisecond prove nothing when the
/// laps inside each of them are half a second apart.
#[test]
fn the_scatter_inside_a_session_counts() {
    let falling = [90_300.0, 90_200.0, 90_100.0, 90_000.0];
    assert!(matches!(
        trend(&falling, &EXACT[..4]),
        Trend::Better { by_ms: 300, .. }
    ));
    assert!(matches!(
        trend(&falling, &[200.0; 4]),
        Trend::WithinTheSpread {
            change_ms: -300,
            ..
        }
    ));
}

/// Two thousand drivers who are not getting any quicker. At 95 % about one in
/// twenty is told otherwise, and the table being off by a row would show.
#[test]
fn a_driver_who_is_not_improving_is_rarely_told_so() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut uniform = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    for sessions in [4, 6, 12] {
        let mut wrong = 0;
        for _ in 0..2_000 {
            let values: Vec<f64> = (0..sessions)
                // The sum of twelve uniforms is as near normal as matters.
                .map(|_| 90_000.0 + 400.0 * ((0..12).map(|_| uniform()).sum::<f64>() - 6.0))
                .collect();
            if !matches!(
                trend(&values, &EXACT[..sessions]),
                Trend::WithinTheSpread { .. }
            ) {
                wrong += 1;
            }
        }
        assert!(
            (50..=150).contains(&wrong),
            "{wrong} of 2000 at {sessions} sessions"
        );
    }
}

// ---- Corners across sessions, from pages written by hand.

pub fn corner(number: usize, apex: f32, min_speed: f32, lost_ms: i32) -> CornerPage {
    CornerPage {
        number,
        apex,
        direction: Direction::Left,
        min_speed,
        laps: 8,
        lost_ms,
        spread_ms: 40,
        cause: (lost_ms >= WORTH_MS).then_some(Cause {
            what: What::BrakeLater,
            by: Some(10.0),
        }),
    }
}

pub fn session(circuit: &str, corners: Vec<CornerPage>) -> Session {
    Session {
        version: VERSION,
        game: "acc".into(),
        car: "a_car".into(),
        circuit: circuit.into(),
        laps: 8,
        racing_laps: 8,
        best_ms: Some(90_000),
        typical_ms: Some(90_200),
        spread_ms: Some(150),
        corners,
        ..Default::default()
    }
}

fn at(circuit: &str) -> Place {
    session(circuit, Vec::new()).place()
}

#[test]
fn a_corner_that_keeps_costing_is_weak_and_one_bad_evening_is_not() {
    let journal = Journal::of(vec![
        session(
            "x",
            vec![corner(1, 0.2, 80.0, 120), corner(2, 0.6, 80.0, 10)],
        ),
        session(
            "x",
            vec![corner(1, 0.2, 80.0, 160), corner(2, 0.6, 80.0, 300)],
        ),
        session(
            "x",
            vec![corner(1, 0.2, 80.0, 140), corner(2, 0.6, 80.0, 15)],
        ),
    ]);
    let read = progress::of(&journal, &at("x"));
    assert_eq!(read.weak.len(), 1, "{:?}", read.weak);
    let weak = &read.weak[0];
    assert_eq!((weak.number, weak.lost_ms), (1, 140));
    assert_eq!((weak.in_sessions, weak.of_sessions), (3, 3));
    assert_eq!(weak.cause.map(|cause| cause.what), Some(What::BrakeLater));
}

/// One lap read with an extra kink in it renumbers everything after it.
#[test]
fn a_corner_is_the_same_corner_under_another_number() {
    let journal = Journal::of(vec![
        session("x", vec![corner(4, 0.501, 80.0, 120)]),
        session("x", vec![corner(5, 0.499, 80.0, 120)]),
        session(
            "x",
            vec![corner(4, 0.2, 80.0, 0), corner(5, 0.5, 80.0, 120)],
        ),
    ]);
    let read = progress::of(&journal, &at("x"));
    assert_eq!(read.weak.len(), 1);
    assert_eq!((read.weak[0].number, read.weak[0].of_sessions), (5, 3));
}

/// The line is in the middle of nowhere on a circuit.
#[test]
fn a_corner_across_the_line_is_one_corner() {
    assert!(apart(0.999, 0.002) < 0.004);
}

#[test]
fn a_corner_put_right_is_said_to_be_and_leaves_the_plan() {
    let costing = |lost| session("x", vec![corner(1, 0.2, 80.0, lost)]);
    let journal = Journal::of(vec![
        costing(200),
        costing(220),
        costing(210),
        costing(60),
        costing(40),
    ]);
    let read = progress::of(&journal, &at("x"));
    assert_eq!(read.weak, Vec::new());
    assert_eq!(read.fixed.len(), 1);
    assert_eq!((read.fixed[0].from_ms, read.fixed[0].to_ms), (210, 60));

    // One good evening is not two.
    let once = Journal::of(vec![costing(200), costing(220), costing(210), costing(40)]);
    let read = progress::of(&once, &at("x"));
    assert_eq!(read.fixed, Vec::new());
    assert_eq!(read.weak.len(), 1);
}

/// What the plan promises has to be what the page then says.
#[test]
fn the_check_in_the_plan_is_the_rule_that_ends_it() {
    let mut sessions = vec![session("x", vec![corner(1, 0.2, 80.0, 200)]); 3];
    let read = plan::read(&Journal::of(sessions.clone()), &at("x"), false);
    assert!(read.2.tasks[0].check.contains("0.10 s"), "{:?}", read.2);
    assert_eq!(read.2.tasks[0].done, "under 0.10 s, two sessions running");
    sessions.extend(vec![session("x", vec![corner(1, 0.2, 80.0, 100)]); 2]);
    let after = plan::read(&Journal::of(sessions), &at("x"), false);
    assert_eq!(after.0.fixed.len(), 1);
    assert!(after.2.tasks.iter().all(|task| task.corner != Some(1)));
}

#[test]
fn the_plan_is_three_things_at_most_and_the_dearest_first() {
    let corners = |_| {
        (1..=6)
            .map(|n| corner(n, n as f32 * 0.15, 80.0, 60 + 20 * n as i32))
            .collect()
    };
    let journal = Journal::of((0..4).map(|n| session("x", corners(n))).collect());
    let (_, _, plan) = plan::read(&journal, &at("x"), false);
    let numbers: Vec<_> = plan.tasks.iter().map(|task| task.corner).collect();
    assert_eq!(numbers, [Some(6), Some(5), Some(4)]);
    assert_eq!(plan.instead, None);
}

/// What one evening was lost in: the dear ones, and none that is not worth a
/// word.
#[test]
fn a_session_names_only_the_corners_that_cost_it() {
    let page = session(
        "x",
        vec![
            corner(1, 0.2, 80.0, WORTH_MS),
            corner(2, 0.4, 80.0, WORTH_MS - 1),
            corner(3, 0.6, 80.0, 200),
        ],
    );
    let named: Vec<usize> = page.costly().iter().map(|one| one.number).collect();
    assert_eq!(named, [3, 1]);
}

/// Laps all over the place are something to work on, once.
#[test]
fn unsteady_laps_make_a_task_of_their_own() {
    let mut wild = session("x", vec![corner(1, 0.2, 80.0, 0)]);
    wild.typical_ms = Some(91_500);
    let (_, _, plan) = plan::read(&Journal::of(vec![wild; 3]), &at("x"), false);
    assert_eq!(plan.tasks.len(), 1);
    assert_eq!(plan.tasks[0].corner, None);
    assert_eq!(plan.tasks[0].worth_ms, 1_500);

    let calm = session("x", vec![corner(1, 0.2, 80.0, 0)]);
    let (_, _, plan) = plan::read(&Journal::of(vec![calm; 3]), &at("x"), false);
    assert!(plan.tasks.is_empty());
    assert!(plan.instead.is_some());
}

#[test]
fn too_few_sessions_say_so_everywhere() {
    let journal = Journal::of(vec![session("x", vec![corner(1, 0.2, 80.0, 300)]); 2]);
    let (read, habits, plan) = plan::read(&journal, &at("x"), false);
    assert_eq!(read.pace, Trend::TooFew { have: 2 });
    assert!(read.weak.is_empty() && habits.is_empty() && plan.tasks.is_empty());
    assert!(plan.instead.is_some_and(|why| why.contains("2 of the 3")));
    assert!(read.no_weak_corners(false).contains("2 of the 3"));
}

#[test]
fn the_same_mistake_on_two_circuits_is_a_habit_and_on_one_is_not() {
    let slow = |circuit: &str| {
        session(
            circuit,
            vec![corner(1, 0.2, 70.0, 120), corner(2, 0.6, 90.0, 100)],
        )
    };
    let one = Journal::of(vec![slow("x"); 3]);
    assert_eq!(progress::habits(&one), Vec::new());

    let mut both = vec![slow("x"); 3];
    both.extend(vec![slow("y"); 3]);
    let habits = progress::habits(&Journal::of(both));
    assert_eq!(habits.len(), 1, "{habits:?}");
    let habit = &habits[0];
    assert_eq!((habit.speed, habit.what), (Speed::Slow, What::BrakeLater));
    assert_eq!((habit.corners, habit.of, habit.circuits), (4, 4, 2));
    assert!(habit.said(false).contains("braking too early"));
}

/// The same circuit in three cars is one circuit.
#[test]
fn three_cars_at_one_circuit_are_not_three_circuits() {
    let mut all = Vec::new();
    for car in ["a", "b", "c"] {
        for _ in 0..3 {
            let mut one = session(
                "x",
                vec![corner(1, 0.2, 70.0, 120), corner(2, 0.6, 90.0, 100)],
            );
            one.car = car.into();
            all.push(one);
        }
    }
    assert_eq!(progress::habits(&Journal::of(all)), Vec::new());
}

#[test]
fn a_finding_that_stopped_is_put_right() {
    let said = |component: &str| Said {
        component: component.into(),
        category: String::new(),
        severity: Default::default(),
        message: String::new(),
        parameters: Vec::new(),
    };
    let with = |findings: Vec<Said>| {
        let mut one = session("x", Vec::new());
        one.findings = findings;
        one
    };
    let journal = Journal::of(vec![
        with(vec![said("Tyres"), said("Brakes")]),
        with(vec![said("tyres"), said("Brakes")]),
        with(vec![said("Brakes")]),
        with(vec![]),
    ]);
    // The brakes were still being mentioned one session ago.
    assert_eq!(progress::of(&journal, &at("x")).settled, ["Tyres"]);
}

// ---- The words.

/// A sentence with no Russian is an English sentence on a Russian screen, and
/// one that lost its `{1}` is a sentence with a hole in it.
#[test]
fn every_phrase_on_the_screens_has_its_russian() {
    for phrase in words::ALL {
        let russian = phrase.tr(true);
        assert_ne!(russian, *phrase, "no Russian for {phrase:?}");
        for hole in ["{0}", "{1}"] {
            assert_eq!(phrase.contains(hole), russian.contains(hole), "{phrase:?}");
        }
    }

    let mut wild = session("x", vec![corner(1, 0.2, 80.0, 200)]);
    wild.typical_ms = Some(92_000);
    let kinds = [
        What::BrakeLater,
        What::BrakeHarder,
        What::EaseOffTheBrake,
        What::ReleaseSooner,
        What::ArriveFaster,
        What::CarrySpeed,
        What::ThrottleSooner,
        What::LeaveFaster,
        What::PowerEarlier,
        What::Line,
        What::Unnamed,
    ];
    for what in kinds {
        assert_ne!(what.named(true), what.named(false), "{what:?}");
        wild.corners[0].cause = Some(Cause {
            what,
            by: Some(3.0),
        });
        let journal = Journal::of(vec![wild.clone(); 4]);
        for text in [
            export::markdown(&journal, &at("x"), true),
            plan::read(&journal, &at("x"), true)
                .2
                .tasks
                .iter()
                .map(|task| format!("{} {} {} {}\n", task.what, task.place, task.why, task.check))
                .collect(),
        ] {
            for line in text.lines().filter(|line| line.len() > 40) {
                assert!(
                    line.to_lowercase()
                        .chars()
                        .any(|c| ('\u{430}'..='\u{44f}').contains(&c))
                        || line.starts_with('|'),
                    "an English line on a Russian page: {line}"
                );
            }
            assert!(!text.contains("{0}"), "{text}");
        }
    }
    for speed in [70.0, 130.0, 200.0] {
        let mut all = vec![
            session(
                "x",
                vec![corner(1, 0.2, speed, 90), corner(2, 0.5, speed, 90)]
            );
            3
        ];
        all.extend(vec![session("y", all[0].corners.clone()); 3]);
        let habits = progress::habits(&Journal::of(all));
        assert_ne!(habits[0].said(true), habits[0].said(false));
    }
    for trend in [
        Trend::TooFew { have: 1 },
        Trend::WithinTheSpread {
            change_ms: 1,
            spread_ms: 2,
            over: 5,
        },
        Trend::Better {
            by_ms: 9,
            spread_ms: 2,
            over: 5,
        },
        Trend::Worse {
            by_ms: 9,
            spread_ms: 2,
            over: 5,
        },
    ] {
        assert_ne!(trend.pace(true), trend.pace(false));
        assert_ne!(trend.steadiness(true), trend.steadiness(false));
    }
}

// ---- Out of the program.

#[test]
fn a_name_from_a_mod_cannot_break_a_table_or_run_in_a_spreadsheet() {
    let mut odd = session("x", Vec::new());
    odd.car = "=HYPERLINK(\"evil\"),2".into();
    odd.circuit = "a|b".into();
    odd.best_ms = None;
    let journal = Journal::of(vec![odd.clone()]);
    let csv = export::csv(&journal);
    let row = csv.lines().nth(1).expect("a row");
    assert!(row.contains("\"'=HYPERLINK(\"\"evil\"\"),2\""), "{row}");
    // Not measured is an empty cell.
    assert!(row.contains(",8,8,,90200,150,,,,"), "{row}");
    let heading_cells = csv.lines().next().map(|line| line.split(',').count());
    let plain = export::csv(&Journal::of(vec![session("x", Vec::new())]));
    assert_eq!(
        plain.lines().nth(1).map(|line| line.split(',').count()),
        heading_cells
    );
    assert!(export::markdown(&journal, &odd.place(), false).contains("a\\|b"));
}

/// An evening in Tokyo stays an evening after the flight home.
#[test]
fn a_session_is_shown_in_the_time_it_was_driven_in() {
    let tokyo = Stamp {
        unix: 1_766_491_200, // 2025-12-23 12:00 UTC
        offset_min: 540,
    };
    assert_eq!(tokyo.date_time(), "2025-12-23 21:00");
    let nonsense = Stamp {
        unix: i64::MAX,
        offset_min: i32::MIN,
    };
    assert_eq!(nonsense.date(), "—");
}
