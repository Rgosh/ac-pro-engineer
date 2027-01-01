//! One thing to fix, and whether it got fixed.
//!
//! **A list of everything that went wrong is a list nobody works through.**
//! The corner table says where every tenth went and the braking analysis
//! names a fault at every corner that has one — both right, and both more
//! than anybody can act on between one lap and the next. A coach beside the
//! track does the opposite: picks the one corner that cost the most, says the
//! one thing to do differently there, and watches the next lap to see whether
//! it worked.
//!
//! That is all this does. After each lap it compares the lap with the
//! session's best, takes the corner that lost the most, and turns the
//! measurement into a sentence a driver can carry into the next lap — "brake
//! 12 m later into T5", not "T5: −0.31 s". Then it stays on that corner:
//!
//! * **fixed** when the corner costs half what it did, or under a twentieth —
//!   said, and the next corner is picked;
//! * **given up on** after four laps without that — also said, because
//!   hammering one corner for an evening is how people stop listening, and
//!   another corner is usually where the next tenth is.
//!
//! # What it decides
//!
//! Which corner to talk about, and in what words. The measurements are
//! [`crate::corners`] and [`crate::braking`]'s, unchanged — this is the
//! sentence on top, the same split the engineer and the debrief keep between
//! what was measured and what is said about it.

use crate::analyzer::{LapData, TelemetryPoint};
use crate::braking;
use crate::corners::{self, CornerComparison};
use crate::i18n::{Translate, tr_fmt};

/// Below this a corner is not worth a coach's breath.
pub(crate) const WORTH_MS: i32 = 60;

/// How many laps a corner is kept in focus without improving.
const PATIENCE: usize = 4;

/// Where on the track two laps' corners count as the same corner.
pub const SAME_CORNER: f32 = 0.015;

/// Which part of the corner the time went in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Braking,
    Middle,
    Exit,
}

/// How the last thing worked out.
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// A new corner, nothing to compare yet.
    New,
    /// The same corner, and what it cost last lap. `laps` is how many laps
    /// have already been driven on it since it was picked.
    Again { last_ms: i32, laps: usize },
    /// The previous corner is fixed: from what, to what.
    Fixed {
        corner: usize,
        from_ms: i32,
        to_ms: i32,
    },
    /// Four laps on the previous corner without it coming.
    MovedOn { corner: usize },
}

/// The one thing.
#[derive(Debug, Clone, PartialEq)]
pub struct Focus {
    /// The corner, as the corner table numbers it.
    pub corner: usize,
    /// What it cost against the best lap, in milliseconds.
    pub lost_ms: i32,
    pub phase: Option<Phase>,
    /// How many metres later to brake, when that is the instruction and it
    /// was measured — for the radio, which speaks a number and not a sentence.
    pub later_m: Option<f32>,
    /// What to do: "Brake 12 m later into T5".
    pub instruction: String,
    /// The measurement behind it.
    pub because: String,
    /// How to know next lap whether it worked.
    pub check: String,
    pub progress: Progress,
}

impl Focus {
    /// What happened to the last one, as a sentence, when there is anything
    /// to say.
    pub fn progress_line(&self, ru: bool) -> Option<String> {
        let seconds = |ms: i32| seconds(ms, ru);
        match &self.progress {
            Progress::New => None,
            Progress::Again { last_ms, laps } => Some(tr_fmt(
                "lap {0} on this corner: {1} last time, {2} now",
                ru,
                &[
                    &(laps + 2).to_string(),
                    &seconds(*last_ms),
                    &seconds(self.lost_ms),
                ],
            )),
            Progress::Fixed {
                corner,
                from_ms,
                to_ms,
            } => Some(tr_fmt(
                "T{0} fixed: {1} down to {2}",
                ru,
                &[&corner.to_string(), &seconds(*from_ms), &seconds(*to_ms)],
            )),
            Progress::MovedOn { corner } => Some(tr_fmt(
                "T{0} has not come in four laps — leave it for now",
                ru,
                &[&corner.to_string()],
            )),
        }
    }
}

impl Focus {
    /// The category every coaching line carries, so a front end can tell it
    /// from the engineer's own findings without matching on translated words.
    pub const CATEGORY: &'static str = "Coach";

    /// The one thing, as a finding the engineer's list can carry.
    ///
    /// **So every place that already draws findings draws this**: the
    /// terminal's engineer list, the window, the in-game panel, the overlay
    /// and a watcher's screens. A warning when the corner costs three tenths
    /// or more, otherwise information — it is a lesson, not an alarm.
    pub fn as_recommendation(&self, ru: bool) -> crate::engineer::Recommendation {
        crate::engineer::Recommendation {
            component: "Coach".tr(ru).to_string(),
            category: Self::CATEGORY.to_string(),
            severity: if self.lost_ms >= 300 {
                crate::engineer::Severity::Warning
            } else {
                crate::engineer::Severity::Info
            },
            message: self.instruction.clone(),
            action: self.check.clone(),
            parameters: Vec::new(),
            confidence: 0.8,
            chain: Some(crate::engineer::Chain {
                cause: self.because.clone(),
                effect: self
                    .progress_line(ru)
                    .unwrap_or_else(|| self.because.clone()),
                confirm: self.check.clone(),
                evidence: Default::default(),
            }),
        }
    }
}

/// The lap to learn from: one somebody chose, when it is of this car at
/// this track, and the session's own best otherwise.
///
/// **A chosen lap is the whole point of choosing one.** A driver who loads a
/// faster friend's lap, or one from the library, wants to be told where *that*
/// lap was quicker — not where their own best was. But a lap of another car,
/// or another circuit, is not a reference for anything here, and is passed
/// over rather than compared corner by corner with a different track.
pub fn reference<'a>(
    laps: &'a [LapData],
    best: Option<usize>,
    chosen: Option<&'a LapData>,
) -> Option<&'a LapData> {
    let latest = laps.last()?;
    chosen
        .filter(|lap| {
            !lap.telemetry_trace.is_empty()
                && lap.lap_time_ms > 0
                && lap.car_model == latest.car_model
                && lap.track_name == latest.track_name
        })
        .or_else(|| best.and_then(|at| laps.get(at)))
}

/// The corner being worked on.
#[derive(Debug, Clone)]
struct Working {
    corner: usize,
    apex: f32,
    first_ms: i32,
    last_ms: i32,
    laps: usize,
}

/// Keeps one corner in focus across laps.
#[derive(Debug, Clone, Default)]
pub struct Coach {
    working: Option<Working>,
}

impl Coach {
    /// Forget the corner — a new car or a new track.
    pub fn forget(&mut self) {
        self.working = None;
    }

    /// Look at a finished lap against the reference, and say the one thing.
    ///
    /// `None` when there is nothing to compare — no trace, the reference is
    /// this lap — or nothing worth a word: a lap within a twentieth of the
    /// reference at every corner is a lap to leave alone.
    pub fn after_lap(&mut self, lap: &LapData, reference: &LapData, ru: bool) -> Option<Focus> {
        if lap.telemetry_trace.is_empty()
            || reference.telemetry_trace.is_empty()
            || (lap.lap_number == reference.lap_number && lap.lap_time_ms == reference.lap_time_ms)
        {
            return None;
        }
        let mine = corners::detect(&lap.telemetry_trace);
        let theirs = corners::detect(&reference.telemetry_trace);
        let split = corners::decompose(
            &lap.telemetry_trace,
            &reference.telemetry_trace,
            &mine,
            &theirs,
        );
        let report = braking::look(
            &split,
            &lap.telemetry_trace,
            &reference.telemetry_trace,
            lap.track_length_m,
        );
        self.choose(&split, &report, lap, reference, ru)
    }

