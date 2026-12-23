//! One screen for somebody's first hour: what to do now, and the one thing
//! the last lap cost.
//!
//! **Ten screens and twenty-seven channels is a lot to arrive at.** Everything
//! this picks from exists already — the engineer's findings, the coach's
//! corner, the debrief, the session's corners — and nothing here measures
//! anything again. What it decides is which *one* of them a newcomer is shown,
//! and in what words:
//!
//! * **[`now`]**, while driving. Only what can be done from the seat: "raise
//!   the ride height" is right and useless at 200 km/h, so it waits until the
//!   car stands.
//! * **[`lessons`]**, after a lap. A corner that cost measured time comes
//!   before anything about the car, because it is the one with a price. One
//!   for the lap just driven and one for all of them.
//! * **[`Standing`]**, when there is nothing to read: which of the reasons it
//!   is, and the next step.
//!
//! Numbers a game does not publish are `None` here and never zero.

pub mod words;

use crate::analyzer::LapData;
use crate::coach::{Focus, Phase};
use crate::config::AppConfig;
use crate::corners::Corner;
use crate::engineer::{Engineer, Recommendation, Severity};
use crate::games::{Reading, reading::Fixed};
use crate::i18n::{Translate, tr_fmt};
use crate::repeatability::Repeatability;

/// Where the full program goes further into something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Explains {
    Corners,
    Braking,
    Consistency,
    Pressures,
    PostStint,
}

/// A tyre against the window the engineer judges it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TyreWord {
    Cold,
    Good,
    Hot,
}

impl TyreWord {
    pub fn said(self, ru: bool) -> &'static str {
        match self {
            TyreWord::Cold => "Cold".tr(ru),
            TyreWord::Good => "Good".tr(ru),
            TyreWord::Hot => "Hot".tr(ru),
        }
    }
}

/// How far back inside its window a tyre has to come before the word changes
/// back, in °C. A tyre resting on the limit would otherwise blink between two
/// words several times a second.
const SETTLED_C: f32 = 1.5;

fn tyre_word(temp: f32, (low, high): (f32, f32), before: Option<TyreWord>) -> TyreWord {
    let (low, high) = match before {
        Some(TyreWord::Cold) => (low + SETTLED_C, high),
        Some(TyreWord::Hot) => (low, high - SETTLED_C),
        _ => (low, high),
    };
    match temp {
        t if t > high => TyreWord::Hot,
        t if t < low => TyreWord::Cold,
        _ => TyreWord::Good,
    }
}

/// The four tyres in words, or `None` where the game publishes no temperature.
///
/// The same reading the engineer judges — the tread where it is measured, the
/// core where it is not — or this word and the engineer's sentence would
/// disagree on one screen.
fn tyre_words(
    reading: &Reading,
    window: (f32, f32),
    before: Option<[TyreWord; 4]>,
) -> Option<[TyreWord; 4]> {
    let car = &reading.car;
    let temps: [f32; 4] = std::array::from_fn(|wheel| {
        if reading.capabilities.tyre_edge_temps {
            (car.tyre_temp_inner_c[wheel]
                + car.tyre_temp_middle_c[wheel]
                + car.tyre_temp_outer_c[wheel])
                / 3.0
        } else {
            car.tyre_core_temp_c[wheel]
        }
    });
    temps
        .iter()
        .all(|temp| temp.is_finite() && *temp > 0.0)
        .then(|| {
            std::array::from_fn(|wheel| {
                tyre_word(temps[wheel], window, before.map(|words| words[wheel]))
            })
        })
}

/// One word for the four, and which of them it is about. Hot comes before
/// cold: it is the one that ends a tyre.
pub fn tyres_said(words: [TyreWord; 4], ru: bool) -> (TyreWord, String) {
    let worst = [TyreWord::Hot, TyreWord::Cold]
        .into_iter()
        .find(|word| words.contains(word))
        .unwrap_or(TyreWord::Good);
    let which: Vec<usize> = (0..4).filter(|wheel| words[*wheel] == worst).collect();
    (worst, wheels(&which, ru))
}

