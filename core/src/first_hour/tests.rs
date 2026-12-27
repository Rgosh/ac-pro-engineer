use super::*;
use crate::analyzer::TelemetryPoint;
use crate::config::Language;
use crate::engineer::Chain;
use crate::games::Capabilities;
use crate::repeatability::Section;

fn russian() -> AppConfig {
    AppConfig {
        language: Language::Russian,
        ..AppConfig::default()
    }
}

fn finding(component: &str, category: &str, severity: Severity) -> Recommendation {
    Recommendation {
        component: component.to_string(),
        category: category.to_string(),
        severity,
        message: format!("{category} measured"),
        action: format!("{category} action"),
        chain: Some(Chain {
            cause: "the cause".to_string(),
            confirm: "the check".to_string(),
            ..Chain::default()
        }),
        ..Recommendation::default()
    }
}

fn focus(corner: usize, lost_ms: i32, phase: Option<Phase>) -> Focus {
    Focus {
        corner,
        lost_ms,
        phase,
        later_m: Some(12.0),
        instruction: format!("Brake 12 m later into T{corner}"),
        because: String::new(),
        check: "next lap".to_string(),
        progress: crate::coach::Progress::New,
    }
}

fn moving() -> Reading {
    let mut reading = Reading::default();
    reading.car.speed_kmh = 180.0;
    reading
}

fn corner(number: usize, apex: f32) -> Corner {
    Corner {
        number,
        direction: crate::corners::Direction::Left,
        entry: apex - 0.02,
        apex,
        exit: apex + 0.02,
        entry_speed: 0.0,
        min_speed: 0.0,
        exit_speed: 0.0,
        peak_lat_g: 0.0,
        brake_point: None,
        braking: None,
        throttle_point: None,
        throttle_delay_ms: None,
        entry_time_ms: 0,
        exit_time_ms: 0,
    }
}

/// A lap at an even pace: `ms` for the whole of it.
fn lap(number: i32, ms: i32) -> LapData {
    LapData {
        lap_number: number,
        lap_time_ms: ms,
        valid: true,
        track_length_m: 5_000.0,
        telemetry_trace: (0..=100)
            .map(|step| TelemetryPoint {
                distance: step as f32 / 100.0,
                time_ms: ms * step / 100,
                speed: 150.0,
                gas: 1.0,
                brake: 0.0,
                gear: 4,
                steer: 0.0,
                lat_g: 0.0,
                lon_g: 0.0,
                slip_avg: 0.0,
                x: 0.0,
                y: 0.0,
                rpms: 6_000,
                detail: Default::default(),
            })
            .collect(),
        ..LapData::default()
    }
}

// --- the glance ------------------------------------------------------------

#[test]
fn a_tyre_nobody_measured_is_not_a_cold_one() {
    let window = (70.0, 100.0);
    let mut reading = moving();
    assert_eq!(tyre_words(&reading, window, None), None);
    // Three of four is a game that does not publish them either.
    reading.car.tyre_core_temp_c = [80.0, 80.0, 0.0, 80.0];
    assert_eq!(tyre_words(&reading, window, None), None);
    reading.car.tyre_core_temp_c = [80.0, 101.0, 60.0, 80.0];
    assert_eq!(
        tyre_words(&reading, window, None),
        Some([
            TyreWord::Good,
            TyreWord::Hot,
            TyreWord::Cold,
            TyreWord::Good
        ])
    );
    // The tread is what is judged where there is one, as the engineer does.
    reading.capabilities = Capabilities::all();
    assert_eq!(tyre_words(&reading, window, None), None);
    reading.car.tyre_temp_inner_c = [90.0; 4];
    reading.car.tyre_temp_middle_c = [90.0; 4];
    reading.car.tyre_temp_outer_c = [90.0; 4];
    assert_eq!(
        tyre_words(&reading, window, None),
        Some([TyreWord::Good; 4])
    );
}

/// A tyre on its limit keeps its word instead of blinking.
#[test]
fn a_word_holds_until_the_tyre_is_clearly_back() {
    let window = (70.0, 100.0);
    assert_eq!(
        tyre_word(100.2, window, Some(TyreWord::Good)),
        TyreWord::Hot
    );
    assert_eq!(tyre_word(99.5, window, Some(TyreWord::Hot)), TyreWord::Hot);
    assert_eq!(tyre_word(98.0, window, Some(TyreWord::Hot)), TyreWord::Good);
    assert_eq!(
        tyre_word(70.5, window, Some(TyreWord::Cold)),
        TyreWord::Cold
    );
    assert_eq!(
        tyre_word(72.0, window, Some(TyreWord::Cold)),
        TyreWord::Good
    );
    // Straight from one end to the other is still seen.
    assert_eq!(tyre_word(60.0, window, Some(TyreWord::Hot)), TyreWord::Cold);
}

