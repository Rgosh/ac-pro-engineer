//! Every gear change of a lap, and what it cost.
//!
//! **Nothing reads this and it is free.** A lap trace already carries the
//! gear and the revs at every sample; the number of shifts was counted and
//! then thrown away as a single integer. What a driver can act on is not "38
//! shifts" — it is *which* of them were early, which were late, and how long
//! the car spent on the limiter getting nowhere.
//!
//! Three faults, and each is a different thing to change:
//!
//! * **Short-shifting.** Up a gear well below the power band, so the engine
//!   drops out of it and the car pulls worse than it could. Costs most on the
//!   exit of a slow corner, which is where it is most tempting.
//! * **Bouncing off the limiter.** Every millisecond above the limit is a
//!   millisecond of no acceleration at all. A little is a driver reacting; a
//!   lot is a gear held too long, and on a long straight it is free time.
//! * **Downshifting into the limiter.** Asking for a gear the revs cannot take
//!   — the car refuses it or the engine screams — which unsettles the rear
//!   exactly where a driver is already braking.
//!
//! # It says nothing it cannot measure
//!
//! No simulator publishes the power band while driving. What is published is
//! the rev limit, so [`read`] calls "below the band" a fraction of the limit
//! and states it as such: it reports *where the revs were*, not what the
//! engine's torque curve was doing. A car whose limit is unknown gets no
//! verdict at all rather than a verdict against a guessed number.
//!
//! Some games ship the curve beside the car. Where one does, [`against_power`]
//! says where each change up would have paid: at the same speed the wheels are
//! driven by whichever gear has the engine making more power, so the change
//! pays from the revs at which the next gear makes as much as this one.

use crate::analyzer::TelemetryPoint;
use crate::i18n::{Translate, tr_fmt};
use serde::{Deserialize, Serialize};

/// Below this fraction of the limit, an upshift has left the power band.
///
/// **Two thirds, and it is deliberately forgiving.** Engines differ, and this
/// has no torque curve to read — so it is set where nobody sensible argues:
/// almost nothing makes peak power at 65 % of its limit, and a driver shifting
/// there is losing drive on any car.
const SHORT_OF: f32 = 0.65;

/// Within this fraction of the limit, the engine is on it.
const ON_THE_LIMIT: f32 = 0.995;

/// One gear change.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Shift {
    /// Where on the lap it happened, as a fraction.
    pub at: f32,
    /// The gear before it, and after.
    pub from: i32,
    pub to: i32,
    /// The revs it was taken at, as a fraction of the limit.
    pub revs: f32,
}

impl Shift {
    pub fn upshift(&self) -> bool {
        self.to > self.from
    }

    /// An upshift taken so far below the limit that the engine falls out of
    /// its band.
    pub fn short(&self) -> bool {
        self.upshift() && self.revs < SHORT_OF
    }

    /// A downshift into revs the engine cannot take.
    pub fn over(&self) -> bool {
        !self.upshift() && self.revs > ON_THE_LIMIT
    }
}

/// What a lap's gear changes looked like.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Shifting {
    pub shifts: Vec<Shift>,
    /// How much of the lap was spent on the limiter, in milliseconds.
    ///
    /// **Time, not a count.** One sample over the limit is a driver reacting;
    /// four hundred milliseconds is a gear held too long, and the difference
    /// is the whole point of measuring it this way.
    pub on_the_limiter_ms: i32,
    /// The longest single stretch of it, and where that was.
    pub worst_limiter_ms: i32,
    pub worst_limiter_at: f32,
}

impl Shifting {
    /// The upshifts taken below the power band.
    pub fn short(&self) -> Vec<&Shift> {
        self.shifts.iter().filter(|shift| shift.short()).collect()
    }

    /// The downshifts asked for above the limit.
    pub fn over(&self) -> Vec<&Shift> {
        self.shifts.iter().filter(|shift| shift.over()).collect()
    }

    /// Whether any of it is worth saying out loud.
    ///
    /// A tenth on the limiter across a whole lap is nothing; four is a gear
    /// somebody is holding. One short shift is a driver being careful out of a
    /// wet corner; three is a habit.
    pub fn worth_saying(&self) -> bool {
        self.worst_limiter_ms >= HELD_ON_IT_MS
            || self.short().len() >= A_HABIT
            || !self.over().is_empty()
    }
}

