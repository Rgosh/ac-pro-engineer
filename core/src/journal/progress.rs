//! What many sessions say that one cannot.
//!
//! **Three evenings that each went a tenth quicker look like progress and are
//! very often three evenings.** The track was a degree cooler, the tank was
//! lighter, the third one had more laps in it. A program that congratulates
//! somebody on that is wrong about half of the time, and the driver who
//! believes it stops working on the thing that was still wrong.
//!
//! So every change here is held against how much sessions like these wander on
//! their own, and there are three answers rather than two: it moved, it moved
//! no more than they do anyway, and there are not enough of them to tell.
//!
//! # The test
//!
//! A straight line through the sessions in the order they were driven, and
//! Student's *t* on its slope at 95 %. It is the ordinary test for "is there a
//! trend", it is honest about few points — with four sessions the line has to
//! be four times steeper than its own error — and it needs nothing but the
//! figures already on the pages. How wide the scatter is comes from the
//! sessions themselves and never from less than what the laps *inside* them
//! say, or three sessions that happened to agree to the hundredth would prove
//! anything.
//!
//! What it cannot do is say *why*. Fuel, weather and traffic are in the
//! numbers, and [`crate::followup`]'s rule holds here too: what was observed,
//! never what was proven.

use super::store::Journal;
use super::{Cause, CornerPage, Kind, Place, Session, What, apart, median, median_f32, nearest};
use crate::coach::{WORTH_MS, seconds};
use crate::corners::Direction;
use crate::i18n::{Translate, tr_fmt};
use std::collections::BTreeMap;

/// Sessions before a trend is a trend. Three points and a line through them
/// is one point left over to be wrong with.
pub const ENOUGH_SESSIONS: usize = 4;
/// Racing laps before a session has a typical lap to compare.
pub const ENOUGH_LAPS: usize = 3;
/// The trend is over this many of the newest sessions: "am I getting quicker"
/// is about now, and a first month of finding the circuit would answer yes for
/// ever.
const TREND_OVER: usize = 12;
/// Smaller than this is not worth a sentence however sure it is.
const WORTH_SAYING_MS: f64 = 50.0;

/// Sessions with corners in them before a corner is called a habit.
pub const ENOUGH_CORNERS: usize = 3;
/// How far back a weak corner is looked for.
const CORNERS_OVER: usize = 8;

/// One session on the chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub date: String,
    pub best_ms: Option<i32>,
    pub typical_ms: Option<i32>,
    pub spread_ms: Option<i32>,
    pub racing_laps: usize,
}

impl Point {
    fn of(session: &Session) -> Self {
        Self {
            date: session.started.date(),
            best_ms: session.best_ms,
            typical_ms: session.typical_ms,
            spread_ms: session.spread_ms,
            racing_laps: session.racing_laps,
        }
    }
}

/// Whether a figure moved over the sessions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Trend {
    /// Not enough sessions, and how many there are.
    TooFew { have: usize },
    /// It moved less than sessions like these differ anyway.
    WithinTheSpread {
        change_ms: i32,
        spread_ms: i32,
        over: usize,
    },
    /// Down, by this much from the first of them to the last. `spread_ms` is
    /// what it had to beat, here as above.
    Better {
        by_ms: i32,
        spread_ms: i32,
        over: usize,
    },
    /// Up.
    Worse {
        by_ms: i32,
        spread_ms: i32,
        over: usize,
    },
}

