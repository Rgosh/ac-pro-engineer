//! Properties, not examples: hundreds of races nobody would have thought of,
//! each driven by a second implementation that knows nothing of the solver.

#![allow(clippy::unwrap_used, clippy::panic)]

use super::live::{Call, Planner, Verdict};
use super::solve::{Model, Situation, cost_of_stopping, plans, saving_for};
use super::*;
use crate::analyzer::LapData;
use crate::games::{Reading, SessionKind};

/// Numbers that look random and are the same on every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / f64::from(1u32 << 31)
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }

    fn whole(&mut self, low: u32, high: u32) -> u32 {
        (low + (self.next() * f64::from(high - low + 1)) as u32).min(high)
    }

    fn maybe(&mut self, low: f64, high: f64) -> Option<f64> {
        (self.next() < 0.5).then(|| self.between(low, high))
    }
}

fn model(laps: u32) -> Model {
    Model {
        length: Length::Laps(laps),
        tank_l: 100.0,
        burn_l: 3.0,
        spread_l: Some(0.05),
        reserve_l: 1.0,
        lap_s: 100.0,
        loss_s: Some(0.0),
        wear_pct: None,
        min_tyre_pct: 0.0,
        lane_s: 25.0,
        refuel_l_per_s: 2.0,
        tyre_change_s: 20.0,
        together: false,
        refuelling: true,
        mandatory: 0,
        max_stint_s: None,
    }
}

fn any_race(dice: &mut Dice) -> Model {
    let lap_s = dice.between(45.0, 480.0);
    let length = match dice.next() < 0.5 {
        true => Length::Laps(dice.whole(2, 200)),
        false => Length::Time {
            seconds: dice.between(600.0, 6.0 * 3600.0),
            extra_lap: dice.next() < 0.3,
        },
    };
    Model {
        length,
        tank_l: dice.between(40.0, 130.0),
        burn_l: dice.between(1.0, 14.0),
        spread_l: dice.maybe(0.0, 0.3),
        reserve_l: dice.between(0.0, 4.0),
        lap_s,
        loss_s: dice.maybe(0.0, 0.3),
        wear_pct: dice.maybe(0.2, 4.0),
        min_tyre_pct: dice.between(0.0, 60.0),
        lane_s: dice.between(5.0, 60.0),
        refuel_l_per_s: dice.between(0.5, 6.0),
        tyre_change_s: dice.between(0.0, 40.0),
        together: dice.next() < 0.5,
        refuelling: dice.next() < 0.9,
        mandatory: dice.whole(0, 2),
        max_stint_s: dice.maybe(lap_s * 5.0, lap_s * 40.0),
    }
}

/// Drive a plan and complain about anything a race would not forgive.
fn drive(model: &Model, plan: &Plan) {
    let what = format!("{model:#?}\n{plan:#?}");
    let mut fuel = plan.fuel_l;
    let mut tread = 100.0;
    let mut age = 0u32;
    let mut clock = 0.0;
    assert!(fuel <= model.tank_l + 1e-6, "started over the brim\n{what}");
    let (mut lap, mut at_stop) = (0u32, 0usize);
    let mut stint = 0.0;
    while lap < plan.laps {
        lap += 1;
        fuel -= plan.burn_l;
        tread -= model.wear_pct.unwrap_or(0.0);
        let seconds = model.lap_s + model.loss_s.unwrap_or(0.0) * f64::from(age);
        age += 1;
        clock += seconds;
        stint += seconds;
        assert!(
            fuel >= model.reserve_l - 1e-6,
            "ran into the reserve on lap {lap}\n{what}"
        );
        assert!(
            tread >= model.min_tyre_pct - 1e-6,
            "tyres gone on lap {lap}\n{what}"
        );
        if let Some(longest) = model.max_stint_s {
            assert!(
                stint <= longest + 0.01,
                "stint over its time on lap {lap}\n{what}"
            );
        }
        let Some(stop) = plan.stops.get(at_stop).filter(|stop| stop.lap == lap) else {
            continue;
        };
        assert!(stop.add_l >= 0.0, "{what}");
        assert!(model.refuelling || stop.add_l == 0.0, "{what}");
        fuel += stop.add_l;
        assert!(
            fuel <= model.tank_l + 1e-6,
            "filled over the brim on lap {lap}\n{what}"
        );
        assert!((fuel - stop.leave_with_l).abs() < 1e-6, "{what}");
        if stop.tyres {
            tread = 100.0;
            age = 0;
        }
        clock += stop.seconds;
        stint = 0.0;
        at_stop += 1;
    }
    assert_eq!(
        at_stop,
        plan.stops.len(),
        "a stop was never reached\n{what}"
    );
    assert!(
        (clock - plan.total_s).abs() < 1e-3,
        "{clock} against the plan\n{what}"
    );
    let driven: f64 = plan.stints.iter().map(|stint| stint.seconds).sum::<f64>()
        + plan.stops.iter().map(|stop| stop.seconds).sum::<f64>();
    assert!((driven - plan.total_s).abs() < 1e-3, "{what}");
}

#[test]
fn no_plan_runs_dry_or_over_the_brim_and_every_window_is_inside_the_race() {
    let mut dice = Dice(11);
    let (mut planned, mut refused) = (0, 0);
    for _ in 0..400 {
        let model = any_race(&mut dice);
        let Ok(found) = plans(&model, &Situation::default()) else {
            refused += 1;
            continue;
        };
        planned += 1;
        for plan in &found.plans {
            // The safest plan was made for tyres and a rule worse than the
            // real ones, so the real ones have to allow it too.
            drive(&model, plan);
            assert!(plan.stops.len() >= model.mandatory as usize);
            for stop in &plan.stops {
                let window = stop.window;
                assert!(window.earliest >= 1, "{model:#?}\n{plan:#?}");
                assert!(window.latest < plan.laps, "{model:#?}\n{plan:#?}");
                assert!(
                    window.earliest <= stop.lap && stop.lap <= window.latest,
                    "{model:#?}\n{plan:#?}"
                );
            }
        }
        let count = |kind| found.of(kind).map(|plan| plan.stops.len());
        assert!(count(Kind::Fewest) <= count(Kind::Fastest));
    }
    assert!(planned > 200, "{planned} planned, {refused} refused");
}