/// Read a lap's gear changes.
///
/// `rev_limit` is what the game publishes for this car. **Zero means unknown**
/// and everything that depends on it goes unreported rather than guessed — a
/// verdict measured against a number nobody published is the class of bug this
/// project cares most about.
pub fn read(trace: &[TelemetryPoint], rev_limit: i32) -> Shifting {
    if trace.len() < 2 || rev_limit <= 0 {
        return Shifting::default();
    }
    let limit = rev_limit as f32;

    let mut shifts = Vec::new();
    let mut on_the_limiter_ms = 0;
    let mut worst_limiter_ms = 0;
    let mut worst_limiter_at = 0.0;
    let mut run_ms = 0;
    let mut run_from = 0.0;

    for pair in trace.windows(2) {
        let (before, after) = (&pair[0], &pair[1]);
        let step = (after.time_ms - before.time_ms).max(0);

        if after.gear != before.gear && before.gear > 0 && after.gear > 0 {
            shifts.push(Shift {
                at: after.distance,
                from: before.gear,
                to: after.gear,
                // The revs *going into* the change: after it they are already
                // whatever the new gear made them, which says nothing about
                // the decision.
                revs: before.rpms as f32 / limit,
            });
        }

        if before.rpms as f32 / limit >= ON_THE_LIMIT {
            if run_ms == 0 {
                run_from = before.distance;
            }
            run_ms += step;
            on_the_limiter_ms += step;
            if run_ms > worst_limiter_ms {
                worst_limiter_ms = run_ms;
                worst_limiter_at = run_from;
            }
        } else {
            run_ms = 0;
        }
    }

    Shifting {
        shifts,
        on_the_limiter_ms,
        worst_limiter_ms,
        worst_limiter_at,
    }
}

/// The throttle this far down is a driver who wants to accelerate. Changing up
/// early on half throttle is a choice and not a mistake.
const PULLING: f32 = 0.9;
/// How long before the gear changes the revs of the change are looked for, in
/// milliseconds: by the sample it changes on, the clutch has let them fall.
const JUST_BEFORE_MS: i32 = 250;
/// The revs a change can be held to. Under a hundred and fifty nobody hits
/// twice running.
const WORTH_REVS: i32 = 150;
/// The pull a change has to give away before anybody is told of it.
const WORTH_PULL: f32 = 0.02;
/// The last of the revs before the limiter, as a share of it: at the limiter
/// itself the engine is already cutting out.
const BEFORE_THE_LIMITER: f32 = 0.99;
/// Under this a gear was not driven in long enough to know its ratio.
const SAMPLES_OF_A_GEAR: usize = 20;

/// One change up, as this lap made it, against where it pays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    pub from: i32,
    pub to: i32,
    /// How many times on the lap, with the throttle down.
    pub times: usize,
    /// Where on the lap the first of those was, as a fraction.
    pub at: f32,
    /// The revs it was made at: the middle one of those times.
    pub revs: f32,
    /// The revs it pays to make it at.
    pub pays: f32,
    /// What is left of the revs in the next gear, 0..1.
    pub keeps: f32,
    /// How much of the pull there was is given away at that moment by changing
    /// where it was changed, 0..1.
    pub lost: f32,
}

impl Change {
    /// How much later it pays to make it, in revs, to the nearest fifty: a
    /// minus is sooner.
    pub fn later(&self) -> i32 {
        ((self.pays - self.revs) / 50.0).round() as i32 * 50
    }

    /// Whether it is far enough off to say so.
    pub fn worth_saying(&self) -> bool {
        self.later().abs() >= WORTH_REVS && self.lost >= WORTH_PULL
    }
}

