//! Automobilista 2, met on 25 December 2026: version 14, a stock car round
//! Interlagos with eighteen others, laps, a pit stop and the grass.
//!
//! One page, `$pcars2$`, in the format Project CARS 2 began, and only once the
//! driver sets *Options → System → Shared Memory* to "Project CARS 2".
//!
//! The header is the game's own `SharedMemory.h`. Versions 9 to 14 were
//! compared field by field: each only adds to the end, so one set of offsets
//! reads them all and the version says which of the later fields are there.
//!
//! **Its comments are not to be trusted for units.** Beside the game's own
//! screen the tyre pressure was kilopascals and not PSI, the time left seconds
//! and not milliseconds, and the wheels turned in radians and not revolutions
//! a second. Everything read here was looked at that way.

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
    // Published, and its unit is not: "0 to 100". 0.75 beside the game's own
    // 3 km/h looks like metres a second; one light breeze does not settle it.
    wind: false,
    ride_height: true,
    in_game_panel: false,
    damage: false,
    aids: true,
    lap_delta: false,
    windows_unproven: true,
    // The participants, and the side each is on: see `reading::facing_of`.
    other_cars: true,
    // Not in what it publishes; the reading leaves them at zero.
    wheel_slip: false,
    front_slide: false,
    slip_of_grip: false,
    steering: true,
    force_feedback: false,
    wheels_off: true,
    // It goes with the height of the car, 0.8 correlated over a lap at
    // Interlagos; in AC EVO it goes against it.
    travel_is_droop: true,
};

pub struct Automobilista2 {
    page: Page<{ layout::PAGE.1 }>,
}

impl Automobilista2 {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Self::on(layout::PAGE.0)
    }

    fn on(name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            page: Page::connect(name)?,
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

#[cfg(test)]
#[cfg(not(target_os = "windows"))]
mod tests {
    use super::*;
    use crate::games::drafts::testing::{TempPage, on_this_machine};

    #[test]
    fn it_is_reachable_while_its_page_is_there() {
        assert_eq!(telemetry_is_reachable(), on_this_machine("$pcars2$"));
    }

    #[test]
    fn the_page_is_read_as_the_game_writes_it() {
        let bytes = reading::tests::a_page(14);
        let page = TempPage::new("ams2", &bytes);
        let mut game = Automobilista2::on(page.name()).expect("the page maps");
        assert_eq!((game.id(), game.capabilities()), (GAME_ID, CAPABILITIES));
        assert_eq!(game.poll(), reading::reading_of(&bytes));
        assert!(game.poll().is_some());

        // Odd: the game is in the middle of it, and a frame is still a frame.
        page.write(layout::SEQUENCE, &3u32.to_le_bytes());
        page.write(layout::GEAR, &5i32.to_le_bytes());
        assert_eq!(game.poll().expect("a car").car.gear, 5);

        page.write(layout::VERSION, &[0; 4]);
        assert_eq!(game.poll(), None, "a page the game has not written");
    }
}