/// Fit the line and judge it. `own` is how uncertain each value is by itself,
/// from the laps inside that session.
///
/// Public to the module's tests, which hand it series whose answer is known.
pub(super) fn trend(values: &[f64], own: &[f64]) -> Trend {
    let n = values.len();
    if n < ENOUGH_SESSIONS || own.len() != n {
        return Trend::TooFew { have: n };
    }
    let count = n as f64;
    let mean_x = (count - 1.0) / 2.0;
    let mean_y = values.iter().sum::<f64>() / count;
    let (mut sxx, mut sxy) = (0.0, 0.0);
    for (x, y) in values.iter().enumerate() {
        let dx = x as f64 - mean_x;
        sxx += dx * dx;
        sxy += dx * (y - mean_y);
    }
    let slope = sxy / sxx;
    let left_over: f64 = values
        .iter()
        .enumerate()
        .map(|(x, y)| (y - mean_y - slope * (x as f64 - mean_x)).powi(2))
        .sum();
    let scatter = (left_over / (count - 2.0)).sqrt();
    let inside = (own.iter().map(|one| one * one).sum::<f64>() / count).sqrt();
    let error = scatter.max(inside) / sxx.sqrt();

    let change = slope * (count - 1.0);
    let needed = t_95(n - 2) * error * (count - 1.0);
    let ms = |value: f64| value.abs().round() as i32;
    if change.abs() <= needed || change.abs() < WORTH_SAYING_MS {
        Trend::WithinTheSpread {
            change_ms: change.round() as i32,
            spread_ms: ms(needed),
            over: n,
        }
    } else if change < 0.0 {
        Trend::Better {
            by_ms: ms(change),
            spread_ms: ms(needed),
            over: n,
        }
    } else {
        Trend::Worse {
            by_ms: ms(change),
            spread_ms: ms(needed),
            over: n,
        }
    }
}

/// Student's t, two-sided at 95 %, by degrees of freedom — the table at the
/// back of every statistics book.
fn t_95(freedom: usize) -> f64 {
    const TABLE: [f64; 10] = [
        12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228,
    ];
    // Only ever ten here: `TREND_OVER` less two.
    TABLE[freedom.clamp(1, TABLE.len()) - 1]
}

/// A corner that goes on costing time.
#[derive(Debug, Clone, PartialEq)]
pub struct Weak {
    /// As the newest session numbers it.
    pub number: usize,
    pub apex: f32,
    pub direction: Direction,
    pub min_speed: f32,
    /// How many of the sessions that measured it lost time there.
    pub in_sessions: usize,
    pub of_sessions: usize,
    /// What it typically costs a lap, in the sessions where it did.
    pub lost_ms: i32,
    /// Why, when most of those sessions agree on the kind of thing.
    pub cause: Option<Cause>,
}

/// A corner that used to cost time and has stopped.
#[derive(Debug, Clone, PartialEq)]
pub struct Fixed {
    pub number: usize,
    pub apex: f32,
    pub from_ms: i32,
    pub to_ms: i32,
}

/// One place, over every session driven there.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub place: Place,
    /// Oldest first.
    pub points: Vec<Point>,
    /// The typical lap. Not the best one: a best is the luckiest lap of the
    /// evening, and it falls with the number of laps driven.
    pub pace: Trend,
    /// The lap-to-lap spread.
    pub steadiness: Trend,
    /// Worst first.
    pub weak: Vec<Weak>,
    pub fixed: Vec<Fixed>,
    /// What the engineer used to say here in session after session, and has
    /// not in the last two. In English; the dictionary knows them.
    pub settled: Vec<String>,
    /// How many of the recent sessions had corners to compare.
    pub corner_sessions: usize,
    /// Typical lap less best lap, over the last three sessions.
    pub off_the_best_ms: Option<i32>,
}

/// Read one place's sessions.
pub fn of(journal: &Journal, place: &Place) -> Progress {
    let sessions = journal.at(place);
    let usable: Vec<&Session> = sessions
        .iter()
        .copied()
        .filter(|session| session.racing_laps >= ENOUGH_LAPS && session.typical_ms.is_some())
        .collect();
    let recent = &usable[usable.len().saturating_sub(TREND_OVER)..];

    // A middle lap is known to about the spread over the root of the laps, and
    // a spread to about itself over the root of twice as many.
    let lap_spread = |session: &Session| session.spread_ms.unwrap_or(0) as f64;
    let laps = |session: &Session| session.racing_laps.max(1) as f64;
    let pace = trend(
        &recent
            .iter()
            .filter_map(|session| session.typical_ms.map(f64::from))
            .collect::<Vec<_>>(),
        &recent
            .iter()
            .map(|session| lap_spread(session) / laps(session).sqrt())
            .collect::<Vec<_>>(),
    );
    let spreads: Vec<&Session> = recent
        .iter()
        .copied()
        .filter(|session| session.spread_ms.is_some())
        .collect();
    let steadiness = trend(
        &spreads
            .iter()
            .map(|session| lap_spread(session))
            .collect::<Vec<_>>(),
        &spreads
            .iter()
            .map(|session| lap_spread(session) / (2.0 * laps(session)).sqrt())
            .collect::<Vec<_>>(),
    );

    let tracked = tracked(&sessions);
    let mut weak: Vec<Weak> = tracked.iter().filter_map(Tracked::weak).collect();
    weak.sort_by_key(|corner| -corner.lost_ms);
    let mut gaps: Vec<i32> = usable
        .iter()
        .rev()
        .take(3)
        .filter_map(|session| Some(session.typical_ms? - session.best_ms?))
        .collect();

    Progress {
        place: place.clone(),
        points: sessions.iter().map(|session| Point::of(session)).collect(),
        pace,
        steadiness,
        weak,
        fixed: tracked.iter().filter_map(Tracked::fixed).collect(),
        settled: settled(&sessions),
        corner_sessions: with_corners(&sessions).len(),
        off_the_best_ms: median(&mut gaps),
    }
}

