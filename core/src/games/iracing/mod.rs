//! iRacing — **written from its SDK and its own recordings, and not yet driven
//! with: its anti-cheat has no module for Linux.**
//!
//! Not fixed pages: one mapping with a header, a table describing every
//! variable by name, up to four rows of values the sim writes in turn, and the
//! session as YAML text. An offset is asked of the table and never written
//! down here, so [`variables`] is most of the reader and a variable a car or a
//! build does not have is `None` — not a zero.
//!
//! **What it does not publish decides what the engineer may say.** On the page
//! the tyres' temperatures, wear and pressures are the last stop's; they are
//! left out rather than passed off as live. There is no world position either.
//!
//! The sim does measure all of that on the move but the wear, and writes it
//! into its own recording. [`ibt`] reads one from disk, with neither the game
//! nor its anti-cheat, and [`ibt::follow`] reads the one being written, beside
//! the page.
//!
//! See `docs/plan-more-sims.md` for what to check on the first drive.

pub mod ibt;
pub mod line;
pub mod reading;
pub mod session;
pub mod variables;

use super::page::{self, Page, i32_at};
use crate::games::reading::Status;
use crate::games::{Capabilities, GameId, Reading, Source};
use ibt::follow::Follower;
use line::Line;
use session::SessionInfo;
use std::path::PathBuf;
use variables::{Table, header};

pub const GAME_ID: GameId = "iracing";
pub const APP_ID: u32 = 266_410;

/// Where the simulator is: in Steam's folder, or where its own installer puts
/// it. **By the simulator's file and not by the folder**, which outlives the
/// game it held.
pub fn install_root() -> Option<std::path::PathBuf> {
    let steam = crate::steam::install_dir("iRacing");
    let own = std::env::var_os("ProgramFiles(x86)")
        .map(|programs| std::path::PathBuf::from(programs).join("iRacing"));
    [steam, own]
        .into_iter()
        .flatten()
        .find(|root| PROCESS_NAMES.iter().any(|name| root.join(name).is_file()))
}
pub const PROCESS_NAMES: &[&str] = &["iRacingSim64DX11.exe"];

/// The SDK's mapping, and the size its readers open it at.
pub const PAGE: (&str, usize) = ("IRSDKMemMapFileName", 1_164 * 1024);

pub fn telemetry_is_reachable() -> bool {
    page::is_published(PAGE.0)
}

/// The most it publishes; [`reading::reading_of`] withdraws what the car being
/// driven has no variable for.
pub const CAPABILITIES: Capabilities = Capabilities {
    tyre_edge_temps: false,
    sectors: false,
    // `.sto` files, in a format of iRacing's own.
    setups: false,
    tyre_wear: false,
    track_grip: false,
    brake_wear: false,
    // An incident count, which is not the same question.
    lap_validity: false,
    wind: true,
    ride_height: true,
    in_game_panel: false,
    damage: false,
    aids: true,
    lap_delta: true,
    windows_unproven: true,
    // The `CarIdx` arrays, and the sim's own word for who is alongside.
    other_cars: true,
    // Only in its recording: see [`ibt::follow`]. The page has no speed of a
    // wheel, and nothing has the angle the front ones stand at.
    wheel_slip: false,
    front_slide: false,
    slip_of_grip: false,
    steering: true,
    force_feedback: true,
    wheels_off: true,
    travel_is_droop: false,
};

pub struct IRacing {
    page: Page<{ PAGE.1 }>,
    /// The table and the session, with the header values they were read at.
    known: Option<(Key, Table, SessionInfo)>,
    /// What the page has not: the tyres on the move, while the sim records.
    recording: Follower,
    line: Line,
}

/// What says the table or the session text has been written again.
type Key = [i32; 3];

impl IRacing {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Self::on(PAGE.0, ibt::folders())
    }

    fn on(name: &str, recordings: Vec<PathBuf>) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            page: Page::connect(name)?,
            known: None,
            recording: Follower::new(recordings),
            line: Line::default(),
        })
    }
}

impl Source for IRacing {
    fn id(&self) -> GameId {
        GAME_ID
    }

    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    fn poll(&mut self) -> Option<Reading> {
        let page = self.page.live()?;
        if i32_at(page, header::STATUS) & header::CONNECTED == 0 {
            self.known = None;
            return None;
        }
        // The table is a few hundred names and the session tens of kilobytes
        // of text; both are read when they change and not sixty times a second.
        let key = [
            i32_at(page, header::SESSION_UPDATE),
            i32_at(page, header::NUM_VARS),
            i32_at(page, header::VARS_OFFSET),
        ];
        if self.known.as_ref().is_none_or(|(at, _, _)| *at != key) {
            let info = SessionInfo::parse(&session::text_of(page));
            self.known = Some((key, Table::read(page), info));
        }
        let (_, table, info) = self.known.as_ref()?;
        let row = table.latest(page)?;
        let mut reading = reading::reading_of(&row, info);
        self.line.settle(&row, info, &mut reading);
        if reading.session.status == Status::Live {
            self.recording.add_to(&row, info, &mut reading);
        }
        Some(reading)
    }
}

#[cfg(test)]
#[cfg(not(target_os = "windows"))]
mod tests {
    use super::*;
    use crate::games::drafts::testing::{TempPage, on_this_machine};

    #[test]
    fn it_is_reachable_while_its_page_is_there() {
        assert_eq!(
            telemetry_is_reachable(),
            on_this_machine("IRSDKMemMapFileName")
        );
    }

    const BOOL: i32 = 1;

    fn number(value: i32) -> [u8; 4] {
        value.to_le_bytes()
    }

    #[test]
    fn the_session_is_read_again_when_the_sim_says_it_changed() {
        let text = |track: &str| format!("TrackDisplayName: {track}\n\0").into_bytes();
        let mut bytes = reading::tests::page_with(&[("IsOnTrack", BOOL, 1.0)]);
        let session_at = bytes.len();
        let spa = text("Spa");
        bytes.extend(&spa);
        let page = TempPage::new("iracing", &bytes);
        page.write(header::SESSION_OFFSET, &number(session_at as i32));
        page.write(header::SESSION_LENGTH, &number(spa.len() as i32));
        page.write(header::STATUS, &number(0));

        let mut game = IRacing::on(page.name(), Vec::new()).expect("the page maps");
        assert_eq!((game.id(), game.capabilities()), (GAME_ID, CAPABILITIES));
        let mut track = || game.poll().map(|reading| reading.fixed.track);

        assert_eq!(track(), None, "the page is there and the sim is not");
        // One bit of several, and the only one that says the sim is there.
        page.write(header::STATUS, &number(2));
        assert_eq!(track(), None);
        page.write(header::STATUS, &number(3));
        assert_eq!(track().as_deref(), Some("Spa"));

        page.write(session_at, &text("Rio"));
        assert_eq!(track().as_deref(), Some("Spa"), "not read every tick");
        page.write(header::SESSION_UPDATE, &number(1));
        assert_eq!(track().as_deref(), Some("Rio"));

        // Closed and started again: the count may begin where it stood.
        page.write(session_at, &text("Ulm"));
        page.write(header::STATUS, &number(0));
        assert_eq!(track(), None);
        page.write(header::STATUS, &number(1));
        assert_eq!(track().as_deref(), Some("Ulm"));
    }
}