/// Every way there is to divide a short race, tried.
fn by_hand(model: &Model, laps: u32) -> Option<(f64, usize)> {
    let mut quickest: Option<f64> = None;
    let mut fewest: Option<usize> = None;
    // A digit per lap end: 0 drives on, 1 stops, 2 stops and changes tyres.
    for code in 0..3u32.pow(laps - 1) {
        let choice = |lap: u32| code / 3u32.pow(lap - 1) % 3;
        let stops = (1..laps).filter(|lap| choice(*lap) > 0).count();
        if stops < model.mandatory as usize {
            continue;
        }
        let need = |left: u32| (f64::from(left) * model.burn_l + model.reserve_l).min(model.tank_l);
        let (mut fuel, mut tread, mut age) = (need(laps), 100.0, 0);
        let (mut clock, mut stint) = (0.0, 0.0);
        let mut good = true;
        for lap in 1..=laps {
            fuel -= model.burn_l;
            tread -= model.wear_pct.unwrap_or(0.0);
            let seconds = model.lap_s + model.loss_s.unwrap_or(0.0) * f64::from(age);
            age += 1;
            clock += seconds;
            stint += seconds;
            if fuel < model.reserve_l - 1e-6
                || tread < model.min_tyre_pct - 1e-6
                || model.max_stint_s.is_some_and(|longest| stint > longest)
            {
                good = false;
                break;
            }
            if lap < laps && choice(lap) > 0 {
                let leave = match model.refuelling {
                    true => need(laps - lap).max(fuel),
                    false => fuel,
                };
                let filling = (leave - fuel) / model.refuel_l_per_s;
                let change = match choice(lap) == 2 {
                    true => model.tyre_change_s,
                    false => 0.0,
                };
                clock += model.lane_s
                    + match model.together {
                        true => filling.max(change),
                        false => filling + change,
                    };
                fuel = leave;
                stint = 0.0;
                if choice(lap) == 2 {
                    tread = 100.0;
                    age = 0;
                }
            }
        }
        if good {
            quickest = Some(quickest.map_or(clock, |best| best.min(clock)));
            fewest = Some(fewest.map_or(stops, |best| best.min(stops)));
        }
    }
    quickest.zip(fewest)
}

/// **The solver against brute force**: over every division of a short race,
/// nothing is quicker than the fastest plan and nothing stops less often than
/// the one with the fewest stops.
#[test]
fn nothing_beats_the_fastest_plan_and_nothing_stops_less_than_the_fewest() {
    let mut dice = Dice(5);
    let mut compared = 0;
    for _ in 0..250 {
        let laps = dice.whole(2, 9);
        let model = Model {
            length: Length::Laps(laps),
            tank_l: dice.between(12.0, 40.0),
            burn_l: dice.between(3.0, 8.0),
            loss_s: dice.maybe(0.0, 12.0),
            wear_pct: dice.maybe(8.0, 35.0),
            mandatory: dice.whole(0, 1),
            // One after the other: at once, which stop the litres go into
            // changes the race by the seconds the two overlap, and that is
            // not searched for.
            together: false,
            max_stint_s: None,
            ..any_race(&mut dice)
        };
        let found = plans(&model, &Situation::default());
        match (by_hand(&model, laps), found) {
            (Some((quickest, fewest)), Ok(found)) => {
                compared += 1;
                let fastest = found.of(Kind::Fastest).unwrap();
                // Only so many stops past the fewest are tried.
                if fastest.stops.len() < fewest + 3 {
                    assert!(
                        (fastest.total_s - quickest).abs() < 1e-3,
                        "{quickest} by hand\n{model:#?}\n{fastest:#?}"
                    );
                }
                assert_eq!(
                    found.of(Kind::Fewest).unwrap().stops.len(),
                    fewest,
                    "{model:#?}"
                );
            }
            (None, Err(_)) => {}
            (by_hand, found) => panic!("{by_hand:?} by hand, {found:?}\n{model:#?}"),
        }
    }
    assert!(compared > 120, "{compared}");
}

/// Over a race of so many laps. Over one to a clock it is not true and must
/// not be tested as if it were: more fuel takes longer to put in, and the
/// race can end a lap sooner.
#[test]
fn a_thirstier_car_never_stops_less_often() {
    let mut dice = Dice(23);
    for _ in 0..60 {
        let mut model = any_race(&mut dice);
        model.length = Length::Laps(dice.whole(5, 150));
        model.refuelling = true;
        let mut before = 0;
        model.burn_l = 1.0;
        while model.burn_l < 16.0 {
            match plans(&model, &Situation::default()) {
                Ok(found) => {
                    let stops = found.of(Kind::Fewest).unwrap().stops.len();
                    assert!(stops >= before, "{before} then {stops}\n{model:#?}");
                    before = stops;
                    let safest = found.of(Kind::Safest).map(|plan| plan.stops.len());
                    assert!(safest.is_none_or(|safest| safest >= stops), "{model:#?}");
                }
                // And once it is impossible, it stays impossible.
                Err(_) => before = usize::MAX,
            }
            model.burn_l += 0.7;
        }
    }
}

/// The laps make the time and the time makes the laps, and they agree.
#[test]
fn a_race_to_a_clock_ends_on_the_lap_the_clock_runs_out_on() {
    let mut dice = Dice(41);
    let mut checked = 0;
    for _ in 0..300 {
        let mut model = any_race(&mut dice);
        let seconds = dice.between(1_200.0, 4.0 * 3600.0);
        let extra_lap = dice.next() < 0.5;
        model.length = Length::Time { seconds, extra_lap };
        let Ok(found) = plans(&model, &Situation::default()) else {
            continue;
        };
        let plan = found.of(Kind::Fastest).unwrap();
        // When each lap ends, stops in it.
        let mut ends = vec![0.0];
        let (mut clock, mut age) = (0.0, 0);
        for lap in 1..=plan.laps {
            clock += model.lap_s + model.loss_s.unwrap_or(0.0) * f64::from(age);
            age += 1;
            ends.push(clock);
            if let Some(stop) = plan.stops.iter().find(|stop| stop.lap == lap) {
                clock += stop.seconds;
                if stop.tyres {
                    age = 0;
                }
            }
        }
        let last = (plan.laps - u32::from(extra_lap)) as usize;
        if plan.borderline {
            continue;
        }
        checked += 1;
        assert!(
            ends[last] >= seconds - 1e-3,
            "time left at the flag\n{plan:#?}"
        );
        assert!(ends[last - 1] < seconds, "a lap too many\n{plan:#?}");
    }
    assert!(checked > 100, "{checked}");
}

