//! The driver's journal: what each session came to, kept after the program
//! closes, and what the weeks of them say.
//!
//! **Everything this program works out is about today.** [`crate::laps`] keeps
//! the laps a driver saved by hand, [`crate::records`] the best one,
//! [`crate::followup`] what the engineer said *last* time and nothing before
//! it. None of them can answer what somebody who practises wants to know: am I
//! getting quicker, or was that one good evening — and which corner have I
//! been losing the same tenth in since October.
//!
//! So a session leaves a page here: a few kilobytes of what the existing
//! analysis found, never the traces it found it in.
//!
//! * [`Session`] is the page, and [`summarise`] writes it from the laps — the
//!   run and the spread from [`crate::consistency`], the corners from
//!   [`crate::repeatability`], why they cost time from [`crate::coach`]'s own
//!   [`Change`]. **Nothing is measured here a second way.**
//! * [`store`] is where the pages live, and [`store::Keeper`] turns laps into
//!   them as they are driven.
//! * [`progress`] reads many pages and says what changed — and, more often,
//!   that nothing can be shown to have.
//! * [`plan`] turns that into the next one to three things to work on.
//! * [`export`] is Markdown and CSV, for a driver who wants it elsewhere.
//!
//! # It stays on this computer
//!
//! Files in the program's own folder, which nothing in this program sends
//! anywhere. A watched friend's session and the demo are refused by the
//! [`store::Keeper`] itself and not only by its callers — see [`Whose`].

use crate::analyzer::LapData;
use crate::coach::{Change, SAME_CORNER, WORTH_MS};
use crate::consistency::{self, MIN_LAP_MS, RACING_LAP};
use crate::corners::{Corner, Direction};
use crate::followup::Said;
use crate::games::Capabilities;
use crate::repeatability;
use serde::{Deserialize, Serialize};

pub mod export;
pub mod plan;
pub mod progress;
pub mod store;
pub mod words;

/// The format this build writes. A page naming a later one was written by a
/// newer program and is left alone rather than half understood.
pub const VERSION: u32 = 1;

/// The most lap times a page lists. An endurance stint has more laps than
/// this; the newest are kept, and [`Session::laps`] is still the whole count.
pub const MAX_TIMES: usize = 400;
/// The most corners a page lists — more than any circuit has.
const MAX_CORNERS: usize = 200;
/// The most findings a page lists, worst first.
const MAX_FINDINGS: usize = 12;
/// The longest name or sentence a page carries, in characters.
const MAX_TEXT: usize = 300;
/// The corners are measured over this many of the newest racing laps. They
/// are measured again after every lap, so the cost has to stop growing.
const CORNER_LAPS: usize = 20;

/// Whose driving a lap is.
///
/// **Asked for by the [`store::Keeper`] rather than remembered by whoever
/// calls it.** A friend's lap or a made-up one written down here would be this
/// driver's own habit in every comparison after it, and nothing on the page
/// would say otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// The person at this computer, measured by a game.
    Driver,
    /// Somebody else's session, arriving over the network.
    Watched,
    /// Made up.
    Demo,
}

impl Whose {
    /// From the two things a front end knows. **Watched wins**: a copy that
    /// reads a game may be following a friend instead of it.
    pub fn of(measured: bool, watched: bool) -> Self {
        match (watched, measured) {
            (true, _) => Whose::Watched,
            (false, true) => Whose::Driver,
            (false, false) => Whose::Demo,
        }
    }
}

/// A moment, and what the clock on the wall said.
///
/// Both, because they answer different questions: the seconds say what
/// overlapped with what, and the offset shows an evening in Tokyo as an
/// evening after the driver flew home. **Neither decides the order of the
/// sessions** — clocks are set back, and [`Session::seq`] is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stamp {
    /// Seconds since 1970, UTC.
    pub unix: i64,
    /// Minutes east of UTC where it was written.
    pub offset_min: i32,
}

impl Stamp {
    pub fn now() -> Self {
        let now = chrono::Local::now();
        Self {
            unix: now.timestamp(),
            offset_min: now.offset().local_minus_utc() / 60,
        }
    }

