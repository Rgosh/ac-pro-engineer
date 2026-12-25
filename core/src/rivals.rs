//! Who is ahead and behind on the road, by how many seconds, and whether that
//! is changing.
//!
//! # How a gap is measured
//!
//! **By passing times, the way a timing loop does it.** The lap is cut into
//! [`MARKS`] marks. The moment each car passes each of them is written down,
//! and the gap between two cars is how long after the one in front the other
//! passed the same mark. That is the time a driver means by "two seconds": it
//! does not swell on a straight and shrink in a hairpin, which metres divided
//! by speed does twice in every corner.
//!
//! Metres over speed is the second choice ([`Method::Distance`]), used where
//! there is no passing time to compare — the first seconds of a session, a
//! car just out of the pits — or where a passing time answers the wrong
//! question: a car that has all but stopped ahead went by that mark half a
//! minute ago and is two seconds away.
//!
//! A game says where a car is a few times a second, so a passing time is
//! drawn between the two looks either side of the mark. Without that every
//! gap on rFactor 2 would be a multiple of its 0.2 s.
//!
//! # A game that gives only a point in space
//!
//! Competizione. The marks are laid on the road as the driver drives over
//! them, and another car is placed by the nearest stretch between two marks.
//! So a car *behind* is known once there is any road behind, and a car
//! *ahead* only where the driver has already been — on the first lap, not at
//! all. That is said ([`Silence::Learning`]) rather than guessed. Nor does
//! such a game say who is in the pit lane, so a car is on the road when it is
//! within [`ROAD_M`] of the line the driver took.
//!
//! # Closing
//!
//! **Against the same mark a lap ago**, never against a second ago: two cars
//! holding station gain and lose half a second on each other through every
//! corner. So nothing is said about closing until the two have been round
//! once together, and the laps to catch follow from that figure.
//!
//! # What is left out
//!
//! A car in the pits is on no list, and everybody's gap is withheld while the
//! driver is. A car that jumps — back to its garage, reconnecting — starts
//! its passing times again. One that vanishes is gone from the next tick.

use std::collections::HashMap;

use crate::games::reading::{Name, Reading, SessionKind, Status};
use crate::i18n::{Translate, tr_fmt};

/// Marks round the lap: 20 metres apart at Monza, 80 at the Nordschleife.
pub const MARKS: usize = 256;
/// Points the driver's own line is kept at, for a game that gives only
/// positions: 25 metres apart at the Nordschleife, close enough that the
/// straight between two of them does not cut a hairpin.
const ROAD_POINTS: usize = 1024;
/// How many cars each way are kept.
pub const SHOWN: usize = 4;
/// The furthest a car may be from the driver's own line and still be on the
/// road, for a game that gives only a point in space: a lane and a half
/// either way, and short of a pit lane beside the straight.
const ROAD_M: f32 = 15.0;
/// How much of a lap a car may cover between two looks before it has been
/// moved rather than driven.
const JUMP: f32 = 0.05;
/// A look older than this is a car that was standing still, not one that
/// covered the ground since at one speed.
const LOOK_MS: f64 = 400.0;
/// Past this a gap is not a fight and is not a number worth drawing.
const LONGEST_GAP_S: f32 = 120.0;
/// A car slower than this, in km/h, has all but stopped...
const STOPPED_KMH: f32 = 20.0;
/// ...and matters to one going faster than this.
const RACING_KMH: f32 = 60.0;
/// How quickly the number shown follows the one measured.
const SETTLE_MS: f64 = 1_500.0;
/// A measured gap further than this from the one shown is news, not noise.
const NEWS_S: f32 = 1.0;
/// Marks that have to be compared with the lap before a trend is said.
const TREND_AFTER: u32 = 12;
/// A tenth of a second a lap either way is two cars holding station.
const STEADY_S: f32 = 0.1;
/// Further off than this, "laps to catch" is arithmetic and not a forecast.
const LONGEST_CHASE: f32 = 60.0;
/// A lap difference has to hold this long: the lap count and the distance
/// round the lap do not turn over on the same tick in every game.
const LAP_HOLD_MS: f64 = 1_000.0;
/// Nothing read for this long, and the passing times are of another drive.
const LOST_MS: u64 = 3_000;

/// How a gap was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// The two cars' times past the same mark.
    Passing,
    /// Metres between them over the speed of the one behind.
    Distance,
}

/// What the gap has done since this point a lap ago.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Trend {
    /// Not a lap together yet.
    #[default]
    Unknown,
    Closing,
    Steady,
    Opening,
}

impl Trend {
    /// The word for a screen, or nothing while there is nothing to say.
    pub fn word(self, russian: bool) -> &'static str {
        match self {
            Trend::Unknown => "",
            Trend::Closing => "closing".tr(russian),
            Trend::Steady => "holding".tr(russian),
            Trend::Opening => "opening".tr(russian),
        }
    }
}

/// One car on the road near the driver.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rival {
    pub id: i32,
    /// Empty where the game gives none; see [`Rival::label`].
    pub name: Name,
    pub number: Name,
    pub class: Name,
    /// `None` where either class is not published.
    pub same_class: Option<bool>,
    pub place: Option<i32>,
    /// The game's own, or counted from the places of that class.
    pub class_place: Option<i32>,
    /// Seconds, never negative. `None` until it can be measured.
    pub gap_s: Option<f32>,
    pub method: Option<Method>,
    pub trend: Trend,
    /// Seconds the gap grew over the last lap; negative is closing.
    pub per_lap_s: Option<f32>,
    /// Laps until the one behind is on the one ahead, at this rate.
    pub laps_to_catch: Option<f32>,
    /// Whole laps this car is ahead (or, negative, down) in a race. `None`
    /// outside one and where the game does not count laps.
    pub laps_ahead: Option<i32>,
}

