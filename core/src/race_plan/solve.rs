//! Dividing the race into stints. Arithmetic only.
//!
//! # The model, all of it
//!
//! A lap costs `base + loss x age of the tyres in laps`. A stop costs the
//! lane, and then the litres over the refuelling rate and the tyre change —
//! one after the other, or whichever is longer when the crew does both at
//! once. A stint is no longer than the fuel, the tread and the stint-time
//! rule allow. Nothing else is priced; the module above says what and why.
//!
//! # How it is solved
//!
//! For a number of stops and a number of tyre changes the quickest division
//! is the one that keeps the sets of tyres equally old, because every lap
//! costs more than the one before it on the same set. So each combination has
//! one answer, found by filling the sets level, and the combinations are few
//! enough to try. That is exact within the model, and a day-long race takes
//! milliseconds.
//!
//! A race to a clock has no number of laps until the stops are known and no
//! stops until the laps are. Each combination is therefore settled on its
//! own: laps give a time, the time gives laps, until the two agree.

use super::{
    Cannot, Change, Confidence, Doubt, Earliest, Kind, Latest, Length, MOST_LAPS, Plan, Plans,
    Stint, Stop, Sure, Window,
};

/// More stops than the fewest are worth trying up to this many: each costs a
/// whole pit lane, and past three more no tyre earns it back.
const MORE_STOPS: u32 = 3;
/// Up to this many stops every number of tyre changes is tried.
const LOOK_AT_ALL: u32 = 12;
/// No limit on a stint, as a number of laps that can still be added to.
const UNLIMITED: u32 = MOST_LAPS * 4;

/// Every number the arithmetic needs, checked by [`super::facts`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Model {
    /// Of the race from where it is planned: all of it, or what is left.
    pub length: Length,
    pub tank_l: f64,
    pub burn_l: f64,
    /// How much a lap's fuel varies, litres. `None` when too few laps say.
    pub spread_l: Option<f64>,
    /// Kept in the tank at the end of every stint.
    pub reserve_l: f64,
    /// A lap on new tyres.
    pub lap_s: f64,
    /// Seconds a lap the tyres lose. `None` when it was not measured, which
    /// plans as no loss and is said as a doubt.
    pub loss_s: Option<f64>,
    /// Percent of tread a lap, where the game publishes tread.
    pub wear_pct: Option<f64>,
    pub min_tyre_pct: f64,
    pub lane_s: f64,
    pub refuel_l_per_s: f64,
    pub tyre_change_s: f64,
    pub together: bool,
    pub refuelling: bool,
    pub mandatory: u32,
    pub max_stint_s: Option<f64>,
}

/// Where the car is in the race. The default is the grid.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Situation {
    pub laps_done: u32,
    /// In the tank at the last crossing of the line; `None` on the grid,
    /// where the plan says how much to start with.
    pub fuel_l: Option<f64>,
    /// Laps on the tyres fitted.
    pub tyre_age: u32,
    /// Tread on the most worn of them, percent.
    pub tread_pct: Option<f64>,
    /// How long this stint has run.
    pub stint_s: f64,
    pub stops_done: u32,
}

/// The longest stints possible, in laps, by what ends them.
#[derive(Debug, Clone, Copy)]
struct Limits {
    fuel_now: u32,
    fuel_full: u32,
    tyres_now: u32,
    tyres_new: u32,
    time_now: u32,
    time_new: u32,
}

impl Limits {
    fn first(&self) -> u32 {
        self.fuel_now.min(self.time_now)
    }

    fn next(&self) -> u32 {
        self.fuel_full.min(self.time_new)
    }
}

/// Whole laps in `amount` at `each`. The nudge is for a tank that holds
/// exactly thirty laps and divides into 29.999999.
fn whole_laps(amount: f64, each: f64) -> u32 {
    if each <= 0.0 {
        return UNLIMITED;
    }
    ((amount / each + 1e-9).floor().max(0.0) as u32).min(UNLIMITED)
}