/// The recent sessions whose corners were measured, newest first.
fn with_corners<'a>(sessions: &[&'a Session]) -> Vec<&'a Session> {
    sessions
        .iter()
        .rev()
        .copied()
        .filter(|session| !session.corners.is_empty())
        .take(CORNERS_OVER)
        .collect()
}

/// One corner, followed back through the sessions. Newest first.
struct Tracked<'a> {
    seen: Vec<&'a CornerPage>,
}

/// Follow each corner of the newest session back through the others, by where
/// it is and never by its number.
fn tracked<'a>(sessions: &[&'a Session]) -> Vec<Tracked<'a>> {
    let recent = with_corners(sessions);
    let Some((newest, older)) = recent.split_first() else {
        return Vec::new();
    };
    let mut found: Vec<Tracked<'a>> = newest
        .corners
        .iter()
        .map(|corner| Tracked { seen: vec![corner] })
        .collect();
    for session in older {
        for (at, anchor) in newest.corners.iter().enumerate() {
            let same = nearest(
                anchor.apex,
                anchor.direction,
                session
                    .corners
                    .iter()
                    .map(|corner| (corner.apex, corner.direction)),
            );
            // Two corners of the newest session can both be nearest to one old
            // one — a chicane that was once read as a single corner. It
            // belongs to whichever is nearer.
            let Some(corner) = same.map(|at| &session.corners[at]) else {
                continue;
            };
            let nearer_elsewhere = newest.corners.iter().enumerate().any(|(other, there)| {
                other != at
                    && there.direction == anchor.direction
                    && apart(there.apex, corner.apex) < apart(anchor.apex, corner.apex)
            });
            if !nearer_elsewhere {
                found[at].seen.push(corner);
            }
        }
    }
    found
}

fn costly(corner: &CornerPage) -> bool {
    corner.lost_ms >= WORTH_MS
}

fn typical_loss<'a>(corners: impl Iterator<Item = &'a CornerPage>) -> i32 {
    let mut lost: Vec<i32> = corners.map(|corner| corner.lost_ms).collect();
    median(&mut lost).unwrap_or(0)
}

impl Tracked<'_> {
    /// Fixed: the last two sessions both at half of what it cost before, or
    /// under a twentieth — the coach's own rule for a corner, held for two
    /// sessions instead of one lap.
    fn fixed(&self) -> Option<Fixed> {
        let (now, before) = self.seen.split_at_checked(2)?;
        let was: Vec<&&CornerPage> = before.iter().filter(|corner| costly(corner)).collect();
        if was.len() < 2 || was.len() * 3 < before.len() * 2 {
            return None;
        }
        let from_ms = typical_loss(was.into_iter().copied());
        let to_ms = now.iter().map(|corner| corner.lost_ms).max()?;
        (to_ms <= (from_ms / 2).max(50)).then(|| Fixed {
            number: self.seen[0].number,
            apex: self.seen[0].apex,
            from_ms,
            to_ms,
        })
    }

    /// Weak: it cost time in two sessions out of three, and it is not fixed.
    fn weak(&self) -> Option<Weak> {
        let of = self.seen.len();
        let lost: Vec<&CornerPage> = self
            .seen
            .iter()
            .copied()
            .filter(|corner| costly(corner))
            .collect();
        let lately = self.seen.iter().take(2).any(|corner| costly(corner));
        if of < ENOUGH_CORNERS || lost.len() * 3 < of * 2 || !lately || self.fixed().is_some() {
            return None;
        }
        let newest = self.seen[0];
        Some(Weak {
            number: newest.number,
            apex: newest.apex,
            direction: newest.direction,
            min_speed: newest.min_speed,
            in_sessions: lost.len(),
            of_sessions: of,
            lost_ms: typical_loss(lost.iter().copied()),
            cause: common_cause(&lost),
        })
    }
}