fn wheels(which: &[usize], ru: bool) -> String {
    match which {
        [0, 1, 2, 3] => "all four".tr(ru).to_string(),
        [0, 1] => "both front".tr(ru).to_string(),
        [2, 3] => "both rear".tr(ru).to_string(),
        [0, 2] => "both left".tr(ru).to_string(),
        [1, 3] => "both right".tr(ru).to_string(),
        many => many
            .iter()
            .filter_map(|wheel| {
                ["front left", "front right", "rear left", "rear right"].get(*wheel)
            })
            .map(|name| name.tr(ru))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// How far this lap is off the driver's best, in seconds; negative is quicker.
///
/// Against the best lap of this session, by distance. Until there is one, the
/// game's own figure where it measures one — and a game that has nothing to
/// compare with yet publishes zero, which is not "level".
pub fn delta_s(reading: &Reading, laps: &[LapData]) -> Option<f32> {
    let session = &reading.session;
    if session.current_lap_ms <= 0 {
        return None;
    }
    let best = quickest(laps.iter().filter(|lap| of_this(lap, &reading.fixed)));
    match best {
        // Right after the line the trace still answers with the lap before.
        Some(best) => (session.track_position > 0.02)
            .then(|| crate::corners::time_at(&best.telemetry_trace, session.track_position))
            .flatten()
            .map(|then| session.current_lap_ms.saturating_sub(then) as f32 / 1000.0),
        None => (reading.capabilities.lap_delta && reading.car.reference_delta_s != 0.0)
            .then_some(reading.car.reference_delta_s),
    }
    .filter(|delta| delta.is_finite() && delta.abs() < 600.0)
}

fn quickest<'a>(laps: impl Iterator<Item = &'a LapData>) -> Option<&'a LapData> {
    laps.filter(|lap| {
        lap.valid && !lap.from_file && lap.lap_time_ms > 0 && !lap.telemetry_trace.is_empty()
    })
    .min_by_key(|lap| lap.lap_time_ms)
}

fn of_this(lap: &LapData, fixed: &Fixed) -> bool {
    lap.car_model == fixed.car_model && lap.track_name == fixed.track
}

// ---------------------------------------------------------------------------
// Now
// ---------------------------------------------------------------------------

/// How loudly [`Now`] is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Nothing wrong.
    Calm,
    /// Something to do.
    Do,
    /// Something to do before anything else.
    Urgent,
}

/// The one thing to do this minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Now {
    pub say: String,
    /// The measurement behind it. Empty when there is none.
    pub why: String,
    pub tone: Tone,
}

/// What can be done about a finding from the driver's seat, in a sentence.
/// `None` for what is garage work.
fn from_the_seat(one: &Recommendation) -> Option<&'static str> {
    let category = |english: &str| one.category == english || one.category == english.tr(true);
    let brakes = one.component == "Brakes" || one.component == "Brakes".tr(true);
    Some(match () {
        () if category("Fuel") => "Come into the pits now and add fuel.",
        () if category("Race Finish") => {
            "Save fuel, or plan a stop: there is not enough to finish."
        }
        () if category("Rejoin") => "Drive this lap gently: your tyres cooled down.",
        () if category("Overheat") && brakes => {
            "Brake a little earlier for a lap: the brakes are too hot."
        }
        () if category("Overheat") => "Ease off for a few corners: the tyres are too hot.",
        () if category("Temperature") && !brakes => "Take it gently until the tyres warm up.",
        () if category("Wear") && brakes => "Brake gently and plan a stop: the brakes are worn.",
        () if category("Wear") => "Drive gently and plan a stop: the tyres are worn.",
        () if category("Overdriving") => "Turn the wheel less: the front tyres are sliding.",
        () if category("Time Loss") => "Stay on the throttle or the brake: rolling costs time.",
        () => return None,
    })
}