    fn choose(
        &mut self,
        split: &corners::Decomposition,
        report: &braking::Report,
        lap: &LapData,
        reference: &LapData,
        ru: bool,
    ) -> Option<Focus> {
        let mut progress = Progress::New;

        // The corner already in focus, if it is still on this lap.
        if let Some(working) = self.working.clone() {
            let now = split
                .sections
                .iter()
                .find(|section| (section.corner.apex - working.apex).abs() < SAME_CORNER);
            match now {
                Some(section)
                    if section.delta_ms <= (working.first_ms / 2).max(WORTH_MS / 2)
                        || section.delta_ms < 50 =>
                {
                    progress = Progress::Fixed {
                        corner: working.corner,
                        from_ms: working.first_ms,
                        to_ms: section.delta_ms.max(0),
                    };
                    self.working = None;
                }
                Some(section) if working.laps + 1 < PATIENCE => {
                    let focus = describe(
                        section,
                        split,
                        report,
                        lap,
                        reference,
                        Progress::Again {
                            last_ms: working.last_ms,
                            laps: working.laps,
                        },
                        ru,
                    );
                    self.working = Some(Working {
                        last_ms: section.delta_ms,
                        laps: working.laps + 1,
                        ..working
                    });
                    return Some(focus);
                }
                _ => {
                    progress = Progress::MovedOn {
                        corner: working.corner,
                    };
                    self.working = None;
                }
            }
        }

        // A new corner: the one that cost the most, if it cost enough — and
        // not the one just given up on.
        let given_up = match &progress {
            Progress::MovedOn { corner } => Some(*corner),
            _ => None,
        };
        let worst = split
            .losses_over(WORTH_MS as f32 / 1000.0)
            .into_iter()
            .find(|section| Some(section.corner.number) != given_up)?;
        self.working = Some(Working {
            corner: worst.corner.number,
            apex: worst.corner.apex,
            first_ms: worst.delta_ms,
            last_ms: worst.delta_ms,
            laps: 0,
        });
        Some(describe(worst, split, report, lap, reference, progress, ru))
    }
}

impl Phase {
    /// The phase [`corners::Inside::worst`] names in words.
    fn named(part: &str) -> Self {
        match part {
            "braking" => Phase::Braking,
            "through the middle" => Phase::Middle,
            _ => Phase::Exit,
        }
    }
}

/// Which part of a corner cost the most, and what it cost, from the clock
/// read at entry, apex and exit.
fn part_of(
    section: &CornerComparison,
    split: &corners::Decomposition,
    lap: &LapData,
    reference: &LapData,
) -> Option<(&'static str, i32)> {
    let index = split
        .sections
        .iter()
        .position(|candidate| candidate.corner.number == section.corner.number)?;
    section
        .inside(
            &lap.telemetry_trace,
            &reference.telemetry_trace,
            split.range(index),
        )
        .and_then(|inside| inside.worst())
}

/// What to do differently at a corner, before it is a sentence.
///
/// **Decided here once and worded here once**, because two things say it: the
/// coach after a lap, and the training plan [`crate::journal`] draws from many
/// sessions. A plan with its own rules would sooner or later ask for a later
/// brake point at the corner where the coach asks for an earlier one.
///
/// The number is how much by, where it was measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// Metres.
    BrakeLater(Option<f32>),
    /// Deceleration short of the reference, in g.
    BrakeHarder(Option<f32>),
    /// Off the pedal in one movement.
    EaseOffTheBrake,
    /// Seconds.
    ReleaseSooner(Option<f32>),
    /// Slow on the way in, with nothing the pedal explains.
    ArriveFaster,
    /// Speed short at the slowest point, km/h.
    CarrySpeed(Option<f32>),
    /// Seconds.
    ThrottleSooner(Option<f32>),
    /// Speed short at the exit, km/h.
    LeaveFaster(f32),
    /// Slow on the way out, with nothing the pedal explains.
    PowerEarlier,
    /// It cost time, and no one thing says why.
    Unnamed,
}

/// How much later than the reference the throttle has to come in to be the
/// reason, in seconds.
const LATE_THROTTLE_S: f32 = 0.05;

/// How much longer than the reference a lap may roll past the apex on no pedal
/// at all before that is the reason, in seconds.
const WAITED_S: f32 = 0.2;

/// Seconds this lap rolled on neither pedal, past the apex, beyond what the
/// reference did there.
///
/// **Not the same as a late throttle after the slowest point**, which is what
/// [`corners::Corner::throttle_delay_s`] times: a car nobody is driving keeps
/// slowing, so its slowest point moves to wherever the foot came back and the
/// delay from there is nought. Counted over the same road in both laps.
fn waited_s(
    section: &CornerComparison,
    range: std::ops::Range<f32>,
    lap: &LapData,
    reference: &LapData,
) -> Option<f32> {
    let from = section.corner.apex.min(section.reference.as_ref()?.apex);
    let rolled = |lap: &LapData| -> i32 {
        lap.telemetry_trace
            .windows(2)
            .filter(|pair| pair[0].distance >= from && pair[1].distance < range.end)
            .filter(|pair| pair[0].gas < 0.2 && pair[0].brake < 0.05)
            .map(|pair| (pair[1].time_ms - pair[0].time_ms).max(0))
            .sum()
    };
    let more = (rolled(lap) - rolled(reference)) as f32 / 1000.0;
    (more > WAITED_S).then_some(more)
}

impl Change {
    /// What to change at one corner of `lap` against `reference`.
    pub fn at(
        section: &CornerComparison,
        split: &corners::Decomposition,
        report: &braking::Report,
        lap: &LapData,
        reference: &LapData,
    ) -> Self {
        let pedal = report
            .corners
            .iter()
            .find(|at| at.number == section.corner.number)
            .and_then(braking::AtCorner::change);
        let phase = part_of(section, split, lap, reference).map(|(part, _)| Phase::named(part));
        // Seen in the pedals themselves, so it stands before anything read
        // off the speeds. Not where the time went on the way in.
        if phase != Some(Phase::Braking)
            && let Some(late) = split
                .sections
                .iter()
                .position(|one| one.corner.number == section.corner.number)
                .and_then(|index| waited_s(section, split.range(index), lap, reference))
        {
            return Change::ThrottleSooner(Some(late));
        }
        Self::of(section, pedal, phase, lap.track_length_m)
    }

    fn of(
        section: &CornerComparison,
        pedal: Option<Change>,
        phase: Option<Phase>,
        track_m: f32,
    ) -> Self {
        // **The pedal answers for the part of the corner the pedal is in.** A
        // tenth of a g short on the way in is true and beside the point when
        // the time went between the apex and the next corner, and it used to
        // win there: a driver who waited a second with the throttle was told
        // to brake harder.
        let late = section.throttle_delta_s().filter(|s| *s > LATE_THROTTLE_S);
        let slow_out = section
            .speed_deltas()
            .is_some_and(|(_, _, exit)| exit < -1.0);
        let pedal = pedal.filter(|_| phase != Some(Phase::Exit) || (late.is_none() && !slow_out));
        match (pedal, phase) {
            // The braking analysis named it, and says what to do about it in
            // the units a driver can feel.
            (Some(change), _) => change,
            (None, Some(Phase::Middle)) => Change::CarrySpeed(
                section
                    .speed_deltas()
                    .map(|(_, apex, _)| apex)
                    .filter(|kmh| *kmh < -1.0)
                    .map(|kmh| -kmh),
            ),
            (None, Some(Phase::Exit)) => match late {
                Some(late) => Change::ThrottleSooner(Some(late)),
                None => match section
                    .speed_deltas()
                    .map(|(_, _, exit)| exit)
                    .filter(|kmh| *kmh < -1.0)
                {
                    Some(kmh) => Change::LeaveFaster(-kmh),
                    None => Change::PowerEarlier,
                },
            },
            (None, Some(Phase::Braking)) => {
                match section.braking_delta_m(track_m).filter(|m| *m < -2.0) {
                    Some(metres) => Change::BrakeLater(Some(-metres)),
                    None => Change::ArriveFaster,
                }
            }
            (None, None) => Change::Unnamed,
        }
    }