#[test]
fn the_four_tyres_become_one_word() {
    use TyreWord::{Cold, Good, Hot};
    assert_eq!(tyres_said([Good; 4], false), (Good, "all four".into()));
    assert_eq!(
        tyres_said([Hot, Hot, Cold, Good], false),
        (Hot, "both front".into())
    );
    assert_eq!(
        tyres_said([Cold, Good, Good, Cold], false),
        (Cold, "front left, rear right".into())
    );
}

#[test]
fn the_delta_is_against_the_drivers_own_best() {
    let laps = [lap(1, 102_000), lap(2, 100_000)];
    let mut reading = moving();
    reading.session.track_position = 0.5;
    reading.session.current_lap_ms = 50_400;
    let delta = delta_s(&reading, &laps).expect("a best lap");
    assert!((delta - 0.4).abs() < 0.01, "{delta}");

    // Another car's lap, a file and an invalid lap are nobody's best here.
    let mut others = [lap(1, 90_000), lap(2, 90_000), lap(3, 90_000)];
    others[0].car_model = "another".into();
    others[1].from_file = true;
    others[2].valid = false;
    assert_eq!(delta_s(&reading, &others), None);
}

/// Before there is a best lap the game's own figure is used, if it measures
/// one, and a zero is not "level".
#[test]
fn a_delta_nobody_measured_is_not_level() {
    let mut reading = moving();
    reading.session.current_lap_ms = 10_000;
    assert_eq!(delta_s(&reading, &[]), None);
    reading.car.reference_delta_s = -0.3;
    assert_eq!(delta_s(&reading, &[]), None, "the game does not measure it");
    reading.capabilities.lap_delta = true;
    assert_eq!(delta_s(&reading, &[]), Some(-0.3));
    reading.car.reference_delta_s = f32::NAN;
    assert_eq!(delta_s(&reading, &[]), None);
}

// --- now -------------------------------------------------------------------

/// Garage work waits for the garage.
#[test]
fn a_moving_car_is_not_told_to_change_its_setup() {
    let advice = [
        finding("Suspension", "Bottoming", Severity::Critical),
        finding("Tyres", "Pressure", Severity::Warning),
        finding("Tyres", "Overheat", Severity::Critical),
    ];
    let said = now(&advice, &moving(), 5, false);
    assert_eq!(
        said.say,
        "Ease off for a few corners: the tyres are too hot."
    );
    assert_eq!(said.why, "Overheat measured");
    assert_eq!(said.tone, Tone::Urgent);

    let said = now(&advice, &Reading::default(), 5, false);
    assert_eq!(said.say, "Bottoming action", "standing still, the plan");

    let mut in_pits = moving();
    in_pits.session.in_pit_lane = true;
    assert_eq!(now(&advice, &in_pits, 5, false).say, "Bottoming action");
}

/// Trouble, then the corner being worked on, then habits.
#[test]
fn the_order_while_driving() {
    let coach = focus(5, 400, None).as_recommendation(false);
    let habit = finding("Driving", "Time Loss", Severity::Warning);
    let fuel = finding("Strategy", "Fuel", Severity::Critical);

    let all = [coach.clone(), habit.clone(), fuel];
    assert!(now(&all, &moving(), 5, false).say.contains("add fuel"));
    assert_eq!(
        now(&[habit.clone(), coach], &moving(), 5, false).say,
        "Brake 12 m later into T5"
    );
    assert!(now(&[habit], &moving(), 5, false).say.contains("rolling"));
}

/// The engineer's words arrive in the driver's language.
#[test]
fn a_russian_finding_is_recognised() {
    let hot = finding("Brakes".tr(true), "Overheat".tr(true), Severity::Critical);
    let said = now(&[hot], &moving(), 5, true);
    assert_eq!(
        said.say,
        "Brake a little earlier for a lap: the brakes are too hot.".tr(true)
    );
}

#[test]
fn silence_says_what_comes_next() {
    let calm = |laps| now(&[], &moving(), laps, false);
    assert!(calm(0).say.contains("advice starts at the line"));
    assert!(calm(1).say.contains("compare"));
    assert_eq!(calm(9).tone, Tone::Calm);
    assert!(
        now(&[], &Reading::default(), 0, false)
            .say
            .contains("one full lap")
    );
}

