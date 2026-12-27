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
//! * **[`Helped`]**, the lap after: whether the last advice was worth it.
//! * **[`LapNote`]**, whether the lap was kept, and why it does not count.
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
use crate::followup::{self, Outcome, Said};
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
    let temps: [f32; 4] = std::array::from_fn(|wheel| {
        crate::engineer::judged_tyre_temp(&reading.car, &reading.capabilities, wheel)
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

pub(crate) fn wheels(which: &[usize], ru: bool) -> String {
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
        () if category("Temperature") && !brakes => "Careful at first: the tyres are still cold.",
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
    /// Where the braking for it begins, which is where it starts to cost.
    pub from: f32,
    pub entry: f32,
    pub apex: f32,
    pub exit: f32,
    /// Where the next corner begins. A corner is charged with the straight
    /// after it, which is where a bad exit is paid for — see
    /// [`crate::corners::decompose`], whose sections these are.
    pub until: f32,
}

impl Place {
    fn of(number: usize, corners: &[Corner]) -> Option<Self> {
        let at = corners.iter().position(|corner| corner.number == number)?;
        let corner = &corners[at];
        let begins = crate::corners::begins(corners);
        Some(Self {
            from: begins[at],
            until: begins.get(at + 1).copied().unwrap_or(1.0),
            corner: corner.number,
            entry: corner.entry,
            apex: corner.apex,
            exit: corner.exit,
        })
    }

    /// How long a lap took from the braking for this corner to the next.
    fn time_ms(&self, lap: &LapData) -> Option<i32> {
        let at = |distance| crate::corners::time_at(&lap.telemetry_trace, distance);
        Some(at(self.until)? - at(self.from)?).filter(|ms| *ms > 0)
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

/// A cost as it is written beside the headline: "−0.42 s" reads as a gain, so
/// it carries no sign.
pub fn cost_said(ms: i32, ru: bool) -> String {
    crate::coach::seconds(ms, ru)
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
            !lap.from_file
                && whole(lap)
                && lap.car_model == last.car_model
                && lap.track_name == last.track_name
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

/// Whether the recording goes round the whole circuit. A lap joined half-way,
/// or ended by going back to the pits, does not.
fn whole(lap: &LapData) -> bool {
    match (lap.telemetry_trace.first(), lap.telemetry_trace.last()) {
        (Some(first), Some(last)) => first.distance < 0.05 && last.distance > 0.95,
        _ => false,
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

    if !whole(last) {
        return Lesson {
            headline: "Only part of that lap was recorded".tr(ru).to_string(),
            cost_ms: None,
            why: "It began or ended part-way round, so there is nothing to compare."
                .tr(ru)
                .to_string(),
            act: "Drive one full lap.".tr(ru).to_string(),
            check: "Advice comes when you cross the line.".tr(ru).to_string(),
            place: None,
            explains: Explains::PostStint,
            also: None,
        };
    }

    if let Some(focus) = focus {
        let place = Place::of(focus.corner, corners);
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
    let place = Place::of(
        worst.number,
        &crate::corners::detect(&quickest.telemetry_trace),
    );
    let corner = format!("T{}", worst.number);

    let moves = worst.moves(quickest.track_length_m);
    let (why, act) = (moves.why(ru), moves.act(&corner, ru));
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
// Whether it helped
// ---------------------------------------------------------------------------

/// What came of the last advice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helped {
    pub say: String,
    pub outcome: Outcome,
}

/// Smaller than this is two laps being two laps.
const NOTICED_MS: i32 = 50;

/// Advice that was given, and what it was given against.
#[derive(Debug, Clone)]
struct Given {
    about: About,
    /// Laps finished since.
    laps: usize,
}

#[derive(Debug, Clone)]
enum About {
    /// This corner took this long.
    Corner(Place, i32),
    /// The debrief said this about the car.
    Car(Said),
}

impl Given {
    /// **Measured on the corner itself**, lap against lap: the same stretch,
    /// timed twice. What the coach compares with is the best lap, and that
    /// moves — a driver who fixes a corner usually sets it doing so.
    fn answer(&self, lap: &LapData, car: &[Recommendation], ru: bool) -> Option<Helped> {
        match &self.about {
            About::Corner(place, then_ms) => {
                let gained = then_ms - place.time_ms(lap)?;
                let corner = place.corner.to_string();
                let by = crate::coach::seconds(gained.abs(), ru);
                let (outcome, say) = match gained {
                    g if g >= NOTICED_MS => (
                        Outcome::Eased,
                        "It helped: T{0} is {1} quicker than before the advice.",
                    ),
                    g if g <= -NOTICED_MS => (
                        Outcome::Worse,
                        "Not yet: T{0} is {1} slower than before the advice.",
                    ),
                    _ => (Outcome::Same, "No change yet: T{0} takes the same time."),
                };
                Some(Helped {
                    say: tr_fmt(say, ru, &[&corner, &by]),
                    outcome,
                })
            }
            About::Car(said) => {
                let now = followup::worst_of(car);
                let report = followup::compare(std::slice::from_ref(said), &now, 0, 0);
                let outcome = report
                    .changes
                    .iter()
                    .find(|change| change.then.is_some())?
                    .outcome;
                let say = match outcome {
                    Outcome::Gone => "It helped: no longer a problem — {0}.",
                    Outcome::Eased => "It is better, and not gone — {0}.",
                    Outcome::Worse => "It got worse — {0}.",
                    // Said again as the lesson itself.
                    Outcome::Same | Outcome::New => return None,
                };
                Some(Helped {
                    say: tr_fmt(say, ru, &[&said.message]),
                    outcome,
                })
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Whether it was recorded
// ---------------------------------------------------------------------------

/// Whether laps are written down, and why not when they are not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Keeps {
    #[default]
    Disk,
    /// Made-up numbers.
    Demo,
    /// Somebody else's driving.
    Friend,
}

impl Keeps {
    /// The sign that recording works. True beside it when a lap is being
    /// written down.
    pub fn said(self, moving: bool, ru: bool) -> (&'static str, bool) {
        let (say, on) = match (self, moving) {
            (Keeps::Disk, true) => ("Recording", true),
            (Keeps::Disk, false) => ("Recording waits until you drive", false),
            (Keeps::Demo, _) => ("Demo laps are not saved", false),
            (Keeps::Friend, _) => ("Their laps are not saved here", false),
        };
        (say.tr(ru), on)
    }
}

/// What happened to the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    Written,
    Failed,
    /// Nothing of this session is.
    NotKept,
}

/// The last lap finished: whether it is on disk and whether it counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LapNote {
    pub number: i32,
    pub time_ms: i32,
    pub stored: Stored,
    pub fault: Option<Fault>,
}

/// Why a lap says less than a lap should.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Partial,
    NoTime,
    /// The game called it invalid. It is no best lap and no part of how
    /// steady the driving is.
    Invalid,
}

impl LapNote {
    fn of(lap: &LapData, stored: Stored) -> Self {
        Self {
            number: lap.lap_number,
            time_ms: lap.lap_time_ms,
            stored,
            fault: match lap {
                lap if !whole(lap) => Some(Fault::Partial),
                lap if lap.lap_time_ms <= 0 => Some(Fault::NoTime),
                lap if !lap.valid => Some(Fault::Invalid),
                _ => None,
            },
        }
    }

    pub fn said(&self, ru: bool) -> String {
        let number = self.number.to_string();
        let lap = match self.stored {
            Stored::Written => "Lap {0} saved",
            Stored::Failed => "Lap {0} was not saved: the disk refused it",
            Stored::NotKept => "Lap {0}",
        };
        let mut said = tr_fmt(lap, ru, &[&number]);
        let after = match self.fault {
            Some(Fault::Partial) => Some("only part of it was recorded"),
            Some(Fault::NoTime) => Some("the game gave it no time"),
            Some(Fault::Invalid) => Some("does not count: the game called it invalid"),
            None => None,
        };
        said.push_str(" · ");
        match after {
            Some(after) => said.push_str(after.tr(ru)),
            None => said.push_str(&crate::consistency::lap_time(self.time_ms)),
        }
        said
    }

    /// Whether there is nothing wrong with it.
    pub fn is_good(&self) -> bool {
        self.fault.is_none() && self.stored != Stored::Failed
    }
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
    /// Whole laps driven in this car here.
    pub laps: usize,
    pub lessons: Lessons,
    pub helped: Option<Helped>,
    pub keeps: Keeps,
    pub last: Option<LapNote>,
    given: Option<Given>,
    /// Counts up whenever anything but the glance changed — see
    /// [`FirstHour::show_in`].
    revision: u64,
    /// The car and circuit all of it is about.
    about: (String, String),
}

impl FirstHour {
    pub fn new(keeps: Keeps) -> Self {
        Self {
            keeps,
            ..Self::default()
        }
    }

    /// Take in a reading. Every tick: it copies a few numbers.
    pub fn tick(&mut self, reading: &Reading, engineer: &Engineer, config: &AppConfig) {
        let fixed = &reading.fixed;
        if self.about.0 != fixed.car_model || self.about.1 != fixed.track {
            *self = Self {
                about: (fixed.car_model.clone(), fixed.track.clone()),
                keeps: self.keeps,
                revision: self.revision + 1,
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

    /// Bring a front end's copy up to date. The sentences change once a lap
    /// and are copied once a lap.
    pub fn show_in(&self, shown: &mut Self) {
        if shown.revision != self.revision {
            shown.clone_from(self);
            return;
        }
        shown.tyres = self.tyres;
        shown.fuel_laps = self.fuel_laps;
        shown.fuel_low = self.fuel_low;
        shown.keeps = self.keeps;
    }

    /// Start again, with nothing driven: somebody else's session, or back.
    pub fn restart(&mut self, keeps: Keeps) {
        *self = Self {
            keeps,
            revision: self.revision + 1,
            ..Self::default()
        };
    }

    /// Take in a finished lap, the last of `laps`: note whether it was kept,
    /// answer the last advice, and give the next. It walks laps, so not on a
    /// drawing thread.
    pub fn lap_finished(
        &mut self,
        laps: &[LapData],
        stored: Stored,
        focus: Option<&Focus>,
        corners: &[Corner],
        repeatable: Option<&Repeatability>,
        config: &AppConfig,
    ) {
        let Some(last) = laps.last() else {
            return;
        };
        self.revision += 1;
        self.last = Some(LapNote::of(last, stored));
        self.lessons = lessons(laps, focus, corners, repeatable, config);
        self.helped = None;
        if !whole(last) {
            return;
        }
        self.laps += 1;
        let ru = config.language == crate::config::Language::Russian;
        let car = crate::debrief::debrief(last, config);
        // A spin is no answer to anything, and no lap to measure from.
        if focus.is_some_and(|focus| focus.lost_ms >= NOT_DRIVEN_MS) {
            return;
        }
        if let Some(given) = &mut self.given {
            given.laps += 1;
            self.helped = given.answer(last, &car, ru);
        }

        let Some(lesson) = &self.lessons.last_lap else {
            return;
        };
        let next = match lesson.place.filter(|_| lesson.cost_ms.is_some()) {
            Some(place) => place
                .time_ms(last)
                .map(|then_ms| About::Corner(place, then_ms)),
            None => car
                .iter()
                .find(|one| one.message == lesson.headline)
                .map(|one| About::Car(Said::from(one))),
        };
        // The same corner again keeps the lap it was first measured on, for
        // as long as the coach stays on it.
        let still = match (&self.given, &next) {
            (Some(given), Some(next)) if given.laps < FOLLOWED_LAPS => match (&given.about, next) {
                (About::Corner(a, _), About::Corner(b, _)) => (a.apex - b.apex).abs() < 0.015,
                (About::Car(a), About::Car(b)) => a.same_thing_as(b),
                _ => false,
            },
            // Nothing new to say: the last advice is still the one to answer.
            (Some(given), None) => given.laps < FOLLOWED_LAPS,
            _ => false,
        };
        if !still {
            self.given = next.map(|about| Given { about, laps: 0 });
        }
    }
}

/// How many laps one piece of advice is followed for.
const FOLLOWED_LAPS: usize = 5;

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
    /// The game needs a file of ours in its folder, and it is not there or is
    /// another version's.
    pub file_missing: bool,
    /// Another game of ours is up, and the chosen one is not: its name.
    pub another: Option<&'a str>,
    /// The game is up and publishes nothing, which one of its own options
    /// decides.
    pub kept_to_itself: bool,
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
    /// Not the chosen one, and running.
    Another(String),
    BridgeMissing,
    BridgeTooOld,
    PluginMissing(String),
    FileMissing(String),
    KeptToItself(String),
    /// Running, and no car in it yet.
    NoCar,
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
        // Before anything about the chosen game: a driver sitting in another
        // one has nothing to put right in this one.
        if let Some(another) = facts.another.filter(|_| !facts.running) {
            return Standing::Another(another.to_string());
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
        if facts.file_missing {
            return Standing::FileMissing(game.to_string());
        }
        match facts.running {
            false => Standing::NotRunning(game.to_string()),
            true if facts.kept_to_itself => Standing::KeptToItself(game.to_string()),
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
            Standing::Another(game) => {
                return Some((
                    tr_fmt("{0} is running", ru, &[game]),
                    "This program is set to another game: switch to see the numbers of this one."
                        .tr(ru)
                        .to_string(),
                ));
            }
            Standing::KeptToItself(game) => {
                return Some((
                    tr_fmt("{0} is running and sends no numbers yet", ru, &[game]),
                    "If it stays like this, open Options, System in the game, set Use Shared Memory to Project CARS 2 and save."
                        .tr(ru)
                        .to_string(),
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
            Standing::FileMissing(game) => {
                return Some((
                    tr_fmt("{0} needs one file of ours", ru, &[game]),
                    "Press SET UP EVERYTHING on the start screen, then restart the game."
                        .tr(ru)
                        .to_string(),
                ));
            }
            Standing::NoCar => ("The game is running", "Take a car on track."),
        };
        Some((title.tr(ru).to_string(), next.tr(ru).to_string()))
    }

    /// Whether the next step is on the program's own start screen.
    pub fn fixed_on_the_start_screen(&self) -> bool {
        matches!(
            self,
            Standing::NoGame
                | Standing::BridgeMissing
                | Standing::BridgeTooOld
                | Standing::PluginMissing(_)
                | Standing::FileMissing(_)
        )
    }
}

#[cfg(test)]
mod tests;
