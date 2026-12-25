//! RaceRoom Racing Experience, a draft written on 25 December 2026 from
//! Sector3's own header, before the game was here.
//!
//! One page, `$R3E`, published by the game itself with nothing to switch on.
//! It says more than most: the load on each tyre, the force sent to the wheel
//! before it clips, and the temperature each tyre works best at.
//!
//! **What the header does not settle, and this guesses.** Each has to be
//! looked at beside the game:
//!
//! - z is taken to grow to the north, as in every game on this engine;
//! - a sector's time is taken to count from the start of the lap;
//! - tyre wear is taken to be what is left, 1 for a new tyre;
//! - camber is taken to be outwards on either side, as in rFactor 2;
//! - which way the suspension's travel counts;
//! - which way the car faces is not read at all, so the spotter is silent.

pub mod layout;
pub mod names;
pub mod reading;

use super::page::{self, Page};
use crate::games::{Capabilities, GameId, Reading, Source};
use names::Names;

pub const GAME_ID: GameId = "raceroom";
pub const APP_ID: u32 = 211_500;
pub const PROCESS_NAMES: &[&str] = &["RRRE64.exe", "RRRE.exe"];

pub fn telemetry_is_reachable() -> bool {
    page::is_published(layout::PAGE.0)
}

pub const CAPABILITIES: Capabilities = Capabilities {
    tyre_edge_temps: true,
    sectors: true,
    setups: false,
    tyre_wear: true,
    track_grip: false,
    brake_wear: false,
    lap_validity: true,
    wind: false,
    ride_height: true,
    in_game_panel: false,
    // The state of four systems, and not of five sides of the body.
    damage: false,
    aids: true,
    lap_delta: true,
    windows_unproven: true,
    other_cars: true,
    // How fast each tyre turns, and not how much it slips.
    wheel_slip: false,
    front_slide: false,
    steering: true,
    force_feedback: true,
    wheels_off: true,
    travel_is_droop: false,
};

pub struct RaceRoom {
    page: Page<{ layout::PAGE.1 }>,
    names: Names,
}

impl RaceRoom {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Self::on(layout::PAGE.0, Names::of_this_machine())
    }

    fn on(name: &str, names: Names) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            page: Page::connect(name)?,
            names,
        })
    }
}

impl Source for RaceRoom {
    fn id(&self) -> GameId {
        GAME_ID
    }

    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    fn poll(&mut self) -> Option<Reading> {
        // It has no counter of writes. Its physics count on with each one.
        let copy = page::settled(self.page.live()?, |bytes| {
            Some(page::u32_at(bytes, layout::player::TICKS))
        });
        reading::reading_of(&copy, &self.names)
    }
}

#[cfg(test)]
#[cfg(not(target_os = "windows"))]
mod tests {
    use super::*;
    use crate::games::drafts::testing::{TempPage, on_this_machine};

    #[test]
    fn it_is_reachable_while_its_page_is_there() {
        assert_eq!(telemetry_is_reachable(), on_this_machine("$R3E"));
    }

    #[test]
    fn the_page_is_read_as_the_game_writes_it() {
        let bytes = reading::tests::a_page();
        let page = TempPage::new("r3e", &bytes);
        let names = names::tests::some;
        let mut game = RaceRoom::on(page.name(), names()).expect("the page maps");
        assert_eq!((game.id(), game.capabilities()), (GAME_ID, CAPABILITIES));
        assert_eq!(game.poll(), reading::reading_of(&bytes, &names()));
        page.write(layout::GEAR, &5i32.to_le_bytes());
        assert_eq!(game.poll().expect("a car").car.gear, 5);
        page.write(layout::VERSION_MAJOR, &[0; 4]);
        assert_eq!(game.poll(), None, "a page the game has not written");
    }
}
