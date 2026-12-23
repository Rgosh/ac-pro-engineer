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
    windows_unproven: true,
    // Where they are, as Competizione does, and nothing more.
    other_cars: true,
    // Not in what it publishes; the reading leaves them at zero.
    wheel_slip: true,
    steering: true,
    force_feedback: false,
};

pub struct AssettoCorsaEvo {
    physics: Page<{ layout::PHYSICS.1 }>,
    graphics: Page<{ layout::GRAPHICS.1 }>,
    fixed: Page<{ layout::STATIC.1 }>,
}

impl AssettoCorsaEvo {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Self::on([layout::PHYSICS.0, layout::GRAPHICS.0, layout::STATIC.0])
    }

    fn on([physics, graphics, fixed]: [&str; 3]) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            physics: Page::connect(physics)?,
            graphics: Page::connect(graphics)?,
            fixed: Page::connect(fixed)?,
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

#[cfg(test)]
#[cfg(not(target_os = "windows"))]
mod tests {
    use super::*;
    use crate::games::drafts::testing::{TempPage, on_this_machine};

    #[test]
    fn it_is_reachable_while_its_page_is_there() {
        assert_eq!(
            telemetry_is_reachable(),
            on_this_machine("acevo_pmf_physics")
        );
    }

    #[test]
    fn the_three_pages_are_one_reading() {
        let (p, g, s) = reading::tests::pages();
        let physics = TempPage::new("evo-physics", &p);
        let graphics = TempPage::new("evo-graphics", &g);
        let fixed = TempPage::new("evo-static", &s);
        let names = [physics.name(), graphics.name(), fixed.name()];

        let mut game = AssettoCorsaEvo::on(names).expect("the pages map");
        assert_eq!((game.id(), game.capabilities()), (GAME_ID, CAPABILITIES));
        assert_eq!(game.poll(), reading::reading_of(&p, &g, &s));
        // The next packet, and not the one it connected on.
        physics.write(0, &10i32.to_le_bytes());
        physics.write(layout::physics::SPEED_KMH, &99f32.to_le_bytes());
        assert_eq!(game.poll().expect("a packet").car.speed_kmh, 99.0);
        // The bridge's pages before the game has written any.
        physics.write(0, &[0; 4]);
        graphics.write(0, &[0; 4]);
        assert_eq!(game.poll(), None);

        assert!(AssettoCorsaEvo::on(["acpe-test-none"; 3]).is_err());
    }
}
