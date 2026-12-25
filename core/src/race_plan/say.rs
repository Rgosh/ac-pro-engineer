//! Every sentence about the race plan, once, for every front end.
//!
//! The English is here and the Russian is in `data/locales/ru.json`, as
//! everywhere; what is new is only that the window's own captions are here
//! too, in [`WORDS`], because the window has no dictionary and the plan has
//! to read as one thing in one language.

use super::live::{Call, Live, Verdict};
use super::solve::{Cost, Saving};
use super::{Cannot, Change, Confidence, Doubt, Earliest, Kind, Latest, Plan, Source, Stop, Sure};
use crate::i18n::{Translate, tr_fmt};

fn litres(value: f64) -> String {
    format!("{value:.1}")
}

/// Whether the figure for the fuel to add would be more than "0.0": a stop
/// for tyres alone is said as one, not as a hose for nothing.
fn fuelled(add_l: f64) -> bool {
    add_l >= 0.05
}

fn fine(value: f64) -> String {
    format!("{value:.2}")
}

/// Captions and short words the front ends draw.
///
/// A list, so that a test can insist every one of them has its Russian: a
/// missing entry falls back to English without a sound.
pub const WORDS: &[&str] = &[
    "RACE PLAN",
    "THE RACE",
    "THE CAR",
    "THE STOP",
    "THE RULES",
    "Laps in the race",
    "Minutes in the race",
    "One more lap after time",
    "Tank, L",
    "Fuel per lap, L",
    "Lap on fresh tyres, s",
    "Pace lost per lap, s",
    "Tyre wear per lap, %",
    "Change tyres at, % left",
    "Pit lane loss, s",
    "Refuelling, L/s",
    "Tyre change, s",
    "Fuel and tyres together",
    "Refuelling allowed",
    "Mandatory stops",
    "Longest stint, min",
    "Fuel kept in hand, L",
    "PLANS SIDE BY SIDE",
    "Stops",
    "Time to the flag",
    "Laps",
    "Start with",
    "In the tank",
    "FOLLOW",
    "FOLLOWING",
    "The radio calls the stops of the plan you follow. Until you pick one, it says nothing.",
    "THE FOLLOWED PLAN, STOP BY STOP",
    "THE FASTEST PLAN, STOP BY STOP",
    "Same as the fastest",
    "HOW SURE THIS IS",
    "What would change it",
    "IN THE RACE",
    "Not in a race yet. Once it starts, the plan is worked out again every lap.",
    "No stop: one tank and one set of tyres reach the flag.",
    "not measured",
    "not known: type it",
    "no limit",
    "This cannot be right, so it is not used.",
    "In use",
    "Not kept for the next start:",
    "stop",
    "window",
    "THE NUMBERS IT RESTS ON",
    "Leave a field empty to use what the game or your laps say.",
    "Type the race into RG Pro Engineer's STRATEGY, or into race_plan.json.",
    "lap",
    "L",
];

/// One of [`WORDS`], in the screen's language.
pub fn word(text: &'static str, ru: bool) -> &'static str {
    debug_assert!(WORDS.contains(&text), "{text:?} is not in WORDS");
    crate::i18n::translate(text, ru)
}

impl Kind {
    pub fn name(self, ru: bool) -> &'static str {
        crate::i18n::translate(
            match self {
                Kind::Fewest => "FEWEST STOPS",
                Kind::Fastest => "FASTEST",
                Kind::Safest => "SAFEST",
            },
            ru,
        )
    }

    /// What this plan is for, in one line.
    pub fn why(self, ru: bool) -> &'static str {
        crate::i18n::translate(
            match self {
                Kind::Fewest => "The fewest visits to the pits that reach the flag.",
                Kind::Fastest => "The least time to the flag, stops included.",
                Kind::Safest => "Allows for thirstier laps and tyres that go sooner than measured.",
            },
            ru,
        )
    }
}

