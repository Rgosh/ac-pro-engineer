//! The whole race: how many stops, on which laps, with how much fuel.
//!
//! [`crate::stint`] answers "how is this stint going"; this answers the
//! question before and after it: how the race is divided. The same arithmetic
//! runs before the start, from what the driver types and the laps driven so
//! far, and during the race, from what is in the tank at the line.
//!
//! * [`facts`] collects what is known, and **where each number is from**. A
//!   pit lane loss nobody measured is an assumption and is drawn as one.
//! * [`solve`] is the arithmetic: no game, no clock, no file.
//! * [`live`] follows a race lap by lap and says when the plan stops holding.
//! * [`say`] is every sentence, in English with its Russian in the dictionary.
//! * [`store`] is what the driver typed, kept in a file of its own so that
//!   neither front end's settings page can write an old copy over it.
//!
//! # What is deliberately left out
//!
//! * **A price on fuel weight.** A car is slower heavy, by a figure that
//!   differs per car and circuit and that nobody has measured here — the
//!   reason [`crate::stint`] gives for not correcting its trend. So every
//!   stop fills to the finish or to the brim: the litres added over a race
//!   are the same either way, and a full tank keeps the next window widest.
//! * **Other cars.** Where a stop rejoins is not known here. The seam for it
//!   is [`solve::cost_of_stopping`], the price in seconds of stopping on a
//!   given lap, which is what a gap to another car has to be compared with.
//! * **The leader.** A race to a clock ends when the leader crosses the line
//!   after time; this counts the driver's own laps, and a lapped car drives
//!   fewer than it says, never more.

pub mod facts;
pub mod live;
pub mod say;
pub mod solve;
pub mod store;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

/// No race is planned past this many laps. A day at Le Mans is under four
/// hundred; a number beyond this is a typing mistake or a broken page.
pub const MOST_LAPS: u32 = 3_000;
/// Nor past this long, in minutes: two days.
pub const LONGEST_MINUTES: f64 = 2_880.0;

/// Seconds lost to the pit lane itself, when nobody has said. **An
/// assumption**: a round figure, not a measurement of any circuit.
pub const ASSUMED_PIT_LOSS_S: f64 = 25.0;
/// Litres a second. An assumption as well.
pub const ASSUMED_REFUEL_L_PER_S: f64 = 2.0;
/// Seconds to change four tyres. An assumption as well.
pub const ASSUMED_TYRE_CHANGE_S: f64 = 20.0;
/// How much more fuel the safest plan allows for when too few laps have been
/// driven to know how much a lap varies. An assumption as well.
pub const ASSUMED_FUEL_SPREAD: f64 = 0.05;

/// Where a number is from. Drawn beside it, always.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The game publishes it.
    Game,
    /// Worked out from this many laps the driver drove.
    Driven(u32),
    /// The driver typed it into the plan.
    Typed,
    /// From the program's settings.
    Settings,
    /// Nobody measured it and nobody typed it.
    Assumed,
}

/// A number and where it is from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Known {
    pub value: f64,
    pub from: Source,
}

impl Known {
    pub fn new(value: f64, from: Source) -> Self {
        Self { value, from }
    }
}

/// How long the race is — or, once it is running, how much of it is left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    Laps(u32),
    /// To a clock: the lap on which it runs out is finished, and with
    /// `extra_lap` one more is driven.
    Time {
        seconds: f64,
        extra_lap: bool,
    },
}

/// What the driver typed. Every field absent means "take it from the game or
/// the laps, or assume it and say so".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Typed {
    pub race_laps: Option<u32>,
    pub race_minutes: Option<f64>,
    /// One more lap after the lap the clock runs out on.
    pub extra_lap: bool,
    pub tank_l: Option<f64>,
    pub fuel_per_lap_l: Option<f64>,
    pub lap_time_s: Option<f64>,
    /// What the pit lane costs against staying out, without the service.
    pub pit_loss_s: Option<f64>,
    pub refuel_l_per_s: Option<f64>,
    pub tyre_change_s: Option<f64>,
    /// Fuel and tyres at the same time, rather than one after the other.
    pub together: bool,
    /// Whether the race allows fuel to be added at all.
    pub refuelling: bool,
    pub mandatory_stops: u32,
    /// The longest one stint may last, in minutes.
    pub max_stint_min: Option<f64>,
    /// Tread left at which a tyre has to be off the car, in percent.
    pub min_tyre_pct: Option<f64>,
    /// The plan the driver chose to follow. **Nothing is said on the radio
    /// until there is one**: a call to box from a plan nobody asked for, on a
    /// pit loss nobody measured, is noise.
    pub follow: Option<Kind>,
}

