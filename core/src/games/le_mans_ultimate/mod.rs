//! Le Mans Ultimate — **a draft: written before the game was here to read.**
//!
//! The game runs on rFactor 2's engine and publishes by itself, with no plugin
//! to install: one mapping, `LMU_Data`, described by the header Studio 397
//! ships in `Support/SharedMemoryInterface`. The structs inside it are the
//! ones rFactor 2's plugin copies out, **at the same offsets to the byte** —
//! the car, its wheels, the session and the scoring entry — so the conversion
//! is `rfactor2::reading`'s, which *is* pinned to a recording, and this folder
//! holds what differs: where the structs sit, and what LMU adds.
//!
//! Offsets are from the community's transcription of that header
//! (TinyPedal/pyLMUSharedMemory), not from a capture. See
//! `docs/plan-more-sims.md` for what to check on the first drive.

pub mod layout;
pub mod reading;

use super::page::{self, Page};
use crate::games::{Capabilities, GameId, Reading, Source};

pub const GAME_ID: GameId = "le_mans_ultimate";
pub const APP_ID: u32 = 2_399_420;
pub const PROCESS_NAMES: &[&str] = &["Le Mans Ultimate.exe"];

pub fn telemetry_is_reachable() -> bool {
    page::is_published(layout::PAGE.0)
}

/// rFactor 2's, and what LMU adds to it: the aids' levels and activity, and a
/// delta of its own.
pub const CAPABILITIES: Capabilities = Capabilities {
    aids: true,
    lap_delta: true,
    // Its tyres are its own, whichever class the car is in.
    windows_unproven: true,
    // rFactor 2's comes from its plugin's own page, and there is none here.
    force_feedback: false,
    ..super::rfactor2::CAPABILITIES
};

/// The folder Steam installs it into.
pub const INSTALL_DIR: &str = "Le Mans Ultimate";

/// Its setups are rFactor 2's files, in a folder of its own. Read, never
/// written; see `rfactor2::setups`.
pub fn setups_root(_configured_docs: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    super::rfactor2::setups::root_of(INSTALL_DIR)
}

pub fn scan_setups(
    car: &str,
    track: &str,
    _configured_docs: &std::path::Path,
) -> Vec<crate::setup_manager::CarSetup> {
    setups_root(None)
        .map(|root| super::rfactor2::setups::scan(&root, car, track))
        .unwrap_or_default()
}

pub struct LeMansUltimate {
    page: Page<{ layout::PAGE.1 }>,
}

impl LeMansUltimate {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Self::on(layout::PAGE.0)
    }

    fn on(name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            page: Page::connect(name)?,
        })
    }
}

impl Source for LeMansUltimate {
    fn id(&self) -> GameId {
        GAME_ID
    }

    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    fn poll(&mut self) -> Option<Reading> {
        reading::reading_of(self.page.live()?)
    }
}

#[cfg(test)]
#[cfg(not(target_os = "windows"))]
mod tests {
    use super::*;
    use crate::games::drafts::testing::{TempPage, on_this_machine};

    #[test]
    fn it_is_reachable_while_its_page_is_there() {
        assert_eq!(telemetry_is_reachable(), on_this_machine("LMU_Data"));
    }

    #[test]
    fn the_page_is_read_as_the_game_writes_it() {
        let bytes = reading::tests::a_page();
        let page = TempPage::new("lmu", &bytes);
        let mut game = LeMansUltimate::on(page.name()).expect("the page maps");
        assert_eq!((game.id(), game.capabilities()), (GAME_ID, CAPABILITIES));
        let reading = game.poll();
        assert!(reading.is_some());
        assert_eq!(reading, reading::reading_of(&bytes));

        page.write(layout::PLAYER_HAS_VEHICLE, &[0]);
        assert_eq!(game.poll(), None, "back at the monitor");
    }
}