impl Source {
    pub fn say(self, ru: bool) -> String {
        match self {
            Source::Game => "from the game".tr(ru).to_string(),
            Source::Driven(laps) => tr_fmt("measured, laps: {0}", ru, &[&laps.to_string()]),
            Source::Typed => "typed by you".tr(ru).to_string(),
            Source::Settings => "from the settings".tr(ru).to_string(),
            Source::Assumed => "ASSUMED, not measured".tr(ru).to_string(),
        }
    }
}

impl Source {
    /// The same in a word, for a column beside the number.
    pub fn brief(self, ru: bool) -> String {
        match self {
            Source::Game => "the game".tr(ru).to_string(),
            Source::Driven(laps) => tr_fmt("your laps: {0}", ru, &[&laps.to_string()]),
            Source::Typed => "you".tr(ru).to_string(),
            Source::Settings => "settings".tr(ru).to_string(),
            Source::Assumed => "assumed".tr(ru).to_string(),
        }
    }
}

impl Cannot {
    /// What has to be answered first, as a question or as few words.
    pub fn ask(&self, ru: bool) -> &'static str {
        crate::i18n::translate(
            match self {
                Cannot::NoLength => "How long is the race?",
                Cannot::NoFuelPerLap => "How much fuel does a lap use?",
                Cannot::NoLapTime => "How long is a lap?",
                Cannot::NoTank => "How big is the tank?",
                Cannot::Over => "The race is over",
                _ => "This race cannot be driven on these numbers",
            },
            ru,
        )
    }

    /// The whole sentence, from "cannot plan because".
    pub fn say(&self, ru: bool) -> String {
        let why = match self {
            Cannot::NoLength => "the race length is not known: type its laps or its minutes"
                .tr(ru)
                .to_string(),
            Cannot::NoFuelPerLap => "nobody knows the fuel a lap uses yet: drive a full lap, or \
                                     type it"
                .tr(ru)
                .to_string(),
            Cannot::NoLapTime => "there is no valid lap yet: drive one, or type a lap time"
                .tr(ru)
                .to_string(),
            Cannot::NoTank => "this game does not say how big the tank is: type it"
                .tr(ru)
                .to_string(),
            Cannot::BadNumber(what) => tr_fmt("one number makes no sense: {0}", ru, &[what.tr(ru)]),
            Cannot::TooLong => "the race is longer than any race: check its length"
                .tr(ru)
                .to_string(),
            Cannot::LapNeedsMoreThanTheTank => {
                "one lap and the fuel kept in hand need more than the tank holds"
                    .tr(ru)
                    .to_string()
            }
            Cannot::NoRefuelling { needed_l, tank_l } => tr_fmt(
                "refuelling is not allowed and the race needs {0} L, with {1} L to start from",
                ru,
                &[&litres(*needed_l), &litres(*tank_l)],
            ),
            Cannot::TyresDoNotLastALap => "at this wear a set of tyres does not last one lap"
                .tr(ru)
                .to_string(),
            Cannot::StintShorterThanALap => "the longest stint allowed is shorter than one lap"
                .tr(ru)
                .to_string(),
            Cannot::TooManyMandatoryStops => {
                "there are more mandatory stops than laps to make them on"
                    .tr(ru)
                    .to_string()
            }
            Cannot::NothingFits => "no division of the race fits all of these numbers at once"
                .tr(ru)
                .to_string(),
            Cannot::Over => "there are no more laps to plan".tr(ru).to_string(),
        };
        tr_fmt("Cannot plan because {0}.", ru, &[&why])
    }
}

impl Earliest {
    pub fn say(self, ru: bool) -> &'static str {
        crate::i18n::translate(
            match self {
                Earliest::NextLap => "it can be made straight away",
                Earliest::Fuel => "any earlier and a full tank does not cover the rest",
                Earliest::Tyres => "any earlier and the tyres do not cover the rest",
                Earliest::StintTime => "any earlier and the stints left run over the time allowed",
            },
            ru,
        )
    }
}