    /// The instruction: "Brake 12 m later into T5". `against` is whose lap it
    /// was measured against, already in the reader's language.
    pub fn said(&self, corner: &str, against: &str, ru: bool) -> String {
        let seconds = |s: f32| seconds((s * 1000.0).round() as i32, ru);
        match self {
            Change::BrakeLater(Some(metres)) => tr_fmt(
                "Brake {0} m later into {1}",
                ru,
                &[&format!("{metres:.0}"), corner],
            ),
            Change::BrakeLater(None) => tr_fmt("Brake later into {0}", ru, &[corner]),
            Change::BrakeHarder(Some(g)) => tr_fmt(
                "Brake harder into {0} — {1} g short of {2}",
                ru,
                &[corner, &format!("{g:.2}"), against],
            ),
            Change::BrakeHarder(None) => tr_fmt("Brake harder into {0}", ru, &[corner]),
            Change::EaseOffTheBrake => tr_fmt(
                "Ease off the brake into {0} rather than letting go in one movement",
                ru,
                &[corner],
            ),
            Change::ReleaseSooner(Some(s)) => tr_fmt(
                "Release the brake {0} sooner in {1}",
                ru,
                &[&seconds(*s), corner],
            ),
            Change::ReleaseSooner(None) => tr_fmt("Release the brake sooner in {0}", ru, &[corner]),
            Change::ArriveFaster => tr_fmt("Arrive at {0} with more speed", ru, &[corner]),
            Change::CarrySpeed(Some(kmh)) => tr_fmt(
                "Carry {0} km/h more through the middle of {1}",
                ru,
                &[&format!("{kmh:.0}"), corner],
            ),
            Change::CarrySpeed(None) => {
                tr_fmt("Carry more speed through the middle of {0}", ru, &[corner])
            }
            Change::ThrottleSooner(Some(s)) => tr_fmt(
                "Back on the throttle {0} sooner out of {1}",
                ru,
                &[&seconds(*s), corner],
            ),
            Change::ThrottleSooner(None) | Change::PowerEarlier => {
                tr_fmt("Get on the power earlier out of {0}", ru, &[corner])
            }
            Change::LeaveFaster(kmh) => tr_fmt(
                "Leave {0} {1} km/h faster — the straight after it is where it is paid for",
                ru,
                &[corner, &format!("{kmh:.0}")],
            ),
            Change::Unnamed => tr_fmt(
                "{0} is where the lap went — compare it with your best on the corner view",
                ru,
                &[corner],
            ),
        }
    }
}

/// One line of a table of corners: what it cost, what was different there,
/// and what to do about it.
#[derive(Debug, Clone, PartialEq)]
pub struct AtCorner {
    /// The corner, as the corner table numbers it.
    pub number: usize,
    pub entry: f32,
    pub apex: f32,
    pub exit: f32,
    /// Against the reference: more is slower.
    pub delta_ms: i32,
    /// Where braking began against the reference, metres: less is earlier.
    /// `None` where either lap took it flat.
    pub braking_m: Option<f32>,
    /// The slowest point against the reference, km/h.
    pub apex_kmh: Option<f32>,
    /// `None` where it cost too little to change anything for.
    pub change: Option<Change>,
}

/// Every corner of `lap` that `reference` has too, the dearest first.
///
/// **The same rules as [`Coach`], for every corner at once**, so a table never
/// says one thing about T5 and the coach beside it another.
pub fn by_corner(lap: &LapData, reference: &LapData) -> Vec<AtCorner> {
    let (mine, theirs) = (&lap.telemetry_trace, &reference.telemetry_trace);
    if mine.is_empty() || theirs.is_empty() {
        return Vec::new();
    }
    let split = corners::decompose(
        mine,
        theirs,
        &corners::detect(mine),
        &corners::detect(theirs),
    );
    let report = braking::look(&split, mine, theirs, lap.track_length_m);
    rows(&split, &report, lap, reference)
}

/// One corner of the lap being driven, against the best one.
#[derive(Debug, Clone, PartialEq)]
pub struct SoFar {
    /// As the best lap numbers it, which is how it is drawn.
    pub number: usize,
    pub apex: f32,
    /// The road it is charged for, as [`corners::decompose`] charges it.
    pub range: std::ops::Range<f32>,
    /// Against the best lap: more is slower. `None` until the corner is over,
    /// and where this lap was joined after it had begun.
    pub delta_ms: Option<i32>,
}

/// Every corner of the best lap, and what the ones already driven came to.
///
/// **Before the line, and by the numbers of the best lap.** [`by_corner`]
/// needs a finished lap and finds its corners again; half a lap has half its
/// corners, and one that has just begun would be another one every metre.
pub fn so_far(
    mine: &[TelemetryPoint],
    best: &[TelemetryPoint],
    corners: &[corners::Corner],
) -> Vec<SoFar> {
    let begins = corners::begins(corners);
    let behind = |at| corners::delta_ms_at(mine, best, at);
    // The last one runs to the line, and a lap that is there is a new lap:
    // near enough to it is over. A lap that is over has it to its last metre,
    // or the same corner would cost another hundredth here than after the lap.
    let end = |trace: &[TelemetryPoint]| trace.last().map_or(0.0, |point| point.distance);
    let line = end(mine).min(end(best)).max(0.99);
    corners
        .iter()
        .enumerate()
        .map(|(index, corner)| {
            let until = begins.get(index + 1).copied().unwrap_or(line);
            let range = begins[index]..until.max(corner.exit);
            SoFar {
                number: corner.number,
                apex: corner.apex,
                delta_ms: behind(range.end)
                    .zip(behind(range.start))
                    .map(|(after, before)| after - before),
                range,
            }
        })
        .collect()
}

/// What to do about one of them, by the same rules as after the lap.
///
/// Both laps are cut where the corner is over: the rules charge the last
/// corner of a lap with everything up to the line, and there is no line yet.
pub fn change_so_far(lap: &LapData, best: &LapData, one: &SoFar) -> Option<Change> {
    if one.delta_ms? < WORTH_MS {
        return None;
    }
    let cut = |lap: &LapData| LapData {
        telemetry_trace: lap
            .telemetry_trace
            .iter()
            .take_while(|point| point.distance <= one.range.end)
            .cloned()
            .collect(),
        track_length_m: lap.track_length_m,
        ..Default::default()
    };
    by_corner(&cut(lap), &cut(best))
        .into_iter()
        .find(|row| one.range.contains(&row.apex))
        .and_then(|row| row.change)
}

/// The dearest of them, where one of them cost enough to speak of.
pub fn dearest_so_far(corners: &[SoFar]) -> Option<&SoFar> {
    corners
        .iter()
        .filter(|one| one.delta_ms.is_some_and(|ms| ms >= WORTH_MS))
        .max_by_key(|one| one.delta_ms)
}

fn rows(
    split: &corners::Decomposition,
    report: &braking::Report,
    lap: &LapData,
    reference: &LapData,
) -> Vec<AtCorner> {
    let mut rows: Vec<AtCorner> = split
        .sections
        .iter()
        .enumerate()
        .filter(|(_, section)| section.reference.is_some())
        .map(|(index, section)| AtCorner {
            number: section.corner.number,
            entry: split.range(index).start,
            apex: section.corner.apex,
            exit: section.corner.exit,
            delta_ms: section.delta_ms,
            braking_m: section.braking_delta_m(lap.track_length_m),
            apex_kmh: section.speed_deltas().map(|(_, apex, _)| apex),
            change: (section.delta_ms >= WORTH_MS)
                .then(|| Change::at(section, split, report, lap, reference)),
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.delta_ms));
    rows
}