impl Rival {
    /// What to call it: the driver, the number on the door, or — in words, so
    /// that it is not taken for that — the game's own number for the car,
    /// where it has one.
    pub fn label(&self, russian: bool) -> String {
        if !self.name.is_empty() {
            self.name.to_string()
        } else if !self.number.is_empty() {
            format!("#{}", self.number)
        } else if self.id < 0 {
            "another car".tr(russian).to_string()
        } else {
            tr_fmt("car {0}", russian, &[&self.id.to_string()])
        }
    }

    /// What the gap is doing, and in how many laps it is gone: "closing, 5 L".
    pub fn outlook(&self, russian: bool) -> String {
        match self.laps_to_catch {
            Some(laps) => tr_fmt(
                "closing, {0} L",
                russian,
                &[&format!("{:.0}", laps.ceil().max(1.0))],
            ),
            None => self.trend.word(russian).to_string(),
        }
    }

    /// "+1 L", "−2 L", or nothing for a car on the same lap.
    pub fn laps_word(&self, russian: bool) -> Option<String> {
        let laps = self.laps_ahead.filter(|&laps| laps != 0)?;
        let sign = if laps > 0 { '+' } else { '\u{2212}' };
        Some(format!(
            "{sign}{} {}",
            laps.unsigned_abs(),
            "L|laps".tr(russian)
        ))
    }
}

/// Why there is nothing on the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Silence {
    /// The game does not publish the other cars.
    OnlyYours,
    /// This session came from another copy, which does not send them.
    NotSent,
    /// Not driving: a menu, a pause, a replay.
    NotDriving,
    /// The driver is in the pit lane.
    InPits,
    /// There are cars, and none of them can be placed on the lap yet.
    Learning,
    /// Nobody else is on the road.
    Alone,
}

impl Silence {
    pub fn said(self, russian: bool) -> &'static str {
        match self {
            Silence::OnlyYours => {
                "This game publishes only your own car: no gaps and no spotter here."
            }
            Silence::NotSent => "A shared session carries the driver's car, not the others.",
            Silence::NotDriving => "The gaps are measured while you are driving.",
            Silence::InPits => "In the pit lane. The gaps come back on the track.",
            Silence::Learning => {
                "This game gives positions only: a car ahead is placed once you have driven that stretch yourself."
            }
            Silence::Alone => "No other car on the road.",
        }
        .tr(russian)
    }
}

/// The cars either side of the driver, nearest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// Why both lists are empty, when they are.
    pub silence: Option<Silence>,
    pub ahead: Vec<Rival>,
    pub behind: Vec<Rival>,
}

impl Default for Picture {
    fn default() -> Self {
        Self::silent(Silence::NotDriving)
    }
}

impl Picture {
    fn silent(why: Silence) -> Self {
        Self {
            silence: Some(why),
            ahead: Vec::new(),
            behind: Vec::new(),
        }
    }
}

/// `b` after `a` round the lap, −0.5..0.5: positive is further on, whichever
/// side of the line either of them is.
fn ahead_by(a: f32, b: f32) -> f32 {
    let apart = (b - a).rem_euclid(1.0);
    if apart > 0.5 { apart - 1.0 } else { apart }
}

/// When one car passed each mark, and what its gap was there last time.
#[derive(Debug, Clone)]
struct Passed {
    /// Where it was when it was last seen to have moved, and when.
    last: Option<(f32, f64)>,
    /// The clock at each mark; NaN where it has not been.
    at: Vec<f64>,
    /// The mark it passed last, and how many times it has been round.
    newest: Option<usize>,
    turns: u32,
}

impl Default for Passed {
    fn default() -> Self {
        Self {
            last: None,
            at: vec![f64::NAN; MARKS],
            newest: None,
            turns: 0,
        }
    }
}

impl Passed {
    fn forget(&mut self) {
        // Asked every tick of a car in the pits; there is nothing to forget
        // twice.
        if self.last.is_some() {
            *self = Self {
                // On by two, so that no gap from before is ever taken for the
                // one a lap ago.
                turns: self.turns.saturating_add(2),
                ..Self::default()
            };
        }
    }

    /// The car is at `now_at` at `clock`.
    fn seen(&mut self, now_at: f32, clock: f64) {
        let Some((from, when)) = self.last else {
            self.last = Some((now_at, clock));
            return;
        };
        let step = ahead_by(from, now_at);
        if step == 0.0 {
            // The same look again: the game has not written since.
            return;
        }
        if step.abs() > JUMP {
            self.forget();
            self.last = Some((now_at, clock));
            return;
        }
        self.last = Some((now_at, clock));
        // Rolling backwards passes nothing.
        if step < 0.0 {
            return;
        }
        let began = when.max(clock - LOOK_MS);
        let marks = MARKS as f32;
        let mut mark = (from * marks).floor() + 1.0;
        while mark <= (from + step) * marks {
            let share = ((mark / marks - from) / step).clamp(0.0, 1.0);
            let index = mark as usize % MARKS;
            if index == 0 {
                self.turns = self.turns.saturating_add(1);
            }
            self.at[index] = began + (clock - began) * f64::from(share);
            self.newest = Some(index);
            mark += 1.0;
        }
    }
}