impl Latest {
    pub fn say(self, ru: bool) -> &'static str {
        crate::i18n::translate(
            match self {
                Latest::Fuel => "the fuel ends",
                Latest::Tyres => "the tyres end",
                Latest::StintTime => "the longest stint ends",
                Latest::Finish => "the finish is next",
            },
            ru,
        )
    }
}

impl Sure {
    pub fn say(self, ru: bool) -> &'static str {
        crate::i18n::translate(
            match self {
                Sure::Low => "A rough plan",
                Sure::Fair => "A fair plan",
                Sure::Good => "A sure plan",
            },
            ru,
        )
    }
}

impl Doubt {
    pub fn say(&self, ru: bool) -> String {
        match self {
            Doubt::FuelFromFewLaps(laps) => tr_fmt(
                "the fuel a lap uses is known from few laps: {0}",
                ru,
                &[&laps.to_string()],
            ),
            Doubt::FuelNotMeasured => "the fuel a lap uses was not measured over your laps"
                .tr(ru)
                .to_string(),
            Doubt::PaceFromFewLaps(laps) => tr_fmt(
                "the pace is known from few laps: {0}",
                ru,
                &[&laps.to_string()],
            ),
            Doubt::PaceNotMeasured => "the lap time was typed, not driven".tr(ru).to_string(),
            Doubt::FuelVaries(share) => tr_fmt(
                "the fuel a lap uses varies by {0} %",
                ru,
                &[&format!("{:.0}", share * 100.0)],
            ),
            Doubt::PitLossAssumed => "the pit lane loss is assumed: type the one for this circuit"
                .tr(ru)
                .to_string(),
            Doubt::RefuelAssumed => "the refuelling rate is assumed".tr(ru).to_string(),
            Doubt::TyreChangeAssumed => "the tyre change time is assumed".tr(ru).to_string(),
            Doubt::TyresNotMeasured => "tyre wear is not measured, so no stop is made for it"
                .tr(ru)
                .to_string(),
            Doubt::TyreLimitNotKnown => "nobody has said at how much tread left to change tyres \
                                         in this game, so no stop is made for them"
                .tr(ru)
                .to_string(),
            Doubt::PaceLossNotMeasured => "too few laps in a row to say how the pace falls, so \
                                           it is planned as steady"
                .tr(ru)
                .to_string(),
            Doubt::Borderline => "the clock runs out close to the line: it may be one lap more \
                                  or fewer"
                .tr(ru)
                .to_string(),
            Doubt::JoinedLate => "the race was joined part way: earlier stops are not known"
                .tr(ru)
                .to_string(),
        }
    }
}

impl Change {
    pub fn say(&self, ru: bool) -> String {
        match self {
            Change::FuelAbove { litres, stops } => tr_fmt(
                "Above {0} L a lap it takes more stops: {1}.",
                ru,
                &[&fine(*litres), &stops.to_string()],
            ),
            Change::StopDearer { seconds, stops } => tr_fmt(
                "If the pit lane costs more than {0} s, fewer stops are faster: {1}.",
                ru,
                &[&format!("{seconds:.0}"), &stops.to_string()],
            ),
            Change::StopCheaper { seconds, stops } => tr_fmt(
                "If the pit lane costs less than {0} s, more stops are faster: {1}.",
                ru,
                &[&format!("{seconds:.0}"), &stops.to_string()],
            ),
        }
    }
}

impl Confidence {
    /// "A fair plan: the pit lane loss is assumed; …"
    pub fn say(&self, ru: bool) -> String {
        if self.doubts.is_empty() {
            return format!("{}.", self.sure.say(ru));
        }
        let doubts: Vec<String> = self.doubts.iter().map(|doubt| doubt.say(ru)).collect();
        format!("{}: {}.", self.sure.say(ru), doubts.join("; "))
    }
}