/// A name in the coach's place cannot be taken for a change to the car.
#[test]
fn standing_still_skips_the_coach() {
    let coach = focus(5, 400, None).as_recommendation(false);
    assert_eq!(
        now(&[coach], &Reading::default(), 5, false).tone,
        Tone::Calm
    );
}

// --- after a lap -----------------------------------------------------------

#[test]
fn the_corner_that_cost_time_is_the_lesson() {
    let laps = [lap(1, 100_000), lap(2, 101_000)];
    let corners = [corner(4, 0.3), corner(5, 0.5)];
    let found = lessons(
        &laps,
        Some(&focus(5, 420, Some(Phase::Braking))),
        &corners,
        None,
        &AppConfig::default(),
    )
    .last_lap
    .expect("a lesson");
    assert_eq!(found.headline, "T5");
    assert_eq!(found.cost_ms, Some(420));
    assert_eq!(found.act, "Brake 12 m later into T5");
    assert_eq!(found.place.expect("a place").apex, 0.5);
    assert_eq!(found.explains, Explains::Braking);
    assert_eq!(found.also, None);
}

/// The car's trouble does not take the corner's place and is not lost either.
#[test]
fn a_cooked_brake_is_said_beside_the_corner() {
    let mut laps = [lap(1, 100_000), lap(2, 101_000), lap(3, 101_000)];
    laps[2].max_brake_temp = [1_200.0, 1_200.0, 300.0, 300.0];
    let corners = [corner(5, 0.5)];
    let config = AppConfig::default();
    let with = |focus: Option<&Focus>| {
        lessons(&laps, focus, &corners, None, &config)
            .last_lap
            .expect("a lesson")
    };
    let beside = with(Some(&focus(5, 420, None)));
    assert_eq!(beside.headline, "T5");
    assert!(beside.also.expect("the brakes").contains("overheating"));

    let alone = with(None);
    assert!(alone.headline.contains("overheating"), "{}", alone.headline);
    assert_eq!(alone.cost_ms, None, "nobody measured what it cost");
    assert!(!alone.why.is_empty() && !alone.check.is_empty());

    // Cold brakes and tyres on the first laps are not the car's fault.
    let early = lessons(&laps[1..], None, &corners, None, &config);
    assert!(
        !early
            .last_lap
            .expect("a lesson")
            .headline
            .contains("overheating")
    );
}

/// Forty seconds in one corner is not a braking point.
#[test]
fn a_spin_is_not_coached() {
    let laps = [lap(1, 100_000), lap(2, 140_000)];
    let found = lessons(
        &laps,
        Some(&focus(5, 40_000, Some(Phase::Braking))),
        &[],
        None,
        &AppConfig::default(),
    )
    .last_lap
    .expect("a lesson");
    assert_eq!(found.headline, "You nearly stopped at T5");
    assert!(!found.act.contains("later"));
}

#[test]
fn the_first_lap_asks_for_a_second() {
    let config = AppConfig::default();
    let first = lessons(&[lap(1, 100_000)], None, &[], None, &config);
    let found = first.last_lap.expect("a lesson");
    assert_eq!(found.headline, "First lap: 1:40.000");
    assert!(found.act.contains("one more"));
    assert_eq!(first.all_laps, None);
    assert_eq!(lessons(&[], None, &[], None, &config), Lessons::default());

    // Laps of another car are not something to compare with.
    let mut other = lap(1, 100_000);
    other.car_model = "another".into();
    let found = lessons(&[other, lap(2, 99_000)], None, &[], None, &config);
    assert!(found.last_lap.expect("a lesson").headline.contains("First"));
}

#[test]
fn a_good_lap_is_said_to_be_one() {
    let laps = [lap(1, 100_000), lap(2, 99_000)];
    let config = AppConfig::default();
    let best = lessons(&laps, None, &[], None, &config);
    assert_eq!(
        best.last_lap.expect("a lesson").headline,
        "Your best lap: 1:39.000"
    );
    let laps = [lap(1, 99_000), lap(2, 99_020)];
    let clean = lessons(&laps, None, &[], None, &config);
    assert_eq!(clean.last_lap.expect("a lesson").headline, "A clean lap");
}

fn section(number: usize, to_gain_ms: i32) -> Section {
    Section {
        number,
        laps: 4,
        to_gain_ms,
        ..Section::default()
    }
}