    fn before(self, ms: i64) -> Self {
        Self {
            unix: self.unix.saturating_sub(ms / 1000),
            ..self
        }
    }

    fn local(self) -> Option<chrono::DateTime<chrono::FixedOffset>> {
        // Fourteen hours either way is as far as any clock on earth is.
        let offset = chrono::FixedOffset::east_opt(self.offset_min.clamp(-840, 840) * 60)?;
        Some(chrono::DateTime::from_timestamp(self.unix, 0)?.with_timezone(&offset))
    }

    /// `2026-12-23 21:14`, where it was driven.
    pub fn date_time(self) -> String {
        self.local()
            .map(|at| at.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "—".to_string())
    }

    /// `2026-12-23`.
    pub fn date(self) -> String {
        self.local()
            .map(|at| at.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| "—".to_string())
    }
}

/// One car at one layout of one circuit in one game: the only sessions that
/// can be compared lap time against lap time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub game: String,
    pub car: String,
    pub circuit: String,
    pub layout: String,
}

impl Place {
    /// `ferrari 488 gt3`: the id without the parts only a program reads.
    pub fn car_name(&self) -> String {
        readable(&self.car)
    }

    /// `nurburgring · layout gp`, and a layout that already says the circuit
    /// alone: `Interlagos GP`, not `Interlagos · Interlagos GP`.
    pub fn circuit_name(&self) -> String {
        let circuit = readable(&self.circuit);
        if self.layout.trim().is_empty() {
            return circuit;
        }
        let layout = readable(&self.layout);
        let (short, long) = (circuit.to_lowercase(), layout.to_lowercase());
        let repeats = long
            .strip_prefix(&short)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
        match repeats {
            true => layout,
            false => format!("{circuit} · {layout}"),
        }
    }
}

fn readable(id: &str) -> String {
    let id = id.trim();
    if id.is_empty() {
        return "—".to_string();
    }
    id.strip_prefix("ks_").unwrap_or(id).replace('_', " ")
}

/// One lap, as much of it as a page carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapTime {
    pub ms: i32,
    /// Whether it counted. A game that never says calls every lap valid.
    #[serde(default = "yes")]
    pub valid: bool,
}

fn yes() -> bool {
    true
}

/// Why a corner cost time: the coach's [`Change`], without its number, and the
/// one thing the coach does not say — the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    BrakeLater,
    BrakeHarder,
    EaseOffTheBrake,
    ReleaseSooner,
    ArriveFaster,
    CarrySpeed,
    ThrottleSooner,
    LeaveFaster,
    PowerEarlier,
    /// Off the best lap's line, where nothing else explained the time.
    Line,
    /// Nothing named it — or a newer program did, in a word this one does not
    /// know.
    #[serde(other)]
    Unnamed,
}

/// The four things a corner is lost in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Braking,
    Line,
    MinimumSpeed,
    Throttle,
}

impl What {
    pub fn kind(self) -> Option<Kind> {
        match self {
            What::BrakeLater
            | What::BrakeHarder
            | What::EaseOffTheBrake
            | What::ReleaseSooner
            | What::ArriveFaster => Some(Kind::Braking),
            What::CarrySpeed => Some(Kind::MinimumSpeed),
            What::ThrottleSooner | What::LeaveFaster | What::PowerEarlier => Some(Kind::Throttle),
            What::Line => Some(Kind::Line),
            What::Unnamed => None,
        }
    }
}

/// Why, and by how much — metres, seconds, g or km/h, as [`Change`] says.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cause {
    pub what: What,
    #[serde(default)]
    pub by: Option<f32>,
}

impl From<Change> for Cause {
    fn from(change: Change) -> Self {
        let (what, by) = match change {
            Change::BrakeLater(by) => (What::BrakeLater, by),
            Change::BrakeHarder(by) => (What::BrakeHarder, by),
            Change::EaseOffTheBrake => (What::EaseOffTheBrake, None),
            Change::ReleaseSooner(by) => (What::ReleaseSooner, by),
            Change::ArriveFaster => (What::ArriveFaster, None),
            Change::CarrySpeed(by) => (What::CarrySpeed, by),
            Change::ThrottleSooner(by) => (What::ThrottleSooner, by),
            Change::LeaveFaster(by) => (What::LeaveFaster, Some(by)),
            Change::PowerEarlier => (What::PowerEarlier, None),
            Change::Unnamed => (What::Unnamed, None),
        };
        Self { what, by }
    }
}

