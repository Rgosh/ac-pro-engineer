//! Assetto Corsa EVO — **a draft: written before the game was here to read.**
//!
//! Three pages under names of its own, `acevo_pmf_*`, so nothing has to tell
//! them from Assetto Corsa's or Competizione's. The physics page is
//! Competizione's 800 bytes with the same fields in the same places; the
//! graphics page is new, and carries most of what a lap needs.
//!
//! The layout is Kunos's `SharedFileOut.h` for 0.6 as dSyncro's
//! acevo-shared-memory keeps it. **The game is in early access and has changed
//! these pages before**, so this is the draft most likely to need correcting:
//! `static.sm_version` is printed by the probe for that reason. See
//! `docs/plan-more-sims.md` for what to check on the first drive.

pub mod layout;
pub mod reading;

use super::page::{self, Page, i32_at, settled};
use crate::games::{Capabilities, GameId, Reading, Source};

pub const GAME_ID: GameId = "assetto_corsa_evo";
pub const APP_ID: u32 = 3_058_630;
pub const PROCESS_NAMES: &[&str] = &["AssettoCorsaEVO.exe"];

pub fn telemetry_is_reachable() -> bool {
    page::is_published(layout::PHYSICS.0)
}

/// The most it may publish. The tread and the ride height are fields
/// Competizione has and never fills, so [`reading::reading_of`] withdraws
/// each while it reads zero.
pub const CAPABILITIES: Capabilities = Capabilities {
    tyre_edge_temps: true,
    sectors: false,
    setups: false,
    // The field is there, and whether it counts up or down is not known.
    // Guessed wrong it is four destroyed tyres on a new set.
    tyre_wear: false,
    track_grip: false,
    // Pads and discs as a fraction of life, not millimetres.
    brake_wear: false,
    lap_validity: true,
    wind: false,
    ride_height: true,
    in_game_panel: false,
    damage: false,
    aids: true,
    lap_delta: true,
    // Where they are, as Competizione does, and nothing more.
    other_cars: true,
};

pub struct AssettoCorsaEvo {
    physics: Page<{ layout::PHYSICS.1 }>,
    graphics: Page<{ layout::GRAPHICS.1 }>,
    fixed: Page<{ layout::STATIC.1 }>,
}

impl AssettoCorsaEvo {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            physics: Page::connect(layout::PHYSICS.0)?,
            graphics: Page::connect(layout::GRAPHICS.0)?,
            fixed: Page::connect(layout::STATIC.0)?,
        })
    }
}

impl Source for AssettoCorsaEvo {
    fn id(&self) -> GameId {
        GAME_ID
    }

    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    fn poll(&mut self) -> Option<Reading> {
        // Both moving pages begin with the packet's number.
        let packet = |bytes: &[u8]| Some(i32_at(bytes, 0) as u32);
        let physics = settled(self.physics.live()?, packet);
        let graphics = settled(self.graphics.live()?, packet);
        reading::reading_of(&physics, &graphics, self.fixed.live()?)
    }
}