/// The corner that costs most on average, and why it does.
#[test]
fn all_laps_name_the_corner_that_varies() {
    let laps = [lap(1, 100_000), lap(2, 101_000), lap(3, 102_000)];
    let config = AppConfig::default();
    let of = |sections: Vec<Section>| {
        let found = Repeatability {
            sections,
            laps: 4,
            ..Repeatability::default()
        };
        lessons(&laps, None, &[], Some(&found), &config).all_laps
    };
    let mut worst = section(7, 300);
    worst.brake_spread = Some(0.004);
    let found = of(vec![section(2, 120), worst.clone()]).expect("T7");
    assert_eq!((found.headline.as_str(), found.cost_ms), ("T7", Some(300)));
    assert!(found.why.contains("about 20 m"), "{}", found.why);
    assert!(found.act.contains("mark before T7"));

    worst.brake_spread = Some(0.0002);
    worst.apex_spread = 6.0;
    assert!(of(vec![worst.clone()]).expect("T7").why.contains("6 km/h"));
    worst.apex_spread = 0.5;
    assert!(of(vec![worst]).expect("T7").act.contains("next three laps"));

    assert_eq!(of(vec![section(2, 30)]), None, "not worth a word");
    assert_eq!(of(vec![section(2, 30_000)]), None, "a pit stop");
}

// --- states ----------------------------------------------------------------

#[test]
fn every_state_is_told_apart_and_says_the_next_step() {
    let base = Facts {
        game: Some("A Game"),
        running: true,
        ..Facts::default()
    };
    let game = || "A Game".to_string();
    let cases = [
        (
            Facts {
                game: None,
                ..base.clone()
            },
            Standing::NoGame,
        ),
        (
            Facts {
                running: false,
                ..base.clone()
            },
            Standing::NotRunning(game()),
        ),
        // Told only to start the game, a driver with no bridge waits for ever.
        (
            Facts {
                running: false,
                bridge: Bridge::Missing,
                ..base.clone()
            },
            Standing::BridgeMissing,
        ),
        (
            Facts {
                bridge: Bridge::TooOld,
                ..base.clone()
            },
            Standing::BridgeTooOld,
        ),
        (
            Facts {
                plugin_missing: true,
                ..base.clone()
            },
            Standing::PluginMissing(game()),
        ),
        (
            Facts {
                file_missing: true,
                ..base.clone()
            },
            Standing::FileMissing(game()),
        ),
        // In another game, whatever this one is short of.
        (
            Facts {
                running: false,
                bridge: Bridge::Missing,
                another: Some("Another Game"),
                ..base.clone()
            },
            Standing::Another("Another Game".into()),
        ),
        (
            Facts {
                another: Some("Another Game"),
                ..base.clone()
            },
            Standing::NoCar,
        ),
        (
            Facts {
                kept_to_itself: true,
                ..base.clone()
            },
            Standing::KeptToItself(game()),
        ),
        // A stopped bridge starts with the game: not the driver's to fix.
        (
            Facts {
                running: false,
                bridge: Bridge::Stopped,
                ..base.clone()
            },
            Standing::NotRunning(game()),
        ),
        (base.clone(), Standing::NoCar),
        (
            Facts {
                reading: true,
                ..base.clone()
            },
            Standing::Driving,
        ),
        (
            Facts {
                reading: true,
                still: true,
                ..base.clone()
            },
            Standing::Paused,
        ),
        (
            Facts {
                watching: true,
                ..base.clone()
            },
            Standing::NobodySending,
        ),
        (
            Facts {
                watching: true,
                friend: Some("Alex"),
                reading: true,
                ..base.clone()
            },
            Standing::Friend("Alex".into()),
        ),
        (
            Facts {
                watching: true,
                friend: Some("Alex"),
                friend_quiet: true,
                reading: true,
                ..base
            },
            Standing::FriendQuiet("Alex".into()),
        ),
    ];
    for (facts, expected) in cases {
        let standing = Standing::of(&facts);
        assert_eq!(standing, expected);
        match standing.said(false) {
            None => assert_eq!(standing, Standing::Driving),
            Some((title, next)) => {
                assert!(!title.is_empty());
                assert!(next.ends_with('.'), "{next}");
                assert_eq!(next.matches(". ").count(), 0, "one sentence: {next}");
                let (ru_title, ru_next) = standing.said(true).expect("in Russian too");
                assert_ne!(title, ru_title);
                assert_ne!(next, ru_next);
            }
        }
    }
}