/// The cause most of these sessions share: first the kind of thing — braking,
/// line, minimum speed, throttle — because "earlier" one night and "softer"
/// the next are both the brakes, and then the commonest one of that kind.
fn common_cause(corners: &[&CornerPage]) -> Option<Cause> {
    let named: Vec<Cause> = corners.iter().filter_map(|corner| corner.cause).collect();
    let mut kinds: BTreeMap<Kind, usize> = BTreeMap::new();
    for kind in named.iter().filter_map(|cause| cause.what.kind()) {
        *kinds.entry(kind).or_default() += 1;
    }
    let (kind, times) = kinds.into_iter().rev().max_by_key(|(_, times)| *times)?;
    if times * 2 <= corners.len() {
        return None;
    }
    let mut whats: BTreeMap<What, Vec<Option<f32>>> = BTreeMap::new();
    for cause in named.iter().filter(|cause| cause.what.kind() == Some(kind)) {
        whats.entry(cause.what).or_default().push(cause.by);
    }
    let (what, by) = whats.into_iter().rev().max_by_key(|(_, by)| by.len())?;
    let mut by: Vec<f32> = by.into_iter().flatten().collect();
    Some(Cause {
        what,
        by: median_f32(&mut by),
    })
}

/// What the engineer said in at least two of the earlier sessions here and in
/// neither of the last two.
fn settled(sessions: &[&Session]) -> Vec<String> {
    let recent = &sessions[sessions.len().saturating_sub(CORNERS_OVER)..];
    // A session of one lap in the garage heard nothing because nothing was
    // driven, and is not evidence of anything being put right.
    let driven: Vec<&Session> = recent
        .iter()
        .copied()
        .filter(|session| session.racing_laps >= ENOUGH_LAPS)
        .collect();
    let Some(cut) = driven.len().checked_sub(2) else {
        return Vec::new();
    };
    let (before, lately) = driven.split_at(cut);
    let mut found: Vec<String> = Vec::new();
    for said in before.iter().flat_map(|session| &session.findings) {
        let heard = |sessions: &[&Session]| {
            sessions
                .iter()
                .filter(|session| session.findings.iter().any(|one| one.same_thing_as(said)))
                .count()
        };
        if heard(before) >= 2
            && heard(lately) == 0
            && !found
                .iter()
                .any(|there| there.eq_ignore_ascii_case(&said.component))
        {
            found.push(said.component.clone());
        }
    }
    found
}

/// How quick a corner is, by its slowest point.
///
/// **This program's own cut, not a standard one** — there is none — so every
/// sentence that uses it says the numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Speed {
    /// Under 100 km/h.
    Slow,
    /// 100 to 160.
    Medium,
    /// Over 160.
    Fast,
}

impl Speed {
    pub fn of(kmh: f32) -> Self {
        if kmh < 100.0 {
            Speed::Slow
        } else if kmh <= 160.0 {
            Speed::Medium
        } else {
            Speed::Fast
        }
    }
}

/// The same mistake at different circuits: not a corner to learn, a habit.
#[derive(Debug, Clone, PartialEq)]
pub struct Habit {
    pub speed: Speed,
    pub what: What,
    /// How many corners show it, of how many of that speed that cost time.
    pub corners: usize,
    pub of: usize,
    pub circuits: usize,
    /// What it typically costs at each.
    pub lost_ms: i32,
}