/// A stop costs laps in a race to a clock, and the plan knows.
#[test]
fn the_time_lost_in_the_pits_shortens_a_race_to_a_clock() {
    let race = |lane_s| {
        let found = plans(
            &Model {
                length: Length::Time {
                    seconds: 7_200.0,
                    extra_lap: false,
                },
                lane_s,
                ..model(0)
            },
            &Situation::default(),
        )
        .unwrap();
        found.of(Kind::Fastest).unwrap().clone()
    };
    let (cheap, dear) = (race(5.0), race(400.0));
    assert!(!cheap.stops.is_empty());
    assert!(cheap.laps > dear.laps, "{} and {}", cheap.laps, dear.laps);
}

#[test]
fn the_ends_of_a_window_are_what_the_numbers_say() {
    // 33 laps to a tank, 50 to drive: the stop cannot be later than 33, nor
    // earlier than the 17 a full tank then leaves.
    let found = plans(&model(50), &Situation::default()).unwrap();
    let plan = found.of(Kind::Fastest).unwrap();
    assert_eq!(plan.stops.len(), 1, "{plan:#?}");
    let window = plan.stops[0].window;
    assert_eq!((window.earliest, window.earliest_why), (17, Earliest::Fuel));
    assert_eq!((window.latest, window.latest_why), (33, Latest::Fuel));

    // The same race on tyres that last 28 laps.
    let worn = Model {
        wear_pct: Some(2.5),
        min_tyre_pct: 30.0,
        ..model(50)
    };
    let found = plans(&worn, &Situation::default()).unwrap();
    let window = found.of(Kind::Fastest).unwrap().stops[0].window;
    assert_eq!(
        (window.earliest, window.earliest_why),
        (22, Earliest::Tyres)
    );
    assert_eq!((window.latest, window.latest_why), (28, Latest::Tyres));

    // And with stints of forty minutes, 24 laps, two stops.
    let rule = Model {
        max_stint_s: Some(2_400.0),
        ..model(50)
    };
    let found = plans(&rule, &Situation::default()).unwrap();
    let plan = found.of(Kind::Fastest).unwrap();
    assert_eq!(plan.stops.len(), 2);
    assert_eq!(
        (plan.stops[0].window.latest, plan.stops[0].window.latest_why),
        (24, Latest::StintTime)
    );
}

/// Tyres that fall off quickly are worth a stop, and a pit lane that costs
/// minutes is not worth saving seconds for — and the plan says where between
/// the two it changes its mind.
#[test]
fn the_price_of_a_stop_decides_how_many_there_are() {
    let race = |lane_s| Model {
        loss_s: Some(0.12),
        lane_s,
        ..model(60)
    };
    let cheap = plans(&race(8.0), &Situation::default()).unwrap();
    let dear = plans(&race(90.0), &Situation::default()).unwrap();
    let stops = |found: &Plans| found.of(Kind::Fastest).unwrap().stops.len();
    assert!(stops(&cheap) > stops(&dear));
    let (limit, fewer) = cheap
        .confidence
        .changes
        .iter()
        .find_map(|change| match change {
            Change::StopDearer { seconds, stops } => Some((*seconds, *stops)),
            _ => None,
        })
        .expect("it says when fewer stops would be faster");
    let above = plans(&race(limit + 0.5), &Situation::default()).unwrap();
    assert_eq!(stops(&above), fewer as usize);
    let below = plans(&race(limit - 0.5), &Situation::default()).unwrap();
    assert_eq!(stops(&below), stops(&cheap));
}

#[test]
fn the_fuel_that_breaks_a_plan_is_the_fuel_that_breaks_it() {
    let race = |burn_l| Model {
        burn_l,
        ..model(60)
    };
    let stops = |burn_l: f64| {
        let found = plans(&race(burn_l), &Situation::default()).unwrap();
        let plan = found.of(Kind::Fewest).unwrap().clone();
        (plan.stops.len(), plan.burn_limit_l)
    };
    let (count, limit) = stops(3.0);
    let limit = limit.expect("fuel decides here");
    assert_eq!(stops(limit - 0.001).0, count);
    assert_eq!(stops(limit + 0.001).0, count + 1);
}

/// Absurd and missing numbers, one at a time: a reason, and never a panic.
#[test]
fn a_number_that_makes_no_sense_is_a_reason_and_not_a_plan() {
    let good = model(40);
    let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0];
    for value in bad {
        for broken in [
            Model {
                tank_l: value,
                ..good
            },
            Model {
                burn_l: value,
                ..good
            },
            Model {
                reserve_l: value,
                ..good
            },
            Model {
                lap_s: value,
                ..good
            },
            Model {
                loss_s: Some(value),
                ..good
            },
            Model {
                wear_pct: Some(value),
                ..good
            },
            Model {
                min_tyre_pct: value,
                ..good
            },
            Model {
                lane_s: value,
                ..good
            },
            Model {
                refuel_l_per_s: value,
                ..good
            },
            Model {
                tyre_change_s: value,
                ..good
            },
            Model {
                max_stint_s: Some(value),
                ..good
            },
        ] {
            assert!(
                matches!(
                    plans(&broken, &Situation::default()),
                    Err(Cannot::BadNumber(_))
                ),
                "{broken:?}"
            );
        }
    }
    let cannot = |model: Model| plans(&model, &Situation::default()).unwrap_err();
    assert_eq!(cannot(model(0)), Cannot::Over);
    assert_eq!(cannot(model(1_000_000)), Cannot::TooLong);
    assert_eq!(
        cannot(Model {
            burn_l: 150.0,
            ..good
        }),
        Cannot::LapNeedsMoreThanTheTank
    );
    assert_eq!(
        cannot(Model {
            wear_pct: Some(90.0),
            min_tyre_pct: 50.0,
            ..good
        }),
        Cannot::TyresDoNotLastALap
    );
    assert_eq!(
        cannot(Model {
            max_stint_s: Some(60.0),
            ..good
        }),
        Cannot::StintShorterThanALap
    );
    assert_eq!(
        cannot(Model {
            mandatory: 40,
            ..good
        }),
        Cannot::TooManyMandatoryStops
    );
    assert!(matches!(
        cannot(Model {
            refuelling: false,
            ..good
        }),
        Cannot::NoRefuelling { .. }
    ));
    let hour = Length::Time {
        seconds: f64::NAN,
        extra_lap: false,
    };
    assert!(matches!(
        cannot(Model {
            length: hour,
            ..good
        }),
        Cannot::BadNumber(_)
    ));
}