/// A reading from a game nobody chose is still a reading: the default game is
/// read before anybody picks one.
#[test]
fn numbers_win_over_a_missing_choice() {
    let facts = Facts {
        reading: true,
        ..Facts::default()
    };
    assert_eq!(Standing::of(&facts), Standing::Driving);
}

// --- both languages --------------------------------------------------------

#[test]
fn the_views_words_are_all_translated() {
    for word in words::ALL {
        assert_ne!(word.tr(true), *word, "{word} has no Russian");
    }
}

#[test]
fn a_russian_lesson_is_russian_throughout() {
    let laps = [lap(1, 100_000), lap(2, 101_000), lap(3, 99_000)];
    let mut worst = section(7, 300);
    worst.brake_spread = Some(0.004);
    let found = Repeatability {
        sections: vec![worst],
        laps: 4,
        ..Repeatability::default()
    };
    let lessons = lessons(&laps, None, &[], Some(&found), &russian());
    for lesson in [lessons.last_lap, lessons.all_laps].into_iter().flatten() {
        for text in [&lesson.why, &lesson.act, &lesson.check] {
            let latin = text
                .split_whitespace()
                .filter(|word| word.chars().filter(char::is_ascii_alphabetic).count() > 1)
                .count();
            assert_eq!(latin, 0, "{text}");
        }
    }
}

/// What is kept belongs to one car on one circuit.
#[test]
fn another_car_starts_again() {
    let config = AppConfig::default();
    let engineer = Engineer::new(&config);
    let mut kept = FirstHour::new(Keeps::Demo);
    let mut reading = moving();
    reading.fixed.car_model = "one".into();
    kept.tick(&reading, &engineer, &config);
    assert_eq!(kept.fuel_laps, None, "no lap measured is not no fuel");
    kept.lap_finished(
        &[lap(1, 100_000)],
        Stored::NotKept,
        None,
        &[],
        None,
        &config,
    );
    let mut shown = FirstHour::default();
    kept.show_in(&mut shown);
    assert_eq!(shown.lessons, kept.lessons);
    kept.tick(&reading, &engineer, &config);
    assert!(kept.lessons.last_lap.is_some());
    assert_eq!(kept.laps, 1);
    reading.fixed.car_model = "two".into();
    kept.tick(&reading, &engineer, &config);
    assert_eq!(kept.lessons, Lessons::default());
    assert_eq!(kept.laps, 0);
    assert_eq!(kept.last, None);
    assert_eq!(kept.keeps, Keeps::Demo, "still a demo");
    kept.show_in(&mut shown);
    assert_eq!(shown.lessons, Lessons::default(), "and the screen follows");
}

// --- whether it helped -----------------------------------------------------

/// A lap that loses `lost_ms` between a tenth and a half of the way round.
fn losing(number: i32, lost_ms: i32) -> LapData {
    let mut lap = lap(number, 100_000);
    for point in &mut lap.telemetry_trace {
        point.time_ms += (lost_ms as f32 * ((point.distance - 0.1) / 0.4).clamp(0.0, 1.0)) as i32;
    }
    lap.lap_time_ms += lost_ms;
    lap
}

/// Told about T1, and then the corner is timed again.
fn told_about_a_corner(after: LapData, focus_after: Option<&Focus>) -> FirstHour {
    let config = AppConfig::default();
    let corners = [corner(1, 0.12), corner(2, 0.62)];
    let mut hour = FirstHour::default();
    let mut laps = vec![lap(1, 100_000)];
    hour.lap_finished(&laps, Stored::Written, None, &corners, None, &config);
    assert_eq!(hour.helped, None);
    laps.push(losing(2, 400));
    hour.lap_finished(
        &laps,
        Stored::Written,
        Some(&focus(1, 400, None)),
        &corners,
        None,
        &config,
    );
    assert_eq!(hour.helped, None, "nothing was advised before this lap");
    laps.push(after);
    hour.lap_finished(&laps, Stored::Written, focus_after, &corners, None, &config);
    hour
}

/// The lap that fixes a corner is often the best one, and the coach has
/// nothing to say about that: the answer still has to come.
#[test]
fn a_corner_that_came_is_said_to_have() {
    let hour = told_about_a_corner(losing(3, 0), None);
    let helped = hour.helped.expect("an answer");
    assert_eq!(helped.outcome, Outcome::Eased);
    assert!(
        helped.say.starts_with("It helped: T1 is 0.4"),
        "{}",
        helped.say
    );
}