/// What a lap made of its changes up, lowest gear first.
///
/// `power` is the engine's own curve against revs, `rev_limit` what the game
/// publishes, nought where it does not. Empty without a curve, and without two
/// gears next to each other that were both driven in.
///
/// **The ratios are measured and not read.** The revs one gear makes at a speed
/// against the revs the next one makes at it is the step between them, whoever
/// set the gearbox up and whatever is in the car's file.
pub fn against_power(
    trace: &[TelemetryPoint],
    power: &[(f32, f32)],
    rev_limit: i32,
) -> Vec<Change> {
    let Some(best) = power.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return Vec::new();
    };
    let end = power.last().map_or(0.0, |(revs, _)| *revs);
    let end = match rev_limit {
        limit if limit > 0 => end.min(limit as f32 * BEFORE_THE_LIMITER),
        _ => end,
    };
    if best.1 <= 0.0 || end <= 0.0 {
        return Vec::new();
    }

    let mut made: std::collections::BTreeMap<i32, Vec<f32>> = Default::default();
    let mut first: std::collections::BTreeMap<i32, f32> = Default::default();
    for (index, pair) in trace.windows(2).enumerate() {
        let (before, after) = (&pair[0], &pair[1]);
        if before.gear < 1 || after.gear != before.gear + 1 {
            continue;
        }
        let lately = trace[..=index].iter().rev().take_while(|point| {
            point.gear == before.gear && before.time_ms - point.time_ms <= JUST_BEFORE_MS
        });
        let (revs, gas) = lately.fold((0, 0.0_f32), |(revs, gas), point| {
            (revs.max(point.rpms), gas.max(point.gas))
        });
        if revs > 0 && gas >= PULLING {
            made.entry(before.gear).or_default().push(revs as f32);
            first.entry(before.gear).or_insert(after.distance);
        }
    }

    made.into_iter()
        .filter_map(|(from, mut revs)| {
            let keeps = revs_a_kmh(trace, from + 1)? / revs_a_kmh(trace, from)?;
            // Two gears next to each other in anything with wheels.
            if !(0.4..0.98).contains(&keeps) {
                return None;
            }
            let pays = pays_at(power, keeps, best.0, end);
            let times = revs.len();
            let revs = middle(&mut revs);
            let (here, next) = (at_revs(power, revs), at_revs(power, revs * keeps));
            // Sooner gives away what this gear still had, later what the next
            // one had already.
            let (kept, had) = match revs < pays {
                true => (next, here),
                false => (here, next),
            };
            let lost = match had > 0.0 {
                true => (1.0 - kept / had).clamp(0.0, 1.0),
                false => 0.0,
            };
            Some(Change {
                from,
                to: from + 1,
                times,
                at: first.get(&from).copied().unwrap_or_default(),
                revs,
                pays,
                keeps,
                lost,
            })
        })
        .collect()
}

/// The change up to put right first: the one that gives the most away over the
/// lap. `None` where every one is made about where it pays.
pub fn worst(changes: &[Change]) -> Option<&Change> {
    let over_the_lap = |one: &Change| one.lost * one.times as f32;
    changes
        .iter()
        .filter(|one| one.worth_saying())
        .max_by(|a, b| over_the_lap(a).total_cmp(&over_the_lap(b)))
}

/// What is worth saying about the gears of a lap: one thing, the dearest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Word {
    /// A change up that is not made where it pays.
    Move(Change),
    /// The engine stood on its limiter: all of it, the longest stretch of it
    /// and where that began.
    Limiter { ms: i32, longest_ms: i32, at: f32 },
    /// Changes up made far below the power: how many, and the first of them.
    Short { times: usize, at: f32 },
    /// Changes down with the engine still at its limiter.
    Over { times: usize, at: f32 },
    /// Every change was looked at against the engine's own power.
    Fine,
    /// Only the limiter and very early changes could be looked for.
    NothingFound,
    /// Neither the power nor the limiter is known.
    Unjudged,
}

/// The one thing to say, out of what [`against_power`] and [`read`] found.
///
/// The limiter comes before a change that could be better: on it the car does
/// not pull at all, and the change it is about is already known to be late.
pub fn word(changes: &[Change], read: &Shifting, rev_limit: i32) -> Word {
    let first = |found: Vec<&Shift>| found.first().map(|one| (found.len(), one.at));
    if read.worst_limiter_ms >= HELD_ON_IT_MS {
        return Word::Limiter {
            ms: read.on_the_limiter_ms,
            longest_ms: read.worst_limiter_ms,
            at: read.worst_limiter_at,
        };
    }
    if let Some(change) = worst(changes) {
        return Word::Move(*change);
    }
    match (first(read.short()), first(read.over())) {
        // Where the curve is known it has already said what is early.
        (Some((times, at)), _) if changes.is_empty() && times >= A_HABIT => {
            Word::Short { times, at }
        }
        (_, Some((times, at))) => Word::Over { times, at },
        _ if !changes.is_empty() => Word::Fine,
        _ if rev_limit > 0 && !read.shifts.is_empty() => Word::NothingFound,
        _ => Word::Unjudged,
    }
}