/// The gap to one car, and its history.
#[derive(Debug, Clone)]
struct Gap {
    /// Signed: positive while that car is ahead.
    shown: Option<(f32, f64, Method)>,
    /// The signed gap at each mark, and which time round it was.
    before: Vec<(u32, f32)>,
    /// Which of the two was in front when it was last compared.
    ahead: Option<bool>,
    /// The last mark compared, so one passing counts once.
    compared: Option<(u32, usize)>,
    per_lap: Option<f32>,
    samples: u32,
    laps_ahead: Option<i32>,
    laps_seen: Option<(i32, f64)>,
}

impl Default for Gap {
    fn default() -> Self {
        Self {
            shown: None,
            before: vec![(u32::MAX, 0.0); MARKS],
            ahead: None,
            compared: None,
            per_lap: None,
            samples: 0,
            laps_ahead: None,
            laps_seen: None,
        }
    }
}

impl Gap {
    fn settle(&mut self, gap: f32, clock: f64, method: Method) {
        self.shown = Some(match self.shown {
            Some((shown, when, how))
                if how == method
                    && shown.signum() == gap.signum()
                    && (shown - gap).abs() < NEWS_S =>
            {
                let share = 1.0 - (-(clock - when).max(0.0) / SETTLE_MS).exp();
                (shown + (gap - shown) * share as f32, clock, method)
            }
            _ => (gap, clock, method),
        });
    }

    /// Which of the two is in front now. Once they have swapped, everything
    /// before is about another chase — and by another count, since the turns
    /// are the ones of whichever car is behind.
    fn side(&mut self, ahead: bool) {
        if self.ahead.replace(ahead) != Some(ahead) {
            self.before.fill((u32::MAX, 0.0));
            self.compared = None;
            self.per_lap = None;
            self.samples = 0;
        }
    }

    /// The gap at this mark, against the same one a lap ago.
    fn compare(&mut self, turn: u32, mark: usize, gap: f32) {
        if self.compared == Some((turn, mark)) {
            return;
        }
        self.compared = Some((turn, mark));
        let (last_turn, last) = std::mem::replace(&mut self.before[mark], (turn, gap));
        if last_turn.checked_add(1) != Some(turn) {
            // Nothing here from a lap ago: a figure from before the break is
            // about a chase that has gone.
            self.per_lap = None;
            self.samples = 0;
            return;
        }
        let grew = gap.abs() - last.abs();
        self.samples = self.samples.saturating_add(1);
        self.per_lap = Some(match self.per_lap {
            Some(so_far) => so_far + (grew - so_far) * 0.15,
            None => grew,
        });
    }

    fn trend(&self) -> (Trend, Option<f32>) {
        match self.per_lap.filter(|_| self.samples >= TREND_AFTER) {
            None => (Trend::Unknown, None),
            Some(grew) if grew < -STEADY_S => (Trend::Closing, Some(grew)),
            Some(grew) if grew > STEADY_S => (Trend::Opening, Some(grew)),
            Some(grew) => (Trend::Steady, Some(grew)),
        }
    }

    /// Whole laps between the two, once the same answer has held.
    fn laps(&mut self, found: Option<i32>, clock: f64) -> Option<i32> {
        let Some(found) = found else {
            self.laps_seen = None;
            self.laps_ahead = None;
            return None;
        };
        match self.laps_seen {
            Some((laps, since)) if laps == found => {
                if clock - since >= LAP_HOLD_MS {
                    self.laps_ahead = Some(found);
                }
            }
            _ => self.laps_seen = Some((found, clock)),
        }
        self.laps_ahead
    }
}

/// The road as the driver has driven it: where each of [`ROAD_POINTS`]
/// is in the world.
#[derive(Debug, Clone)]
struct Road {
    at: Vec<Option<[f32; 3]>>,
}

impl Default for Road {
    fn default() -> Self {
        Self {
            at: vec![None; ROAD_POINTS],
        }
    }
}

impl Road {
    /// The driver has gone from one place on the lap to another, seen at two
    /// points in space: every road point between them is on that line.
    fn lay(&mut self, (from, a): (f32, [f32; 3]), (to, b): (f32, [f32; 3])) {
        let step = ahead_by(from, to);
        if !(step > 0.0 && step <= JUMP) || a == [0.0; 3] || b == [0.0; 3] {
            return;
        }
        let points = ROAD_POINTS as f32;
        let mut point = (from * points).floor() + 1.0;
        while point <= (from + step) * points {
            let share = ((point / points - from) / step).clamp(0.0, 1.0);
            self.at[point as usize % ROAD_POINTS] = Some(std::array::from_fn(|axis| {
                a[axis] + (b[axis] - a[axis]) * share
            }));
            point += 1.0;
        }
    }

    /// How far round the lap this point is, or `None` where it is nowhere
    /// near road that has been driven.
    ///
    /// Looked for first near where the car was last: where a circuit runs
    /// back beside itself, both stretches are within reach, and only one is
    /// the next place it could have got to.
    fn place(&self, point: [f32; 3], was: Option<f32>) -> Option<f32> {
        let around = |from: usize, count: usize| {
            (0..count)
                .filter_map(|n| self.on_stretch((from + n) % ROAD_POINTS, point))
                .min_by(|a, b| a.1.total_cmp(&b.1))
        };
        let near = was.and_then(|was| {
            let mark = (was * ROAD_POINTS as f32) as usize % ROAD_POINTS;
            around((mark + ROAD_POINTS - 24) % ROAD_POINTS, 49)
        });
        near.or_else(|| around(0, ROAD_POINTS)).map(|(at, _)| at)
    }