impl Change {
    /// The same instruction where the corner is already named: a cell of a
    /// table, beside "T5".
    pub fn short(&self, ru: bool) -> String {
        let seconds = |s: f32| seconds((s * 1000.0).round() as i32, ru);
        let whole = |value: f32| format!("{value:.0}");
        match self {
            Change::BrakeLater(Some(m)) => tr_fmt("Brake {0} m later", ru, &[&whole(*m)]),
            Change::BrakeLater(None) => "Brake later".tr(ru).to_string(),
            Change::BrakeHarder(_) => "Brake harder".tr(ru).to_string(),
            Change::EaseOffTheBrake => "Ease off the brake".tr(ru).to_string(),
            Change::ReleaseSooner(Some(s)) => {
                tr_fmt("Release the brake {0} sooner", ru, &[&seconds(*s)])
            }
            Change::ReleaseSooner(None) => "Release the brake sooner".tr(ru).to_string(),
            Change::ArriveFaster => "Arrive with more speed".tr(ru).to_string(),
            Change::CarrySpeed(Some(kmh)) => {
                tr_fmt("Carry {0} km/h more to the apex", ru, &[&whole(*kmh)])
            }
            Change::CarrySpeed(None) => "Carry more speed to the apex".tr(ru).to_string(),
            Change::ThrottleSooner(Some(s)) => {
                tr_fmt("Back on the throttle {0} sooner", ru, &[&seconds(*s)])
            }
            Change::ThrottleSooner(None) | Change::PowerEarlier => {
                "Get on the power earlier".tr(ru).to_string()
            }
            Change::LeaveFaster(kmh) => tr_fmt("Leave {0} km/h faster", ru, &[&whole(*kmh)]),
            Change::Unnamed => "Compare it with the best lap".tr(ru).to_string(),
        }
    }
}

/// The places on the plot of a corner that show what [`Change`] is about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    /// Where the brakes came on, and how many metres are between them.
    Braking { mine: f32, theirs: f32, metres: f32 },
    /// The slowest point of each lap and the speed missing at it, km/h.
    Slowest { mine: f32, theirs: f32, kmh: f32 },
    /// Where the throttle came back, and how many seconds later it was.
    Throttle { mine: f32, theirs: f32, late: f32 },
}

impl Mark {
    /// The two places, this lap's first.
    pub fn places(&self) -> (f32, f32) {
        match *self {
            Mark::Braking { mine, theirs, .. }
            | Mark::Slowest { mine, theirs, .. }
            | Mark::Throttle { mine, theirs, .. } => (mine, theirs),
        }
    }

    /// How far apart they are, for the label between them.
    pub fn said(&self, ru: bool) -> String {
        match *self {
            Mark::Braking { metres, .. } => tr_fmt("{0} m", ru, &[&format!("{metres:.0}")]),
            Mark::Slowest { kmh, .. } => tr_fmt("{0} km/h", ru, &[&format!("{kmh:.0}")]),
            Mark::Throttle { late, .. } => tr_fmt("{0} s", ru, &[&format!("{late:.2}")]),
        }
    }
}

/// One corner taken apart: what it cost, in which of its three parts, what to
/// do about it and how to tell that it worked.
#[derive(Debug, Clone, PartialEq)]
pub struct Apart {
    pub number: usize,
    /// The track it is charged for, from where it begins to where the next
    /// one does.
    pub range: std::ops::Range<f32>,
    pub apex: f32,
    /// Against the reference: more is slower.
    pub delta_ms: i32,
    /// `None` where it cost too little to change anything for.
    pub change: Option<Change>,
    /// Braking, the middle and the exit. They add up to [`Self::delta_ms`].
    pub parts: Option<[i32; 3]>,
    pub mark: Option<Mark>,
    /// Whose lap it is measured against: one out of a file, or the session's
    /// own best.
    from_file: bool,
    how: [Told; 3],
}

/// What was different in one part of a corner.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Told {
    Flat,
    BrakedEarlier(f32),
    BrakedLater(f32),
    BrakedSofter(f32),
    BrakedAlike,
    Slower(f32),
    Faster(f32),
    AsFast,
    PowerLater(f32),
    PowerSooner(f32),
    PowerInTime,
    LeftSlower(f32),
    LeftFaster(f32),
    LeftAlike,
    Unknown,
}

impl Told {
    fn braking(section: &CornerComparison, track_m: f32) -> Self {
        let theirs = section.reference.as_ref();
        if section.corner.brake_point.is_none()
            && theirs.is_some_and(|theirs| theirs.brake_point.is_none())
        {
            return Told::Flat;
        }
        match section.braking_delta_m(track_m) {
            Some(m) if m <= -2.0 => Told::BrakedEarlier(-m),
            Some(m) if m >= 2.0 => Told::BrakedLater(m),
            Some(_) => match section.peak_decel_delta_g() {
                Some(g) if g <= -0.1 => Told::BrakedSofter(-g),
                _ => Told::BrakedAlike,
            },
            None => Told::Unknown,
        }
    }

    fn middle(section: &CornerComparison) -> Self {
        match section.speed_deltas() {
            Some((_, apex, _)) if apex <= -1.0 => Told::Slower(-apex),
            Some((_, apex, _)) if apex >= 1.0 => Told::Faster(apex),
            Some(_) => Told::AsFast,
            None => Told::Unknown,
        }
    }

    /// **The page says one thing about the foot.** Where the corner's finding
    /// is the throttle, its figure is the one told here too: the delay after
    /// the slowest point can read "sooner" for a driver who rolled to a stop
    /// waiting, and the two stood one above the other.
    fn exit(section: &CornerComparison, change: Option<Change>) -> Self {
        if let Some(Change::ThrottleSooner(Some(late))) = change {
            return Told::PowerLater(late);
        }
        match (section.throttle_delta_s(), section.speed_deltas()) {
            (Some(s), _) if s >= 0.05 => Told::PowerLater(s),
            (Some(s), _) if s <= -0.05 => Told::PowerSooner(-s),
            (_, Some((_, _, exit))) if exit <= -1.0 => Told::LeftSlower(-exit),
            (Some(_), _) => Told::PowerInTime,
            (_, Some((_, _, exit))) if exit >= 1.0 => Told::LeftFaster(exit),
            (_, Some(_)) => Told::LeftAlike,
            (_, None) => Told::Unknown,
        }
    }

    fn said(self, ru: bool) -> String {
        let whole = |value: f32| format!("{value:.0}");
        let with = |template: &str, value: String| tr_fmt(template, ru, &[&value]);
        match self {
            Told::Flat => "taken without braking".tr(ru).to_string(),
            Told::BrakedEarlier(m) => with("{0} m earlier", whole(m)),
            Told::BrakedLater(m) => with("{0} m later", whole(m)),
            Told::BrakedSofter(g) => with("{0} g gentler", format!("{g:.2}")),
            Told::BrakedAlike => "from the same place".tr(ru).to_string(),
            Told::Slower(kmh) => with("{0} km/h slower", whole(kmh)),
            Told::Faster(kmh) => with("{0} km/h faster", whole(kmh)),
            Told::AsFast => "as fast".tr(ru).to_string(),
            Told::PowerLater(s) => with("throttle {0} s later", format!("{s:.2}")),
            Told::PowerSooner(s) => with("throttle {0} s sooner", format!("{s:.2}")),
            Told::PowerInTime => "throttle in time".tr(ru).to_string(),
            Told::LeftSlower(kmh) => with("{0} km/h slower at the end", whole(kmh)),
            Told::LeftFaster(kmh) => with("{0} km/h faster at the end", whole(kmh)),
            Told::LeftAlike => "as fast at the end".tr(ru).to_string(),
            Told::Unknown => "not measured".tr(ru).to_string(),
        }
    }
}

/// Every corner of `lap` that `reference` has too, taken apart, in the order
/// they are driven.
pub fn apart(lap: &LapData, reference: &LapData) -> Vec<Apart> {
    let (mine, theirs) = (&lap.telemetry_trace, &reference.telemetry_trace);
    if mine.is_empty() || theirs.is_empty() {
        return Vec::new();
    }
    let split = corners::decompose(
        mine,
        theirs,
        &corners::detect(mine),
        &corners::detect(theirs),
    );
    let report = braking::look(&split, mine, theirs, lap.track_length_m);
    (0..split.sections.len())
        .filter_map(|index| one_apart(index, &split, &report, lap, reference))
        .collect()
}