/// The one thing to do now.
///
/// `advice` is the engineer's list as every screen draws it, the coach's line
/// in it. While the car moves: what threatens the lap first, then the corner
/// the coach is on, then how it is being driven. While it stands: the first
/// change to the car.
pub fn now(advice: &[Recommendation], reading: &Reading, laps: usize, ru: bool) -> Now {
    let driving = reading.car.speed_kmh > 5.0 && !reading.session.in_pit_lane;
    let coach = advice.iter().find(|one| one.category == Focus::CATEGORY);
    let findings = || advice.iter().filter(|one| one.category != Focus::CATEGORY);
    let tone = |one: &Recommendation| match one.severity {
        Severity::Critical => Tone::Urgent,
        _ => Tone::Do,
    };

    if !driving {
        if let Some(change) = findings().find(|one| !one.action.is_empty()) {
            return Now {
                say: change.action.clone(),
                why: change.message.clone(),
                tone: tone(change),
            };
        }
        return Now {
            say: match laps {
                0 => "Drive one full lap.",
                _ => "Nothing to change. Go and drive.",
            }
            .tr(ru)
            .to_string(),
            why: String::new(),
            tone: Tone::Calm,
        };
    }

    let category = |one: &Recommendation, english: &str| {
        one.category == english || one.category == english.tr(true)
    };
    let habit = |one: &Recommendation| category(one, "Overdriving") || category(one, "Time Loss");
    let doable = |habits: bool| {
        findings()
            .filter(|one| habit(one) == habits)
            .find_map(|one| from_the_seat(one).map(|say| (one, say)))
    };
    if let Some((one, say)) = doable(false) {
        return Now {
            say: say.tr(ru).to_string(),
            why: one.message.clone(),
            tone: tone(one),
        };
    }
    if let Some(coach) = coach {
        return Now {
            say: coach.message.clone(),
            why: String::new(),
            tone: Tone::Do,
        };
    }
    if let Some((one, say)) = doable(true) {
        return Now {
            say: say.tr(ru).to_string(),
            why: one.message.clone(),
            tone: Tone::Do,
        };
    }
    Now {
        say: match laps {
            0 => "Finish this lap cleanly: advice starts at the line.",
            1 => "One more clean lap to compare with.",
            _ => "All good. Keep driving like this.",
        }
        .tr(ru)
        .to_string(),
        why: String::new(),
        tone: Tone::Calm,
    }
}

// ---------------------------------------------------------------------------
// After a lap
// ---------------------------------------------------------------------------

/// Where on the lap, as fractions of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub corner: usize,
    pub entry: f32,
    pub apex: f32,
    pub exit: f32,
}

impl Place {
    fn of(corner: &Corner) -> Self {
        Self {
            corner: corner.number,
            entry: corner.entry,
            apex: corner.apex,
            exit: corner.exit,
        }
    }
}

/// The one thing, whole: what it cost, why, what to do and how to check it.
#[derive(Debug, Clone, PartialEq)]
pub struct Lesson {
    pub headline: String,
    /// What it cost in milliseconds. `None` for a finding about the car, whose
    /// price nobody measured.
    pub cost_ms: Option<i32>,
    pub why: String,
    pub act: String,
    pub check: String,
    pub place: Option<Place>,
    pub explains: Explains,
    /// What the car is in trouble with besides, in one line.
    pub also: Option<String>,
}

/// A loss this large in one corner is a stop, a spin or a trip to the pits,
/// and no advice about braking points is worth reading for it.
const NOT_DRIVEN_MS: i32 = 5_000;

/// An average worth a word, in milliseconds a lap.
const WORTH_MS: i32 = 60;

/// How many laps before a lap average says anything about the car: tyres and
/// brakes need the first ones to reach their temperatures.
const CAR_NEEDS_LAPS: usize = 3;

/// What the last lap and all of them have to teach.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lessons {
    pub last_lap: Option<Lesson>,
    pub all_laps: Option<Lesson>,
}

/// Pick them. Once a lap, off the drawing thread: it walks laps.
///
/// `focus` is what the coach said about the last lap, `corners` that lap's
/// corners, `repeatable` the session's.
pub fn lessons(
    laps: &[LapData],
    focus: Option<&Focus>,
    corners: &[Corner],
    repeatable: Option<&Repeatability>,
    config: &AppConfig,
) -> Lessons {
    let ru = config.language == crate::config::Language::Russian;
    let Some(last) = laps.last() else {
        return Lessons::default();
    };
    let mine: Vec<&LapData> = laps
        .iter()
        .filter(|lap| {
            !lap.from_file && lap.car_model == last.car_model && lap.track_name == last.track_name
        })
        .collect();
    let all_laps = repeatable.and_then(|found| over_all_laps(found, &mine, ru));
    let car = match mine.len() >= CAR_NEEDS_LAPS {
        true => crate::debrief::debrief(last, config),
        false => Vec::new(),
    };
    Lessons {
        last_lap: Some(after_lap(
            last,
            &mine,
            focus,
            corners,
            &car,
            all_laps.as_ref(),
            ru,
        )),
        all_laps,
    }
}