/// The first letter as a sentence starts.
fn capital(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

impl Plan {
    /// The plan in one line: how many stops, and on which laps.
    pub fn headline(&self, ru: bool) -> String {
        let lap = |at: usize| {
            let stop = self.stops.get(at);
            stop.map_or_else(String::new, |stop| stop.lap.to_string())
        };
        match self.stops.len() {
            0 => "No stop: drive to the flag".tr(ru).to_string(),
            1 => tr_fmt("Stop once, at the end of lap {0}", ru, &[&lap(0)]),
            2 => tr_fmt("Stop twice, on laps {0} and {1}", ru, &[&lap(0), &lap(1)]),
            many => tr_fmt(
                "Stops: {0}, the first on lap {1}",
                ru,
                &[&many.to_string(), &lap(0)],
            ),
        }
    }

    /// What to do before the start and at the first stop.
    pub fn how(&self, ru: bool) -> String {
        let start = tr_fmt("Start with {0} L.", ru, &[&litres(self.fuel_l)]);
        match (self.stops.first(), self.stops.len()) {
            (None, _) => start,
            (Some(stop), 1) => format!(
                "{start} {}",
                tr_fmt("At the stop: {0}.", ru, &[&stop.work(ru)])
            ),
            (Some(stop), _) => format!(
                "{start} {}",
                tr_fmt("At the first stop: {0}.", ru, &[&stop.work(ru)])
            ),
        }
    }
}

impl Live {
    /// What happens next, in one line.
    pub fn headline(&self, ru: bool) -> String {
        match (self.next, self.laps_to_stop()) {
            (Some(_), Some(0 | 1)) => "Box at the end of this lap".tr(ru).to_string(),
            (Some(stop), _) => tr_fmt("Box at the end of lap {0}", ru, &[&stop.lap.to_string()]),
            (None, _) if self.stops_done == 0 => "No stop: drive to the flag".tr(ru).to_string(),
            (None, _) => "No more stops: drive to the flag".tr(ru).to_string(),
        }
    }

    /// What to do there, and which other laps would do as well.
    pub fn how(&self, ru: bool) -> Option<String> {
        let stop = self.next?;
        let work = capital(&stop.work(ru));
        let (from, to) = (stop.window.earliest, stop.window.latest);
        let from = from.max(self.laps_done + 1);
        Some(match from >= to {
            true => tr_fmt("{0}. It cannot wait for another lap.", ru, &[&work]),
            false => tr_fmt(
                "{0}. Any lap from {1} to {2} will do.",
                ru,
                &[&work, &from.to_string(), &to.to_string()],
            ),
        })
    }
}

impl Stop {
    /// "add 61.0 L, new tyres"
    pub fn work(&self, ru: bool) -> String {
        tr_fmt(
            match (fuelled(self.add_l), self.tyres) {
                (true, true) => "add {0} L, new tyres",
                (true, false) => "add {0} L, keep the tyres",
                (false, true) => "new tyres, no fuel",
                (false, false) => "through the pits, no fuel and no tyres",
            },
            ru,
            &[&litres(self.add_l)],
        )
    }

    /// "Lap 24: add 61.0 L, new tyres, 55 s"
    pub fn say(&self, ru: bool) -> String {
        tr_fmt(
            match (fuelled(self.add_l), self.tyres) {
                (true, true) => "Lap {0}: add {1} L, new tyres, {2} s",
                (true, false) => "Lap {0}: add {1} L, keep the tyres, {2} s",
                (false, true) => "Lap {0}: no fuel, new tyres, {2} s",
                (false, false) => "Lap {0}: through the pits, no fuel and no tyres, {2} s",
            },
            ru,
            &[
                &self.lap.to_string(),
                &litres(self.add_l),
                &format!("{:.0}", self.seconds),
            ],
        )
    }

    /// The window, and the reason at each end of it.
    pub fn say_window(&self, ru: bool) -> String {
        tr_fmt(
            "Window: laps {0} to {1}. From lap {0}: {2}. By lap {1}: {3}.",
            ru,
            &[
                &self.window.earliest.to_string(),
                &self.window.latest.to_string(),
                self.window.earliest_why.say(ru),
                self.window.latest_why.say(ru),
            ],
        )
    }
}

impl Verdict {
    pub fn say(&self, ru: bool) -> String {
        match self {
            Verdict::NotRacing => word(
                "Not in a race yet. Once it starts, the plan is worked out again every lap.",
                ru,
            )
            .to_string(),
            Verdict::Holds => "The plan holds.".tr(ru).to_string(),
            Verdict::MoreFuel { planned, now } => tr_fmt(
                "More fuel than planned: {0} L a lap against {1}. The stops still cover it.",
                ru,
                &[&fine(*now), &fine(*planned)],
            ),
            Verdict::TyresGoing { planned, now } => tr_fmt(
                "The tyres go sooner than planned: {0} s a lap against {1}.",
                ru,
                &[&fine(*now), &fine(*planned)],
            ),
            Verdict::AnotherStop { planned, needed } => tr_fmt(
                "The plan no longer holds: stops needed from here {0}, planned {1}.",
                ru,
                &[&needed.to_string(), &planned.to_string()],
            ),
            Verdict::Sooner {
                planned,
                latest,
                why,
            } => tr_fmt(
                "The plan no longer holds: stop by lap {0}, not {1}, because {2}.",
                ru,
                &[&latest.to_string(), &planned.to_string(), why.say(ru)],
            ),
        }
    }
}

impl Saving {
    pub fn say(&self, ru: bool) -> String {
        let saved = fine(self.per_lap_l);
        let share = format!("{:.0}", (self.share * 100.0).max(1.0));
        match (self.stops, self.share <= super::live::CAN_BE_SAVED) {
            (0, true) => tr_fmt(
                "Save {0} L a lap ({1} %) to reach the flag without stopping.",
                ru,
                &[&saved, &share],
            ),
            (stops, true) => tr_fmt(
                "Save {0} L a lap ({1} %) to make one stop fewer: {2}.",
                ru,
                &[&saved, &share, &stops.to_string()],
            ),
            (_, false) => tr_fmt(
                "One stop fewer would take {0} L a lap less ({1} %), more than lifting is likely to save.",
                ru,
                &[&saved, &share],
            ),
        }
    }
}

impl Cost {
    pub fn say(&self, ru: bool) -> String {
        if self.seconds < 0.5 {
            return "A stop at the end of this lap costs nothing against the plan."
                .tr(ru)
                .to_string();
        }
        let cost = format!("{:.0}", self.seconds);
        match self.pays_below_s {
            Some(lane) => tr_fmt(
                "A stop at the end of this lap costs {0} s more than the plan. Behind a safety \
                 car it pays if the pit lane costs under {1} s.",
                ru,
                &[&cost, &format!("{lane:.0}")],
            ),
            None => tr_fmt(
                "A stop at the end of this lap costs {0} s more than the plan, more than a \
                 safety car gives back.",
                ru,
                &[&cost],
            ),
        }
    }
}

impl Call {
    /// The number behind the call, under the subtitle.
    pub fn detail(&self, ru: bool) -> String {
        match self {
            Call::Box { lap, add_l, tyres } => tr_fmt(
                match (fuelled(*add_l), tyres) {
                    (true, true) => "lap {0}, add {1} L, new tyres",
                    (true, false) => "lap {0}, add {1} L, keep the tyres",
                    (false, true) => "lap {0}, no fuel, new tyres",
                    (false, false) => "lap {0}, no fuel and no tyres",
                },
                ru,
                &[&lap.to_string(), &litres(*add_l)],
            ),
            Call::WindowOpen { lap, latest } => tr_fmt(
                "planned on lap {0}, lap {1} at the latest",
                ru,
                &[&lap.to_string(), &latest.to_string()],
            ),
            Call::SaveFuel { per_lap_l, .. } => {
                tr_fmt("{0} L a lap less", ru, &[&fine(*per_lap_l)])
            }
        }
    }
}

/// A race's length on a clock: "1:02:45".
pub fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u64;
    match whole >= 3_600 {
        true => format!("{}:{:02}:{:02}", whole / 3_600, whole / 60 % 60, whole % 60),
        false => format!("{}:{:02}", whole / 60, whole % 60),
    }
}
