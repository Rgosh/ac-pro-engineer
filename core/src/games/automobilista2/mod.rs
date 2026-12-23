//! Automobilista 2 — **a draft: written before the game was here to read.**
//!
//! One page, `$pcars2$`, in the format Project CARS 2 began, and only once the
//! driver sets *Options → System → Shared Memory* to "Project CARS 2".
//!
//! The header is the game's own `SharedMemory.h`, as CREST2-AMS2 keeps it.
//! Versions 9 to 14 were compared field by field: each only adds to the end,
//! so one set of offsets reads them all and the version says which of the
//! later fields are there. See `docs/plan-more-sims.md` for what to check on
//! the first drive.

pub mod layout;
pub mod reading;

use super::page::{self, Page};
use crate::games::{Capabilities, GameId, Reading, Source};

pub const GAME_ID: GameId = "automobilista_2";
pub const APP_ID: u32 = 1_066_890;
pub const PROCESS_NAMES: &[&str] = &["AMS2AVX.exe", "AMS2.exe"];

pub fn telemetry_is_reachable() -> bool {
    page::is_published(layout::PAGE.0)
}

/// The most it publishes; [`reading::reading_of`] withdraws what the page's
/// version does not carry.
pub const CAPABILITIES: Capabilities = Capabilities {
    tyre_edge_temps: true,
    sectors: true,
    setups: false,
    tyre_wear: true,
    track_grip: false,
    // Damage to the brakes, as a fraction. Not a thickness.
    brake_wear: false,
    lap_validity: true,
    // Published, and its unit is not: "0 to 100".
    wind: false,
    ride_height: true,
    in_game_panel: false,
    damage: false,
    aids: true,
    lap_delta: false,
    // The participants. Without a class, and with no side the spotter could
    // call: see `reading::others_of`.
    other_cars: true,
};

pub struct Automobilista2 {
    page: Page<{ layout::PAGE.1 }>,
}

impl Automobilista2 {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            page: Page::connect(layout::PAGE.0)?,
        })
    }
}

impl Source for Automobilista2 {
    fn id(&self) -> GameId {
        GAME_ID
    }

    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    fn poll(&mut self) -> Option<Reading> {
        // Odd while the game is filling the page.
        let copy = page::settled(self.page.live()?, |bytes| {
            let sequence = page::u32_at(bytes, layout::SEQUENCE);
            sequence.is_multiple_of(2).then_some(sequence)
        });
        reading::reading_of(&copy)
    }
}