impl Word {
    /// Where on the lap to look at it.
    pub fn at(&self) -> Option<f32> {
        match self {
            Word::Move(change) => Some(change.at),
            Word::Limiter { at, .. } | Word::Short { at, .. } | Word::Over { at, .. } => Some(*at),
            Word::Fine | Word::NothingFound | Word::Unjudged => None,
        }
    }

    /// The answer in a line, and where it is a thing to do it says what.
    pub fn headline(&self, ru: bool) -> String {
        match self {
            Word::Move(change) => tr_fmt(
                "Change up from gear {0} at {1} rpm",
                ru,
                &[&change.from.to_string(), &round(change.pays)],
            ),
            Word::Limiter { ms, .. } => tr_fmt(
                "The engine stood on its limiter for {0} s",
                ru,
                &[&tenths(*ms)],
            ),
            Word::Short { times, .. } => {
                tr_fmt("Changes up made too early: {0}", ru, &[&times.to_string()])
            }
            Word::Over { times, .. } => tr_fmt(
                "Changes down made too early: {0}",
                ru,
                &[&times.to_string()],
            ),
            Word::Fine => "You change up where it pays".tr(ru).to_string(),
            Word::NothingFound => "Nothing stands out in the gear changes".tr(ru).to_string(),
            Word::Unjudged => "The gear changes cannot be judged".tr(ru).to_string(),
        }
    }

    /// Why, with the numbers it is out of.
    pub fn why(&self, ru: bool) -> String {
        match self {
            Word::Move(change) => {
                let said = match change.later() > 0 {
                    true => {
                        "You do it at {0}, {1} revs too early: {2} % of the pull is given away \
                         each time."
                    }
                    false => {
                        "You do it at {0}, {1} revs too late: {2} % of the pull is given away \
                         each time."
                    }
                };
                tr_fmt(
                    said,
                    ru,
                    &[
                        &round(change.revs),
                        &change.later().abs().to_string(),
                        &format!("{:.0}", change.lost * 100.0),
                    ],
                )
            }
            Word::Limiter { longest_ms, .. } => tr_fmt(
                "{0} s of it in one go. There the car no longer pulls.",
                ru,
                &[&tenths(*longest_ms)],
            ),
            Word::Short { .. } => "They were made under two thirds of the revs this engine has."
                .tr(ru)
                .to_string(),
            Word::Over { .. } => "The engine was still at its limiter.".tr(ru).to_string(),
            Word::Fine => "Sooner or later would gain nothing on this lap."
                .tr(ru)
                .to_string(),
            Word::NothingFound => {
                "This engine's power is not known: only the limiter and very early changes were \
                 looked for."
                    .tr(ru)
                    .to_string()
            }
            Word::Unjudged => "The game gives neither the power of this engine nor its limiter."
                .tr(ru)
                .to_string(),
        }
    }

    /// What to do, where the headline has not said it.
    pub fn act(&self, ru: bool) -> &'static str {
        match self {
            Word::Limiter { .. } => "Change up a little sooner there.",
            Word::Short { .. } => "Hold the gear longer.",
            Word::Over { .. } => "Brake a little longer before you change down.",
            _ => return "",
        }
        .tr(ru)
    }
}

/// A quarter of a second on the limiter in one go is a gear held too long.
const HELD_ON_IT_MS: i32 = 250;
/// One early change is a driver being careful, and three are a habit.
const A_HABIT: usize = 3;

/// Revs as they are read off a counter: to the nearest fifty.
fn round(revs: f32) -> String {
    ((revs / 50.0).round() as i32 * 50).to_string()
}