fn one_apart(
    index: usize,
    split: &corners::Decomposition,
    report: &braking::Report,
    lap: &LapData,
    reference: &LapData,
) -> Option<Apart> {
    let section = &split.sections[index];
    let theirs = section.reference.as_ref()?;
    let range = split.range(index);
    let change =
        (section.delta_ms >= WORTH_MS).then(|| Change::at(section, split, report, lap, reference));
    let how = [
        Told::braking(section, lap.track_length_m),
        Told::middle(section),
        Told::exit(section, change),
    ];
    let mark = change.and_then(|change| match change {
        Change::BrakeLater(Some(metres)) => Some(Mark::Braking {
            mine: section.corner.brake_point?,
            theirs: theirs.brake_point?,
            metres,
        }),
        Change::CarrySpeed(Some(kmh)) => Some(Mark::Slowest {
            mine: section.corner.apex,
            theirs: theirs.apex,
            kmh,
        }),
        Change::ThrottleSooner(Some(late)) => Some(Mark::Throttle {
            mine: section.corner.throttle_point?,
            theirs: theirs.throttle_point?,
            late,
        }),
        _ => None,
    });
    let inside = section.inside(
        &lap.telemetry_trace,
        &reference.telemetry_trace,
        range.clone(),
    );
    Some(Apart {
        number: section.corner.number,
        range,
        apex: section.corner.apex,
        delta_ms: section.delta_ms,
        change,
        parts: inside.map(|inside| [inside.braking_ms, inside.turning_ms, inside.exit_ms]),
        mark,
        from_file: reference.from_file,
        how,
    })
}

impl Apart {
    /// What was different in the braking, the middle and the exit.
    pub fn told(&self, ru: bool) -> [String; 3] {
        self.how.map(|one| one.said(ru))
    }

    /// Which of the three parts took the most, where one of them took enough
    /// to speak of.
    pub fn dearest(&self) -> Option<usize> {
        let parts = self.parts?;
        let most = (0..3).max_by_key(|at| parts[*at])?;
        (parts[most] >= 30).then_some(most)
    }

    /// The answer: the instruction, or that there is none to give.
    pub fn answer(&self, ru: bool) -> String {
        match &self.change {
            Some(change) => change.short(ru),
            None if self.delta_ms <= -WORTH_MS => "Quicker than the lap it is compared with"
                .tr(ru)
                .to_string(),
            None => "Nothing to change here".tr(ru).to_string(),
        }
    }

    /// Why, in one sentence.
    pub fn why(&self, ru: bool) -> String {
        let against = match self.from_file {
            true => "the reference lap",
            false => "your best lap",
        }
        .tr(ru);
        let than = match self.from_file {
            true => "than on the reference lap",
            false => "than on your best lap",
        }
        .tr(ru);
        let lost = seconds(self.delta_ms.abs(), ru);
        let whole = |value: f32| format!("{value:.0}");
        let Some(change) = &self.change else {
            return match self.delta_ms {
                gained if gained <= -WORTH_MS => {
                    tr_fmt("You gain {0} here against {1}", ru, &[&lost, against])
                }
                _ => tr_fmt("The difference with {1} is {0}", ru, &[&lost, against]),
            };
        };
        match change {
            Change::BrakeLater(_) => tr_fmt(
                "You brake earlier {0} and lose {1} here",
                ru,
                &[than, &lost],
            ),
            Change::BrakeHarder(_) => tr_fmt(
                "You brake more gently {0} and lose {1} here",
                ru,
                &[than, &lost],
            ),
            Change::EaseOffTheBrake => tr_fmt(
                "You let the brake go all at once and lose {1} here against {0}",
                ru,
                &[against, &lost],
            ),
            Change::ReleaseSooner(_) => tr_fmt(
                "You hold the brake longer {0} and lose {1} here",
                ru,
                &[than, &lost],
            ),
            Change::ArriveFaster => tr_fmt(
                "You arrive slower {0} and lose {1} here",
                ru,
                &[than, &lost],
            ),
            Change::CarrySpeed(Some(kmh)) => tr_fmt(
                "Your slowest point is {2} km/h slower {0}, and that is {1} here",
                ru,
                &[than, &lost, &whole(*kmh)],
            ),
            Change::CarrySpeed(None) => tr_fmt(
                "The middle of the corner is slower {0} and costs {1}",
                ru,
                &[than, &lost],
            ),
            Change::ThrottleSooner(_) => tr_fmt(
                "You are back on the throttle later {0} and lose {1} here",
                ru,
                &[than, &lost],
            ),
            Change::LeaveFaster(_) | Change::PowerEarlier => tr_fmt(
                "The time goes on the way out: {1} here against {0}",
                ru,
                &[against, &lost],
            ),
            Change::Unnamed => tr_fmt(
                "It costs {1} against {0}, and no one thing says why",
                ru,
                &[against, &lost],
            ),
        }
    }

    /// How to go about it. `None` where there is nothing to change.
    pub fn practise(&self, ru: bool) -> Option<String> {
        let said = match self.change.as_ref()? {
            // Half first: a braking point moved by all of it at once is a car
            // in the gravel and a driver who never tries again.
            Change::BrakeLater(Some(metres)) if *metres >= 6.0 => {
                let first = format!("{:.0}", (metres / 2.0).floor());
                return Some(tr_fmt(
                    "Move the braking point little by little: {0} m first, then the rest.",
                    ru,
                    &[&first],
                ));
            }
            Change::BrakeLater(_) => "Move the braking point little by little.",
            Change::BrakeHarder(_) => {
                "Press harder at the very start, and ease off as the car slows down."
            }
            Change::EaseOffTheBrake => "Let the pedal up slowly, all the way to the apex.",
            Change::ReleaseSooner(_) => "Start letting the brake go as you begin to turn.",
            Change::ArriveFaster => {
                "Look at the corner before it: the speed you bring here is made there."
            }
            Change::CarrySpeed(_) => {
                "Brake from the same place and let the car roll faster through the middle, \
                 a little more every lap."
            }
            Change::ThrottleSooner(_) => {
                "Begin to open the throttle as you begin to straighten the wheel."
            }
            Change::LeaveFaster(_) | Change::PowerEarlier => {
                "Finish turning first, then open the throttle once and keep it open."
            }
            Change::Unnamed => {
                "Compare the two laps on the plot: where they part is where to look."
            }
        };
        Some(said.tr(ru).to_string())
    }

    /// What the next lap should show if it worked.
    pub fn check(&self, ru: bool) -> Option<String> {
        self.change.as_ref()?;
        let half = seconds((self.delta_ms / 2).max(50), ru);
        Some(tr_fmt(
            "On the next lap T{0} should cost less than {1}.",
            ru,
            &[&self.number.to_string(), &half],
        ))
    }
}

/// A whole lap against another one: how far apart they are and where most of
/// it went.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Whole {
    /// More is slower.
    pub gap_ms: i32,
    /// The place in the list from [`apart`] of the corner that cost the most,
    /// where one of them cost enough to change something for.
    pub dearest: Option<usize>,
    /// The number of that corner and what it cost.
    cost: Option<(usize, i32)>,
    from_file: bool,
}

impl Whole {
    /// `None` where either of them has no time: a lap still being driven is
    /// not a slow one.
    pub fn of(lap: &LapData, reference: &LapData, apart: &[Apart]) -> Option<Self> {
        if lap.lap_time_ms <= 0 || reference.lap_time_ms <= 0 {
            return None;
        }
        let dearest = (0..apart.len())
            .max_by_key(|at| apart[*at].delta_ms)
            .filter(|at| apart[*at].delta_ms >= WORTH_MS);
        Some(Self {
            gap_ms: lap.lap_time_ms - reference.lap_time_ms,
            dearest,
            cost: dearest.map(|at| (apart[at].number, apart[at].delta_ms)),
            from_file: reference.from_file,
        })
    }