impl Model {
    /// Refuse a number that is not one before anything divides by it.
    pub fn check(&self) -> Result<(), Cannot> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let counted = |v: f64| v.is_finite() && v >= 0.0;
        for (name, good) in [
            ("tank", positive(self.tank_l)),
            ("fuel per lap", positive(self.burn_l)),
            ("fuel spread", self.spread_l.is_none_or(counted)),
            ("fuel reserve", counted(self.reserve_l)),
            ("lap time", positive(self.lap_s) && self.lap_s >= 5.0),
            ("pace loss", self.loss_s.is_none_or(counted)),
            ("tyre wear", self.wear_pct.is_none_or(counted)),
            ("tyre limit", counted(self.min_tyre_pct)),
            ("pit lane loss", counted(self.lane_s)),
            ("refuelling rate", positive(self.refuel_l_per_s)),
            ("tyre change", counted(self.tyre_change_s)),
            ("longest stint", self.max_stint_s.is_none_or(positive)),
        ] {
            if !good {
                return Err(Cannot::BadNumber(name));
            }
        }
        match self.length {
            Length::Laps(0) => Err(Cannot::Over),
            Length::Laps(n) if n > MOST_LAPS => Err(Cannot::TooLong),
            Length::Time { seconds, .. } if !seconds.is_finite() => {
                Err(Cannot::BadNumber("race length"))
            }
            Length::Time { seconds, .. } if seconds <= 0.0 => Err(Cannot::Over),
            Length::Time { seconds, .. } if seconds / self.lap_s > f64::from(MOST_LAPS) => {
                Err(Cannot::TooLong)
            }
            _ => Ok(()),
        }
    }

    fn loss(&self) -> f64 {
        self.loss_s.unwrap_or(0.0)
    }

    /// `laps` laps on tyres already `age` laps old.
    fn drive(&self, laps: u32, age: u32) -> f64 {
        let (n, age) = (f64::from(laps), f64::from(age));
        n * self.lap_s + self.loss() * (n * age + n * (n - 1.0).max(0.0) / 2.0)
    }

    fn service(&self, add_l: f64, tyres: bool) -> f64 {
        let fuel = add_l.max(0.0) / self.refuel_l_per_s;
        let change = if tyres { self.tyre_change_s } else { 0.0 };
        match self.together {
            true => fuel.max(change),
            false => fuel + change,
        }
    }

    /// Whole laps in `seconds`, on tyres `age` laps old.
    fn laps_in(&self, seconds: f64, age: u32) -> u32 {
        let mut laps = whole_laps(seconds, self.lap_s).min(MOST_LAPS);
        while laps > 0 && self.drive(laps, age) > seconds + 1e-6 {
            laps -= 1;
        }
        laps
    }

    fn limits(&self, at: &Situation) -> Result<Limits, Cannot> {
        // The lap in progress is driven whatever the numbers say, so the
        // first stint of a race already running is never under one lap.
        let running = u32::from(at.fuel_l.is_some());
        let fuel_full = whole_laps(self.tank_l - self.reserve_l, self.burn_l);
        if fuel_full == 0 {
            return Err(Cannot::LapNeedsMoreThanTheTank);
        }
        let fuel_now = match at.fuel_l {
            Some(litres) => whole_laps(litres - self.reserve_l, self.burn_l).max(running),
            None => fuel_full,
        };
        let (tyres_now, tyres_new) = match self.wear_pct {
            Some(wear) if wear > 0.0 => {
                let new = whole_laps(100.0 - self.min_tyre_pct, wear);
                if new == 0 {
                    return Err(Cannot::TyresDoNotLastALap);
                }
                let now = match at.tread_pct {
                    Some(tread) => whole_laps(tread - self.min_tyre_pct, wear),
                    None => new.saturating_sub(at.tyre_age),
                };
                (now.max(running), new)
            }
            _ => (UNLIMITED, UNLIMITED),
        };
        let (time_now, time_new) = match self.max_stint_s {
            Some(longest) => {
                let new = self.laps_in(longest, 0);
                if new == 0 {
                    return Err(Cannot::StintShorterThanALap);
                }
                (
                    self.laps_in(longest - at.stint_s, at.tyre_age).max(running),
                    new,
                )
            }
            None => (UNLIMITED, UNLIMITED),
        };
        Ok(Limits {
            fuel_now,
            fuel_full,
            tyres_now,
            tyres_new,
            time_now,
            time_new,
        })
    }
}

/// The fewest stops that cover `laps`.
fn fewest_stops(laps: u32, limits: &Limits) -> u32 {
    let first = limits.first().min(limits.tyres_now);
    let next = limits.next().min(limits.tyres_new).max(1);
    laps.saturating_sub(first).div_ceil(next)
}

