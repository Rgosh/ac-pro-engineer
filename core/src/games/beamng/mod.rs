//! BeamNG.drive — **a draft: written before the game was here to read.**
//!
//! Two UDP protocols of its own, both switched on in *Options → Other →
//! Protocols*: OutGauge, which is Live For Speed's dashboard packet, and
//! MotionSim, which is where the car is and how it is being pushed. Both can
//! be sent to one port and are told apart by size and marker, so one port is
//! all the driver types.
//!
//! The layouts are the game's documentation at
//! <https://docs.beamng.com/modding/protocols/>, and its own
//! `lua/vehicle/protocols/*.lua` agrees: 96 bytes and 88, both to port 4444
//! until somebody changes it. It names no car, no track and no lap, so nothing
//! here rests on any of them.

pub mod reading;

use super::datagram::{Latest, Listener};
use crate::games::{Capabilities, GameId, Reading, Source};
use std::time::Instant;

pub const GAME_ID: GameId = "beamng_drive";
pub const APP_ID: u32 = 284_160;
pub const PROCESS_NAMES: &[&str] = &["BeamNG.drive.x64.exe", "BeamNG.drive.x64"];

/// To be typed into both of the game's protocol pages.
pub const PORT: u16 = 4444;

/// What it does not send is nearly everything the engineer judges by: this
/// game gets the dashboard, and no advice on tyres it says nothing about.
pub const CAPABILITIES: Capabilities = Capabilities {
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
    // One light each for "working" and "switched off", which is no level.
    aids: false,
    lap_delta: false,
    windows_unproven: true,
    // One car a packet, and it is the driver's.
    other_cars: false,
    // Not in what it publishes; the reading leaves them at zero.
    wheel_slip: false,
    front_slide: false,
    steering: false,
    force_feedback: false,
    wheels_off: false,
    travel_is_droop: false,
};

pub struct BeamNg {
    listener: Listener,
    gauge: Latest,
    motion: Latest,
}

impl BeamNg {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Self::on(PORT)
    }

    fn on(port: u16) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            listener: Listener::open(port)?,
            gauge: Latest::default(),
            motion: Latest::default(),
        })
    }
}

impl Source for BeamNg {
    fn id(&self) -> GameId {
        GAME_ID
    }

    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    fn poll(&mut self) -> Option<Reading> {
        let now = Instant::now();
        let (gauge, motion) = (&mut self.gauge, &mut self.motion);
        self.listener.drain(|packet| {
            if reading::is_motion(packet) {
                motion.keep(packet, now);
            } else if reading::is_gauge(packet) {
                gauge.keep(packet, now);
            }
        });
        reading::reading_of(self.gauge.fresh(now)?, self.motion.fresh(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::drafts::testing::{poll_until, send};

    #[test]
    fn both_protocols_arrive_on_one_port() {
        let mut game = BeamNg::on(0).expect("a free port");
        assert_eq!((game.id(), game.capabilities()), (GAME_ID, CAPABILITIES));
        assert_eq!(game.poll(), None, "nothing has been sent");
        let port = game.listener.port();
        send(port, &[9; 40]);
        send(port, &reading::tests::motion());
        send(port, &reading::tests::gauge());
        let reading = poll_until(&mut game, |r| r.session.car_position_m[0] != 0.0);
        assert_eq!(reading.car.rpm, 6100);
    }
}