    /// How far apart the two laps are, in words.
    pub fn answer(&self, ru: bool) -> String {
        let apart = seconds(self.gap_ms.abs(), ru);
        // Under a hundredth is the same time as far as anybody can drive.
        let said = match (self.gap_ms, self.from_file) {
            (-9..=9, false) => return "Level with your best lap".tr(ru).to_string(),
            (-9..=9, true) => return "Level with the reference lap".tr(ru).to_string(),
            (10.., false) => "{0} slower than your best lap",
            (10.., true) => "{0} slower than the reference lap",
            (_, false) => "{0} quicker than your best lap",
            (_, true) => "{0} quicker than the reference lap",
        };
        tr_fmt(said, ru, &[&apart])
    }

    /// Where most of it went, in one sentence.
    pub fn why(&self, ru: bool) -> String {
        let Some((number, cost)) = self.cost else {
            return "No corner cost enough to change anything for"
                .tr(ru)
                .to_string();
        };
        // Counted from the two numbers as they are read, so that the three
        // add up for whoever reads them.
        let read = |ms: i32| (ms as f32 / 10.0).round() as i32 * 10;
        let rest = read(self.gap_ms) - read(cost);
        let (number, cost) = (format!("T{number}"), seconds(cost, ru));
        let said = match rest {
            ..=-20 => "The dearest place is {0}, {1}; the rest of the lap gave back {2}",
            20.. => "The dearest place is {0}, {1}; the rest of the lap cost {2} more",
            _ => return tr_fmt("The dearest place is {0}, {1}", ru, &[&number, &cost]),
        };
        tr_fmt(said, ru, &[&number, &cost, &seconds(rest.abs(), ru)])
    }
}

/// "0.31 s", with the unit in the language of the sentence it goes into.
pub fn seconds(ms: i32, ru: bool) -> String {
    tr_fmt("{0} s", ru, &[&format!("{:.2}", ms as f32 / 1000.0)])
}