/// Fill `sets` level: each starts at `age`, holds at least `least` and at
/// most `most`, and together they hold `total`. Keeping them equally old is
/// what makes the sum of an ever-dearer lap smallest.
fn level(sets: &[(u32, u32, u32)], total: u32) -> Option<Vec<u32>> {
    let least: u64 = sets.iter().map(|(_, least, _)| u64::from(*least)).sum();
    let most: u64 = sets.iter().map(|(_, _, most)| u64::from(*most)).sum();
    if sets.iter().any(|(_, least, most)| least > most)
        || u64::from(total) < least
        || u64::from(total) > most
    {
        return None;
    }
    let at = |line: u32| -> Vec<u32> {
        sets.iter()
            .map(|(age, least, most)| line.saturating_sub(*age).clamp(*least, *most))
            .collect()
    };
    let held = |line: u32| -> u64 { at(line).iter().map(|laps| u64::from(*laps)).sum() };
    let (mut low, mut high) = (0u32, UNLIMITED + MOST_LAPS);
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        match held(middle) <= u64::from(total) {
            true => low = middle,
            false => high = middle - 1,
        }
    }
    let mut laps = at(low);
    let above = at(low + 1);
    let mut left = u64::from(total) - held(low);
    for (mine, more) in laps.iter_mut().zip(above) {
        if left > 0 && more > *mine {
            *mine += 1;
            left -= 1;
        }
    }
    (left == 0).then_some(laps)
}

/// The laps of each stint, and whether the stop after it changes tyres.
type Shape = Vec<(u32, bool)>;

/// `stops` stops with `changes` tyre changes, the first set doing
/// `first_set` stints. `None` when it cannot cover `laps`.
fn shape(
    laps: u32,
    at: &Situation,
    limits: &Limits,
    stops: u32,
    changes: u32,
    first_set: u32,
) -> Option<Shape> {
    let rest = (stops + 1).checked_sub(first_set)?;
    if first_set == 0 || rest < changes || (changes == 0 && rest > 0) {
        return None;
    }
    let mut counts = vec![first_set];
    for set in 0..changes {
        counts.push(rest / changes + u32::from(set < rest % changes));
    }
    let cap = |stints: u32, first: u32| -> u32 {
        first
            .saturating_add((stints - 1).saturating_mul(limits.next()))
            .min(UNLIMITED)
    };
    let sets: Vec<(u32, u32, u32)> = counts
        .iter()
        .enumerate()
        .map(|(set, stints)| match set {
            0 => (
                at.tyre_age,
                *stints,
                cap(*stints, limits.first()).min(limits.tyres_now),
            ),
            _ => (
                0,
                *stints,
                cap(*stints, limits.next()).min(limits.tyres_new),
            ),
        })
        .collect();
    let filled = level(&sets, laps)?;
    let mut shape = Shape::with_capacity(stops as usize + 1);
    for (set, (held, stints)) in filled.iter().zip(&counts).enumerate() {
        let parts: Vec<(u32, u32, u32)> = (0..*stints)
            .map(|part| match set == 0 && part == 0 {
                true => (0, 1, limits.first()),
                false => (0, 1, limits.next()),
            })
            .collect();
        let parts = level(&parts, *held)?;
        let last = parts.len();
        for (part, laps) in parts.into_iter().enumerate() {
            shape.push((laps, part + 1 == last));
        }
    }
    Some(shape)
}

/// A shape with its fuel and its clock.
#[derive(Debug, Clone)]
struct Timed {
    laps: u32,
    start_l: f64,
    /// Laps, tyres changed after it, seconds driving, fuel at its end.
    stints: Vec<(u32, bool, f64, f64)>,
    /// Litres added, litres on leaving, seconds.
    stops: Vec<(f64, f64, f64)>,
    total_s: f64,
    changes: u32,
    borderline: bool,
}

impl Timed {
    fn stops(&self) -> u32 {
        self.stops.len() as u32
    }
}

fn timed(model: &Model, at: &Situation, shape: &Shape) -> Timed {
    let laps: u32 = shape.iter().map(|(laps, _)| laps).sum();
    let to_finish =
        |left: u32| (f64::from(left) * model.burn_l + model.reserve_l).min(model.tank_l);
    let start_l = at.fuel_l.unwrap_or_else(|| to_finish(laps));
    let mut out = Timed {
        laps,
        start_l,
        stints: Vec::with_capacity(shape.len()),
        stops: Vec::new(),
        total_s: 0.0,
        changes: 0,
        borderline: false,
    };
    let (mut fuel, mut age, mut done) = (start_l, at.tyre_age, 0);
    for (index, (stint, change)) in shape.iter().enumerate() {
        let driving = model.drive(*stint, age);
        fuel -= f64::from(*stint) * model.burn_l;
        done += stint;
        age += stint;
        out.total_s += driving;
        out.stints.push((*stint, *change, driving, fuel));
        if index + 1 == shape.len() {
            break;
        }
        // To the finish, or to the brim: see the module above.
        let leave = match model.refuelling {
            true => to_finish(laps - done).max(fuel),
            false => fuel,
        };
        let seconds = model.lane_s + model.service(leave - fuel, *change);
        out.stops.push((leave - fuel, leave, seconds));
        out.total_s += seconds;
        fuel = leave;
        if *change {
            age = 0;
            out.changes += 1;
        }
    }
    out
}

