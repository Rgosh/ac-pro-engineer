//! Assetto Corsa EVO, read and compared with its own screen on 25 December
//! 2026: version 0.10.2, shared memory "1.0", a race weekend at Paul Ricard.
//!
//! Three pages under names of its own, `acevo_pmf_*`, so nothing has to tell
//! them from Assetto Corsa's or Competizione's. The physics page is
//! Competizione's 800 bytes with the same fields in the same places; the
//! graphics page is new, and carries most of what a lap needs.
//!
//! The layout is Kunos's `SharedFileOut.h` for 0.6 as dSyncro's
//! acevo-shared-memory keeps it. **The game is in early access and has changed
//! these pages before.** What its comments get wrong is said beside each
//! field: the place counts from nought, the pads are in metres, and the
//! session's name is the first one's all through a race weekend.

pub mod layout;
pub mod reading;

use super::page::{self, Page, i32_at, settled};
use crate::games::reading::Session;
use crate::games::{Capabilities, GameId, Reading, Source};

pub const GAME_ID: GameId = "assetto_corsa_evo";
pub const APP_ID: u32 = 3_058_630;
pub const PROCESS_NAMES: &[&str] = &["AssettoCorsaEVO.exe"];

pub fn telemetry_is_reachable() -> bool {
    page::is_published(layout::PHYSICS.0)
}

/// The most it may publish. [`reading::reading_of`] withdraws the tread, the
/// ride height and the pads while each reads zero: Competizione has fields for
/// the first two and never fills them.
pub const CAPABILITIES: Capabilities = Capabilities {
    tyre_edge_temps: true,
    sectors: false,
    setups: false,
    // The field is there and stays at nought, lap after lap.
    tyre_wear: false,
    track_grip: false,
    // The pads. What the header calls the discs is the pads over again.
    brake_wear: true,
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
    front_slide: true,
    steering: true,
    force_feedback: false,
    wheels_off: false,
    travel_is_droop: false,
};

pub struct AssettoCorsaEvo {
    physics: Page<{ layout::PHYSICS.1 }>,
    graphics: Page<{ layout::GRAPHICS.1 }>,
    fixed: Page<{ layout::STATIC.1 }>,
    clock: LapClock,
}

/// The lap's clock, kept going where the game starts it again.
///
/// On the first lap of a race it went from 73.1 seconds to nought four tenths
/// of the way round, on the game's own screen too, and the lap was then given
/// its whole 2:41.000. A lap whose time goes backwards has no trace to compare.
#[derive(Default)]
struct LapClock {
    lap: i32,
    at: f32,
    last_ms: i32,
    lost_ms: i32,
    over_the_line: bool,
}

impl LapClock {
    fn keep(&mut self, reading: &mut Reading) {
        let session = &mut reading.session;
        self.keep_time(session);
        self.keep_place(session);
        session.distance_travelled_m = (session.completed_laps.max(0) as f32
            + session.track_position)
            * reading.fixed.track_length_m;
    }

    /// **The place on the lap passes nought a packet before the clock does**,
    /// or after it. A lap is over where the place falls, and the time read
    /// just then was the time of the lap before: 2:15.243 was kept for a
    /// 2:15.171. The two are handed over together.
    fn keep_place(&mut self, session: &mut Session) {
        let begun = session.current_lap_ms < 1_000;
        match session.track_position {
            place if place > 0.5 => {
                self.over_the_line = false;
                if place > 0.99 && begun && session.completed_laps > 0 {
                    session.track_position = 0.0;
                }
            }
            // Off the grid nothing starts the clock again at the line.
            place if begun || place > 0.01 => self.over_the_line = true,
            _ if !self.over_the_line => session.track_position = 1.0,
            _ => {}
        }
    }

    fn keep_time(&mut self, session: &mut Session) {
        let ms = session.current_lap_ms;
        // In the same place on the same lap. A session begun again and a car
        // put back in its box are somewhere else.
        let here = session.completed_laps == self.lap
            && !session.in_pit_lane
            && (session.track_position - self.at).abs() < 0.005;
        if !here {
            self.lost_ms = match session.completed_laps == self.lap && ms >= self.last_ms {
                true => self.lost_ms,
                false => 0,
            };
        } else if ms + 1_000 < self.last_ms {
            self.lost_ms += self.last_ms;
        }
        (self.lap, self.at, self.last_ms) = (session.completed_laps, session.track_position, ms);
        session.current_lap_ms += self.lost_ms;
    }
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
            clock: LapClock::default(),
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
        let mut reading = reading::reading_of(&physics, &graphics, self.fixed.live()?)?;
        self.clock.keep(&mut reading);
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
            on_this_machine("acevo_pmf_physics")
        );
    }

    #[test]
    fn a_clock_begun_again_on_the_same_lap_goes_on() {
        let mut clock = LapClock::default();
        let mut said = |laps, at, ms, pits| {
            let mut session = Session {
                completed_laps: laps,
                track_position: at,
                current_lap_ms: ms,
                in_pit_lane: pits,
                ..Session::default()
            };
            clock.keep_time(&mut session);
            session.current_lap_ms
        };
        assert_eq!(said(0, 0.378, 73_100, false), 73_100);
        assert_eq!(said(0, 0.379, 150, false), 73_250);
        assert_eq!(said(0, 0.6, 22_000, false), 95_100, "and stays so");
        assert_eq!(said(1, 0.001, 140, false), 140, "the next lap is its own");
        assert_eq!(said(1, 0.3, 40_000, false), 40_000);
        assert_eq!(said(1, 0.067, 0, true), 0, "back in the box");
        assert_eq!(said(1, 0.0671, 100, false), 100);
        assert_eq!(said(0, 0.95, 50, false), 50, "another session");
    }

    /// The packets of 25 December, and the other order, which it also had.
    #[test]
    fn a_lap_is_over_when_its_time_is_there() {
        let mut clock = LapClock::default();
        let mut place = |laps, at, ms| {
            let mut reading = Reading::default();
            reading.fixed.track_length_m = 1_000.0;
            reading.session.completed_laps = laps;
            reading.session.track_position = at;
            reading.session.current_lap_ms = ms;
            clock.keep(&mut reading);
            let session = reading.session;
            (session.track_position, session.distance_travelled_m)
        };
        assert_eq!(place(4, 0.75, 135_288), (0.75, 4_750.0));
        assert_eq!(place(4, 0.000_24, 135_305), (1.0, 5_000.0));
        assert_eq!(place(5, 0.000_40, 118).0, 0.000_40);
        assert_eq!(place(5, 0.005, 1_200).0, 0.005, "and on it goes");
        assert_eq!(place(5, 0.75, 90_000).0, 0.75);
        assert_eq!(place(6, 0.999_6, 34), (0.0, 6_000.0));
        assert_eq!(place(6, 0.000_1, 50).0, 0.000_1);
        // The start of a race: over the line with the clock going on.
        let _ = place(0, 0.98, 20_000);
        assert_eq!(place(0, 0.02, 26_000).0, 0.02);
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