impl Cause {
    /// Back into the coach's own instruction, so the plan is worded by the
    /// coach. `None` for the two the coach has no instruction for.
    pub fn change(self) -> Option<Change> {
        Some(match self.what {
            What::BrakeLater => Change::BrakeLater(self.by),
            What::BrakeHarder => Change::BrakeHarder(self.by),
            What::EaseOffTheBrake => Change::EaseOffTheBrake,
            What::ReleaseSooner => Change::ReleaseSooner(self.by),
            What::ArriveFaster => Change::ArriveFaster,
            What::CarrySpeed => Change::CarrySpeed(self.by),
            What::ThrottleSooner => Change::ThrottleSooner(self.by),
            What::LeaveFaster => self
                .by
                .map(Change::LeaveFaster)
                .unwrap_or(Change::PowerEarlier),
            What::PowerEarlier => Change::PowerEarlier,
            What::Line | What::Unnamed => return None,
        })
    }
}

/// One corner over one session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CornerPage {
    /// The "7" in "T7", numbered on that session's quickest lap.
    pub number: usize,
    /// Where it is, as a fraction of the lap. **What identifies it**: two
    /// sessions' quickest laps can number the same corner differently, and a
    /// place on the track is a place on the track.
    pub apex: f32,
    pub direction: Direction,
    /// The slowest point on the quickest lap, km/h.
    #[serde(default)]
    pub min_speed: f32,
    /// How many laps it was measured over.
    pub laps: usize,
    /// What a typical lap lost here to the driver's own best through it.
    pub lost_ms: i32,
    /// How much it wandered from lap to lap.
    #[serde(default)]
    pub spread_ms: i32,
    /// Why, when at least half of the laps that lost time here agreed.
    #[serde(default)]
    pub cause: Option<Cause>,
}

/// What the day was like. Each `None` where the game does not say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conditions {
    pub air_c: Option<f32>,
    pub road_c: Option<f32>,
    /// Percent.
    pub grip: Option<f32>,
}

/// One session's page.
///
/// Every field that is not what makes it a page is defaulted, so a page from
/// an older build still opens; what it did not carry reads as not measured.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// See [`VERSION`].
    #[serde(default)]
    pub version: u32,
    pub game: String,
    pub car: String,
    pub circuit: String,
    #[serde(default)]
    pub layout: String,
    /// The order sessions were driven in, whatever the clock said. Given by
    /// the [`store`], and read off the file's name rather than from in here.
    #[serde(skip)]
    pub seq: u64,
    pub started: Stamp,
    #[serde(default)]
    pub ended: Stamp,

    /// Every timed lap, cut ones included.
    #[serde(default)]
    pub laps: usize,
    #[serde(default)]
    pub times: Vec<LapTime>,
    /// The laps the figures below are about: valid, and not an out-lap or a
    /// spin. The same rule as [`crate::consistency`].
    #[serde(default)]
    pub racing_laps: usize,
    #[serde(default)]
    pub best_ms: Option<i32>,
    /// The middle racing lap. **Not the mean**: one lap behind a slower car
    /// moves a mean and leaves this where it was.
    #[serde(default)]
    pub typical_ms: Option<i32>,
    #[serde(default)]
    pub spread_ms: Option<i32>,
    /// Laps within the window of the best, and the longest run of them.
    #[serde(default)]
    pub hits: usize,
    #[serde(default)]
    pub longest_run: usize,
    #[serde(default)]
    pub best_sectors: [Option<i32>; 3],

    /// Empty below three racing laps with telemetry.
    #[serde(default)]
    pub corners: Vec<CornerPage>,
    /// What the engineer went on saying — see [`store::Keeper`].
    #[serde(default)]
    pub findings: Vec<Said>,
    #[serde(default)]
    pub conditions: Conditions,
    #[serde(default)]
    pub fuel_per_lap: Option<f32>,
}