#[test]
fn a_corner_that_did_not_is_said_too() {
    let again = focus(1, 700, None);
    let hour = told_about_a_corner(losing(3, 700), Some(&again));
    let helped = hour.helped.expect("an answer");
    assert_eq!(helped.outcome, Outcome::Worse);
    assert!(helped.say.contains("0.30 s slower"), "{}", helped.say);

    let hour = told_about_a_corner(losing(3, 410), Some(&again));
    assert_eq!(hour.helped.expect("an answer").outcome, Outcome::Same);
}

/// Half a lap and a spin are no answer.
#[test]
fn a_lap_that_was_not_driven_answers_nothing() {
    let mut half = losing(3, 0);
    half.telemetry_trace.truncate(60);
    assert_eq!(told_about_a_corner(half, None).helped, None);
    let spun = focus(1, 30_000, None);
    assert_eq!(
        told_about_a_corner(losing(3, 30_000), Some(&spun)).helped,
        None
    );
}

#[test]
fn a_car_finding_that_went_away_is_said() {
    let config = AppConfig::default();
    let mut hour = FirstHour::default();
    let mut laps = vec![lap(1, 100_000), lap(2, 100_000), lap(3, 100_000)];
    laps[2].max_brake_temp = [1_200.0, 1_200.0, 300.0, 300.0];
    hour.lap_finished(&laps, Stored::Written, None, &[], None, &config);
    laps.push(lap(4, 100_000));
    laps[3].max_brake_temp = [400.0; 4];
    hour.lap_finished(&laps, Stored::Written, None, &[], None, &config);
    let helped = hour.helped.expect("an answer");
    assert_eq!(helped.outcome, Outcome::Gone);
    assert!(helped.say.contains("overheating"), "{}", helped.say);
}

// --- whether it was recorded -----------------------------------------------

/// "Saved" is said of a lap that is on the disk, and of no other.
#[test]
fn saved_means_saved() {
    let good = LapNote::of(&lap(3, 100_000), Stored::Written);
    assert_eq!(good.said(false), "Lap 3 saved · 1:40.000");
    assert!(good.is_good());
    let failed = LapNote::of(&lap(3, 100_000), Stored::Failed);
    assert!(failed.said(false).contains("was not saved"));
    assert!(!failed.is_good());
    let demo = LapNote::of(&lap(3, 100_000), Stored::NotKept);
    assert!(!demo.said(false).contains("saved"));

    for keeps in [Keeps::Demo, Keeps::Friend] {
        assert!(!keeps.said(true, false).1);
        assert!(keeps.said(true, false).0.contains("not saved"));
    }
    assert_eq!(Keeps::Disk.said(true, false), ("Recording", true));
    assert!(
        !Keeps::Disk.said(false, false).1,
        "nothing moves, nothing is"
    );
}

#[test]
fn a_lap_that_does_not_count_says_why() {
    let of = |lap: &LapData| LapNote::of(lap, Stored::Written).fault;
    let mut one = lap(3, 100_000);
    one.valid = false;
    assert_eq!(of(&one), Some(Fault::Invalid));
    one.telemetry_trace.drain(..40);
    assert_eq!(of(&one), Some(Fault::Partial));
    let mut one = lap(3, 100_000);
    one.lap_time_ms = 0;
    assert_eq!(of(&one), Some(Fault::NoTime));
    for fault in [Fault::Invalid, Fault::Partial, Fault::NoTime] {
        let note = LapNote {
            number: 3,
            time_ms: 0,
            stored: Stored::Written,
            fault: Some(fault),
        };
        assert_ne!(note.said(false), note.said(true));
    }
}

/// A lap joined half-way is not the first lap to compare with.
#[test]
fn half_a_lap_is_not_a_lap() {
    let config = AppConfig::default();
    let mut half = lap(1, 100_000);
    half.telemetry_trace.drain(..50);
    let found = lessons(&[half.clone()], None, &[], None, &config);
    assert!(found.last_lap.expect("said so").headline.contains("part"));
    let found = lessons(&[half, lap(2, 100_000)], None, &[], None, &config);
    assert!(
        found
            .last_lap
            .expect("a lesson")
            .headline
            .starts_with("First lap")
    );
}

#[test]
fn a_car_change_is_said_while_standing() {
    let change = finding("Tyres", "Pressure", Severity::Warning);
    assert_eq!(
        now(&[change], &Reading::default(), 4, false).why,
        "Pressure measured"
    );
}