/// How many laps the clock allows this division of the race, `seconds` from
/// its start: the lap it runs out on is finished, and `extra` more driven.
fn laps_by_the_clock(
    model: &Model,
    at: &Situation,
    drawn: &Timed,
    seconds: f64,
    extra: u32,
) -> u32 {
    let (mut clock, mut done, mut age) = (0.0, 0u32, at.tyre_age);
    for (index, (laps, change, _, _)) in drawn.stints.iter().enumerate() {
        for lap in 0..*laps {
            clock += model.lap_s + model.loss() * f64::from(age + lap);
            done += 1;
            // Crossing the line at the very moment is crossing it in time.
            if clock >= seconds - 1e-6 {
                return done + extra;
            }
        }
        age += laps;
        if *change {
            age = 0;
        }
        if let Some((_, _, stop)) = drawn.stops.get(index) {
            clock += stop;
        }
    }
    let lap = model.lap_s + model.loss() * f64::from(age);
    let more = ((seconds - clock) / lap).ceil().max(0.0);
    done.saturating_add(more as u32).saturating_add(extra)
}

/// One combination, settled. `None` when it cannot be driven.
fn settle(
    model: &Model,
    at: &Situation,
    limits: &Limits,
    stops: u32,
    changes: u32,
    first_set: u32,
) -> Option<Timed> {
    let build = |laps: u32, limits: &Limits| {
        shape(laps, at, limits, stops, changes, first_set).map(|shape| timed(model, at, &shape))
    };
    let fits = |drawn: &Timed| {
        model.refuelling
            || drawn.start_l + 1e-6 >= f64::from(drawn.laps) * model.burn_l + model.reserve_l
    };
    let Length::Time { seconds, extra_lap } = model.length else {
        let Length::Laps(laps) = model.length else {
            return None;
        };
        return build(laps, limits).filter(fits);
    };
    let extra = u32::from(extra_lap);
    // First without the limits, which only has to land near the answer: with
    // them, a number of laps this many stops cannot cover would end the
    // search before the stops themselves had shortened the race.
    let free = Limits {
        fuel_now: UNLIMITED,
        fuel_full: UNLIMITED,
        tyres_now: UNLIMITED,
        tyres_new: UNLIMITED,
        time_now: UNLIMITED,
        time_new: UNLIMITED,
    };
    let mut laps = whole_laps(seconds, model.lap_s).max(stops + 1);
    for _ in 0..12 {
        let next = laps_by_the_clock(model, at, &build(laps, &free)?, seconds, extra);
        if next == laps || next <= stops {
            break;
        }
        laps = next;
    }
    let mut before = 0;
    for _ in 0..12 {
        let mut drawn = build(laps, limits)?;
        let next = laps_by_the_clock(model, at, &drawn, seconds, extra);
        if next == laps {
            // Whether a couple of seconds either way is another lap.
            let slack = model.lap_s * 0.02;
            drawn.borderline = laps_by_the_clock(model, at, &drawn, seconds + slack, extra)
                != laps_by_the_clock(model, at, &drawn, (seconds - slack).max(0.0), extra);
            return Some(drawn).filter(fits);
        }
        if next == before {
            // With one lap more the refuelling is longer and the lap is not
            // needed; with one fewer it is. Fuel for the longer of the two.
            let mut drawn = build(laps.max(next), limits)?;
            drawn.borderline = true;
            return Some(drawn).filter(fits);
        }
        before = laps;
        laps = next;
    }
    None
}

/// Every combination worth comparing.
fn candidates(model: &Model, at: &Situation) -> Result<Vec<Timed>, Cannot> {
    let mut limits = model.limits(at)?;
    loop {
        let (found, too_long) = divisions(model, at, &limits)?;
        if !found.is_empty() {
            return Ok(found);
        }
        // **The rule is minutes and the limit is laps.** Laps on tyres kept
        // from the stint before are slower, so a stint that fits the rule on
        // new ones can run over it on old ones: allow a lap less and look
        // again.
        if !too_long || limits.time_new <= 1 {
            return Err(nothing_fits(model, at));
        }
        limits.time_new -= 1;
    }
}