/// A day at Le Mans has to be planned between two readings, and a thousand
/// short laps must not take the thread with them.
#[test]
fn a_very_long_race_is_planned_in_moments() {
    let started = std::time::Instant::now();
    let day = Model {
        length: Length::Time {
            seconds: 86_400.0,
            extra_lap: false,
        },
        burn_l: 7.5,
        lap_s: 215.0,
        loss_s: Some(0.08),
        wear_pct: Some(1.2),
        max_stint_s: Some(7_200.0),
        ..model(0)
    };
    let found = plans(&day, &Situation::default()).unwrap();
    drive(&day, found.of(Kind::Fastest).unwrap());
    let took = started.elapsed();
    // A debug build beside other tests; a release build is far under this.
    assert!(took.as_secs_f64() < 5.0, "{took:?}");
}

#[test]
fn stopping_on_the_planned_lap_costs_nothing_and_elsewhere_something() {
    let model = Model {
        loss_s: Some(0.05),
        ..model(60)
    };
    let at = Situation {
        laps_done: 10,
        fuel_l: Some(71.0),
        tyre_age: 10,
        stops_done: 0,
        ..Situation::default()
    };
    let left = Model {
        length: Length::Laps(50),
        ..model
    };
    let found = plans(&left, &at).unwrap();
    let plan = found.of(Kind::Fastest).unwrap();
    let planned = cost_of_stopping(&left, &at, plan.stops[0].lap).unwrap();
    assert!(planned.seconds.abs() < 1e-3, "{planned:?}\n{plan:#?}");
    let now = cost_of_stopping(&left, &at, 11).unwrap();
    assert!(now.seconds > 0.0, "{now:?}");
    if let Some(lane) = now.pays_below_s {
        assert!((lane - (left.lane_s - now.seconds)).abs() < 1e-9);
    }
    // Past what is in the tank there is no price to give.
    assert_eq!(cost_of_stopping(&left, &at, 40), None);
}

#[test]
fn saving_what_it_says_saves_the_stop() {
    // 35 laps left and fuel for 33 of them.
    let model = Model {
        length: Length::Laps(35),
        ..model(0)
    };
    let at = Situation {
        laps_done: 20,
        fuel_l: Some(100.0),
        ..Situation::default()
    };
    let saving = saving_for(&model, &at, 35, 0).expect("two laps short is a saving");
    assert_eq!(saving.stops, 0);
    let stops = |burn_l| {
        plans(&Model { burn_l, ..model }, &at)
            .unwrap()
            .of(Kind::Fewest)
            .unwrap()
            .stops
            .len()
    };
    assert_eq!(stops(model.burn_l), 1);
    assert_eq!(stops(model.burn_l - saving.per_lap_l - 0.001), 0);
    assert_eq!(stops(model.burn_l - saving.per_lap_l + 0.01), 1);
    // A stop the rules demand is not saved by lifting.
    let ruled = Model {
        mandatory: 1,
        ..model
    };
    assert_eq!(saving_for(&ruled, &at, 35, 0), None);
}

// ── From readings ───────────────────────────────────────────────────────

const SETTINGS: facts::Settings = facts::Settings {
    reserve_l: 1.0,
    worn_out_pct: Some(40.0),
};

fn lap(number: i32, ms: i32, fuel: f32) -> LapData {
    LapData {
        lap_number: number,
        lap_time_ms: ms,
        valid: true,
        fuel_used: fuel,
        ..LapData::default()
    }
}

fn typed_race(laps: u32) -> Typed {
    Typed {
        race_laps: Some(laps),
        pit_loss_s: Some(25.0),
        refuel_l_per_s: Some(2.0),
        tyre_change_s: Some(20.0),
        ..Typed::default()
    }
}

fn practice() -> Reading {
    let mut reading = Reading::default();
    reading.session.kind = SessionKind::Practice;
    reading.fixed.max_fuel_litres = 100.0;
    reading
}

#[test]
fn what_is_missing_is_named_in_turn_and_what_is_assumed_is_labelled() {
    let board = |reading: Option<&Reading>, laps: &[LapData], typed: &Typed| {
        facts::gather(reading, laps, typed, &SETTINGS)
    };
    let laps: Vec<LapData> = (1..=6).map(|n| lap(n, 100_000, 3.0)).collect();
    let reading = practice();
    let why = |facts: facts::Facts| facts.model().unwrap_err();
    assert_eq!(why(board(None, &[], &Typed::default())), Cannot::NoLength);
    assert_eq!(why(board(None, &[], &typed_race(30))), Cannot::NoFuelPerLap);
    assert_eq!(why(board(None, &laps, &typed_race(30))), Cannot::NoTank);
    let timed = Typed {
        fuel_per_lap_l: Some(3.0),
        ..typed_race(30)
    };
    assert_eq!(why(board(Some(&reading), &[], &timed)), Cannot::NoLapTime);

    let bare = Typed {
        race_laps: Some(60),
        ..Typed::default()
    };
    let facts = board(Some(&reading), &laps, &bare);
    assert_eq!(facts.pit_loss_s.from, Source::Assumed);
    assert_eq!(facts.burn_l.unwrap().from, Source::Driven(6));
    assert_eq!(facts.tank_l.unwrap().from, Source::Game);
    // No tyre wear published is no number, not a nought.
    assert_eq!(facts.wear_pct, None);
    let found = facts.plans(&Situation::default()).unwrap();
    assert!(found.confidence.doubts.contains(&Doubt::PitLossAssumed));
    assert!(found.confidence.doubts.contains(&Doubt::TyresNotMeasured));
    assert_ne!(found.confidence.sure, Sure::Good);

    // Typed wins over driven, and says so.
    let typed = Typed {
        fuel_per_lap_l: Some(4.0),
        ..bare
    };
    let known = board(Some(&reading), &laps, &typed).burn_l.unwrap();
    assert_eq!((known.value, known.from), (4.0, Source::Typed));
}

/// A lap through the pits, a lap with a splash of fuel in it and laps of
/// another car are not this car's pace or thirst.
#[test]
fn a_lap_that_was_not_one_does_not_move_the_numbers() {
    let mut laps = vec![lap(1, 60_000, 9.0)];
    laps[0].car_model = "another car".into();
    laps.extend((2..=9).map(|n| lap(n, 100_000, 3.0)));
    laps.push(lap(10, 160_000, 0.4));
    let facts = facts::gather(Some(&practice()), &laps, &typed_race(30), &SETTINGS);
    assert!((facts.burn_l.unwrap().value - 3.0).abs() < 1e-6);
    assert!((facts.lap_s.unwrap().value - 100.0).abs() < 1e-6);
}

