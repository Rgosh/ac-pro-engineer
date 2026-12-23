//! The few words a front end's simple view is made of.
//!
//! Here and not in the front end because the dictionary is the core's, and
//! because the terminal will want the same ones.

use crate::i18n::Translate;

pub const SIMPLE: &str = "SIMPLE";
pub const FULL: &str = "FULL";
pub const LAP: &str = "THIS LAP";
pub const LAST: &str = "last {0}";
pub const DELTA: &str = "AGAINST YOUR BEST";
pub const FUEL: &str = "FUEL";
pub const FUEL_LAPS: &str = "laps left";
pub const FUEL_UNKNOWN: &str = "after a full lap";
pub const TYRES: &str = "TYRES";
pub const TYRES_ABSENT: &str = "this game does not say";
pub const NOW: &str = "NOW";
pub const LAST_LAP: &str = "LAST LAP";
pub const THIS_RUN: &str = "ALL LAPS";
pub const WHY: &str = "WHY";
pub const DO: &str = "DO THIS";
pub const CHECK: &str = "CHECK";
pub const SHOW_ME: &str = "SHOW ME IN FULL";
pub const HANDBOOK: &str = "HANDBOOK";
pub const START_SCREEN: &str = "START SCREEN";
pub const OPEN_LAN: &str = "OPEN LAN";
pub const DEMO: &str = "DEMO — MADE-UP DATA";
pub const LIVE: &str = "LIVE";
pub const WAITING: &str = "WAITING";
pub const SENDING: &str = "sending to {0}";
pub const REPORT: &str = "REPORT A PROBLEM";
pub const QUESTION: &str = "How much do you want to see?";
pub const QUESTION_SIMPLE: &str = "One screen: your lap, and the one thing to fix.";
pub const QUESTION_FULL: &str = "Every screen, every channel.";
pub const QUESTION_LATER: &str = "You can switch at any time, at the top right.";

pub const ALL: &[&str] = &[
    SIMPLE,
    FULL,
    LAP,
    LAST,
    DELTA,
    FUEL,
    FUEL_LAPS,
    FUEL_UNKNOWN,
    TYRES,
    TYRES_ABSENT,
    NOW,
    LAST_LAP,
    THIS_RUN,
    WHY,
    DO,
    CHECK,
    SHOW_ME,
    HANDBOOK,
    START_SCREEN,
    OPEN_LAN,
    DEMO,
    LIVE,
    WAITING,
    SENDING,
    REPORT,
    QUESTION,
    QUESTION_SIMPLE,
    QUESTION_FULL,
    QUESTION_LATER,
];

/// One of them in the driver's language.
pub fn said(word: &'static str, ru: bool) -> &'static str {
    word.tr(ru)
}