fn nothing_fits(model: &Model, at: &Situation) -> Cannot {
    if model.refuelling {
        return Cannot::NothingFits;
    }
    let laps = match model.length {
        Length::Laps(laps) => laps,
        Length::Time { seconds, .. } => whole_laps(seconds, model.lap_s) + 1,
    };
    Cannot::NoRefuelling {
        needed_l: f64::from(laps) * model.burn_l + model.reserve_l,
        tank_l: at.fuel_l.unwrap_or(model.tank_l),
    }
}

/// The combinations that fit these limits, and whether any was dropped for
/// running over the stint time.
fn divisions(model: &Model, at: &Situation, limits: &Limits) -> Result<(Vec<Timed>, bool), Cannot> {
    let within_the_rule = |drawn: &Timed| {
        let Some(longest) = model.max_stint_s else {
            return true;
        };
        drawn.stints.iter().enumerate().all(|(index, stint)| {
            // The lap in progress is driven whatever the rule says.
            let run = if index == 0 { at.stint_s } else { 0.0 };
            (index == 0 && stint.0 == 1 && at.fuel_l.is_some()) || run + stint.2 <= longest + 1e-3
        })
    };
    let mut too_long = false;
    let mandatory = model.mandatory.saturating_sub(at.stops_done);
    let (least, most_laps) = match model.length {
        Length::Laps(laps) => {
            if mandatory >= laps {
                return Err(Cannot::TooManyMandatoryStops);
            }
            (fewest_stops(laps, limits).max(mandatory), laps)
        }
        Length::Time { seconds, .. } => {
            let most = whole_laps(seconds, model.lap_s) + 2;
            if mandatory + 1 >= most {
                return Err(Cannot::TooManyMandatoryStops);
            }
            // Stops shorten the race, so fewer than this may be enough.
            let least = fewest_stops(most, limits);
            (least.saturating_sub(least / 8 + 2).max(mandatory), most)
        }
    };
    let mut found: Vec<Timed> = Vec::new();
    let mut first_that_fits = None;
    for stops in least..most_laps.min(least + least / 8 + 16) {
        if first_that_fits.is_some_and(|first| stops > first + MORE_STOPS) {
            break;
        }
        let mut best_here: Option<usize> = None;
        let mut no_better = 0;
        for changes in 0..=stops {
            // Every further change costs the same and saves less than the
            // one before, so past a run of them that only lost time there is
            // nothing to find. All of them at once is always tried: the
            // safest plan asks for it when nobody has measured the tyres.
            if stops > LOOK_AT_ALL && no_better >= 6 && changes < stops {
                continue;
            }
            let before = best_here;
            let stints = stops + 1;
            let even = stints / (changes + 1);
            // The set on the car may be older than new ones, so how many
            // stints it does is tried rather than assumed. In a day-long race
            // only near the even share, which is where the answer is.
            let near = if stints <= 10 { stints } else { 2 };
            for first_set in even.saturating_sub(near).max(1)..=(even + near).min(stints) {
                if let Some(one) = settle(model, at, limits, stops, changes, first_set) {
                    if !within_the_rule(&one) {
                        too_long = true;
                        continue;
                    }
                    first_that_fits.get_or_insert(stops);
                    if best_here.is_none_or(|best| quicker(&one, &found[best]).is_lt()) {
                        best_here = Some(found.len());
                    }
                    found.push(one);
                }
            }
            no_better = match best_here.is_some() && best_here == before {
                true => no_better + 1,
                false => 0,
            };
        }
    }
    Ok((found, too_long))
}

/// Quicker: further round when the race is to a clock, then sooner; and of
/// two that cost the same, the one on newer tyres, because it is free.
fn quicker(a: &Timed, b: &Timed) -> std::cmp::Ordering {
    b.laps
        .cmp(&a.laps)
        .then_with(|| match (a.total_s - b.total_s).abs() < 1e-3 {
            true => a
                .stops()
                .cmp(&b.stops())
                .then_with(|| b.changes.cmp(&a.changes)),
            false => a.total_s.total_cmp(&b.total_s),
        })
}