    /// Where on the stretch after `mark`, and how far off it in metres.
    fn on_stretch(&self, mark: usize, point: [f32; 3]) -> Option<(f32, f32)> {
        let (a, b) = (self.at[mark]?, self.at[(mark + 1) % ROAD_POINTS]?);
        let along: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
        let to: [f32; 3] = std::array::from_fn(|i| point[i] - a[i]);
        let length_sq: f32 = along.iter().map(|d| d * d).sum();
        if length_sq <= f32::EPSILON {
            return None;
        }
        let share =
            (to.iter().zip(along).map(|(t, d)| t * d).sum::<f32>() / length_sq).clamp(0.0, 1.0);
        let off = (0..3)
            .map(|i| (to[i] - along[i] * share).powi(2))
            .sum::<f32>()
            .sqrt();
        (off <= ROAD_M).then(|| (((mark as f32 + share) / ROAD_POINTS as f32).fract(), off))
    }
}

/// One other car's memory.
#[derive(Debug, Clone, Default)]
struct Known {
    name: Name,
    passed: Passed,
    gap: Gap,
}

/// The gaps' memory between ticks. One a front end, fed every reading.
#[derive(Debug, Clone, Default)]
pub struct Rivals {
    /// Milliseconds of driving, which a pause does not add to.
    clock: f64,
    last_tick: Option<u64>,
    /// The car, the circuit and the session all of this is about.
    here: Option<(String, String, SessionKind)>,
    me: Passed,
    /// Where the driver was on the last look: on the lap, and in space.
    was: Option<(f32, [f32; 3])>,
    road: Road,
    cars: HashMap<i32, Known>,
    picture: Picture,
}

/// What both ends of a gap are made of.
struct End<'a> {
    passed: &'a Passed,
    speed_kmh: Option<f32>,
}

impl Rivals {
    pub fn picture(&self) -> &Picture {
        &self.picture
    }

    /// One reading, at a clock in milliseconds of any origin.
    pub fn update(&mut self, now_ms: u64, reading: &Reading) -> &Picture {
        self.picture = match self.look(now_ms, reading) {
            Ok(picture) => picture,
            Err(why) => Picture::silent(why),
        };
        &self.picture
    }

    fn look(&mut self, now_ms: u64, reading: &Reading) -> Result<Picture, Silence> {
        if !reading.capabilities.other_cars {
            return Err(Silence::OnlyYours);
        }
        let around = reading.around.as_ref().ok_or(Silence::NotSent)?;
        let (session, fixed) = (&reading.session, &reading.fixed);
        let here = (fixed.car_model.clone(), fixed.track.clone(), session.kind);
        if self.here.as_ref() != Some(&here) {
            let same_road = self.here.as_ref().is_some_and(|was| was.1 == here.1);
            let road = std::mem::take(&mut self.road);
            *self = Self {
                here: Some(here),
                ..Self::default()
            };
            if same_road {
                self.road = road;
            }
        }
        if session.status != Status::Live {
            // A pause stops the clock and keeps the times: they are as good
            // as they were when the session goes on.
            self.last_tick = None;
            return Err(Silence::NotDriving);
        }
        if let Some(last) = self.last_tick {
            let passed = now_ms.saturating_sub(last);
            if passed > LOST_MS {
                self.me.forget();
                self.cars.clear();
            }
            self.clock += passed as f64;
        }
        self.last_tick = Some(now_ms);
        let clock = self.clock;

        let me_at = session.track_position;
        self.drive(me_at, session.car_position_m, session.in_pit_lane);

        // Seen this tick or gone: an id is given to the next car that joins.
        self.cars
            .retain(|id, _| around.cars.iter().any(|car| car.id == *id));

        let length = fixed.track_length_m;
        let race = session.kind == SessionKind::Race;
        let my_class = Name::new(&fixed.car_class);
        let me = End {
            passed: &self.me,
            speed_kmh: Some(reading.car.speed_kmh),
        };
        let mut near: Vec<(f32, Rival)> = Vec::new();
        let mut on_the_road = false;
        for car in &around.cars {
            let known = self.cars.entry(car.id).or_default();
            if known.name != car.name {
                *known = Known {
                    name: car.name,
                    ..Known::default()
                };
            }
            if car.in_pit_lane == Some(true) {
                if known.passed.last.is_some() {
                    known.passed.forget();
                    known.gap = Gap::default();
                }
                continue;
            }
            on_the_road = true;
            let was = known.passed.last.map(|(at, _)| at);
            let Some(at) = car
                .track_position
                .or_else(|| self.road.place(car.position_m?, was))
            else {
                known.passed.forget();
                continue;
            };
            known.passed.seen(at, clock);
            if session.in_pit_lane {
                continue;
            }

            let apart = ahead_by(me_at, at);
            let them = End {
                passed: &known.passed,
                speed_kmh: car.speed_kmh,
            };
            let (follower, leader) = match apart >= 0.0 {
                true => (&me, &them),
                false => (&them, &me),
            };
            let sign = if apart >= 0.0 { 1.0 } else { -1.0 };
            known.gap.side(apart >= 0.0);
            let passing = between(follower.passed, leader.passed, clock);
            let measured = match passing {
                Some((gap, _)) if !all_but_stopped(leader, follower) => {
                    Some((gap, Method::Passing))
                }
                _ => over_distance(apart.abs() * length, follower.speed_kmh)
                    .map(|gap| (gap, Method::Distance)),
            };
            match measured {
                Some((gap, method)) => known.gap.settle(sign * gap, clock, method),
                None => known.gap.shown = None,
            }
            if let Some((gap, mark)) = passing {
                known.gap.compare(follower.passed.turns, mark, sign * gap);
            }

            // Laps against laps, less the piece of one the road accounts for.
            // Not before both have crossed the line once: some games count
            // the grid's few metres to it as the end of a lap and some do not.
            let laps = car
                .laps
                .filter(|&laps| race && laps > 0 && session.completed_laps > 0)
                .and_then(|laps| {
                    let mine = f64::from(session.completed_laps) + f64::from(me_at);
                    let theirs = f64::from(laps) + f64::from(at);
                    let whole = theirs - mine - f64::from(apart);
                    ((whole - whole.round()).abs() < 0.2).then(|| whole.round() as i32)
                });
            let laps_ahead = known.gap.laps(laps, clock);

            let (trend, per_lap_s) = known.gap.trend();
            let gap_s = known.gap.shown.map(|(gap, _, _)| gap.abs());
            near.push((
                apart,
                Rival {
                    id: car.id,
                    name: car.name,
                    number: car.number,
                    class: car.class,
                    same_class: (!car.class.is_empty() && !my_class.is_empty())
                        .then(|| car.class == my_class),
                    place: car.place,
                    class_place: car.class_place,
                    gap_s,
                    method: known.gap.shown.map(|(_, _, method)| method),
                    trend,
                    per_lap_s,
                    laps_to_catch: (trend == Trend::Closing)
                        .then(|| Some(gap_s? / -per_lap_s?))
                        .flatten()
                        .filter(|laps| *laps <= LONGEST_CHASE),
                    laps_ahead,
                },
            ));
        }

        if session.in_pit_lane {
            return Err(Silence::InPits);
        }
        if near.is_empty() {
            return Err(match on_the_road {
                true => Silence::Learning,
                false => Silence::Alone,
            });
        }
        // The place in class where the game gives only the place: how many of
        // that class are in front, the driver included.
        let counted = |rival: &Rival| {
            let place = rival.place.filter(|_| !rival.class.is_empty())?;
            let ahead = around
                .cars
                .iter()
                .filter(|car| car.class == rival.class && car.place.is_some_and(|p| p < place))
                .count() as i32;
            let and_me = rival.class == my_class && (1..place).contains(&session.position);
            Some(ahead + i32::from(and_me) + 1)
        };
        near.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        let side = |wanted: bool| {
            near.iter()
                .filter(|(apart, _)| (*apart >= 0.0) == wanted)
                .take(SHOWN)
                .map(|(_, rival)| Rival {
                    class_place: rival.class_place.or_else(|| counted(rival)),
                    ..*rival
                })
                .collect()
        };
        Ok(Picture {
            silence: None,
            ahead: side(true),
            behind: side(false),
        })
    }