/// The same thing going wrong in one kind of corner, on at least two circuits.
///
/// Each circuit counts once, in the car it has been driven in most: the same
/// hairpin in three cars is one hairpin.
pub fn habits(journal: &Journal) -> Vec<Habit> {
    let mut circuits: BTreeMap<(String, String, String), (usize, Vec<Weak>)> = BTreeMap::new();
    for (place, _) in journal.places() {
        let sessions = journal.at(&place);
        let weight = with_corners(&sessions).len();
        let weak: Vec<Weak> = tracked(&sessions)
            .iter()
            .filter_map(Tracked::weak)
            .collect();
        let here = circuits
            .entry((place.game, place.circuit, place.layout))
            .or_default();
        if weight > here.0 {
            *here = (weight, weak);
        }
    }

    let mut costing: BTreeMap<Speed, usize> = BTreeMap::new();
    type Shown = (Vec<i32>, std::collections::BTreeSet<usize>);
    let mut shown: BTreeMap<(Speed, What), Shown> = BTreeMap::new();
    for (circuit, (_, weak)) in circuits.values().enumerate() {
        for corner in weak {
            // Nothing measured is not a corner taken at a standstill.
            if corner.min_speed <= 0.0 {
                continue;
            }
            let speed = Speed::of(corner.min_speed);
            *costing.entry(speed).or_default() += 1;
            let Some(cause) = corner.cause else { continue };
            // Late on the throttle, measured or not, is one habit.
            let what = match cause.what {
                What::PowerEarlier => What::ThrottleSooner,
                other => other,
            };
            let (lost, on) = shown.entry((speed, what)).or_default();
            lost.push(corner.lost_ms);
            on.insert(circuit);
        }
    }

    let mut found: Vec<Habit> = shown
        .into_iter()
        .filter_map(|((speed, what), (mut lost, on))| {
            let of = costing.get(&speed).copied().unwrap_or(0);
            (lost.len() >= 3 && on.len() >= 2 && lost.len() * 2 >= of).then(|| Habit {
                speed,
                what,
                corners: lost.len(),
                of,
                circuits: on.len(),
                lost_ms: median(&mut lost).unwrap_or(0),
            })
        })
        .collect();
    found.sort_by_key(|habit| -(habit.lost_ms * habit.corners as i32));
    found
}

// ---- The words.

impl Progress {
    /// Whether the laps are closer together, unless that would only repeat
    /// what [`Trend::pace`] has just said about there being too few of them.
    pub fn steadiness_line(&self, ru: bool) -> Option<String> {
        Some(self.steadiness.steadiness(ru)).filter(|line| *line != self.pace.pace(ru))
    }
}

impl Trend {
    /// Whether the driver is quicker, in a sentence.
    pub fn pace(&self, ru: bool) -> String {
        match *self {
            Trend::TooFew { have } => too_few(have, ru),
            Trend::WithinTheSpread {
                spread_ms, over, ..
            } => tr_fmt(
                "No change can be shown yet: over {0} sessions the typical lap would have to move by more than {1} to stand out from how much they differ anyway",
                ru,
                &[&over.to_string(), &seconds(spread_ms, ru)],
            ),
            Trend::Better { by_ms, over, .. } => tr_fmt(
                "Quicker: the typical lap came down by about {0} over {1} sessions, more than their spread explains",
                ru,
                &[&seconds(by_ms, ru), &over.to_string()],
            ),
            Trend::Worse { by_ms, over, .. } => tr_fmt(
                "Slower: the typical lap went up by about {0} over {1} sessions, more than their spread explains",
                ru,
                &[&seconds(by_ms, ru), &over.to_string()],
            ),
        }
    }

    /// Whether the laps are closer together, in a sentence.
    pub fn steadiness(&self, ru: bool) -> String {
        match *self {
            Trend::TooFew { have } => too_few(have, ru),
            Trend::WithinTheSpread { .. } => {
                "Consistency has not measurably changed".tr(ru).to_string()
            }
            Trend::Better { by_ms, .. } => tr_fmt(
                "Steadier: the lap-to-lap spread came down by about {0}",
                ru,
                &[&seconds(by_ms, ru)],
            ),
            Trend::Worse { by_ms, .. } => tr_fmt(
                "Less steady: the lap-to-lap spread went up by about {0}",
                ru,
                &[&seconds(by_ms, ru)],
            ),
        }
    }
}