impl Default for Typed {
    fn default() -> Self {
        Self {
            race_laps: None,
            race_minutes: None,
            extra_lap: false,
            tank_l: None,
            fuel_per_lap_l: None,
            lap_time_s: None,
            pit_loss_s: None,
            refuel_l_per_s: None,
            tyre_change_s: None,
            together: false,
            refuelling: true,
            mandatory_stops: 0,
            max_stint_min: None,
            min_tyre_pct: None,
            follow: None,
        }
    }
}

impl Typed {
    /// Numbers a file or a text field cannot be trusted with. Out of range is
    /// *absent*, not the nearest value: a tank of -5 litres clamped to one
    /// would be planned with.
    pub fn sane(mut self) -> Self {
        fn within(value: &mut Option<f64>, low: f64, high: f64) {
            *value = value.filter(|v| v.is_finite() && (low..=high).contains(v));
        }
        self.race_laps = self.race_laps.filter(|n| (1..=MOST_LAPS).contains(n));
        within(&mut self.race_minutes, 1.0, LONGEST_MINUTES);
        within(&mut self.tank_l, 1.0, 1_000.0);
        within(&mut self.fuel_per_lap_l, 0.01, 200.0);
        within(&mut self.lap_time_s, 10.0, 3_600.0);
        within(&mut self.pit_loss_s, 0.0, 600.0);
        within(&mut self.refuel_l_per_s, 0.05, 100.0);
        within(&mut self.tyre_change_s, 0.0, 600.0);
        within(&mut self.max_stint_min, 1.0, LONGEST_MINUTES);
        within(&mut self.min_tyre_pct, 0.0, 99.0);
        self.mandatory_stops = self.mandatory_stops.min(50);
        self
    }
}

/// Which question a plan answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Fewest,
    Fastest,
    /// Worked out with more fuel a lap and less tyre life than measured.
    Safest,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Fastest, Kind::Fewest, Kind::Safest];
}

/// Why a stop cannot be earlier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Earliest {
    /// Nothing prevents the very next lap.
    NextLap,
    /// Stopping sooner, the stints left could not cover the rest on fuel.
    Fuel,
    Tyres,
    StintTime,
}

/// Why a stop cannot be later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Latest {
    Fuel,
    Tyres,
    StintTime,
    /// Nothing runs out: the stops left still have to fit before the finish.
    Finish,
}

/// The laps a stop may be made at the end of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub earliest: u32,
    pub earliest_why: Earliest,
    pub latest: u32,
    pub latest_why: Latest,
}

/// One stop, at the end of `lap`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    pub lap: u32,
    pub add_l: f64,
    /// In the tank as the car leaves.
    pub leave_with_l: f64,
    pub tyres: bool,
    /// The whole stop: the lane and the service.
    pub seconds: f64,
    pub window: Window,
}

/// From the end of lap `from` to the end of lap `to`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stint {
    pub from: u32,
    pub to: u32,
    pub seconds: f64,
    /// Fuel left at the end of it.
    pub fuel_left_l: f64,
}

impl Stint {
    pub fn laps(&self) -> u32 {
        self.to.saturating_sub(self.from)
    }
}

/// One way to drive the race.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub kind: Kind,
    /// In the tank at the start, or now in a race already running.
    pub fuel_l: f64,
    /// The lap the plan starts from: 0 before the race.
    pub from_lap: u32,
    /// The lap it finishes on.
    pub laps: u32,
    pub stops: Vec<Stop>,
    pub stints: Vec<Stint>,
    /// From where it starts to the flag, stops included.
    pub total_s: f64,
    /// Fuel a lap it was worked out with.
    pub burn_l: f64,
    /// Above this much a lap it needs another stop. `None` when fuel is not
    /// what decides how many there are.
    pub burn_limit_l: Option<f64>,
    /// The clock runs out so close to the line that one lap more or fewer is
    /// as likely.
    pub borderline: bool,
}

impl Plan {
    /// Whether the two are one race to the driver: the same laps, the same
    /// stops on them, and the same fuel to a litre.
    pub fn drives_like(&self, other: &Self) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 0.5;
        self.laps == other.laps
            && near(self.fuel_l, other.fuel_l)
            && self.stops.len() == other.stops.len()
            && self.stops.iter().zip(&other.stops).all(|(one, two)| {
                one.lap == two.lap
                    && one.tyres == two.tyres
                    && near(one.leave_with_l, two.leave_with_l)
            })
    }

    /// The tank from here to the flag, corner by corner: the lap and the
    /// litres, twice at a stop — as the car comes in and as it leaves.
    ///
    /// `stops` are this plan's own, or what [`live::Live::ahead`] makes of
    /// them once a race is running.
    pub fn fuel_line(&self, stops: &[Stop]) -> Vec<(u32, f64)> {
        let mut line = Vec::with_capacity(stops.len() * 2 + 2);
        let (mut lap, mut litres) = (self.from_lap, self.fuel_l);
        line.push((lap, litres));
        for stop in stops {
            litres -= self.burn_l * f64::from(stop.lap.saturating_sub(lap));
            line.push((stop.lap, litres.max(0.0)));
            (lap, litres) = (stop.lap, stop.leave_with_l);
            line.push((lap, litres));
        }
        litres -= self.burn_l * f64::from(self.laps.saturating_sub(lap));
        line.push((self.laps, litres.max(0.0)));
        line
    }
}