/// How early and how late each stop can be, the ones before it made on time.
fn windows(model: &Model, at: &Situation, limits: &Limits, drawn: &Timed) -> Vec<Window> {
    let count = drawn.stops.len();
    let mut windows = Vec::with_capacity(count);
    let mut previous = 0u32;
    // The lap the tyres on the car are finished at.
    let mut tyres_end = limits.tyres_now;
    let mut age = at.tyre_age;
    let stint_time = |age: u32| {
        model
            .max_stint_s
            .map_or(UNLIMITED, |longest| model.laps_in(longest, age))
    };
    for index in 0..count {
        let planned = previous + drawn.stints[index].0;
        let after = (count - index) as u32;
        let changed = drawn.stints[index].1;
        // What is in the tank as the stint begins says how far it can go.
        let fuel_end = match index {
            0 => {
                previous
                    + limits
                        .fuel_now
                        .min(whole_laps(drawn.start_l - model.reserve_l, model.burn_l).max(1))
            }
            _ => previous + whole_laps(drawn.stops[index - 1].1 - model.reserve_l, model.burn_l),
        };
        let time_end = previous
            + match index {
                0 => limits.time_now,
                _ => stint_time(age),
            };
        let finish = drawn.laps - after;
        let (latest, latest_why) = [
            (fuel_end, Latest::Fuel),
            (tyres_end, Latest::Tyres),
            (time_end, Latest::StintTime),
            (finish, Latest::Finish),
        ]
        .into_iter()
        .min_by_key(|(lap, _)| *lap)
        .unwrap_or((planned, Latest::Finish));

        // Walk the stints left, each as long as it can be, from a stop made
        // on `lap`: does it still reach the flag, and what ran out first.
        let covers = |lap: u32| -> Result<(), Earliest> {
            let mut from = lap;
            let mut tyres = match changed {
                true => lap.saturating_add(limits.tyres_new),
                false => tyres_end,
            };
            let mut worn = if changed { 0 } else { age + (lap - previous) };
            let mut short = Earliest::NextLap;
            for stint in index + 1..=count {
                let fuel = match model.refuelling {
                    true => from.saturating_add(limits.fuel_full),
                    false => UNLIMITED,
                };
                let time = from.saturating_add(stint_time(worn));
                let (end, why) = [
                    (fuel, Earliest::Fuel),
                    (tyres, Earliest::Tyres),
                    (time, Earliest::StintTime),
                ]
                .into_iter()
                .min_by_key(|(lap, _)| *lap)
                .unwrap_or((from, Earliest::Fuel));
                if short == Earliest::NextLap {
                    short = why;
                }
                worn = worn.saturating_add(end.saturating_sub(from));
                from = end;
                if stint < count && drawn.stints.get(stint).is_some_and(|next| next.1) {
                    tyres = from.saturating_add(limits.tyres_new);
                    worn = 0;
                }
            }
            match from >= drawn.laps {
                true => Ok(()),
                false => Err(short),
            }
        };
        let mut earliest = planned;
        let mut earliest_why = Earliest::NextLap;
        while earliest > previous + 1 {
            match covers(earliest - 1) {
                Ok(()) => earliest -= 1,
                Err(why) => {
                    earliest_why = why;
                    break;
                }
            }
        }
        windows.push(Window {
            earliest,
            earliest_why,
            latest: latest.max(planned),
            latest_why,
        });
        age += drawn.stints[index].0;
        if changed {
            tyres_end = planned.saturating_add(limits.tyres_new);
            age = 0;
        }
        previous = planned;
    }
    windows
}

fn plan(kind: Kind, model: &Model, at: &Situation, drawn: &Timed) -> Result<Plan, Cannot> {
    let limits = model.limits(at)?;
    let windows = windows(model, at, &limits, drawn);
    let from = at.laps_done;
    let mut lap = 0;
    let mut stints = Vec::with_capacity(drawn.stints.len());
    let mut stops = Vec::with_capacity(drawn.stops.len());
    for (index, (laps, tyres, seconds, left)) in drawn.stints.iter().enumerate() {
        stints.push(Stint {
            from: from + lap,
            to: from + lap + laps,
            seconds: *seconds,
            fuel_left_l: *left,
        });
        lap += laps;
        if let (Some((add, leave, seconds)), Some(window)) =
            (drawn.stops.get(index), windows.get(index))
        {
            stops.push(Stop {
                lap: from + lap,
                add_l: *add,
                leave_with_l: *leave,
                tyres: *tyres,
                seconds: *seconds,
                window: Window {
                    earliest: from + window.earliest,
                    latest: from + window.latest,
                    ..*window
                },
            });
        }
    }
    Ok(Plan {
        kind,
        fuel_l: drawn.start_l,
        from_lap: from,
        laps: from + drawn.laps,
        burn_limit_l: burn_that_allows(model, at, drawn.laps, drawn.stops(), 3.0),
        stops,
        stints,
        total_s: drawn.total_s,
        burn_l: model.burn_l,
        borderline: drawn.borderline,
    })
}

