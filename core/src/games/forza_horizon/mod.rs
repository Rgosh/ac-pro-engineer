//! Forza Horizon 4 and 5 — **a draft: written before either was here to
//! read.**
//!
//! One UDP packet, *Settings → HUD and Gameplay → Data Out*, the same in both
//! games: the sled block Forza Motorsport 7 published, twelve bytes nobody has
//! documented, then Motorsport's dashboard block. So one folder reads both and
//! the registry has an entry for each.
//!
//! The offsets are `geeooff/forza-data-web`'s, which reads both games. The car
//! is a number and the event is not named at all.

pub mod reading;

use super::datagram::{Latest, Listener};
use crate::games::{Capabilities, GameId, Reading, Source};
use std::time::Instant;

pub const HORIZON_5: GameId = "forza_horizon_5";
pub const HORIZON_4: GameId = "forza_horizon_4";
pub const APP_ID_5: u32 = 1_551_360;
pub const APP_ID_4: u32 = 1_293_830;
pub const PROCESS_NAMES_5: &[&str] = &["ForzaHorizon5.exe"];
pub const PROCESS_NAMES_4: &[&str] = &["ForzaHorizon4.exe"];

/// To be typed into the game, with `127.0.0.1` as the address. Clear of 5200
/// to 5300, which the game keeps for itself.
pub const PORT: u16 = 20_440;

pub const CAPABILITIES: Capabilities = Capabilities {
    // One temperature a tyre.
    tyre_edge_temps: false,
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

pub struct ForzaHorizon {
    id: GameId,
    listener: Listener,
    latest: Latest,
}

impl ForzaHorizon {
    pub fn connect(id: GameId) -> Result<Self, Box<dyn std::error::Error>> {
        Self::on(id, PORT)
    }

    fn on(id: GameId, port: u16) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            id,
            listener: Listener::open(port)?,
            latest: Latest::default(),
        })
    }
}

impl Source for ForzaHorizon {
    fn id(&self) -> GameId {
        self.id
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
            if packet.len() == reading::PACKET {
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
        let mut game = ForzaHorizon::on(HORIZON_4, 0).expect("a free port");
        assert_eq!((game.id(), game.capabilities()), (HORIZON_4, CAPABILITIES));
        assert_eq!(game.poll(), None, "nothing has been sent");
        let port = game.listener.port();
        send(port, &reading::tests::packet());
        // Motorsport's length: not this game's, and not to replace it.
        send(port, &[1; 331]);
        let reading = poll_until(&mut game, |r| r.car.rpm != 0);
        assert_eq!(reading.car.rpm, 5400);
    }
}