#[test]
fn tread_is_read_off_the_set_on_the_car() {
    use crate::analyzer::{Detail, TelemetryPoint};
    let worn = |number: i32, tread: f32| {
        let mut lap = lap(number, 100_000, 3.0);
        lap.telemetry_trace = vec![TelemetryPoint {
            distance: 1.0,
            time_ms: 100_000,
            speed: 180.0,
            gas: 1.0,
            brake: 0.0,
            gear: 5,
            steer: 0.0,
            lat_g: 0.0,
            lon_g: 0.0,
            slip_avg: 0.0,
            x: 0.0,
            y: 0.0,
            rpms: 7_000,
            detail: Detail {
                measured: true,
                tyre_wear: [100.0, tread, 100.0, 100.0],
                ..Detail::default()
            },
        }];
        lap
    };
    // A set that lost five a lap, then a new one that loses two.
    let laps: Vec<LapData> = [90.0, 85.0, 80.0, 98.0, 96.0, 94.0, 92.0]
        .iter()
        .enumerate()
        .map(|(at, tread)| worn(at as i32 + 1, *tread))
        .collect();
    let mut reading = practice();
    let wear = |reading: &Reading| {
        facts::gather(Some(reading), &laps, &typed_race(30), &SETTINGS).wear_pct
    };
    assert_eq!(wear(&reading), None, "the game says it publishes none");
    reading.capabilities.tyre_wear = true;
    let known = wear(&reading).unwrap();
    assert!((known.value - 2.0).abs() < 1e-3, "{known:?}");
}

/// A race on rails: fuel, laps and stops as a game would publish them.
struct Track {
    reading: Reading,
    laps: Vec<LapData>,
    planner: Planner,
    typed: Typed,
}

impl Track {
    fn new(total: i32, fuel: f32, typed: Typed) -> Self {
        let mut reading = Reading::default();
        reading.session.kind = SessionKind::Race;
        reading.session.total_laps = total;
        reading.fixed.max_fuel_litres = 100.0;
        reading.car.fuel_litres = fuel;
        // Practice before the race: the numbers the first plan rests on.
        let laps = (1..=6).map(|n| lap(n, 100_000, 3.0)).collect();
        let mut track = Self {
            reading,
            laps,
            planner: Planner::new(),
            typed,
        };
        track.look();
        track.reading.car.speed_kmh = 150.0;
        track.look();
        track
    }

    fn look(&mut self) -> bool {
        self.planner
            .observe(Some(&self.reading), &self.laps, &self.typed, &SETTINGS)
    }

    fn lap(&mut self, burn: f32) {
        self.reading.car.fuel_litres -= burn;
        self.reading.session.completed_laps += 1;
        let number = self.laps.len() as i32 + 1;
        self.laps.push(lap(number, 100_000, burn));
        self.look();
    }

    fn stop(&mut self, fuel: f32) {
        self.reading.session.in_pit_lane = true;
        self.reading.car.speed_kmh = 0.0;
        self.look();
        self.reading.car.fuel_litres = fuel;
        self.look();
        self.reading.car.speed_kmh = 60.0;
        self.look();
        self.reading.session.in_pit_lane = false;
        self.reading.car.speed_kmh = 120.0;
        self.look();
    }

    fn live(&self) -> &live::Live {
        self.planner
            .board()
            .and_then(|board| board.live.as_ref())
            .expect("a race is on")
    }
}

/// Assetto Corsa EVO, 27 December: the time ran out, the race was begun again
/// from the pits, and the plan was still the old one's.
#[test]
fn a_race_begun_again_is_planned_again() {
    let mut race = Track::new(0, 60.0, Typed::default());
    let length = |race: &Track| match race.planner.board().unwrap().facts.length {
        Some((Length::Time { seconds, .. }, _)) => seconds,
        _ => 0.0,
    };
    race.reading.session.session_time_left_ms = 1_800_000.0;
    race.look();
    assert_eq!(length(&race), 1_800.0);
    race.reading.session.in_pit_lane = true;
    race.reading.car.speed_kmh = 0.0;
    race.reading.session.session_time_left_ms = 1_500_000.0;
    race.look();
    assert_eq!(length(&race), 1_800.0, "not from inside a stop");
    race.reading.session.in_pit_lane = false;
    race.reading.session.session_time_left_ms = 1_799_000.0;
    race.look();
    assert_eq!(length(&race), 1_799.0);
    race.reading.session.session_time_left_ms = 0.0;
    race.look();
    race.reading.session.session_time_left_ms = 1_800_000.0;
    race.look();
    assert_eq!(length(&race), 1_800.0);

    // Opened when the time had run out, standing in the pits.
    let mut late = Track::new(0, 60.0, Typed::default());
    late.reading.session.in_pit_lane = true;
    late.reading.car.speed_kmh = 0.0;
    late.look();
    late.reading.session.in_pit_lane = false;
    late.reading.session.session_time_left_ms = 300_000.0;
    late.look();
    assert_eq!(length(&late), 300.0);
}

#[test]
fn a_race_driven_to_the_plan_holds_and_calls_its_stop_once() {
    let typed = Typed {
        follow: Some(Kind::Fastest),
        ..typed_race(50)
    };
    let mut race = Track::new(50, 100.0, typed);
    let planned = race.live().next.unwrap().lap;
    let mut boxed = Vec::new();
    while race.reading.session.completed_laps < planned as i32 {
        assert_eq!(race.live().verdict, Verdict::Holds, "{:#?}", race.live());
        assert_eq!(race.live().next.unwrap().lap, planned, "it must not wander");
        if let Some(Call::Box { lap, .. }) = race.live().call {
            boxed.push(lap);
        }
        race.lap(3.0);
    }
    assert_eq!(boxed, [planned], "called on the lap, and on no other");
    race.stop(100.0);
    assert_eq!(race.live().stops_done, 1);
    assert_eq!(race.live().next, None);
    assert_eq!(race.live().verdict, Verdict::Holds);
    while race.reading.session.completed_laps < 49 {
        race.lap(3.0);
        assert_eq!(race.live().call, None, "{:#?}", race.live());
    }
    race.lap(3.0);
    assert_eq!(race.planner.board().unwrap().outcome, Err(Cannot::Over));
}