/// The most fuel a lap with which `stops` stops still cover `laps`, looked
/// for up to `times` the burn planned. `None` when even that much is covered,
/// or when no saving is enough because fuel is not what decides.
fn burn_that_allows(
    model: &Model,
    at: &Situation,
    laps: u32,
    stops: u32,
    times: f64,
) -> Option<f64> {
    if !model.refuelling {
        return None;
    }
    let enough = |burn_l: f64| {
        Model { burn_l, ..*model }.limits(at).is_ok_and(|limits| {
            // The lap in progress is driven anyway, but it is not one
            // the fuel covers.
            let fuelled = at
                .fuel_l
                .is_none_or(|litres| litres - model.reserve_l + 1e-9 >= burn_l);
            fuelled && fewest_stops(laps, &limits) <= stops
        })
    };
    let (mut low, mut high) = (model.burn_l * 0.05, model.burn_l * times);
    if enough(high) || !enough(low) {
        return None;
    }
    for _ in 0..40 {
        let middle = (low + high) / 2.0;
        match enough(middle) {
            true => low = middle,
            false => high = middle,
        }
    }
    Some(low)
}

/// The numbers the safest plan is worked out with: a thirstier lap than the
/// ones driven, tyres that go sooner, a stint a lap shorter than the rule.
fn careful(model: &Model) -> Model {
    let more = model
        .spread_l
        .map(|spread| spread * 2.0)
        .unwrap_or(model.burn_l * super::ASSUMED_FUEL_SPREAD);
    Model {
        burn_l: model.burn_l + more,
        wear_pct: model.wear_pct.map(|wear| wear * 1.15),
        max_stint_s: model
            .max_stint_s
            .map(|longest| (longest - model.lap_s).max(model.lap_s)),
        ..*model
    }
}

/// The plans, side by side.
pub fn plans(model: &Model, at: &Situation) -> Result<Plans, Cannot> {
    model.check()?;
    let all = candidates(model, at)?;
    let fastest = all
        .iter()
        .min_by(|a, b| quicker(a, b))
        .ok_or(Cannot::NothingFits)?;
    let fewest = all
        .iter()
        .min_by(|a, b| a.stops().cmp(&b.stops()).then_with(|| quicker(a, b)))
        .ok_or(Cannot::NothingFits)?;
    let mut plans = vec![
        plan(Kind::Fastest, model, at, fastest)?,
        plan(Kind::Fewest, model, at, fewest)?,
    ];

    let careful = careful(model);
    if careful.check().is_ok()
        && let Ok(all) = candidates(&careful, at)
    {
        let least = all.iter().map(Timed::stops).min().unwrap_or(0);
        // Tyres nobody measured are changed at every stop: it is the one
        // plan that must not rest on them lasting.
        let unknown = model.wear_pct.is_none() && model.loss_s.is_none();
        let safest = all
            .iter()
            .filter(|one| one.stops() == least && (!unknown || one.changes == one.stops()))
            .min_by(|a, b| quicker(a, b));
        if let Some(safest) = safest {
            plans.push(plan(Kind::Safest, &careful, at, safest)?);
        }
    }

    let mut changes = Vec::new();
    if let Some(litres) = plans[0].burn_limit_l {
        changes.push(Change::FuelAbove {
            litres,
            stops: fastest.stops() + 1,
        });
    }
    // One stop fewer or more, and what a stop would have to cost for it to
    // be the quicker race. Only between races of the same distance.
    let best_with = |stops: u32| {
        all.iter()
            .filter(|one| one.stops() == stops && one.laps == fastest.laps)
            .min_by(|a, b| quicker(a, b))
    };
    if let Some(fewer) = fastest.stops().checked_sub(1).and_then(best_with) {
        changes.push(Change::StopDearer {
            seconds: model.lane_s + fewer.total_s - fastest.total_s,
            stops: fastest.stops() - 1,
        });
    }
    if let Some(more) = best_with(fastest.stops() + 1) {
        let seconds = model.lane_s - (more.total_s - fastest.total_s);
        if seconds > 0.0 {
            changes.push(Change::StopCheaper {
                seconds,
                stops: fastest.stops() + 1,
            });
        }
    }
    let mut doubts = Vec::new();
    if fastest.borderline {
        doubts.push(Doubt::Borderline);
    }
    Ok(Plans {
        plans,
        confidence: Confidence {
            sure: Sure::Good,
            doubts,
            changes,
        },
    })
}

