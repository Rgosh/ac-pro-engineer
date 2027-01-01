//! DiRT Rally — **a draft: written before the game was here to read.**
//!
//! Codemasters' packet of floats, switched on in a file and not in the game:
//! `Documents/My Games/DiRT Rally/hardwaresettings/hardware_settings_config.xml`,
//! the line
//!
//! ```xml
//! <udp enabled="true" extradata="3" ip="127.0.0.1" port="20777" delay="1" />
//! ```
//!
//! `extradata="3"` is what makes the packet carry the car at all. The offsets
//! are the `cm-telemetry` crate's, for DiRT Rally 2.0; the family has kept
//! them since DiRT 3 and the first drive has to say it did here.

pub mod reading;

use super::datagram::{Latest, Listener};
use crate::games::{Capabilities, GameId, Reading, Source};
use std::time::Instant;

pub const GAME_ID: GameId = "dirt_rally";
pub const APP_ID: u32 = 310_560;
pub const PROCESS_NAMES: &[&str] = &["drt.exe"];

/// The one the game's own file comes with.
pub const PORT: u16 = 20_777;

pub const CAPABILITIES: Capabilities = Capabilities {
    tyre_edge_temps: false,
    // Published for a circuit and not for a stage; not read until one is seen.
    sectors: false,
    setups: false,
    tyre_wear: false,
    track_grip: false,
    brake_wear: false,
    lap_validity: false,
    wind: false,
    ride_height: false,
    in_game_panel: false,
    damage: false,
    aids: false,
    lap_delta: false,
    windows_unproven: true,
    // One car a packet, and it is the driver's.
    other_cars: false,
    // Not in what it publishes; the reading leaves them at zero.
    wheel_slip: false,
    front_slide: false,
    slip_of_grip: false,
    steering: false,
    force_feedback: false,
    wheels_off: false,
    travel_is_droop: false,
};

pub struct DirtRally {
    listener: Listener,
    latest: Latest,
}

impl DirtRally {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Self::on(PORT)
    }

    fn on(port: u16) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            listener: Listener::open(port)?,
            latest: Latest::default(),
        })
    }
}

impl Source for DirtRally {
    fn id(&self) -> GameId {
        GAME_ID
    }

    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    fn listens(&self) -> bool {
        true
    }

    fn poll(&mut self) -> Option<Reading> {
        let now = Instant::now();
        let latest = &mut self.latest;
        self.listener.drain(|packet| {
            if packet.len() >= reading::SHORTEST {
                latest.keep(packet, now);
            }
        });
        reading::reading_of(self.latest.fresh(now)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::drafts::testing::{poll_until, send};

    #[test]
    fn a_packet_sent_is_a_reading() {
        let mut game = DirtRally::on(0).expect("a free port");
        assert_eq!((game.id(), game.capabilities()), (GAME_ID, CAPABILITIES));
        assert_eq!(game.poll(), None, "nothing has been sent");
        let port = game.listener.port();
        send(port, &reading::tests::packet());
        // What the game sends without `extradata="3"`.
        send(port, &[1; 152]);
        let reading = poll_until(&mut game, |r| r.car.rpm != 0);
        assert_eq!(reading.car.rpm, 6500);
    }
}