fn after_lap(
    last: &LapData,
    mine: &[&LapData],
    focus: Option<&Focus>,
    corners: &[Corner],
    car: &[Recommendation],
    all_laps: Option<&Lesson>,
    ru: bool,
) -> Lesson {
    let time = |ms: i32| crate::consistency::lap_time(ms);

    if let Some(focus) = focus {
        let place = corners
            .iter()
            .find(|corner| corner.number == focus.corner)
            .map(Place::of);
        let explains = match focus.phase {
            Some(Phase::Braking) => Explains::Braking,
            _ => Explains::Corners,
        };
        if focus.lost_ms >= NOT_DRIVEN_MS {
            return Lesson {
                headline: tr_fmt(
                    "You nearly stopped at T{0}",
                    ru,
                    &[&focus.corner.to_string()],
                ),
                cost_ms: Some(focus.lost_ms),
                why: "A stop, a spin or the pits: the lap says nothing else."
                    .tr(ru)
                    .to_string(),
                act: "Leave it, and drive the next one.".tr(ru).to_string(),
                check: "A full clean lap is compared again.".tr(ru).to_string(),
                place,
                explains,
                also: None,
            };
        }
        return Lesson {
            headline: format!("T{}", focus.corner),
            cost_ms: Some(focus.lost_ms),
            why: match focus.phase {
                Some(Phase::Braking) => "Most of it went under braking.",
                Some(Phase::Middle) => "Most of it went in the middle of the corner.",
                Some(Phase::Exit) => "Most of it went on the way out.",
                None => "It went all the way through the corner.",
            }
            .tr(ru)
            .to_string(),
            act: focus.instruction.clone(),
            check: focus.check.clone(),
            place,
            explains,
            also: car
                .iter()
                .find(|one| one.severity == Severity::Critical)
                .map(|one| format!("{} — {}", one.message, one.action)),
        };
    }

    if last.lap_time_ms <= 0 || mine.len() < 2 {
        return Lesson {
            headline: match last.lap_time_ms > 0 {
                true => tr_fmt("First lap: {0}", ru, &[&time(last.lap_time_ms)]),
                false => "That lap has no time".tr(ru).to_string(),
            },
            cost_ms: None,
            why: "Advice comes from comparing two laps.".tr(ru).to_string(),
            act: "Drive one more, as cleanly as you can.".tr(ru).to_string(),
            check: "The corner that cost most appears here.".tr(ru).to_string(),
            place: None,
            explains: Explains::PostStint,
            also: None,
        };
    }

    // No corner cost anything worth saying. The car's turn, then the habit
    // over all the laps, and then a lap that was simply good.
    if let Some(one) = car.iter().find(|one| one.severity != Severity::Info) {
        let chain = one.chain.as_ref();
        let category = |english: &str| one.category == english || one.category == english.tr(true);
        return Lesson {
            headline: one.message.clone(),
            cost_ms: None,
            why: chain.map(|chain| chain.cause.clone()).unwrap_or_default(),
            act: one.action.clone(),
            check: chain.map(|chain| chain.confirm.clone()).unwrap_or_default(),
            place: None,
            explains: match category("Pressure") {
                true => Explains::Pressures,
                false => Explains::PostStint,
            },
            also: None,
        };
    }
    let best =
        quickest(mine.iter().copied()).is_some_and(|best| best.lap_number == last.lap_number);
    let headline = match best {
        true => tr_fmt("Your best lap: {0}", ru, &[&time(last.lap_time_ms)]),
        false => "A clean lap".tr(ru).to_string(),
    };
    match all_laps {
        Some(habit) => Lesson {
            headline,
            why: "No corner cost you much. This one still varies."
                .tr(ru)
                .to_string(),
            cost_ms: None,
            ..habit.clone()
        },
        None => Lesson {
            headline,
            cost_ms: None,
            why: "No corner cost you much.".tr(ru).to_string(),
            act: "Do the same again.".tr(ru).to_string(),
            check: "Three laps like it are worth more than one fast one."
                .tr(ru)
                .to_string(),
            place: None,
            explains: Explains::Consistency,
            also: None,
        },
    }
}