#[test]
fn a_thirstier_race_says_the_plan_no_longer_holds_and_what_would_save_it() {
    // Fuel for 33 laps a tank; 66 laps with one stop has no slack at all.
    let typed = Typed {
        follow: Some(Kind::Fewest),
        ..typed_race(65)
    };
    let mut race = Track::new(65, 100.0, typed);
    assert_eq!(race.live().verdict, Verdict::Holds);
    let mut calls = Vec::new();
    for _ in 0..8 {
        race.lap(3.15);
        calls.extend(race.live().call);
    }
    let live = race.live();
    assert!(
        matches!(
            live.verdict,
            Verdict::AnotherStop {
                planned: 1,
                needed: 2
            }
        ),
        "{live:#?}"
    );
    let saving = live.saving.expect("saving fuel would do it");
    assert_eq!(saving.stops, 1);
    assert!(saving.share < 0.10, "{saving:?}");
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, Call::SaveFuel { .. }))
    );
}

/// **Nothing on the radio from a plan nobody chose.**
#[test]
fn a_plan_nobody_follows_is_silent() {
    let mut race = Track::new(50, 100.0, typed_race(50));
    for _ in 0..30 {
        race.lap(3.0);
        assert_eq!(race.live().call, None);
    }
}

#[test]
fn a_drive_through_is_not_a_stop() {
    let mut race = Track::new(50, 100.0, typed_race(50));
    race.lap(3.0);
    race.reading.session.in_pit_lane = true;
    race.reading.car.speed_kmh = 60.0;
    race.look();
    race.reading.session.in_pit_lane = false;
    race.reading.car.speed_kmh = 150.0;
    race.lap(3.0);
    assert_eq!(race.live().stops_done, 0);
}

/// Between laps there is nothing new to know, and nothing is worked out.
#[test]
fn a_tick_inside_a_lap_changes_nothing() {
    let mut race = Track::new(50, 100.0, typed_race(50));
    race.lap(3.0);
    race.reading.session.track_position = 0.4;
    race.reading.car.fuel_litres -= 1.2;
    assert!(!race.look());
    race.typed.pit_loss_s = Some(40.0);
    assert!(race.look(), "a number typed is a new plan at once");
    // And made in the middle of a lap it is the plan from the line.
    assert_eq!(race.live().next.unwrap().window.latest, 33);
}

#[test]
fn a_restarted_race_starts_the_count_again() {
    let mut race = Track::new(50, 100.0, typed_race(50));
    for _ in 0..20 {
        race.lap(3.0);
    }
    race.stop(90.0);
    race.lap(3.0);
    race.reading.session.completed_laps = 0;
    race.reading.car.fuel_litres = 100.0;
    race.look();
    assert_eq!(race.live().stops_done, 0);
}

/// The price of a plan is in seconds only against one of the same distance.
#[test]
fn a_plan_is_priced_against_the_quickest() {
    let mut race = model(40);
    (race.loss_s, race.lane_s, race.tyre_change_s) = (Some(0.3), 15.0, 5.0);
    let mut found = plans(&race, &Situation::default()).unwrap();
    let price = |found: &Plans, kind| found.behind(found.of(kind).unwrap());
    assert_eq!(price(&found, Kind::Fastest), Behind::Nothing);
    let (quickest, fewest) = (&found.plans[0], &found.plans[1]);
    assert!(quickest.stops.len() > fewest.stops.len(), "{found:#?}");
    let apart = fewest.total_s - quickest.total_s;
    assert_eq!(price(&found, Kind::Fewest), Behind::Seconds(apart));
    assert!(apart > 0.5);
    found.plans[1].laps -= 1;
    assert_eq!(price(&found, Kind::Fewest), Behind::Laps(1));
}

/// The line through the tank passes through the plan's own figures, and keeps
/// to a stop that was agreed for another lap.
#[test]
fn the_tank_is_drawn_through_the_stops_there_are() {
    let plan = plans(&model(60), &Situation::default()).unwrap().plans;
    for plan in &plan {
        let line = plan.fuel_line(&plan.stops);
        assert_eq!(line.len(), plan.stops.len() * 2 + 2);
        assert_eq!(line[0], (0, plan.fuel_l));
        for (stint, end) in plan.stints.iter().zip(line.iter().skip(1).step_by(2)) {
            assert_eq!(stint.to, end.0);
            assert!((stint.fuel_left_l - end.1).abs() < 1e-6, "{plan:#?}");
        }
    }
    let plan = plan.iter().find(|plan| !plan.stops.is_empty()).unwrap();
    let mut agreed = plan.stops[0];
    agreed.lap -= 1;
    let live = live::Live {
        laps_done: 2,
        stops_done: 0,
        verdict: Verdict::Holds,
        next: Some(agreed),
        allowed_l: None,
        saving: None,
        stop_now: None,
        call: None,
    };
    assert_eq!(live.laps_to_stop(), Some(agreed.lap - 2));
    let ahead = live.ahead(plan);
    assert_eq!(ahead.len(), plan.stops.len());
    assert_eq!(ahead[0], agreed);
    assert_eq!(plan.fuel_line(&ahead)[1].0, agreed.lap);
}

/// Three clocks, and one nobody measures is none rather than nought.
#[test]
fn what_runs_out_first_is_said_only_of_what_is_measured() {
    use super::facts::{Ends, Lasts, gather};
    let mut race = Track::new(50, 100.0, typed_race(50));
    race.typed.fuel_per_lap_l = Some(4.0);
    race.typed.lap_time_s = Some(100.0);
    race.reading.car.fuel_litres = 40.0;
    race.reading.session.session_time_left_ms = 0.0;
    race.reading.capabilities.tyre_wear = false;
    let judged_at = |race: &Track, worn_out_pct: Option<f64>| {
        let settings = facts::Settings {
            reserve_l: 1.0,
            worn_out_pct,
        };
        let mut facts = gather(Some(&race.reading), &[], &race.typed, &settings);
        facts.wear_pct = Some(Known::new(2.0, Source::Driven(5)));
        facts.lasts(&race.reading)
    };
    let look = |race: &Track| judged_at(race, Some(60.0));
    let found = look(&race);
    assert_eq!(
        (found.fuel, found.tyres, found.clock),
        (Some(10.0), None, None)
    );
    assert_eq!(found.first(), Some((Ends::Fuel, 10.0)));
    race.reading.capabilities.tyre_wear = true;
    race.reading.car.tyre_wear = [90.0, 72.0, 95.0, 95.0];
    race.reading.session.session_time_left_ms = 5_000_000.0;
    let found = look(&race);
    assert_eq!((found.tyres, found.clock), (Some(6.0), Some(50.0)));
    assert_eq!(found.first(), Some((Ends::Tyres, 6.0)));
    // On a scale nobody knows the end of, the tyres are no clock.
    assert_eq!(judged_at(&race, None).tyres, None);
    // Past the limit there is nothing left, and not less than nothing.
    race.reading.car.tyre_wear = [40.0; 4];
    assert_eq!(look(&race).tyres, Some(0.0));
    assert_eq!(Lasts::default().first(), None);
}

