//! Listening for one game's packets, for the games that send instead of map.
//!
//! BeamNG.drive, Forza Horizon and DiRT Rally write no shared memory: the
//! driver gives them an address in their own settings and they send UDP to it.
//! **No bridge is involved.** A game under Proton shares this machine's
//! network, so what it sends to `127.0.0.1` arrives here as it would on
//! Windows.

use std::net::UdpSocket;
use std::time::{Duration, Instant};

/// How long the last packet speaks for the car. Every one of these games sends
/// at least ten times a second while driving and goes quiet in its menus.
const STALE: Duration = Duration::from_secs(2);

/// The longest packet of the three is 324 bytes; more than this is not theirs.
const LONGEST: usize = 1024;

/// The most packets taken in one go, so that a flood cannot hold a frame up.
const AT_ONCE: usize = 256;

/// One kind of packet, and when it last came.
#[derive(Debug, Default)]
pub struct Latest {
    bytes: Vec<u8>,
    at: Option<Instant>,
}

impl Latest {
    pub fn keep(&mut self, packet: &[u8], now: Instant) {
        self.bytes.clear();
        self.bytes.extend_from_slice(packet);
        self.at = Some(now);
    }

    /// The packet, unless it is too old to say anything about now.
    pub fn fresh(&self, now: Instant) -> Option<&[u8]> {
        self.at
            .filter(|&at| now.saturating_duration_since(at) <= STALE)
            .map(|_| self.bytes.as_slice())
    }

    /// The packet, however old it is.
    pub fn last(&self) -> Option<&[u8]> {
        self.at.map(|_| self.bytes.as_slice())
    }
}

/// The port a game was told to send to.
pub struct Listener {
    socket: UdpSocket,
}

impl Listener {
    /// **This machine only**: a telemetry port open to the network would take
    /// anybody's packets for the driver's car.
    pub fn open(port: u16) -> Result<Self, Box<dyn std::error::Error>> {
        let socket = UdpSocket::bind(("127.0.0.1", port))
            .map_err(|why| format!("port {port} is not free for the game's telemetry: {why}"))?;
        socket.set_nonblocking(true)?;
        Ok(Self { socket })
    }

    /// Hand over everything that has arrived since the last call, oldest
    /// first.
    pub fn drain(&self, mut take: impl FnMut(&[u8])) {
        let mut packet = [0u8; LONGEST];
        for _ in 0..AT_ONCE {
            match self.socket.recv_from(&mut packet) {
                Ok((length, _)) => take(&packet[..length]),
                // Empty, or a port-unreachable from something else; either way
                // there is nothing more to read this tick.
                Err(_) => break,
            }
        }
    }

    #[cfg(test)]
    pub fn port(&self) -> u16 {
        self.socket
            .local_addr()
            .map(|address| address.port())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_sent_is_handed_over_in_order_and_once() {
        let listener = Listener::open(0).expect("a free port");
        let game = UdpSocket::bind("127.0.0.1:0").expect("a socket");
        for packet in [&b"one"[..], &b"two"[..]] {
            game.send_to(packet, ("127.0.0.1", listener.port()))
                .expect("sent");
        }
        let mut seen = Vec::new();
        // Loopback delivery is not instant on a busy machine.
        for _ in 0..200 {
            listener.drain(|packet| seen.push(packet.to_vec()));
            if seen.len() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(seen, [b"one".to_vec(), b"two".to_vec()]);
        listener.drain(|_| panic_on_a_second_copy());
    }

    fn panic_on_a_second_copy() {
        unreachable!("a packet was handed over twice");
    }

    #[test]
    fn a_taken_port_says_which_one_it_was() {
        let first = Listener::open(0).expect("a free port");
        let why = Listener::open(first.port())
            .err()
            .map(|why| why.to_string())
            .unwrap_or_default();
        assert!(why.contains(&first.port().to_string()), "{why}");
    }

    #[test]
    fn a_packet_goes_stale_and_not_before_time() {
        let start = Instant::now();
        let mut latest = Latest::default();
        assert_eq!(latest.fresh(start), None, "nothing has come yet");
        latest.keep(b"new", start);
        latest.keep(b"er", start);
        assert_eq!(latest.fresh(start + STALE), Some(&b"er"[..]));
        assert_eq!(latest.fresh(start + STALE + Duration::from_millis(1)), None);
    }
}
