//! BeamNG.drive, over UDP.
//!
//! **Its own two protocols are a dashboard.** OutGauge, Live For Speed's
//! packet, and MotionSim, which is where the car is and how it is being
//! pushed; both are switched on in *Options → Other → Protocols*. They name no
//! car, no track and no lap, and say nothing of the tyres.
//!
//! **So there is a third, ours**: a file of a hundred and fifty lines the
//! driver puts into the game's folder of protocols, which the game is made to
//! be extended with. See [`ours`] for what it sends. The game needs nothing
//! switched on for it, and where it speaks the other two are not listened to.
//!
//! All three go to one port and are told apart by size and marker. Read beside
//! a lap driven in version 0.41 on 25 December 2026.

pub mod ours;
pub mod protocol;
pub mod reading;
mod round;

use super::datagram::{Latest, Listener};
use crate::games::{Capabilities, GameId, Reading, Source};
use std::time::Instant;

pub const GAME_ID: GameId = "beamng_drive";
pub const APP_ID: u32 = 284_160;
pub const PROCESS_NAMES: &[&str] = &["BeamNG.drive.x64.exe", "BeamNG.drive.x64"];

/// To be typed into both of the game's protocol pages.
pub const PORT: u16 = 4444;

/// What there is with our file in the game's folder.
pub const CAPABILITIES: Capabilities = Capabilities {
    wheel_slip: true,
    front_slide: true,
    steering: true,
    force_feedback: true,
    ..DASHBOARD
};

/// What the game's own two protocols say, which is nearly nothing the engineer
/// judges by.
pub const DASHBOARD: Capabilities = Capabilities {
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
    ours: Latest,
    round: round::Round,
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
            ours: Latest::default(),
            round: round::Round::default(),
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
        let (ours, gauge, motion) = (&mut self.ours, &mut self.gauge, &mut self.motion);
        self.listener.drain(|packet| {
            if ours::is_ours(packet) {
                ours.keep(packet, now);
            } else if reading::is_motion(packet) {
                motion.keep(packet, now);
            } else if reading::is_gauge(packet) {
                gauge.keep(packet, now);
            }
        });
        if let Some(packet) = self.ours.fresh(now) {
            return ours::reading_of(packet, &mut self.round);
        }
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