fn tenths(ms: i32) -> String {
    format!("{:.1}", ms as f32 / 1000.0)
}

/// The lowest revs, past the most power, at which the next gear pulls as hard.
fn pays_at(power: &[(f32, f32)], keeps: f32, most_at: f32, end: f32) -> f32 {
    const STEP: f32 = 10.0;
    let mut revs = most_at.min(end);
    while revs < end {
        if at_revs(power, revs) <= at_revs(power, revs * keeps) {
            return revs;
        }
        revs += STEP;
    }
    end
}

/// The curve between its points. Past its last one the engine makes what it
/// made there: files stop short of the limiter by a few hundred revs.
fn at_revs(power: &[(f32, f32)], revs: f32) -> f32 {
    let after = power.partition_point(|(at, _)| *at < revs);
    match (after.checked_sub(1).map(|at| power[at]), power.get(after)) {
        (Some((low, a)), Some((high, b))) => a + (b - a) * (revs - low) / (high - low).max(1.0),
        (Some((_, a)), None) => a,
        (None, Some((_, b))) => *b,
        (None, None) => 0.0,
    }
}

/// The revs a gear makes for every km/h: the middle of what it made on the
/// throttle, where the clutch is home.
fn revs_a_kmh(trace: &[TelemetryPoint], gear: i32) -> Option<f32> {
    let mut found: Vec<f32> = trace
        .iter()
        .filter(|point| point.gear == gear && point.gas > 0.5)
        .filter(|point| point.speed > 30.0 && point.rpms > 0)
        .map(|point| point.rpms as f32 / point.speed)
        .collect();
    (found.len() >= SAMPLES_OF_A_GEAR).then(|| middle(&mut found))
}

fn middle(values: &mut [f32]) -> f32 {
    let at = values.len() / 2;
    match values.is_empty() {
        true => 0.0,
        false => *values.select_nth_unstable_by(at, f32::total_cmp).1,
    }
}

/// How a lap used one gear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    pub gear: i32,
    /// The share of the lap's time spent in it, 0..1.
    pub share: f32,
    /// The revs it was driven between, without the odd moment at either end.
    pub low: f32,
    pub high: f32,
}