/// The corner that costs most on average, against the driver's own best
/// through it.
fn over_all_laps(found: &Repeatability, mine: &[&LapData], ru: bool) -> Option<Lesson> {
    let worst = found
        .sections
        .iter()
        .filter(|section| section.laps >= 3)
        .filter(|section| (WORTH_MS..NOT_DRIVEN_MS).contains(&section.to_gain_ms))
        .max_by_key(|section| section.to_gain_ms)?;
    let quickest = quickest(mine.iter().copied())?;
    let place = crate::corners::detect(&quickest.telemetry_trace)
        .iter()
        .find(|corner| corner.number == worst.number)
        .map(Place::of);
    let corner = format!("T{}", worst.number);

    let brakes_wander_m = worst
        .brake_spread
        .map(|spread| spread * quickest.track_length_m)
        .filter(|metres| *metres >= 8.0);
    let (why, act) = if let Some(metres) = brakes_wander_m {
        (
            tr_fmt(
                "You brake for it in a different place each lap, by about {0} m.",
                ru,
                &[&format!("{metres:.0}")],
            ),
            tr_fmt(
                "Pick a mark before {0} and brake at it every lap",
                ru,
                &[&corner],
            ),
        )
    } else if worst.apex_spread >= 3.0 {
        (
            tr_fmt(
                "Your speed in the middle changes by about {0} km/h.",
                ru,
                &[&format!("{:.0}", worst.apex_spread)],
            ),
            tr_fmt(
                "Aim for the same speed through {0} every lap",
                ru,
                &[&corner],
            ),
        )
    } else {
        (
            "You have driven it quicker than you usually do."
                .tr(ru)
                .to_string(),
            tr_fmt("Give {0} the next three laps", ru, &[&corner]),
        )
    };
    Some(Lesson {
        headline: corner.clone(),
        cost_ms: Some(worst.to_gain_ms),
        why,
        act,
        check: tr_fmt("three laps through {0} that feel the same", ru, &[&corner]),
        place,
        explains: Explains::Consistency,
        also: None,
    })
}

// ---------------------------------------------------------------------------
// What is kept between readings
// ---------------------------------------------------------------------------

/// What the simple view draws from, kept beside the readings.
#[derive(Debug, Clone, Default)]
pub struct FirstHour {
    /// `None` where the game publishes no tyre temperature.
    pub tyres: Option<[TyreWord; 4]>,
    /// By the engineer's own count. `None` until a lap has been measured.
    pub fuel_laps: Option<f32>,
    pub fuel_low: bool,
    pub lessons: Lessons,
    /// The car and circuit all of it is about.
    about: (String, String),
}

impl FirstHour {
    /// Take in a reading. Every tick: it copies a few numbers.
    pub fn tick(&mut self, reading: &Reading, engineer: &Engineer, config: &AppConfig) {
        let fixed = &reading.fixed;
        if self.about.0 != fixed.car_model || self.about.1 != fixed.track {
            *self = Self {
                about: (fixed.car_model.clone(), fixed.track.clone()),
                ..Self::default()
            };
        }
        self.tyres = tyre_words(reading, engineer.tyre_window(), self.tyres);
        self.fuel_laps =
            Some(engineer.stats.fuel_laps_remaining).filter(|laps| laps.is_finite() && *laps > 0.0);
        self.fuel_low = self
            .fuel_laps
            .is_some_and(|laps| laps < config.alerts.fuel_warning_laps);
    }
}

// ---------------------------------------------------------------------------
// When there is nothing to read
// ---------------------------------------------------------------------------

/// The Linux bridge, as far as the next step depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bridge {
    /// Running, or not needed on this system.
    #[default]
    Fine,
    /// None on this machine.
    Missing,
    /// Here, and not running. It starts with the game.
    Stopped,
    TooOld,
}

/// What a front end can see when it has no reading, or somebody else's.
#[derive(Debug, Clone, Default)]
pub struct Facts<'a> {
    /// The chosen game's name; `None` until somebody has chosen.
    pub game: Option<&'a str>,
    pub running: bool,
    pub bridge: Bridge,
    /// The game needs a plugin that is not in place.
    pub plugin_missing: bool,
    /// This copy watches somebody else rather than reading a game.
    pub watching: bool,
    pub friend: Option<&'a str>,
    pub friend_quiet: bool,
    pub reading: bool,
    /// The numbers have stopped moving.
    pub still: bool,
}