impl Session {
    pub fn place(&self) -> Place {
        Place {
            game: self.game.clone(),
            car: self.car.clone(),
            circuit: self.circuit.clone(),
            layout: self.layout.clone(),
        }
    }

    /// Whether a lap of it is one the figures are about: valid, and neither an
    /// out-lap nor a spin.
    pub fn counts(&self, lap: &LapTime) -> bool {
        let slowest = |best: i32| best as f32 * RACING_LAP;
        lap.valid
            && self
                .best_ms
                .is_some_and(|best| lap.ms as f32 <= slowest(best))
    }

    /// The corners that cost enough to speak of, the dearest first.
    pub fn costly(&self) -> Vec<&CornerPage> {
        let mut found: Vec<&CornerPage> = self
            .corners
            .iter()
            .filter(|corner| corner.lost_ms >= WORTH_MS)
            .collect();
        found.sort_by_key(|corner| std::cmp::Reverse(corner.lost_ms));
        found
    }

    /// The game as it calls itself, or the id when this build does not know it.
    pub fn game_name(&self) -> String {
        crate::games::registry::by_id(&self.game)
            .map(|game| game.name.to_string())
            .unwrap_or_else(|| self.game.clone())
    }

    /// Make a page safe to show and to calculate with.
    ///
    /// **A file in a folder is something anybody can have written.** Names are
    /// shortened, impossible numbers become "not measured" and lists are cut
    /// to what a real session can hold — on the way in and on the way out,
    /// because a NaN written as JSON is a page that never opens again.
    fn tidy(&mut self) {
        for text in [
            &mut self.game,
            &mut self.car,
            &mut self.circuit,
            &mut self.layout,
        ] {
            shorten(text);
        }
        let excess = self.times.len().saturating_sub(MAX_TIMES);
        self.times.drain(..excess);
        self.times.retain(|lap| plausible(lap.ms));
        self.best_ms = self.best_ms.filter(|ms| plausible(*ms));
        self.typical_ms = self.typical_ms.filter(|ms| plausible(*ms));
        self.spread_ms = self.spread_ms.filter(|ms| (0..=LONGEST_MS).contains(ms));
        for sector in &mut self.best_sectors {
            *sector = sector.filter(|ms| (1..=LONGEST_MS).contains(ms));
        }
        self.laps = self.laps.min(1_000_000);
        self.racing_laps = self.racing_laps.min(self.laps);
        self.hits = self.hits.min(self.laps);
        self.longest_run = self.longest_run.min(self.laps);

        self.corners.truncate(MAX_CORNERS);
        self.corners.retain(|corner| {
            (0.0..=1.0).contains(&corner.apex)
                && corner.min_speed.is_finite()
                && (0..=LONGEST_MS).contains(&corner.lost_ms)
                && (0..=LONGEST_MS).contains(&corner.spread_ms)
        });
        for corner in &mut self.corners {
            if let Some(cause) = &mut corner.cause {
                cause.by = cause.by.filter(|by| by.is_finite() && by.abs() < 10_000.0);
            }
        }

        self.findings.truncate(MAX_FINDINGS);
        for said in &mut self.findings {
            shorten(&mut said.component);
            shorten(&mut said.category);
            shorten(&mut said.message);
            said.parameters.truncate(8);
            said.parameters
                .retain(|one| one.current.is_finite() && one.target.is_finite());
            for one in &mut said.parameters {
                shorten(&mut one.name);
                shorten(&mut one.unit);
            }
        }
        for reading in [
            &mut self.conditions.air_c,
            &mut self.conditions.road_c,
            &mut self.conditions.grip,
            &mut self.fuel_per_lap,
        ] {
            *reading = reading.filter(|value| value.is_finite() && value.abs() < 1_000.0);
        }
    }
}

/// Longer than any lap: the Nordschleife in a road car is ten minutes.
const LONGEST_MS: i32 = 2 * 60 * 60 * 1000;

fn plausible(ms: i32) -> bool {
    (MIN_LAP_MS..=LONGEST_MS).contains(&ms)
}