/// Every gear the lap was driven in, lowest first. Neutral and reverse are not
/// gears a lap is driven in.
pub fn held(trace: &[TelemetryPoint]) -> Vec<Held> {
    let mut gears: std::collections::BTreeMap<i32, (i32, Vec<f32>)> = Default::default();
    let mut whole = 0;
    for pair in trace.windows(2) {
        let ms = (pair[1].time_ms - pair[0].time_ms).max(0);
        whole += ms;
        if pair[0].gear >= 1 && pair[0].rpms > 0 {
            let one = gears.entry(pair[0].gear).or_default();
            one.0 += ms;
            one.1.push(pair[0].rpms as f32);
        }
    }
    gears
        .into_iter()
        .map(|(gear, (ms, mut revs))| {
            revs.sort_unstable_by(f32::total_cmp);
            let at = |share: f32| revs[((revs.len() - 1) as f32 * share) as usize];
            Held {
                gear,
                share: ms as f32 / whole.max(1) as f32,
                low: at(0.05),
                high: at(0.95),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A trace of `(distance, gear, rpms)` a tenth of a second apart.
    fn trace(steps: &[(f32, i32, i32)]) -> Vec<TelemetryPoint> {
        steps
            .iter()
            .enumerate()
            .map(|(index, (distance, gear, rpms))| TelemetryPoint {
                distance: *distance,
                time_ms: index as i32 * 100,
                speed: 200.0,
                gas: 1.0,
                brake: 0.0,
                gear: *gear,
                steer: 0.0,
                lat_g: 0.0,
                lon_g: 0.0,
                slip_avg: 0.0,
                x: 0.0,
                y: 0.0,
                rpms: *rpms,
                detail: crate::analyzer::Detail::default(),
            })
            .collect()
    }

    /// A car whose limit nobody published gets no verdict at all.
    #[test]
    fn an_unknown_rev_limit_reports_nothing() {
        let lap = trace(&[(0.1, 3, 7000), (0.2, 4, 5000)]);
        assert_eq!(read(&lap, 0), Shifting::default());
    }

    /// An upshift at two thirds of the limit is a short shift; one at the top
    /// is not.
    #[test]
    fn a_short_shift_is_the_one_taken_off_the_band() {
        let lap = trace(&[
            (0.10, 3, 5000),
            (0.11, 4, 6000),
            (0.20, 4, 7900),
            (0.21, 5, 8000),
        ]);
        let read = read(&lap, 8000);

        assert_eq!(read.shifts.len(), 2);
        assert!(read.shifts[0].short(), "5000 of 8000 is off the band");
        assert!(!read.shifts[1].short(), "7900 of 8000 is not");
        assert_eq!(read.short().len(), 1);
    }

    /// Time on the limiter is time, and the longest stretch is found with it.
    #[test]
    fn the_limiter_is_measured_in_time_not_in_samples() {
        // Four samples at the limit is three steps of 100 ms between them.
        let lap = trace(&[
            (0.10, 5, 7000),
            (0.20, 5, 8000),
            (0.30, 5, 8000),
            (0.40, 5, 8000),
            (0.50, 5, 8000),
            (0.60, 5, 7000),
        ]);
        let read = read(&lap, 8000);
        assert_eq!(read.on_the_limiter_ms, 400);
        assert_eq!(read.worst_limiter_ms, 400);
        assert!((read.worst_limiter_at - 0.20).abs() < 0.001);
        assert!(read.worth_saying());
    }

    /// A downshift into the limit is its own fault, and it is not a short
    /// shift.
    #[test]
    fn a_downshift_into_the_limit_is_reported_as_one() {
        let lap = trace(&[(0.40, 5, 8000), (0.41, 4, 6000)]);
        let read = read(&lap, 8000);
        assert_eq!(read.over().len(), 1);
        assert!(read.short().is_empty());
        assert!(read.worth_saying());
    }

    /// Neutral and reverse are not gears somebody shifted into on purpose.
    #[test]
    fn neutral_is_not_a_gear_change() {
        let lap = trace(&[(0.10, 3, 7000), (0.11, 0, 3000), (0.12, 3, 7000)]);
        assert!(read(&lap, 8000).shifts.is_empty());
    }

    /// Third to fourth and up a straight, sixty samples a second: a hundred
    /// revs for every km/h a gear is worth, and the change at `revs`.
    fn pulled(revs: i32, gas: f32) -> Vec<TelemetryPoint> {
        const THIRD: f32 = 50.0;
        const FOURTH: f32 = 40.0;
        let mut speed = 80.0;
        let mut gear = 3;
        (0..600)
            .map(|step| {
                speed += 0.2;
                if gear == 3 && speed * THIRD > revs as f32 {
                    gear = 4;
                }
                let each = if gear == 3 { THIRD } else { FOURTH };
                TelemetryPoint {
                    time_ms: step * 1_000 / 60,
                    speed,
                    gas,
                    ..trace(&[(step as f32 / 600.0, gear, (speed * each) as i32)])[0].clone()
                }
            })
            .collect()
    }

    /// An engine that makes the most at seven thousand and falls after it.
    const CURVE: [(f32, f32); 4] = [
        (0.0, 0.0),
        (5_000.0, 300.0),
        (7_000.0, 400.0),
        (8_000.0, 360.0),
    ];

    /// The change pays where the next gear pulls as hard as this one, and one
    /// made under that is told how much later.
    #[test]
    fn a_change_made_early_is_told_how_much_later_it_pays() {
        let lap = pulled(6_800, 1.0);
        let changes = against_power(&lap, &CURVE, 8_200);
        assert_eq!(changes.len(), 1);
        let one = changes[0];
        assert_eq!((one.from, one.to, one.times), (3, 4, 1));
        assert!((one.keeps - 0.8).abs() < 0.01, "{}", one.keeps);
        // Falling 0.04 a rev from 400, and rising 0.05 to it four fifths down:
        // the two meet at 7 875.
        assert!((one.pays - 7_875.0).abs() < 60.0, "{}", one.pays);
        assert!((1_000..=1_150).contains(&one.later()), "{}", one.later());
        // 390 there, 322 after it.
        assert!((one.lost - 0.17).abs() < 0.02, "{}", one.lost);
        assert_eq!(worst(&changes), Some(&one));
    }

    /// Made where it pays, there is nothing to say.
    #[test]
    fn a_change_made_in_time_is_left_alone() {
        let changes = against_power(&pulled(7_850, 1.0), &CURVE, 8_200);
        assert_eq!(changes.len(), 1);
        assert_eq!(worst(&changes), None);
    }

    /// An engine still pulling at the limiter is changed just before it.
    #[test]
    fn it_never_says_to_change_past_the_limiter() {
        let rising = [(0.0, 0.0), (9_000.0, 500.0)];
        let one = against_power(&pulled(7_000, 1.0), &rising, 8_000)[0];
        assert_eq!(one.pays, 7_920.0);
    }

    /// Half throttle is a driver who is not in a hurry, and a car with no curve
    /// is one nobody can say this about.
    #[test]
    fn without_a_curve_or_without_the_throttle_nothing_is_said() {
        assert!(against_power(&pulled(6_000, 0.4), &CURVE, 8_200).is_empty());
        assert!(against_power(&pulled(6_000, 1.0), &[], 8_200).is_empty());
        assert!(against_power(&pulled(6_000, 1.0), &[(0.0, 0.0)], 8_200).is_empty());
        assert!(against_power(&[], &CURVE, 8_200).is_empty());
    }

    #[test]
    fn every_gear_is_held_for_its_share_of_the_lap() {
        let found = held(&pulled(6_800, 1.0));
        assert_eq!(found.iter().map(|one| one.gear).collect::<Vec<_>>(), [3, 4]);
        let whole: f32 = found.iter().map(|one| one.share).sum();
        assert!((whole - 1.0).abs() < 0.01, "{whole}");
        assert!(found[0].low < found[0].high && found[0].high < 6_810.0);
        assert!(held(&trace(&[(0.1, 0, 900), (0.2, -1, 900)])).is_empty());
    }

    /// A clean lap says nothing.
    #[test]
    fn a_tidy_lap_is_not_worth_saying() {
        let lap = trace(&[(0.10, 3, 7800), (0.11, 4, 6200), (0.50, 4, 7900)]);
        let read = read(&lap, 8000);
        assert!(!read.worth_saying());
    }

    /// One thing is said, and never a verdict on what nobody published.
    #[test]
    fn one_word_about_the_gears_and_none_that_was_not_measured() {
        let unread = Shifting::default();
        assert_eq!(word(&[], &unread, 0), Word::Unjudged);

        let early = against_power(&pulled(6_800, 1.0), &CURVE, 8_200);
        let change = match word(&early, &unread, 8_200) {
            Word::Move(change) => Some(change),
            _ => None,
        };
        let change = change.expect("the third is left too early");
        assert_eq!((change.from, change.later() > 0), (3, true));
        assert!(change.at > 0.0 && change.at < 1.0);

        let held = Shifting {
            on_the_limiter_ms: 900,
            worst_limiter_ms: 400,
            worst_limiter_at: 0.4,
            ..Default::default()
        };
        assert_eq!(word(&early, &held, 8_200).at(), Some(0.4), "it pulls least");

        let short = read(
            &trace(&[
                (0.1, 2, 4000),
                (0.2, 3, 4000),
                (0.3, 4, 4000),
                (0.4, 5, 4000),
            ]),
            8_000,
        );
        assert_eq!(word(&[], &short, 8_000), Word::Short { times: 3, at: 0.2 });
        let one = read(&trace(&[(0.1, 2, 4000), (0.2, 3, 4000)]), 8_000);
        assert_eq!(word(&[], &one, 8_000), Word::NothingFound);

        for said in [
            Word::Move(change),
            word(&early, &held, 8_200),
            word(&[], &short, 8_000),
            Word::Over { times: 1, at: 0.1 },
            Word::Fine,
            Word::NothingFound,
            Word::Unjudged,
        ] {
            assert!(!said.headline(true).contains('{') && !said.why(true).contains('{'));
            assert_ne!(said.headline(true), said.headline(false), "{said:?}");
            assert_ne!(said.why(true), said.why(false), "{said:?}");
        }
    }
}