/// How things stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// The driver's own numbers, moving.
    Driving,
    /// Readable and not moving: a pause, a menu, a replay.
    Paused,
    Friend(String),
    FriendQuiet(String),
    NobodySending,
    NoGame,
    NotRunning(String),
    BridgeMissing,
    BridgeTooOld,
    PluginMissing(String),
    /// Running, and no car in it yet.
    NoCar,
}

/// The button that goes with a next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Go {
    StartScreen,
    Lan,
}

impl Standing {
    pub fn of(facts: &Facts<'_>) -> Self {
        if facts.watching {
            return match facts.friend {
                Some(who) if facts.friend_quiet => Standing::FriendQuiet(who.to_string()),
                Some(who) => Standing::Friend(who.to_string()),
                None if facts.reading => Standing::Driving,
                None => Standing::NobodySending,
            };
        }
        if facts.reading {
            return match facts.still {
                true => Standing::Paused,
                false => Standing::Driving,
            };
        }
        let Some(game) = facts.game else {
            return Standing::NoGame;
        };
        // What stops the numbers whether or not the game is up comes first:
        // told only to start the game, a driver starts it and waits for ever.
        match facts.bridge {
            Bridge::Missing => return Standing::BridgeMissing,
            Bridge::TooOld => return Standing::BridgeTooOld,
            Bridge::Fine | Bridge::Stopped => {}
        }
        if facts.plugin_missing {
            return Standing::PluginMissing(game.to_string());
        }
        match facts.running {
            false => Standing::NotRunning(game.to_string()),
            true => Standing::NoCar,
        }
    }

    /// Whether there are numbers to draw under it.
    pub fn has_numbers(&self) -> bool {
        matches!(
            self,
            Standing::Driving | Standing::Paused | Standing::Friend(_)
        )
    }

    /// What it is, and the next step in one sentence. `None` while driving:
    /// there is nothing to explain.
    pub fn said(&self, ru: bool) -> Option<(String, String)> {
        let (title, next) = match self {
            Standing::Driving => return None,
            Standing::Paused => ("Paused", "Go back to the game and drive."),
            Standing::Friend(who) => {
                return Some((
                    tr_fmt("You are watching {0}", ru, &[who]),
                    "Every number and all advice here is about their driving."
                        .tr(ru)
                        .to_string(),
                ));
            }
            Standing::FriendQuiet(who) => {
                return Some((
                    tr_fmt("Nothing from {0}", ru, &[who]),
                    "Ask them whether they are still driving and sending."
                        .tr(ru)
                        .to_string(),
                ));
            }
            Standing::NobodySending => (
                "Waiting for a friend",
                "Ask them to open LAN in their copy and send to you.",
            ),
            Standing::NoGame => ("No game chosen", "Choose yours on the start screen."),
            Standing::NotRunning(game) => {
                return Some((
                    tr_fmt("{0} is not running", ru, &[game]),
                    "Start it and take a car on track.".tr(ru).to_string(),
                ));
            }
            Standing::BridgeMissing => (
                "The Linux bridge is missing",
                "Press SET UP EVERYTHING on the start screen: it brings the game's numbers out of Proton.",
            ),
            Standing::BridgeTooOld => (
                "The Linux bridge is too old",
                "Press SET UP EVERYTHING on the start screen, then restart the game.",
            ),
            Standing::PluginMissing(game) => {
                return Some((
                    tr_fmt("{0} needs its plugin", ru, &[game]),
                    "Press SET UP EVERYTHING on the start screen, then restart the game."
                        .tr(ru)
                        .to_string(),
                ));
            }
            Standing::NoCar => ("The game is running", "Take a car on track."),
        };
        Some((title.tr(ru).to_string(), next.tr(ru).to_string()))
    }

    pub fn go(&self) -> Option<Go> {
        match self {
            Standing::NoGame
            | Standing::BridgeMissing
            | Standing::BridgeTooOld
            | Standing::PluginMissing(_) => Some(Go::StartScreen),
            Standing::Friend(_) | Standing::FriendQuiet(_) | Standing::NobodySending => {
                Some(Go::Lan)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