fn too_few(have: usize, ru: bool) -> String {
    tr_fmt(
        "Not enough yet: {0} of the {1} sessions this needs, each with at least {2} clean laps",
        ru,
        &[
            &have.to_string(),
            &ENOUGH_SESSIONS.to_string(),
            &ENOUGH_LAPS.to_string(),
        ],
    )
}

/// `T5 · 34% of the lap`: the number moves when a lap is read differently and
/// the place does not, so both are said.
pub(super) fn corner_name(number: usize, apex: f32, ru: bool) -> String {
    tr_fmt(
        "T{0} · {1}% of the lap",
        ru,
        &[&number.to_string(), &format!("{:.0}", apex * 100.0)],
    )
}

impl What {
    /// What goes wrong, as a habit is named.
    pub fn named(self, ru: bool) -> &'static str {
        match self {
            What::BrakeLater => "braking too early",
            What::BrakeHarder => "braking too softly",
            What::EaseOffTheBrake => "letting go of the brake in one movement",
            What::ReleaseSooner => "staying on the brake too long",
            What::ArriveFaster => "arriving too slowly",
            What::CarrySpeed => "too little speed through the middle",
            What::ThrottleSooner | What::PowerEarlier => "late on the throttle",
            What::LeaveFaster => "too little speed on the way out",
            What::Line => "off the best lap's line",
            What::Unnamed => "no single cause",
        }
        .tr(ru)
    }
}

impl Weak {
    pub fn name(&self, ru: bool) -> String {
        corner_name(self.number, self.apex, ru)
    }

    /// Why, in a few words.
    pub fn why(&self, ru: bool) -> &'static str {
        self.cause
            .map_or(What::Unnamed, |cause| cause.what)
            .named(ru)
    }

    /// "in 5 of 6 sessions, 0.12 s a lap".
    pub fn how_often(&self, ru: bool) -> String {
        tr_fmt(
            "in {0} of {1} sessions, about {2} a lap",
            ru,
            &[
                &self.in_sessions.to_string(),
                &self.of_sessions.to_string(),
                &seconds(self.lost_ms, ru),
            ],
        )
    }
}

impl Fixed {
    pub fn said(&self, ru: bool) -> String {
        tr_fmt(
            "T{0} no longer costs what it did: {1} a lap before, {2} at most in the last two sessions",
            ru,
            &[
                &self.number.to_string(),
                &seconds(self.from_ms, ru),
                &seconds(self.to_ms, ru),
            ],
        )
    }
}

impl Habit {
    pub fn said(&self, ru: bool) -> String {
        let template = match self.speed {
            Speed::Slow => {
                "Slow corners, under 100 km/h: {0} — in {1} of the {2} that cost you time, on {3} circuits, about {4} each"
            }
            Speed::Medium => {
                "Medium corners, 100 to 160 km/h: {0} — in {1} of the {2} that cost you time, on {3} circuits, about {4} each"
            }
            Speed::Fast => {
                "Fast corners, over 160 km/h: {0} — in {1} of the {2} that cost you time, on {3} circuits, about {4} each"
            }
        };
        tr_fmt(
            template,
            ru,
            &[
                self.what.named(ru),
                &self.corners.to_string(),
                &self.of.to_string(),
                &self.circuits.to_string(),
                &seconds(self.lost_ms, ru),
            ],
        )
    }
}

impl Progress {
    /// What was put right here, in sentences.
    pub fn put_right(&self, ru: bool) -> Vec<String> {
        let mut said: Vec<String> = self.fixed.iter().map(|fixed| fixed.said(ru)).collect();
        said.extend(self.settled.iter().map(|component| {
            tr_fmt(
                "{0}: the engineer used to bring it up here and has not in the last two sessions",
                ru,
                &[component.tr(ru)],
            )
        }));
        said
    }

    /// Why there are no weak corners to list, when there are none.
    pub fn no_weak_corners(&self, ru: bool) -> String {
        if self.corner_sessions < ENOUGH_CORNERS {
            tr_fmt(
                "Not enough yet: {0} of the {1} sessions this needs, each with three clean laps and their telemetry",
                ru,
                &[
                    &self.corner_sessions.to_string(),
                    &ENOUGH_CORNERS.to_string(),
                ],
            )
        } else {
            "No corner keeps costing you time from one session to the next"
                .tr(ru)
                .to_string()
        }
    }
}
