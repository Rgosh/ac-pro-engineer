//! What the progress screens say, in one place for both of them.
//!
//! The window and the terminal show the same journal. Two sets of words for it
//! would be two promises about where it is kept — and only this crate's
//! sentences are held to having a Russian one.

macro_rules! words {
    ($($name:ident = $text:literal;)*) => {
        $(pub const $name: &str = $text;)*
        /// Every one of them, for the test that each has its Russian.
        #[cfg(test)]
        pub(super) const ALL: &[&str] = &[$($text),*];
    };
}

words! {
    TITLE = "PROGRESS";
    SESSIONS = "SESSIONS";
    TREND = "TREND";
    WEAK_CORNERS = "CORNERS THAT KEEP COSTING TIME";
    PLAN = "TRAINING PLAN";
    HABITS = "HABITS ACROSS CIRCUITS";
    PUT_RIGHT = "PUT RIGHT";
    BEST = "best lap";
    TYPICAL = "typical lap";
    PLACE = "car and circuit";
    LAPS = "laps";
    WHEN = "when";
    SPREAD = "lap-to-lap spread";
    WHERE = "Where";
    WHY = "Why";
    WORTH = "Worth";
    CHECK = "How to check";
    A_LAP = "about {0} a lap";
    LOCAL_ONLY = "Kept only on this computer. Nothing in the journal is sent anywhere.";
    EMPTY = "No sessions yet";
    EMPTY_WHY = "Drive a timed lap and it appears here. Each session leaves one page — lap times, what the corners cost and why — that is still here after the program closes. A friend's session you watch and the demo are never written down.";
    SWITCHED_OFF = "The journal is switched off, so new sessions are not kept. It is turned on in the settings, under System.";
    CAVEAT = "Fuel, weather and traffic are in these numbers: they show what happened, not what caused it.";
    WITH_THE_COACH = "The coach works from lap to lap; this is what keeps coming back between sessions. Both work out what to do at a corner by the same rules.";
    NO_HABITS = "Nothing repeats itself from circuit to circuit yet. It takes weak corners on at least two of them.";
    READING = "Reading the journal…";
    DELETE = "DELETE";
    DELETE_ALL = "DELETE EVERYTHING";
    KEEP_IT = "KEEP";
    ASK_ONE = "Delete the session of {0}? It cannot be brought back.";
    ASK_ALL = "Delete all {0} sessions, in every car and at every circuit? They cannot be brought back.";
    DELETED = "Deleted";
    COULD_NOT_DELETE = "Could not delete it: {0}";
    EXPORT_MARKDOWN = "SAVE AS MARKDOWN";
    EXPORT_CSV = "SAVE AS CSV";
    SAVED_TO = "Saved to {0}";
    COULD_NOT_SAVE = "Could not save it: {0}";
    DAMAGED = "{0} files in the journal could not be read. They were left where they are.";
    NEWER = "{0} sessions were written by a newer version of this program and are not shown.";
    DROPPED = "The newest {0} sessions are kept; the oldest is dropped first.";
    SETTING = "Driver's journal";
    SETTING_WHY = "Keep a short page about every session, for the PROGRESS screen. It stays on this computer.";
}