fn shorten(text: &mut String) {
    if let Some((at, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(at);
    }
    // One line each: a name with a line break in it would break the row of
    // every table and export it is put in.
    if text.contains(|c: char| c.is_control()) {
        *text = text.replace(|c: char| c.is_control(), " ");
    }
}

/// The middle value, the lower of the two when there is no one middle — a time
/// that was really driven rather than one between two.
fn median(values: &mut [i32]) -> Option<i32> {
    values.sort_unstable();
    values.get(values.len().checked_sub(1)? / 2).copied()
}

fn median_f32(values: &mut [f32]) -> Option<f32> {
    values.sort_by(f32::total_cmp);
    values.get(values.len().checked_sub(1)? / 2).copied()
}

/// Write the page for a run of laps. `None` when none of them was timed.
///
/// What it does not fill in is what the laps do not know: when it was, its
/// place in the order, and what the engineer went on saying.
pub fn summarise(place: &Place, laps: &[LapData], measured: Capabilities) -> Option<Session> {
    let timed: Vec<&LapData> = laps
        .iter()
        .filter(|lap| !lap.from_file && plausible(lap.lap_time_ms))
        .collect();
    let newest = timed.last()?;
    let counted = consistency::measure(laps);

    let racing: Vec<&LapData> = counted
        .as_ref()
        .map(|counted| {
            let slowest = counted.best_ms as f32 * RACING_LAP;
            timed
                .iter()
                .copied()
                .filter(|lap| lap.valid && lap.lap_time_ms as f32 <= slowest)
                .collect()
        })
        .unwrap_or_default();
    let mut times: Vec<i32> = racing.iter().map(|lap| lap.lap_time_ms).collect();
    let mut fuel: Vec<f32> = racing
        .iter()
        .map(|lap| lap.fuel_used)
        .filter(|litres| *litres > 0.0)
        .collect();

    // No game here publishes a thermometer as a flag, so exactly zero on both
    // is taken for nobody measuring rather than for a freezing day.
    let thermometer = newest.air_temp != 0.0 || newest.road_temp != 0.0;
    let sectors = if measured.sectors {
        crate::analyzer::best_sectors_of(laps)
    } else {
        [None; 3]
    };

    let mut session = Session {
        version: VERSION,
        game: place.game.clone(),
        car: place.car.clone(),
        circuit: place.circuit.clone(),
        layout: place.layout.clone(),
        laps: timed.len(),
        times: timed
            .iter()
            .map(|lap| LapTime {
                ms: lap.lap_time_ms,
                valid: lap.valid,
            })
            .collect(),
        racing_laps: racing.len(),
        best_ms: counted.as_ref().map(|counted| counted.best_ms),
        typical_ms: median(&mut times),
        spread_ms: counted.as_ref().and_then(|counted| counted.spread_ms),
        hits: counted.as_ref().map_or(0, |counted| counted.hits),
        longest_run: counted.as_ref().map_or(0, |counted| counted.longest),
        best_sectors: sectors,
        corners: corners_of(&racing),
        conditions: Conditions {
            air_c: thermometer.then_some(newest.air_temp),
            road_c: thermometer.then_some(newest.road_temp),
            grip: measured.track_grip.then_some(newest.track_grip),
        },
        fuel_per_lap: median_f32(&mut fuel),
        ..Default::default()
    };
    session.tidy();
    Some(session)
}

/// What each corner cost over these laps, and why.
fn corners_of(racing: &[&LapData]) -> Vec<CornerPage> {
    let recent = &racing[racing.len().saturating_sub(CORNER_LAPS)..];
    let Some((measured, skeleton)) = repeatability::of_laps(recent) else {
        return Vec::new();
    };
    let Some(reference) = repeatability::quickest(recent) else {
        return Vec::new();
    };

    // Every lap that lost time somewhere, and what the coach would say of it
    // there. Per skeleton corner, because each lap numbers its own.
    let mut why: Vec<Vec<Cause>> = vec![Vec::new(); skeleton.len()];
    for lap in recent.iter().filter(|lap| !std::ptr::eq(**lap, reference)) {
        for (at, cause) in causes(lap, reference, &skeleton) {
            why[at].push(cause);
        }
    }

    measured
        .sections
        .iter()
        .filter_map(|section| {
            let at = skeleton
                .iter()
                .position(|corner| corner.number == section.number)?;
            let corner = &skeleton[at];
            Some(CornerPage {
                number: corner.number,
                apex: corner.apex,
                direction: corner.direction,
                min_speed: corner.min_speed,
                laps: section.laps,
                lost_ms: section.to_gain_ms,
                spread_ms: section.spread_ms,
                cause: agreed(&why[at]),
            })
        })
        .collect()
}

/// Where one lap lost time against the quickest, and why, by skeleton corner.
fn causes(lap: &LapData, reference: &LapData, skeleton: &[Corner]) -> Vec<(usize, Cause)> {
    let mine = crate::corners::detect(&lap.telemetry_trace);
    let split = crate::corners::decompose(
        &lap.telemetry_trace,
        &reference.telemetry_trace,
        &mine,
        skeleton,
    );
    let report = crate::braking::look(
        &split,
        &lap.telemetry_trace,
        &reference.telemetry_trace,
        lap.track_length_m,
    );
    let mut line = None;
    split
        .sections
        .iter()
        .filter(|section| section.delta_ms >= WORTH_MS)
        .filter_map(|section| {
            let at = nearest(
                section.corner.apex,
                section.corner.direction,
                skeleton
                    .iter()
                    .map(|corner| (corner.apex, corner.direction)),
            )?;
            let mut cause = Cause::from(Change::at(section, &split, &report, lap, reference));
            // **The line is only offered where the coach has nothing to say.**
            // Where it does, two reasons for one corner would be two
            // instructions for one corner.
            if cause.what == What::Unnamed {
                let off = line
                    .get_or_insert_with(|| crate::line::compare(lap, reference))
                    .as_ref()
                    .and_then(|line| {
                        line.corners
                            .iter()
                            .find(|corner| (corner.apex - skeleton[at].apex).abs() < 1e-4)
                    })
                    .filter(|corner| corner.shape() != crate::line::Shape::Same);
                if let Some(off) = off {
                    cause = Cause {
                        what: What::Line,
                        by: Some(off.widest()),
                    };
                }
            }
            Some((at, cause))
        })
        .collect()
}

/// The cause at least half of the laps agree on, and at least two of them.
/// One lap that braked early is a lap; this is about what keeps happening.
fn agreed(causes: &[Cause]) -> Option<Cause> {
    let mut tally: std::collections::BTreeMap<What, Vec<f32>> = Default::default();
    let mut count: std::collections::BTreeMap<What, usize> = Default::default();
    for cause in causes {
        *count.entry(cause.what).or_default() += 1;
        tally.entry(cause.what).or_default().extend(cause.by);
    }
    let (what, laps) = count
        .into_iter()
        .filter(|(what, _)| *what != What::Unnamed)
        // The first of equals, so the same laps always give the same answer.
        .rev()
        .max_by_key(|(_, laps)| *laps)?;
    (laps >= 2 && laps * 2 >= causes.len()).then(|| Cause {
        what,
        by: tally.get_mut(&what).and_then(|by| median_f32(by)),
    })
}

/// How far apart two places on a lap are. The line is in the middle of the
/// circuit as far as this is concerned: 0.999 and 0.001 are neighbours.
fn apart(a: f32, b: f32) -> f32 {
    let gap = (a - b).abs();
    gap.min(1.0 - gap)
}

/// The corner nearest to a place on the lap, when one is close enough to be
/// the same corner. The coach's own distance, and the direction has to agree.
fn nearest(
    apex: f32,
    direction: Direction,
    among: impl Iterator<Item = (f32, Direction)>,
) -> Option<usize> {
    among
        .enumerate()
        .filter(|(_, (there, way))| *way == direction && apart(*there, apex) < SAME_CORNER)
        .min_by(|a, b| apart(a.1.0, apex).total_cmp(&apart(b.1.0, apex)))
        .map(|(at, _)| at)
}

#[cfg(test)]
mod tests;