    /// The driver's own passing times, and the road under them.
    fn drive(&mut self, at: f32, position: [f32; 3], in_pits: bool) {
        let was = self.was.replace((at, position));
        if in_pits {
            // The pit lane is not the road, and its times are nobody's pace.
            self.me.forget();
            return;
        }
        self.me.seen(at, self.clock);
        if let Some(was) = was {
            self.road.lay(was, (at, position));
        }
    }
}

/// How long after `leader` the `follower` passed the last mark it reached,
/// and which mark that was.
fn between(follower: &Passed, leader: &Passed, clock: f64) -> Option<(f32, usize)> {
    let mark = follower.newest?;
    let mine = follower.at[mark];
    // A follower that has not reached another mark in this long has stopped,
    // and the time at the last one says nothing about now.
    if clock - mine > 10_000.0 {
        return None;
    }
    let gap = ((mine - leader.at[mark]) / 1000.0) as f32;
    // A leader who has not been here is NaN, and no comparison is true of it.
    (0.0..=LONGEST_GAP_S).contains(&gap).then_some((gap, mark))
}

fn all_but_stopped(leader: &End<'_>, follower: &End<'_>) -> bool {
    leader.speed_kmh.is_some_and(|kmh| kmh < STOPPED_KMH)
        && follower.speed_kmh.is_some_and(|kmh| kmh > RACING_KMH)
}