/// What a stop at the end of `lap` costs against the quickest race from here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cost {
    /// Seconds more than the quickest plan; nought or less is a stop to take.
    pub seconds: f64,
    /// The pit lane loss below which the stop pays for itself — the question
    /// a safety car asks. `None` when even a free lane would not be enough.
    pub pays_below_s: Option<f64>,
    /// What the stop would add, and whether it would change tyres.
    pub add_l: f64,
    pub tyres: bool,
    /// Stops still to make after it.
    pub stops_after: u32,
}

/// The price of stopping at the end of `lap`, over the same distance as the
/// quickest plan. **This is the seam for whatever knows about other cars**:
/// a stop is worth making when what it gains on the road is more than this.
pub fn cost_of_stopping(model: &Model, at: &Situation, lap: u32) -> Option<Cost> {
    model.check().ok()?;
    let all = candidates(model, at).ok()?;
    let best = all.iter().min_by(|a, b| quicker(a, b))?;
    let laps = best.laps;
    let first = lap.checked_sub(at.laps_done).filter(|n| *n >= 1)?;
    let left = laps.checked_sub(first).filter(|n| *n >= 1)?;
    let limits = model.limits(at).ok()?;
    if first > limits.first().min(limits.tyres_now) {
        return None;
    }
    let fuel = at
        .fuel_l
        .unwrap_or_else(|| (f64::from(laps) * model.burn_l + model.reserve_l).min(model.tank_l));
    let arrive = fuel - f64::from(first) * model.burn_l;
    let leave = match model.refuelling {
        true => (f64::from(left) * model.burn_l + model.reserve_l)
            .min(model.tank_l)
            .max(arrive),
        false => arrive,
    };
    let rest = Model {
        length: Length::Laps(left),
        ..*model
    };
    let driven = model.drive(first, at.tyre_age);
    [true, false]
        .into_iter()
        .filter_map(|tyres| {
            let after = Situation {
                laps_done: lap,
                fuel_l: Some(leave),
                tyre_age: if tyres { 0 } else { at.tyre_age + first },
                tread_pct: match tyres {
                    true => at.tread_pct.map(|_| 100.0),
                    false => at
                        .tread_pct
                        .map(|tread| tread - f64::from(first) * model.wear_pct.unwrap_or(0.0)),
                },
                stint_s: 0.0,
                stops_done: at.stops_done + 1,
            };
            let rest = candidates(&rest, &after)
                .ok()?
                .into_iter()
                .min_by(quicker)?;
            let stop = model.lane_s + model.service(leave - arrive, tyres);
            let seconds = driven + stop + rest.total_s - best.total_s;
            Some(Cost {
                seconds,
                pays_below_s: Some(model.lane_s - seconds).filter(|s| *s > 0.0),
                add_l: leave - arrive,
                tyres,
                stops_after: rest.stops(),
            })
        })
        .min_by(|a, b| a.seconds.total_cmp(&b.seconds))
}

/// Fuel to save to make one stop fewer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Saving {
    /// Litres a lap, and the same as a share of what a lap uses now.
    pub per_lap_l: f64,
    pub share: f64,
    /// Stops left once it is saved; 0 is reaching the end without one.
    pub stops: u32,
}

/// What `stops` stops are missing, with this much fuel a lap. `None` when
/// they are enough as it is, or when saving fuel cannot make them enough.
pub fn saving_for(model: &Model, at: &Situation, laps: u32, stops: u32) -> Option<Saving> {
    model.check().ok()?;
    if stops < model.mandatory.saturating_sub(at.stops_done) {
        return None;
    }
    let burn = burn_that_allows(model, at, laps, stops, 1.0)?;
    let per_lap_l = model.burn_l - burn;
    (per_lap_l > 0.0).then_some(Saving {
        per_lap_l,
        share: per_lap_l / model.burn_l,
        stops,
    })
}

/// The fewest stops from here, and the last lap the car can be on without
/// one and why.
pub fn must_stop(model: &Model, at: &Situation, laps: u32) -> Option<(u32, u32, Latest)> {
    model.check().ok()?;
    let limits = model.limits(at).ok()?;
    let (lap, why) = [
        (limits.fuel_now, Latest::Fuel),
        (limits.tyres_now, Latest::Tyres),
        (limits.time_now, Latest::StintTime),
    ]
    .into_iter()
    .min_by_key(|(lap, _)| *lap)?;
    let stops = fewest_stops(laps, &limits).max(model.mandatory.saturating_sub(at.stops_done));
    Some((stops, at.laps_done.saturating_add(lap), why))
}