/// The sentence for one corner.
fn describe(
    section: &CornerComparison,
    split: &corners::Decomposition,
    report: &braking::Report,
    lap: &LapData,
    reference: &LapData,
    progress: Progress,
    ru: bool,
) -> Focus {
    let number = section.corner.number;
    let corner = format!("T{number}");
    let seconds = |ms: i32| seconds(ms, ru);

    let worst_part = part_of(section, split, lap, reference);
    let phase = worst_part.map(|(part, _)| Phase::named(part));

    // Whose lap this is measured against: the session's own best, or a lap
    // somebody chose to learn from — loaded from a file or the library.
    let against = if reference.from_file {
        "the reference lap"
    } else {
        "your best lap"
    }
    .tr(ru)
    .to_string();

    let change = Change::at(section, split, report, lap, reference);
    let later_m = match change {
        Change::BrakeLater(metres) => metres,
        _ => None,
    };
    let instruction = change.said(&corner, &against, ru);

    let because = match worst_part {
        // The rest of the corner gave some of it back, and a part of a loss
        // that is larger than the loss is a riddle.
        Some((part, ms)) if ms >= section.delta_ms => tr_fmt(
            "{0} cost {1} against {2}, all of it {3}",
            ru,
            &[&corner, &seconds(section.delta_ms), &against, part.tr(ru)],
        ),
        Some((part, ms)) => tr_fmt(
            "{0} cost {1} against {2} — {3} of it {4}",
            ru,
            &[
                &corner,
                &seconds(section.delta_ms),
                &against,
                &seconds(ms),
                part.tr(ru),
            ],
        ),
        None => tr_fmt(
            "{0} cost {1} against {2}",
            ru,
            &[&corner, &seconds(section.delta_ms), &against],
        ),
    };
    let check = tr_fmt(
        "next lap: {0} under {1} lost means it worked",
        ru,
        &[&corner, &seconds((section.delta_ms / 2).max(50))],
    );

    Focus {
        corner: number,
        lost_ms: section.delta_ms,
        phase,
        later_m,
        instruction,
        because,
        check,
        progress,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corners::{Corner, Decomposition};

    fn corner(number: usize, apex: f32) -> Corner {
        Corner {
            number,
            direction: corners::Direction::Left,
            entry: apex - 0.02,
            apex,
            exit: apex + 0.02,
            entry_speed: 150.0,
            min_speed: 90.0,
            exit_speed: 140.0,
            peak_lat_g: 1.5,
            brake_point: None,
            braking: None,
            throttle_point: None,
            throttle_delay_ms: None,
            entry_time_ms: 0,
            exit_time_ms: 0,
        }
    }

    fn section(number: usize, apex: f32, delta_ms: i32) -> CornerComparison {
        CornerComparison {
            corner: corner(number, apex),
            reference: Some(corner(number, apex)),
            delta_ms,
        }
    }

    fn split(deltas: &[(usize, f32, i32)]) -> Decomposition {
        Decomposition {
            sections: deltas
                .iter()
                .map(|(number, apex, ms)| section(*number, *apex, *ms))
                .collect(),
            opening_ms: 0,
            total_ms: deltas.iter().map(|(_, _, ms)| ms).sum(),
        }
    }

    /// A lap a tenth slower through the second corner says so once it is
    /// through it, and nothing about the ones ahead.
    #[test]
    fn a_corner_is_counted_when_it_is_over() {
        let trace = |until: f32, late_from: f32, late: i32| -> Vec<TelemetryPoint> {
            (0..=1000)
                .map(|step| step as f32 / 1000.0)
                .filter(|at| *at <= until)
                .map(|at| {
                    let extra = if at > late_from { late } else { 0 };
                    let mut point = point(at);
                    point.time_ms = (at * 90_000.0) as i32 + extra;
                    point
                })
                .collect()
        };
        let best = trace(1.0, 2.0, 0);
        let found = [corner(1, 0.2), corner(2, 0.5), corner(3, 0.8)];
        let on = |until| so_far(&trace(until, 0.5, 100), &best, &found);

        let half = on(0.6);
        assert_eq!(half[0].delta_ms, Some(0));
        assert_eq!(half[1].delta_ms, None, "still on the straight after it");
        assert_eq!(dearest_so_far(&half), None);

        let most = on(0.85);
        assert_eq!(most[1].delta_ms, Some(100));
        assert_eq!(most[2].delta_ms, None);
        assert_eq!(dearest_so_far(&most).map(|one| one.number), Some(2));
        assert_eq!(on(0.995)[2].delta_ms, Some(0), "the last one ends too");
        // Time lost in the last metres before the line is lost there, on this
        // page as on the one of the finished lap.
        let whole = so_far(&trace(1.0, 0.992, 40), &best, &found);
        assert_eq!(whole[2].delta_ms, Some(40));
        assert!(
            so_far(&[], &best, &found)
                .iter()
                .all(|one| one.delta_ms.is_none())
        );
    }

    /// The table is the dearest corner first, says nothing about one that
    /// cost next to nothing, and leaves out one the reference has not got.
    #[test]
    fn a_table_of_corners_is_dearest_first_and_quiet_where_it_should_be() {
        let mut split = split(&[(1, 0.1, 20), (2, 0.3, 310), (3, 0.6, 90), (4, 0.8, 500)]);
        split.sections[3].reference = None;
        let rows = rows(&split, &braking::Report::default(), &lap(2), &lap(1));
        assert_eq!(
            rows.iter().map(|row| row.number).collect::<Vec<_>>(),
            [2, 3, 1],
            "no reference is no answer, and the rest by what they cost"
        );
        assert!(rows[0].change.is_some());
        assert_eq!(rows[2].change, None, "two hundredths is not a lesson");
    }

    /// A corner taken apart says the same as the table and the coach, marks
    /// the two places its advice is about, and adds up.
    #[test]
    fn a_corner_taken_apart_marks_what_it_is_about() {
        let mut split = split(&[(1, 0.3, 300)]);
        let mut lap = lap(2);
        lap.track_length_m = 5_000.0;
        split.sections[0].corner.brake_point = Some(0.270);
        if let Some(theirs) = &mut split.sections[0].reference {
            theirs.brake_point = Some(0.272);
        }
        let mut report = braking::look(&split, &[], &[], 5_000.0);
        report.corners.clear();
        let said = Change::BrakeLater(Some(10.0));
        let mut one =
            one_apart(0, &split, &report, &lap, &LapData::default()).expect("both laps have it");
        assert_eq!(one.told(false)[0], "10 m earlier");
        one.change = Some(said);
        assert_eq!(one.answer(false), said.short(false));
        assert!(one.why(false).contains("0.30 s"), "{}", one.why(false));
        assert!(one.practise(false).is_some_and(|said| said.contains("5 m")));
        assert!(one.check(false).is_some_and(|said| said.contains("0.15 s")));

        one.change = None;
        assert_eq!((one.practise(false), one.check(false)), (None, None));
        split.sections[0].reference = None;
        assert!(one_apart(0, &split, &report, &lap, &LapData::default()).is_none());
    }

    #[test]
    fn a_dearest_part_is_one_that_cost_something() {
        let split = split(&[(1, 0.3, 20)]);
        let report = braking::Report::default();
        let mut one = one_apart(0, &split, &report, &lap(2), &lap(1)).expect("both have it");
        assert_eq!(one.change, None);
        one.parts = Some([10, -40, 12]);
        assert_eq!(one.dearest(), None);
        one.parts = Some([10, 90, 12]);
        assert_eq!(one.dearest(), Some(1));
        one.parts = None;
        assert_eq!(one.dearest(), None, "nothing measured is nothing to blame");
    }

    /// Every sentence whole and in the language it was asked for.
    #[test]
    fn every_sentence_about_a_corner_is_whole_in_both_languages() {
        let split = split(&[(1, 0.3, 310)]);
        let report = braking::Report::default();
        let mut one = one_apart(0, &split, &report, &lap(2), &lap(1)).expect("both have it");
        let mut said: Vec<(String, String)> = Vec::new();
        for change in [
            Some(Change::BrakeLater(Some(9.0))),
            Some(Change::BrakeLater(None)),
            Some(Change::BrakeHarder(None)),
            Some(Change::EaseOffTheBrake),
            Some(Change::ReleaseSooner(None)),
            Some(Change::ArriveFaster),
            Some(Change::CarrySpeed(Some(6.0))),
            Some(Change::CarrySpeed(None)),
            Some(Change::ThrottleSooner(None)),
            Some(Change::PowerEarlier),
            Some(Change::Unnamed),
            None,
        ] {
            one.change = change;
            for from_file in [false, true] {
                one.from_file = from_file;
                said.push((one.why(false), one.why(true)));
            }
            said.push((one.answer(false), one.answer(true)));
            said.extend(one.practise(false).zip(one.practise(true)));
            said.extend(one.check(false).zip(one.check(true)));
        }
        one.delta_ms = -200;
        said.push((one.why(false), one.why(true)));
        said.push((one.answer(false), one.answer(true)));
        let how = [
            Told::Flat,
            Told::BrakedEarlier(9.0),
            Told::BrakedLater(9.0),
            Told::BrakedSofter(0.2),
            Told::BrakedAlike,
            Told::Slower(4.0),
            Told::Faster(4.0),
            Told::AsFast,
            Told::PowerLater(0.2),
            Told::PowerSooner(0.2),
            Told::PowerInTime,
            Told::LeftSlower(4.0),
            Told::LeftFaster(4.0),
            Told::LeftAlike,
            Told::Unknown,
        ];
        said.extend(how.map(|one| (one.said(false), one.said(true))));
        let marks = [
            Mark::Braking {
                mine: 0.1,
                theirs: 0.2,
                metres: 9.0,
            },
            Mark::Slowest {
                mine: 0.1,
                theirs: 0.2,
                kmh: 4.0,
            },
            Mark::Throttle {
                mine: 0.1,
                theirs: 0.2,
                late: 0.2,
            },
        ];
        said.extend(marks.map(|one| (one.said(false), one.said(true))));
        for (en, ru) in said {
            assert!(!en.contains('{') && !ru.contains('{'), "{en} / {ru}");
            assert_ne!(en, ru, "said in English in Russian");
        }
    }

    #[test]
    fn a_whole_lap_names_the_dearest_corner_and_what_came_back() {
        let one = |number: usize, delta_ms: i32| Apart {
            number,
            range: 0.1..0.2,
            apex: 0.15,
            delta_ms,
            change: None,
            parts: None,
            mark: None,
            from_file: false,
            how: [Told::Unknown; 3],
        };
        let timed = |lap_time_ms: i32| LapData {
            lap_time_ms,
            ..LapData::default()
        };
        let corners = [one(1, 120), one(2, 310), one(3, -90), one(4, -10)];
        let whole = Whole::of(&timed(90_210), &timed(90_000), &corners).expect("both have a time");
        assert_eq!(whole.dearest, Some(1));
        assert_eq!(whole.answer(false), "0.21 s slower than your best lap");
        assert_eq!(
            whole.why(false),
            "The dearest place is T2, 0.31 s; the rest of the lap gave back 0.10 s"
        );
        for gap in [-300, 0, 300] {
            let whole = Whole::of(&timed(90_000 + gap), &timed(90_000), &corners).expect("timed");
            for said in [whole.answer(true), whole.why(true)] {
                assert!(!said.contains('{') && !said.contains("lap"), "{said}");
            }
        }
        // Nothing worth changing is said, not the least bad corner.
        let even = Whole::of(&timed(90_005), &timed(90_000), &[one(1, 5)]).expect("timed");
        assert_eq!(even.dearest, None);
        assert_eq!(even.answer(false), "Level with your best lap");
        assert!(Whole::of(&timed(0), &timed(90_000), &corners).is_none());
    }

    #[test]
    fn no_trace_is_no_table() {
        assert!(by_corner(&LapData::default(), &lap(1)).is_empty());
        assert!(by_corner(&lap(1), &LapData::default()).is_empty());
    }

    /// Beside the corner's name, so never with a hole for it, in either
    /// language.
    #[test]
    fn every_short_instruction_is_a_whole_phrase() {
        let all = [
            Change::BrakeLater(Some(9.0)),
            Change::BrakeLater(None),
            Change::BrakeHarder(Some(0.2)),
            Change::EaseOffTheBrake,
            Change::ReleaseSooner(Some(0.2)),
            Change::ReleaseSooner(None),
            Change::ArriveFaster,
            Change::CarrySpeed(Some(6.0)),
            Change::CarrySpeed(None),
            Change::ThrottleSooner(Some(0.18)),
            Change::PowerEarlier,
            Change::LeaveFaster(4.0),
            Change::Unnamed,
        ];
        for one in all {
            let (en, ru) = (one.short(false), one.short(true));
            assert!(!en.contains('{') && !ru.contains('{'), "{en} / {ru}");
            assert_ne!(en, ru, "said in English in a Russian table");
            assert!(ru.chars().count() < 42, "too long for a cell: {ru}");
        }
    }

    fn lap(number: i32) -> LapData {
        LapData {
            lap_number: number,
            lap_time_ms: 90_000,
            telemetry_trace: vec![point(0.0), point(1.0)],
            ..Default::default()
        }
    }

    fn point(distance: f32) -> TelemetryPoint {
        TelemetryPoint {
            distance,
            time_ms: (distance * 90_000.0) as i32,
            speed: 0.0,
            gas: 0.0,
            brake: 0.0,
            gear: 0,
            steer: 0.0,
            lat_g: 0.0,
            lon_g: 0.0,
            slip_avg: 0.0,
            x: 0.0,
            y: 0.0,
            rpms: 0,
            detail: crate::analyzer::Detail::default(),
        }
    }

    /// **The corner that cost the most, and only it.**
    #[test]
    fn the_worst_corner_is_the_one_thing() {
        let mut coach = Coach::default();
        let found = coach
            .choose(
                &split(&[(1, 0.1, 40), (2, 0.3, 310), (3, 0.6, 120)]),
                &braking::Report::default(),
                &lap(3),
                &lap(1),
                false,
            )
            .expect("a corner worth a word");
        assert_eq!(found.corner, 2);
        assert_eq!(found.lost_ms, 310);
        assert_eq!(found.progress, Progress::New);
        assert!(
            found.because.starts_with("T2 cost 0.31 s"),
            "{}",
            found.because
        );
        assert!(found.check.contains("under 0.16 s"), "{}", found.check);
    }

    /// Nothing worth saying is said as nothing.
    #[test]
    fn a_clean_lap_has_no_one_thing() {
        let mut coach = Coach::default();
        assert!(
            coach
                .choose(
                    &split(&[(1, 0.1, 40), (2, 0.3, 20)]),
                    &braking::Report::default(),
                    &lap(3),
                    &lap(1),
                    false,
                )
                .is_none()
        );
    }

    /// **It stays on the corner, and says when it is fixed.**
    #[test]
    fn a_corner_is_followed_until_it_is_fixed() {
        let mut coach = Coach::default();
        let report = braking::Report::default();
        coach.choose(
            &split(&[(2, 0.3, 300), (3, 0.6, 150)]),
            &report,
            &lap(3),
            &lap(1),
            false,
        );

        let again = coach
            .choose(
                &split(&[(2, 0.3, 240), (3, 0.6, 150)]),
                &report,
                &lap(4),
                &lap(1),
                false,
            )
            .expect("still on T2");
        assert_eq!(again.corner, 2);
        assert_eq!(
            again.progress,
            Progress::Again {
                last_ms: 300,
                laps: 0
            }
        );
        assert_eq!(
            again.progress_line(false).as_deref(),
            Some("lap 2 on this corner: 0.30 s last time, 0.24 s now")
        );

        let next = coach
            .choose(
                &split(&[(2, 0.3, 120), (3, 0.6, 150)]),
                &report,
                &lap(5),
                &lap(1),
                false,
            )
            .expect("on to the next");
        assert_eq!(next.corner, 3, "T2 is fixed, so T3 is next");
        assert_eq!(
            next.progress,
            Progress::Fixed {
                corner: 2,
                from_ms: 300,
                to_ms: 120
            }
        );
    }

    /// Four laps without it coming, and it moves on — to another corner.
    #[test]
    fn a_corner_that_will_not_come_is_left() {
        let mut coach = Coach::default();
        let report = braking::Report::default();
        let stuck = split(&[(2, 0.3, 300), (3, 0.6, 150)]);
        for number in 3..7 {
            let found = coach
                .choose(&stuck, &report, &lap(number), &lap(1), false)
                .expect("a corner");
            assert_eq!(found.corner, 2, "lap {number}");
        }
        let moved = coach
            .choose(&stuck, &report, &lap(7), &lap(1), false)
            .expect("another corner");
        assert_eq!(moved.corner, 3);
        assert_eq!(moved.progress, Progress::MovedOn { corner: 2 });
    }

    /// The best lap is not compared with itself.
    #[test]
    fn the_reference_is_not_its_own_lesson() {
        let mut coach = Coach::default();
        assert!(coach.after_lap(&lap(1), &lap(1), false).is_none());
    }

    /// **A chosen lap of this car and track is learned from; another car's
    /// is not.**
    #[test]
    fn a_chosen_reference_is_used_when_it_is_the_same_car_and_track() {
        let mut mine = vec![lap(1), lap(2)];
        for lap in &mut mine {
            lap.car_model = "bmw_z4_gt3".to_string();
            lap.track_name = "spa".to_string();
        }
        let mut friend = lap(9);
        friend.car_model = "bmw_z4_gt3".to_string();
        friend.track_name = "spa".to_string();
        friend.from_file = true;
        assert_eq!(
            reference(&mine, Some(0), Some(&friend)).map(|lap| lap.lap_number),
            Some(9)
        );

        friend.track_name = "monza".to_string();
        assert_eq!(
            reference(&mine, Some(0), Some(&friend)).map(|lap| lap.lap_number),
            Some(1),
            "another circuit is not a reference here"
        );
        assert_eq!(
            reference(&mine, Some(0), None).map(|lap| lap.lap_number),
            Some(1)
        );
    }

    /// And the sentence says whose lap it was.
    #[test]
    fn the_sentence_names_the_reference() {
        let mut coach = Coach::default();
        let mut friend = lap(1);
        friend.from_file = true;
        let found = coach
            .choose(
                &split(&[(2, 0.3, 300)]),
                &braking::Report::default(),
                &lap(3),
                &friend,
                false,
            )
            .expect("a corner");
        assert!(
            found.because.contains("against the reference lap"),
            "{}",
            found.because
        );
    }

    /// The braking analysis's finding becomes an instruction in metres.
    /// Two laps of one corner, the same to the apex; the second rolls on no
    /// pedal for a second there. Its slowest point moves with the foot, so the
    /// throttle's own delay is nought in both.
    #[test]
    fn a_foot_that_waits_is_told_about_the_throttle_and_not_the_brake() {
        let trace = |wait_ms: i32| -> Vec<crate::analyzer::TelemetryPoint> {
            (0..400)
                .map(|i| {
                    let time_ms = i * 50;
                    let (gas, brake) = match time_ms - 5_000 {
                        ..0 => (1.0, 0.0),
                        0..3_000 => (0.0, 0.8),
                        from if from < 3_000 + wait_ms => (0.0, 0.0),
                        _ => (0.8, 0.0),
                    };
                    crate::analyzer::TelemetryPoint {
                        distance: i as f32 / 400.0,
                        time_ms,
                        gas,
                        brake,
                        speed: 90.0,
                        gear: 2,
                        steer: 0.0,
                        lat_g: 0.0,
                        lon_g: 0.0,
                        slip_avg: 0.0,
                        x: 0.0,
                        y: 0.0,
                        rpms: 5_000,
                        detail: Default::default(),
                    }
                })
                .collect()
        };
        let with = |wait_ms| LapData {
            telemetry_trace: trace(wait_ms),
            ..lap(1)
        };
        let mut split = split(&[(1, 0.40, 500)]);
        split.sections[0].reference = Some(split.sections[0].corner.clone());
        let one = &split.sections[0];
        let waited = waited_s(one, 0.3..0.9, &with(1_200), &with(200));
        assert!(waited.is_some_and(|s| (s - 1.0).abs() < 0.11), "{waited:?}");
        assert_eq!(waited_s(one, 0.3..0.9, &with(200), &with(200)), None);

        // What the corner's own line says of the exit is that same wait, even
        // where the delay after the slowest point says the foot was sooner.
        let mut sooner = one.clone();
        sooner.corner.throttle_delay_ms = Some(0);
        sooner
            .reference
            .as_mut()
            .expect("set above")
            .throttle_delay_ms = Some(190);
        assert_eq!(Told::exit(&sooner, None), Told::PowerSooner(0.19));
        assert_eq!(
            Told::exit(&sooner, Some(Change::ThrottleSooner(Some(1.0)))),
            Told::PowerLater(1.0)
        );

        // And a pedal's fault stays out of a corner lost on the way out.
        let mut slow_out = one.clone();
        slow_out.corner.exit_speed = 100.0;
        slow_out.reference.as_mut().expect("set above").exit_speed = 115.0;
        let soft = Some(Change::BrakeHarder(Some(0.15)));
        assert_eq!(
            Change::of(&slow_out, soft, Some(Phase::Exit), 5_000.0),
            Change::LeaveFaster(15.0)
        );
        assert_eq!(
            Change::of(&slow_out, soft, Some(Phase::Braking), 5_000.0),
            Change::BrakeHarder(Some(0.15))
        );
    }

    #[test]
    fn an_early_brake_is_said_in_metres() {
        let mut coach = Coach::default();
        let report = braking::Report {
            corners: vec![braking::AtCorner {
                number: 2,
                delta_ms: 300,
                entry_loss_ms: Some(250),
                brake_delta_m: Some(-12.4),
                fault: Some(braking::Fault::Early),
                ..Default::default()
            }],
        };
        let found = coach
            .choose(&split(&[(2, 0.3, 300)]), &report, &lap(3), &lap(1), false)
            .expect("a corner");
        assert_eq!(found.instruction, "Brake 12 m later into T2");
    }
}