#[test]
fn a_race_to_a_clock_is_over_when_the_clock_is() {
    let mut race = Track::new(
        0,
        100.0,
        Typed {
            race_laps: None,
            ..typed_race(1)
        },
    );
    race.reading.session.session_time_left_ms = 3_600_000.0;
    race.look();
    let plan = race.planner.board().unwrap().outcome.clone().unwrap();
    assert_eq!(plan.of(Kind::Fastest).unwrap().laps, 36);
    race.reading.session.session_time_left_ms = 0.0;
    race.lap(3.0);
    assert_eq!(race.planner.board().unwrap().outcome, Err(Cannot::Over));
}

/// Everything that can be said, in both languages, with nothing left in
/// braces and nothing left in English.
#[test]
fn every_sentence_has_its_russian() {
    let mut said: Vec<(String, String)> = Vec::new();
    let mut both = |say: &dyn Fn(bool) -> String| said.push((say(false), say(true)));
    for text in say::WORDS {
        both(&|ru| say::word(text, ru).to_string());
    }
    for kind in Kind::ALL {
        both(&|ru| kind.name(ru).to_string());
        both(&|ru| kind.why(ru).to_string());
    }
    for source in [
        Source::Game,
        Source::Driven(4),
        Source::Typed,
        Source::Settings,
        Source::Assumed,
    ] {
        both(&|ru| source.say(ru));
        both(&|ru| source.brief(ru));
    }
    for name in [
        "tank",
        "fuel per lap",
        "fuel spread",
        "fuel reserve",
        "lap time",
        "pace loss",
        "tyre wear",
        "tyre limit",
        "pit lane loss",
        "refuelling rate",
        "tyre change",
        "longest stint",
        "race length",
    ] {
        both(&|ru| Cannot::BadNumber(name).say(ru));
        both(&|ru| crate::i18n::translate(name, ru).to_string());
    }
    for cannot in [
        Cannot::NoLength,
        Cannot::NoFuelPerLap,
        Cannot::NoLapTime,
        Cannot::NoTank,
        Cannot::TooLong,
        Cannot::LapNeedsMoreThanTheTank,
        Cannot::NoRefuelling {
            needed_l: 90.0,
            tank_l: 60.0,
        },
        Cannot::TyresDoNotLastALap,
        Cannot::StintShorterThanALap,
        Cannot::TooManyMandatoryStops,
        Cannot::NothingFits,
        Cannot::Over,
    ] {
        both(&|ru| cannot.say(ru));
        both(&|ru| cannot.ask(ru).to_string());
    }
    let whys = [
        Latest::Fuel,
        Latest::Tyres,
        Latest::StintTime,
        Latest::Finish,
    ];
    let earliest = [
        Earliest::NextLap,
        Earliest::Fuel,
        Earliest::Tyres,
        Earliest::StintTime,
    ];
    for (latest_why, earliest_why) in whys.into_iter().zip(earliest) {
        for (tyres, add_l) in [(true, 50.0), (false, 50.0), (true, 0.0), (false, 0.0)] {
            let stop = Stop {
                lap: 20,
                add_l,
                leave_with_l: 90.0,
                tyres,
                seconds: 60.0,
                window: Window {
                    earliest: 12,
                    earliest_why,
                    latest: 25,
                    latest_why,
                },
            };
            both(&|ru| stop.say(ru));
            both(&|ru| stop.work(ru));
            for laps_done in [3, 19, 24] {
                let live = live::Live {
                    laps_done,
                    stops_done: 1,
                    verdict: Verdict::Holds,
                    next: Some(stop),
                    allowed_l: None,
                    saving: None,
                    stop_now: None,
                    call: None,
                };
                both(&|ru| live.headline(ru));
                both(&|ru| live.how(ru).unwrap());
            }
            for stops in 0..4 {
                let mut plan = plans(&model(20), &Situation::default())
                    .unwrap()
                    .plans
                    .remove(0);
                plan.stops = vec![stop; stops];
                both(&|ru| plan.headline(ru));
                both(&|ru| plan.how(ru));
            }
            both(&|ru| {
                Call::Box {
                    lap: 20,
                    add_l,
                    tyres,
                }
                .detail(ru)
            });
            assert!(!stop.say(false).contains(" 0.0 L"), "{}", stop.say(false));
            both(&|ru| stop.say_window(ru));
            both(&|ru| latest_why.say(ru).to_string());
            both(&|ru| earliest_why.say(ru).to_string());
        }
    }
    for sure in [Sure::Low, Sure::Fair, Sure::Good] {
        both(&|ru| sure.say(ru).to_string());
    }
    for doubt in [
        Doubt::FuelFromFewLaps(2),
        Doubt::FuelNotMeasured,
        Doubt::PaceFromFewLaps(2),
        Doubt::PaceNotMeasured,
        Doubt::FuelVaries(0.08),
        Doubt::PitLossAssumed,
        Doubt::RefuelAssumed,
        Doubt::TyreChangeAssumed,
        Doubt::TyresNotMeasured,
        Doubt::PaceLossNotMeasured,
        Doubt::Borderline,
        Doubt::JoinedLate,
    ] {
        both(&|ru| doubt.say(ru));
    }
    for change in [
        Change::FuelAbove {
            litres: 3.0,
            stops: 2,
        },
        Change::StopDearer {
            seconds: 30.0,
            stops: 1,
        },
        Change::StopCheaper {
            seconds: 10.0,
            stops: 3,
        },
    ] {
        both(&|ru| change.say(ru));
    }
    for verdict in [
        Verdict::NotRacing,
        Verdict::Holds,
        Verdict::MoreFuel {
            planned: 3.0,
            now: 3.2,
        },
        Verdict::TyresGoing {
            planned: 0.1,
            now: 0.2,
        },
        Verdict::AnotherStop {
            planned: 1,
            needed: 2,
        },
        Verdict::Sooner {
            planned: 20,
            latest: 18,
            why: Latest::Fuel,
        },
    ] {
        both(&|ru| verdict.say(ru));
    }
    for (stops, share) in [(0, 0.05), (1, 0.05), (1, 0.4)] {
        let saving = solve::Saving {
            per_lap_l: 0.1,
            share,
            stops,
        };
        both(&|ru| saving.say(ru));
    }
    for (seconds, pays_below_s) in [(0.0, None), (12.0, Some(13.0)), (40.0, None)] {
        let cost = solve::Cost {
            seconds,
            pays_below_s,
            add_l: 10.0,
            tyres: true,
            stops_after: 0,
        };
        both(&|ru| cost.say(ru));
    }
    for call in [
        Call::Box {
            lap: 20,
            add_l: 50.0,
            tyres: true,
        },
        Call::Box {
            lap: 20,
            add_l: 50.0,
            tyres: false,
        },
        Call::WindowOpen {
            lap: 20,
            latest: 25,
        },
        Call::SaveFuel {
            per_lap_l: 0.1,
            stops: 0,
        },
    ] {
        both(&|ru| call.detail(ru));
    }
    for per_lap_s in [0.0, 0.2, -0.2] {
        for turned_at in [None, Some(4)] {
            let stint = crate::stint::Stint {
                laps: 8,
                per_lap_s,
                agreement: 1.0,
                held: per_lap_s < 0.2 || turned_at.is_some(),
                turned_at,
                line: [(0.0, 0.0); 2],
                best_ms: 90_000,
                latest_ms: 91_000,
                wear_per_lap: Some(0.01),
                laps_left: Some(4.0),
            };
            both(&|ru| stint.headline(ru));
            for at in 0..stint.advice(false).len() {
                both(&|ru| stint.advice(ru)[at].message.clone());
                both(&|ru| stint.advice(ru)[at].action.clone());
                for part in 0..3 {
                    both(&|ru| {
                        let chain = stint.advice(ru).remove(at).chain.unwrap();
                        [chain.cause, chain.effect, chain.confirm][part].clone()
                    });
                }
            }
        }
    }
    let left: Vec<&String> = said
        .iter()
        .filter(|(english, russian)| {
            english == russian
                || english.contains('{')
                || russian.contains('{')
                || russian
                    .split_whitespace()
                    .any(|word| word.len() > 2 && word.chars().all(|c| c.is_ascii_alphabetic()))
        })
        .map(|(_, russian)| russian)
        // The program's own name and a file's, which are the same in both.
        .filter(|russian| !russian.contains("RG Pro Engineer"))
        .collect();
    assert!(left.is_empty(), "{left:#?}");
}