/// Why there is no plan. Every one of these is a sentence in [`say`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cannot {
    NoLength,
    NoFuelPerLap,
    NoLapTime,
    NoTank,
    /// A number that is not one: negative, infinite, or beyond any race.
    BadNumber(&'static str),
    TooLong,
    /// One lap needs more than the tank holds.
    LapNeedsMoreThanTheTank,
    /// The race cannot be fuelled from one tank and refuelling is not allowed.
    NoRefuelling {
        needed_l: f64,
        tank_l: f64,
    },
    TyresDoNotLastALap,
    StintShorterThanALap,
    TooManyMandatoryStops,
    /// Each number is possible and together they are not.
    NothingFits,
    /// The race is over, or on its last lap.
    Over,
}

/// How far a plan can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sure {
    Low,
    Fair,
    Good,
}

/// One thing that makes it less sure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Doubt {
    FuelFromFewLaps(u32),
    /// The litres are the game's own or typed, not measured over laps here.
    FuelNotMeasured,
    PaceFromFewLaps(u32),
    PaceNotMeasured,
    /// Fuel a lap varies by this share, 0 to 1.
    FuelVaries(f64),
    PitLossAssumed,
    RefuelAssumed,
    TyreChangeAssumed,
    TyresNotMeasured,
    /// Wear is measured, and nobody has said at how much of it a tyre is
    /// changed in this game.
    TyreLimitNotKnown,
    PaceLossNotMeasured,
    Borderline,
    JoinedLate,
}

/// What would make another plan the right one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// More than this a lap and the fastest plan needs one more stop.
    FuelAbove { litres: f64, stops: u32 },
    /// A stop costing more than this makes fewer stops the faster race.
    StopDearer { seconds: f64, stops: u32 },
    /// A stop costing less than this makes one more stop the faster race.
    StopCheaper { seconds: f64, stops: u32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Confidence {
    pub sure: Sure,
    pub doubts: Vec<Doubt>,
    pub changes: Vec<Change>,
}

/// The plans side by side, and how far to trust them.
#[derive(Debug, Clone, PartialEq)]
pub struct Plans {
    /// Fastest, fewest stops, safest. The last is left out when the worse
    /// figures it is worked out with allow no plan at all.
    pub plans: Vec<Plan>,
    pub confidence: Confidence,
}

/// What a plan costs against the quickest one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Behind {
    /// The same stops, or the same time to a second.
    Nothing,
    Seconds(f64),
    /// In a race to a clock a slower plan may drive fewer laps, and then the
    /// seconds to the flag are of two different races and say nothing.
    Laps(u32),
}

impl Plans {
    /// What `plan` costs against the quickest. **By laps first**: a race to a
    /// clock is won by going further and not by finishing sooner.
    pub fn behind(&self, plan: &Plan) -> Behind {
        let Some(quickest) = self.of(Kind::Fastest) else {
            return Behind::Nothing;
        };
        if plan.laps != quickest.laps {
            return Behind::Laps(quickest.laps.abs_diff(plan.laps));
        }
        let seconds = plan.total_s - quickest.total_s;
        match seconds >= 0.5 {
            true => Behind::Seconds(seconds),
            false => Behind::Nothing,
        }
    }

    /// The plans a driver could tell apart, the quickest first. The fewest
    /// stops and the safest are often the quickest one over again, and three
    /// lines saying one thing are not a choice.
    pub fn apart(&self) -> Vec<&Plan> {
        let mut out: Vec<&Plan> = Vec::with_capacity(self.plans.len());
        for plan in &self.plans {
            if !out.iter().any(|one| one.drives_like(plan)) {
                out.push(plan);
            }
        }
        out
    }

    pub fn of(&self, kind: Kind) -> Option<&Plan> {
        self.plans.iter().find(|plan| plan.kind == kind)
    }

    /// The plan followed, or the fastest while none is chosen.
    pub fn followed(&self, kind: Option<Kind>) -> Option<&Plan> {
        self.of(kind.unwrap_or(Kind::Fastest))
            .or_else(|| self.plans.first())
    }
}