/// Metres at the speed of the one covering them. Nothing for a track of no
/// length, or for a car too slow for the answer to be a gap.
fn over_distance(metres: f32, speed_kmh: Option<f32>) -> Option<f32> {
    let speed = speed_kmh.filter(|&kmh| kmh > STOPPED_KMH)? / 3.6;
    (metres > 0.0)
        .then_some(metres / speed)
        .filter(|gap| *gap <= LONGEST_GAP_S)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]

    use super::*;
    use crate::games::{Around, Capabilities, Fixed, OtherCar, Session};

    const LAP_S: f64 = 60.0;
    const LENGTH_M: f64 = 4_000.0;

    /// How far round, in laps, a car is `seconds` into its drive: twice as
    /// fast down one side of the circuit as the other, as a circuit is.
    fn driven(seconds: f64, lap_s: f64) -> f64 {
        let laps = seconds / lap_s;
        laps + 0.05 * (laps * std::f64::consts::TAU).sin()
    }

    fn at(laps: f64) -> f32 {
        laps.rem_euclid(1.0) as f32
    }

    fn kmh(seconds: f64, lap_s: f64) -> f32 {
        ((driven(seconds + 0.01, lap_s) - driven(seconds, lap_s)) / 0.01 * LENGTH_M * 3.6) as f32
    }

    /// A circuit of that length to put the same drive on in space.
    fn point(laps: f64) -> [f32; 3] {
        let round = laps * std::f64::consts::TAU;
        let radius = LENGTH_M / std::f64::consts::TAU;
        [
            (round.cos() * radius) as f32,
            5.0,
            (round.sin() * radius) as f32,
        ]
    }

    fn other(id: i32, seconds: f64, lap_s: f64) -> OtherCar {
        let laps = driven(seconds, lap_s);
        OtherCar {
            id,
            track_position: Some(at(laps)),
            speed_kmh: Some(kmh(seconds, lap_s)),
            laps: Some(laps.floor() as i32),
            in_pit_lane: Some(false),
            ..OtherCar::default()
        }
    }

    fn reading(seconds: f64, cars: Vec<OtherCar>) -> Reading {
        let laps = driven(seconds, LAP_S);
        let mut reading = Reading {
            capabilities: Capabilities::all(),
            session: Session {
                status: Status::Live,
                kind: SessionKind::Race,
                track_position: at(laps),
                completed_laps: laps.floor() as i32,
                car_position_m: point(laps),
                ..Session::default()
            },
            fixed: Fixed {
                track: "monza".to_string(),
                track_length_m: LENGTH_M as f32,
                ..Fixed::default()
            },
            around: Some(Around {
                cars,
                ..Around::default()
            }),
            ..Reading::default()
        };
        reading.car.speed_kmh = kmh(seconds, LAP_S);
        reading
    }

    /// Drive from one second to another at fifty looks a second, the other
    /// cars written five times a second as rFactor 2 writes them.
    fn drive(
        rivals: &mut Rivals,
        (from, to): (f64, f64),
        cars: impl Fn(f64) -> Vec<OtherCar>,
        mut check: impl FnMut(f64, &Picture),
    ) {
        for tick in (from * 50.0) as u64..(to * 50.0) as u64 {
            let now = tick as f64 / 50.0;
            let written = (tick / 10 * 10) as f64 / 50.0;
            let picture = rivals.update(tick * 20, &reading(now, cars(written)));
            check(now, picture);
        }
    }

    /// The gap is the seconds between the two, on the fast side of the circuit
    /// and the slow one, across the line, ahead and behind.
    #[test]
    fn a_gap_is_the_same_all_the_way_round() {
        let mut rivals = Rivals::default();
        let mut checked = 0;
        drive(
            &mut rivals,
            (10.0, 200.0),
            |t| vec![other(1, t + 2.0, LAP_S), other(2, t - 3.5, LAP_S)],
            |now, picture| {
                if now < 20.0 {
                    return;
                }
                let [ahead] = picture.ahead[..] else {
                    panic!("one ahead at {now}: {picture:?}");
                };
                let [behind] = picture.behind[..] else {
                    panic!("one behind at {now}: {picture:?}");
                };
                assert_eq!((ahead.id, behind.id), (1, 2));
                assert_eq!(ahead.method, Some(Method::Passing));
                let (a, b) = (ahead.gap_s.unwrap(), behind.gap_s.unwrap());
                assert!((a - 2.0).abs() < 0.15, "{a} at {now}");
                assert!((b - 3.5).abs() < 0.15, "{b} at {now}");
                assert_eq!(ahead.laps_ahead.unwrap_or(0), 0);
                checked += 1;
            },
        );
        assert!(checked > 8_000);
        for rival in rivals
            .picture()
            .ahead
            .iter()
            .chain(&rivals.picture().behind)
        {
            assert_eq!(rival.trend, Trend::Steady);
            assert_eq!(rival.laps_to_catch, None);
        }
    }

    /// Before there is a passing time there are metres and a speed, and it
    /// says which of the two it used.
    #[test]
    fn the_first_gap_is_metres_over_speed_and_says_so() {
        let mut rivals = Rivals::default();
        let picture = rivals.update(0, &reading(15.0, vec![other(1, 16.0, LAP_S)]));
        let ahead = picture.ahead[0];
        assert_eq!(ahead.method, Some(Method::Distance));
        assert!((ahead.gap_s.unwrap() - 1.0).abs() < 0.2, "{ahead:?}");
        assert_eq!(ahead.trend, Trend::Unknown);
    }

    #[test]
    fn a_gap_that_shrinks_each_lap_is_closing_and_says_when() {
        let mut rivals = Rivals::default();
        let mut early = None;
        // The one ahead does 60.5 to the driver's 60, the one behind 61.
        drive(
            &mut rivals,
            (30.0, 270.0),
            |t| vec![other(1, t + 5.0, 60.5), other(2, t - 1.0, 61.0)],
            |now, picture| {
                if now < 80.0 {
                    early = early.or(picture.ahead[0].per_lap_s);
                }
            },
        );
        assert_eq!(early, None, "nothing to compare before a lap together");
        let ahead = rivals.picture().ahead[0];
        assert_eq!(ahead.trend, Trend::Closing);
        assert!((ahead.per_lap_s.unwrap() + 0.5).abs() < 0.1, "{ahead:?}");
        let expected = ahead.gap_s.unwrap() / 0.5;
        assert!(
            (ahead.laps_to_catch.unwrap() - expected).abs() < expected * 0.25,
            "{ahead:?}"
        );
        assert!(ahead.outlook(false).starts_with("closing, "), "{ahead:?}");
        let behind = rivals.picture().behind[0];
        assert_eq!(behind.outlook(false), "opening");
        assert_eq!(behind.trend, Trend::Opening);
        assert_eq!(behind.laps_to_catch, None);
    }

    /// A car a lap down two seconds up the road is a car two seconds ahead,
    /// and a lap down.
    #[test]
    fn a_lapped_car_is_near_and_a_lap_down() {
        let mut rivals = Rivals::default();
        drive(
            &mut rivals,
            (130.0, 200.0),
            |t| {
                vec![
                    other(1, t + 2.0 - LAP_S, LAP_S),
                    other(2, t - 2.0 + LAP_S, LAP_S),
                ]
            },
            |now, picture| {
                if now > 135.0 {
                    assert_eq!(picture.ahead[0].laps_ahead, Some(-1), "at {now}");
                    assert_eq!(picture.behind[0].laps_ahead, Some(1), "at {now}");
                }
            },
        );
        let ahead = rivals.picture().ahead[0];
        assert!((ahead.gap_s.unwrap() - 2.0).abs() < 0.15);
        assert_eq!(ahead.laps_word(false).as_deref(), Some("\u{2212}1 L"));
        assert_eq!(
            ahead.laps_word(true).as_deref(),
            Some("\u{2212}1 \u{43a}\u{440}")
        );
    }

    #[test]
    fn a_car_in_the_pits_is_on_no_list_and_neither_is_one_that_left() {
        let mut rivals = Rivals::default();
        drive(
            &mut rivals,
            (30.0, 40.0),
            |t| vec![other(1, t + 1.0, LAP_S), other(2, t + 2.0, LAP_S)],
            |_, _| {},
        );
        assert_eq!(rivals.picture().ahead.len(), 2);
        let mut pitted = other(1, 41.0, LAP_S);
        pitted.in_pit_lane = Some(true);
        let picture = rivals.update(40_000, &reading(40.0, vec![pitted, other(2, 42.0, LAP_S)]));
        assert_eq!(picture.ahead.iter().map(|r| r.id).collect::<Vec<_>>(), [2]);
        let picture = rivals.update(40_020, &reading(40.0, vec![pitted]));
        assert_eq!(picture.silence, Some(Silence::Alone));
        assert!(picture.ahead.is_empty());
    }

    /// Two that swap places, over and over: the gap a lap ago was with the
    /// other in front, and is nothing to compare this one with.
    #[test]
    fn a_car_that_was_passed_is_another_chase() {
        let mut rivals = Rivals::default();
        // Three seconds ahead for two laps, then two behind and falling back.
        let gap = |t: f64| match t < 150.0 {
            true => 3.0,
            false => (3.0 - (t - 150.0) * 0.5).max(-2.0) - (t - 150.0) * 0.005,
        };
        drive(
            &mut rivals,
            (20.0, 200.0),
            |t| vec![other(1, t + gap(t), LAP_S)],
            |now, picture| {
                for rival in &picture.behind {
                    assert_eq!(rival.trend, Trend::Unknown, "{rival:?} at {now}");
                }
            },
        );
        assert_eq!(rivals.picture().behind.len(), 1);
        drive(
            &mut rivals,
            (200.0, 260.0),
            |t| vec![other(1, t + gap(t), LAP_S)],
            |_, _| {},
        );
        let behind = rivals.picture().behind[0];
        assert_eq!(behind.trend, Trend::Opening);
        assert!((behind.per_lap_s.unwrap() - 0.3).abs() < 0.1, "{behind:?}");
    }

    /// Back to its garage: across half the lap between two looks. Its old
    /// passing times are not a gap to where it is now.
    #[test]
    fn a_car_that_was_moved_starts_again() {
        let mut rivals = Rivals::default();
        drive(
            &mut rivals,
            (30.0, 60.0),
            |t| vec![other(1, t + 1.0, LAP_S)],
            |_, _| {},
        );
        let moved = rivals.update(60_000, &reading(60.0, vec![other(1, 60.0 + 20.0, LAP_S)]));
        assert_eq!(moved.ahead[0].method, Some(Method::Distance));
        assert!(moved.ahead[0].gap_s.unwrap() > 10.0);
    }

    /// It went by here half a minute ago, and it is stopped in the road just
    /// ahead.
    #[test]
    fn a_car_stopped_ahead_is_as_near_as_the_metres_say() {
        let mut rivals = Rivals::default();
        let stopped = |t: f64| {
            let mut car = other(1, t.min(35.0) + 0.5, LAP_S);
            if t >= 35.0 {
                car.speed_kmh = Some(0.0);
            }
            vec![car]
        };
        drive(&mut rivals, (20.0, 34.0), stopped, |_, _| {});
        drive(&mut rivals, (34.0, 35.2), stopped, |_, _| {});
        let ahead = rivals.picture().ahead[0];
        assert_eq!(ahead.method, Some(Method::Distance));
        assert!(ahead.gap_s.unwrap() < 1.0, "{ahead:?}");
    }

    /// A pause does not add to the gap, and a menu does not show one.
    #[test]
    fn a_pause_is_not_time_lost() {
        let mut rivals = Rivals::default();
        let cars = |t: f64| vec![other(1, t + 2.0, LAP_S)];
        drive(&mut rivals, (30.0, 40.0), cars, |_, _| {});
        let mut paused = reading(40.0, cars(40.0));
        paused.session.status = Status::Paused;
        assert_eq!(
            rivals.update(41_000, &paused).silence,
            Some(Silence::NotDriving)
        );
        for tick in 0..250u64 {
            let now = 40.0 + tick as f64 / 50.0;
            let picture = rivals.update(100_000 + tick * 20, &reading(now, cars(now)));
            let gap = picture.ahead[0].gap_s.unwrap();
            assert!((gap - 2.0).abs() < 0.15, "{gap} at {now}");
        }
    }

    /// Positions and nothing else, as Competizione gives them. A car behind is
    /// placed on the road the driver has made, and one ahead only once there
    /// is road under it.
    #[test]
    fn a_game_with_positions_only_learns_the_road() {
        let only_a_point = |id: i32, laps: f64| OtherCar {
            id,
            position_m: Some(point(laps)),
            ..OtherCar::default()
        };
        let cars = |t: f64| {
            vec![
                only_a_point(1, driven(t + 2.0, LAP_S)),
                only_a_point(2, driven(t - 3.0, LAP_S)),
            ]
        };
        let mut rivals = Rivals::default();
        assert_eq!(
            rivals.update(0, &reading(0.0, cars(0.0))).silence,
            Some(Silence::Learning)
        );
        let mut rivals = Rivals::default();
        drive(&mut rivals, (0.0, 80.0), cars, |now, picture| {
            if (10.0..50.0).contains(&now) {
                assert!(picture.ahead.is_empty(), "no road there yet at {now}");
                assert_eq!(picture.behind.len(), 1, "at {now}");
            }
        });
        let picture = rivals.picture();
        assert!((picture.ahead[0].gap_s.unwrap() - 2.0).abs() < 0.2);
        assert!((picture.behind[0].gap_s.unwrap() - 3.0).abs() < 0.2);
        // No laps, no class and no name are published, and none are made up.
        assert_eq!(picture.ahead[0].laps_ahead, None);
        assert_eq!(picture.ahead[0].same_class, None);
        assert_eq!(picture.ahead[0].label(false), "car 1");
        let keyed = Rival {
            id: i32::MIN | 7,
            ..picture.ahead[0]
        };
        assert_eq!(keyed.label(false), "another car", "a key is not a number");
    }

    /// A hairpin on the longest lap there is: the road is kept finely enough
    /// that a car in the middle of it is not lost off the outside of a chord.
    #[test]
    fn a_car_in_a_hairpin_is_still_on_the_road() {
        const LAP_M: f32 = 25_000.0;
        const RADIUS_M: f32 = 18.0;
        // A hundred metres in, round, and back the other way.
        let on = |metres: f32, wide: f32| -> [f32; 3] {
            let turn = ((metres - 100.0) / RADIUS_M).clamp(0.0, std::f32::consts::PI);
            let past = (metres - 100.0 - std::f32::consts::PI * RADIUS_M).max(0.0);
            let radius = RADIUS_M + wide;
            [
                metres.min(100.0) + radius * turn.sin() - past,
                3.0,
                RADIUS_M - radius * turn.cos(),
            ]
        };
        let mut road = Road::default();
        for metres in 0..250 {
            let (from, to) = (metres as f32, metres as f32 + 1.0);
            road.lay((from / LAP_M, on(from, 0.0)), (to / LAP_M, on(to, 0.0)));
        }
        let mut was = None;
        for metres in 30..220 {
            let at = road.place(on(metres as f32, 3.0), was);
            let found = at.unwrap_or_else(|| panic!("lost at {metres} m")) * LAP_M;
            assert!((found - metres as f32).abs() < 12.0, "{found} at {metres}");
            was = at;
        }
    }

    /// The driver in the pit lane, a game with one car, and a session from
    /// another copy: three different reasons, none of them a zero.
    #[test]
    fn it_says_why_there_is_nothing() {
        let mut rivals = Rivals::default();
        let mut now = reading(30.0, vec![other(1, 31.0, LAP_S)]);
        now.session.in_pit_lane = true;
        assert_eq!(rivals.update(0, &now).silence, Some(Silence::InPits));
        now.around = None;
        assert_eq!(rivals.update(20, &now).silence, Some(Silence::NotSent));
        now.capabilities = crate::games::assetto_corsa::CAPABILITIES;
        assert_eq!(rivals.update(40, &now).silence, Some(Silence::OnlyYours));
        assert!(Silence::OnlyYours.said(false).contains("only your own car"));
        assert_ne!(
            Silence::OnlyYours.said(true),
            Silence::OnlyYours.said(false)
        );
    }

    #[test]
    fn a_place_in_class_is_counted_where_it_is_not_published() {
        let field = [(1, "LMP2"), (3, "GT3"), (4, "LMP2"), (5, "GT3")];
        let cars = field
            .iter()
            .enumerate()
            .map(|(n, (place, class))| OtherCar {
                class: Name::new(class),
                place: Some(*place),
                ..other(n as i32, 30.5 + n as f64, LAP_S)
            })
            .collect();
        let mut now = reading(30.0, cars);
        now.fixed.car_class = "GT3".to_string();
        now.session.position = 2;
        let mut rivals = Rivals::default();
        let picture = rivals.update(0, &now);
        let of = |id: i32| {
            let rival = picture.ahead.iter().find(|r| r.id == id).unwrap();
            (rival.class_place, rival.same_class)
        };
        assert_eq!(of(0), (Some(1), Some(false)));
        assert_eq!(of(1), (Some(2), Some(true)), "the driver leads the class");
        assert_eq!(of(2), (Some(2), Some(false)));
        assert_eq!(of(3), (Some(3), Some(true)));
    }

    /// Everything a page could hold that no car would do.
    #[test]
    fn nonsense_makes_no_gap_and_no_panic() {
        let mut rivals = Rivals::default();
        for (n, at) in [f32::NAN, -5.0, 7.5, f32::INFINITY, 1.0]
            .into_iter()
            .enumerate()
        {
            let car = OtherCar {
                track_position: Some(at),
                position_m: Some([f32::NAN; 3]),
                speed_kmh: Some(f32::NAN),
                laps: Some(i32::MAX),
                ..other(1, 30.0, LAP_S)
            };
            let mut now = reading(30.0, vec![car]);
            now.session.track_position = at;
            now.session.completed_laps = i32::MIN;
            let picture = rivals.update(n as u64 * 20, &now);
            for rival in picture.ahead.iter().chain(&picture.behind) {
                assert!(rival.gap_s.is_none_or(f32::is_finite));
            }
        }
    }
}
