//! The next one to three things to work on.
//!
//! **Drawn from what keeps coming back, not from the last lap.** The coach
//! ([`crate::coach`]) already takes the last lap's worst corner and stays with
//! it until it is fixed; that is the right thing between two laps and says
//! nothing about which evening to spend on what. A corner lost once is a lap.
//! A corner lost in five sessions out of six is where the time is.
//!
//! # It cannot contradict the coach
//!
//! What to do at a corner comes from the coach's own [`crate::coach::Change`]
//! and is worded by it, and "it worked" is the coach's own measure — half of
//! what it cost, or a twentieth — held for two sessions. What differs is only
//! which corner is worth an evening, and that the two may answer differently
//! is said on the screen.
//!
//! # Every task carries four things
//!
//! Where, why, what it is worth and how to tell that it worked. The last of
//! them is something the journal itself will answer: the numbers in it are the
//! ones [`super::progress`] uses to call a corner fixed.

use super::progress::{self, ENOUGH_CORNERS, ENOUGH_LAPS, Habit, Progress, Speed, Weak};
use super::store::Journal;
use super::{Cause, What};
use crate::coach::seconds;
use crate::consistency;
use crate::i18n::{Translate, tr_fmt};

/// More than three things to work on is nothing to work on.
pub const MOST: usize = 3;

/// One thing to work on.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    /// The corner's number, for a task about one.
    pub corner: Option<usize>,
    /// Where it is, as a fraction of the lap.
    pub apex: Option<f32>,
    /// What to do: "Brake 12 m later into T5".
    pub what: String,
    /// The same without its explanation, for a heading.
    pub title: String,
    /// The same in a row that names the corner itself: "Brake 12 m later".
    pub short: String,
    pub place: String,
    pub why: String,
    /// What a lap would gain, in milliseconds. What the driver has already
    /// done, not what a model says is possible.
    pub worth_ms: i32,
    /// How many of the sessions that measured this corner lost time in it.
    pub seen: Option<(usize, usize)>,
    pub check: String,
    /// The same in a few words: "under 0.09 s, two sessions running".
    pub done: String,
}

/// The plan for one place, or why there is none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    /// Most worth first.
    pub tasks: Vec<Task>,
    /// Why there is nothing to do, when there is nothing.
    pub instead: Option<String>,
}

/// Draw the plan from one place's progress and every place's habits.
pub fn draw(progress: &Progress, habits: &[Habit], ru: bool) -> Plan {
    if progress.corner_sessions < ENOUGH_CORNERS {
        return Plan {
            tasks: Vec::new(),
            instead: Some(tr_fmt(
                "Not enough yet for a plan: {0} of the {1} sessions it needs in this car here, each with {2} clean laps. Until then the coach on the engineer's screen works from lap to lap.",
                ru,
                &[
                    &progress.corner_sessions.to_string(),
                    &ENOUGH_CORNERS.to_string(),
                    &ENOUGH_LAPS.to_string(),
                ],
            )),
        };
    }

    let mut tasks: Vec<Task> = progress
        .weak
        .iter()
        .take(MOST)
        .map(|corner| for_corner(corner, habits, ru))
        .collect();
    if tasks.len() < MOST
        && let Some(task) = for_laps(progress, ru)
    {
        tasks.push(task);
    }
    tasks.sort_by_key(|task| -task.worth_ms);
    let instead = tasks.is_empty().then(|| {
        "Nothing keeps coming back here: no corner costs you time from session to session and your laps are close together. A quicker lap to compare with is the next step — another driver's, or one from the library."
            .tr(ru)
            .to_string()
    });
    Plan { tasks, instead }
}

/// A corner that keeps costing time.
fn for_corner(corner: &Weak, habits: &[Habit], ru: bool) -> Task {
    let label = format!("T{}", corner.number);
    let (what, title, short) = match corner.cause {
        Some(Cause {
            what: What::Line,
            by: Some(metres),
        }) => (
            tr_fmt(
                "Drive your best lap's line through {0} — you were up to {1} m off it",
                ru,
                &[&label, &format!("{metres:.1}")],
            ),
            tr_fmt("Drive your best lap's line through {0}", ru, &[&label]),
            "Drive the best lap's line".tr(ru).to_string(),
        ),
        cause => match cause.and_then(Cause::change) {
            Some(change) => {
                let said = change.said(&label, "your best lap".tr(ru), ru);
                (said.clone(), said, change.short(ru))
            }
            None => (
                tr_fmt(
                    "Settle on one way through {0}: one braking point, one line, five laps the same",
                    ru,
                    &[&label],
                ),
                tr_fmt("Settle on one way through {0}", ru, &[&label]),
                "One way through it".tr(ru).to_string(),
            ),
        },
    };

    let mut why = tr_fmt(
        "It cost you time {0}: {1}",
        ru,
        &[&corner.how_often(ru), corner.why(ru)],
    );
    let habit = corner.cause.and_then(|cause| {
        habits.iter().find(|habit| {
            habit.speed == Speed::of(corner.min_speed) && habit.what.kind() == cause.what.kind()
        })
    });
    if let Some(habit) = habit {
        why.push_str(". ");
        why.push_str(&tr_fmt(
            "The same thing happens on {0} circuits, so it is worth more than this corner",
            ru,
            &[&habit.circuits.to_string()],
        ));
    }
    let under = seconds((corner.lost_ms / 2).max(50), ru);
    Task {
        corner: Some(corner.number),
        apex: Some(corner.apex),
        what,
        title,
        short,
        place: corner.name(ru),
        why,
        worth_ms: corner.lost_ms,
        seen: Some((corner.in_sessions, corner.of_sessions)),
        check: tr_fmt(
            "Two sessions here with {0} costing under {1} a lap on average, and this page calls it fixed",
            ru,
            &[&label, &under],
        ),
        done: tr_fmt("under {0}, two sessions running", ru, &[&under]),
    }
}

/// Laps that are not close together, when that costs more than it should.
fn for_laps(progress: &Progress, ru: bool) -> Option<Task> {
    let best = progress
        .points
        .iter()
        .rev()
        .find_map(|point| point.best_ms)?;
    let off = progress.off_the_best_ms?;
    let window = consistency::window_for(best);
    (off > window).then(|| Task {
        corner: None,
        apex: None,
        what: "Put your best lap in again: leave a margin and repeat it, rather than chasing a quicker one"
            .tr(ru)
            .to_string(),
        title: "Put your best lap in again".tr(ru).to_string(),
        short: "Put the best lap in again".tr(ru).to_string(),
        place: "The whole lap".tr(ru).to_string(),
        why: tr_fmt(
            "Over the last sessions a typical lap was {0} off that session's best",
            ru,
            &[&seconds(off, ru)],
        ),
        worth_ms: off,
        seen: None,
        check: tr_fmt(
            "Next session here: half of your laps within {0} of the best",
            ru,
            &[&seconds(window, ru)],
        ),
        done: tr_fmt("half of the laps within {0}", ru, &[&seconds(window, ru)]),
    })
}

/// Everything the screen shows about one place, worked out together.
pub fn read(journal: &Journal, place: &super::Place, ru: bool) -> (Progress, Vec<Habit>, Plan) {
    let progress = progress::of(journal, place);
    let habits = progress::habits(journal);
    let plan = draw(&progress, &habits, ru);
    (progress, habits, plan)
}