/// Three lines saying one thing are not a choice.
#[test]
fn plans_that_drive_the_same_are_one() {
    let mut found = plans(&model(40), &Situation::default()).unwrap();
    let quickest = found.plans[0].clone();
    let named = |kind| Plan {
        kind,
        ..quickest.clone()
    };
    found.plans = vec![quickest.clone(), named(Kind::Fewest), named(Kind::Safest)];
    assert_eq!(found.apart().len(), 1);
    // A second slower is the same race; another lap to stop on is not.
    found.plans[1].total_s += 1.0;
    assert_eq!(found.apart().len(), 1);
    found.plans[2].fuel_l += 5.0;
    let kinds: Vec<Kind> = found.apart().iter().map(|plan| plan.kind).collect();
    assert_eq!(kinds, [Kind::Fastest, Kind::Safest]);
}

/// **85 % is where a tyre is changed in Assetto Corsa, and nowhere else.** The
/// plan for Automobilista 2 stopped for tyres at that number, on a scale it was
/// never held against.
#[test]
fn no_stop_is_planned_by_another_games_wear() {
    use super::facts::{Settings, gather};
    let mut config = crate::config::AppConfig::default();
    let planned = |config: &crate::config::AppConfig, unproven: bool, typed: Option<f64>| {
        let mut race = Track::new(40, 100.0, typed_race(40));
        race.typed.fuel_per_lap_l = Some(2.0);
        race.typed.lap_time_s = Some(100.0);
        race.typed.min_tyre_pct = typed;
        race.reading.capabilities.windows_unproven = unproven;
        let settings = Settings::of(config, unproven);
        let mut facts = gather(Some(&race.reading), &[], &race.typed, &settings);
        facts.wear_pct = Some(Known::new(1.0, Source::Driven(5)));
        let plans = facts
            .plans(&super::solve::Situation::default())
            .expect("a plan");
        let doubts = &plans.confidence.doubts;
        (
            facts.min_tyre_pct,
            plans.plans[0].stops.iter().any(|stop| stop.tyres),
            doubts.contains(&super::Doubt::TyreLimitNotKnown),
        )
    };
    let from = |tread, from| Some(Known::new(tread, from));
    let own = planned(&config, false, None);
    assert_eq!(own, (from(85.0, Source::Settings), true, false));
    assert_eq!(planned(&config, true, None), (None, false, true));
    // What the driver typed is theirs on any game, in the race or in the
    // settings.
    let typed = planned(&config, true, Some(80.0));
    assert_eq!(typed, (from(80.0, Source::Typed), true, false));
    config.alerts.wear_critical = 70.0;
    let typed = planned(&config, true, None);
    assert_eq!(typed, (from(70.0, Source::Settings), true, false));
}

/// A Hypercar at Monza: the tank is good for thirty laps, and the energy the
/// rule allows for twenty-seven.
#[test]
fn a_hybrids_stint_ends_with_its_energy() {
    let laps: Vec<LapData> = (1..=4)
        .map(|number| LapData {
            energy_used: 0.037,
            ..lap(number, 104_000, 3.0)
        })
        .collect();
    let mut reading = Reading::default();
    reading.fixed.max_fuel_litres = 90.0;
    reading.car.fuel_litres = 90.0;
    reading.car.energy = Some(1.0);
    let ask = |reading: &Reading| facts::gather(Some(reading), &laps, &Typed::default(), &SETTINGS);
    let facts = ask(&reading);
    let tank = facts.tank_l.map_or(0.0, |known| known.value);
    assert!((tank - 3.0 / 0.037).abs() < 0.01, "{tank}");
    let fuel = facts.lasts(&reading).fuel.expect("laps");
    assert!((fuel - 27.027).abs() < 0.01, "{fuel}");

    // With little in the tank it is the tank again.
    reading.car.fuel_litres = 30.0;
    let fuel = ask(&reading).lasts(&reading).fuel.expect("laps");
    assert!((fuel - 10.0).abs() < 0.01, "{fuel}");

    // And a car with no such rule has its whole tank.
    reading.car.energy = None;
    let facts = ask(&reading);
    assert_eq!(facts.tank_l.map(|known| known.value), Some(90.0));
}
