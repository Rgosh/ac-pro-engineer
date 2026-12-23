//! A whole session on the wire, so a watcher's screens are not a summary.
//!
//! [`udp`](super::udp) sends the computed *frame*: speed, four corners, the
//! sentences the engineer wrote. That is the right thing to send to a panel —
//! it is a panel's worth of data and it is what the panel draws. It is the
//! wrong thing to send to another copy of this program, and the difference is
//! not size. A frame has no coordinates in it, so a watcher cannot draw the
//! map; no throttle trace, so it cannot draw a lap; no capabilities, so it
//! cannot tell an unmeasured zero from a measured one. A spectator was handed
//! four sentences and a speed and could not ask a single one of the questions
//! this program exists to answer.
//!
//! So this sends the [`Reading`] — the same struct a game's reader produces,
//! field for field — and the receiving copy hands it to the same analysis a
//! local game feeds. Laps are detected there, traces are built there, the
//! engineer runs there. Every screen then works without knowing where the
//! numbers came from, and the watcher's own units and language apply, which
//! they cannot when the sentences were written on the other machine.
//!
//! ```text
//!   driver's machine                        watcher's machine
//!     game → Reading ──[ Sender ]──►──[ Listener ]──► the same analysis
//!                                                     → every screen
//! ```
//!
//! # Why this and the frame both exist
//!
//! They answer different questions and neither replaces the other:
//!
//! | | [`udp`](super::udp) | this |
//! |---|---|---|
//! | what travels | the finished frame | the reading |
//! | who reads it | the in-game panel, a relay, fifty lines of Python | another copy of this program |
//! | who analyses | the driver's machine | the watcher's |
//! | bytes a message | about 1 kB | about 2 kB |
//!
//! # Rules that are not negotiable
//!
//! * **UDP, and never a wait.** A watcher that stops reading must not be able
//!   to stall the tick that is also feeding the driver's own overlay.
//! * **Nothing here writes a record.** Somebody else's lap is not this
//!   driver's personal best. The rule lives with the caller — there is nothing
//!   in this module that could — and it is stated here because this is where
//!   somebody will come looking for it.

use crate::games::Reading;
use serde::{Deserialize, Serialize};
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

/// So a datagram from something else on this port is not read as a session.
pub const WHAT: &str = "pro-engineer/session";

/// What the window called this before the two programs shared one protocol.
///
/// **Recognised, not understood.** v0.4.2's window put the reading's three
/// parts at the top level rather than under one key, so a datagram of its is
/// not an `Envelope` and cannot be made into one — the shape changed, not just
/// the name. Knowing the name is still worth it: a screen can say "that copy
/// is older" instead of "something arrived that is not a session", which is
/// the difference between updating the other machine and hunting a firewall.
pub const WHAT_WAS: &str = "rg-pro-engineer/reading";

/// Bumped when the shape below changes. A copy speaking another number is told
/// rather than half-understood.
pub const SCHEMA: u32 = 1;

/// The most a reading may be on the wire.
///
/// A tick is about two kilobytes; this is the ceiling past which something is
/// not ours. Not the fragmentation threshold: a reading crosses one Ethernet
/// frame comfortably and IP would reassemble it if it did not.
const MAX_DATAGRAM: usize = 64 * 1024;

/// Just enough of a datagram to say whose it is.
///
/// **Read when the whole thing will not parse.** A copy of the window from
/// v0.4.2 sends its own shape — the reading's three parts at the top level
/// rather than under one key — so it fails as an `Envelope`, and "something
/// arrived on this port that is not a session" is a true sentence that sends
/// somebody looking in the wrong place. This is how the screen can say the
/// useful thing instead: *that is an older copy*.
#[derive(Deserialize)]
struct Header {
    #[serde(default)]
    what: String,
    /// What [`udp`](super::udp) starts its messages with instead.
    #[serde(default)]
    magic: String,
}

impl Header {
    /// Whether this is something else this program sends.
    ///
    /// **Expected, and so not trouble.** A driver sharing a session sends the
    /// summary to the same address, for a panel or a relay that has only the
    /// one port — so a healthy watcher was told ten times a second that
    /// something had arrived which was not a session.
    fn is_ours_and_not_a_session(&self) -> bool {
        self.magic == super::udp::MAGIC
            || self.what == super::discovery::WHAT
            || self.what == super::discovery::WHAT_WAS
    }
}

/// One tick, addressed and numbered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub what: String,
    pub schema: u32,
    /// Who is driving, by the name they chose, for the strip that says whose
    /// numbers these are. A watcher with two feeds arriving cannot tell them
    /// apart without it.
    pub from: String,
    /// Counted by the sender, so a receiver can tell a frame that overtook
    /// another from one that is new, and can count the ones that never came.
    pub sequence: u64,
    pub reading: Reading,
}

/// The sending half: one reading a tick, to one address.
pub struct Sender {
    socket: UdpSocket,
    target: SocketAddr,
    name: String,
    sequence: u64,
    interval: Duration,
    last_sent: Option<Instant>,
    sent: u64,
    /// Sending is paused — the car is off track and the driver asked for that.
    held: bool,
}

impl Sender {
    /// Aim at an address.
    ///
    /// Nothing is connected — UDP has no connection — so this cannot fail
    /// because the far end is absent, which is the point: a watcher may start
    /// after the driver has already gone out. A name is resolved rather than
    /// parsed, so `friend-pc:9001` works.
    ///
    /// `rate_hz` of zero means every tick.
    pub fn open(target: &str, name: &str, rate_hz: f32) -> Result<Self, String> {
        let address = target
            .trim()
            .to_socket_addrs()
            .map_err(|error| format!("{target}: {error}"))?
            .next()
            .ok_or_else(|| format!("{target}: no address"))?;
        let socket = UdpSocket::bind("0.0.0.0:0")
            .map_err(|error| format!("cannot open a socket: {error}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|error| format!("cannot set non-blocking: {error}"))?;
        Ok(Self {
            socket,
            target: address,
            name: name.trim().to_string(),
            sequence: 0,
            interval: super::interval(rate_hz),
            last_sent: None,
            sent: 0,
            held: false,
        })
    }

    /// Send this tick, if it is time.
    ///
    /// **Never waits.** A non-blocking socket that would block drops the
    /// datagram, which is the right answer for telemetry: the next one is
    /// already better than the one that did not fit.
    pub fn send(&mut self, reading: &Reading) {
        if self.held {
            return;
        }
        let due = self
            .last_sent
            .is_none_or(|when| when.elapsed() >= self.interval);
        if !due {
            return;
        }
        self.sequence += 1;
        let envelope = Envelope {
            what: WHAT.to_string(),
            schema: SCHEMA,
            from: self.name.clone(),
            sequence: self.sequence,
            reading: reading.clone(),
        };
        if let Ok(bytes) = serde_json::to_vec(&envelope)
            && self.socket.send_to(&bytes, self.target).is_ok()
        {
            self.sent += 1;
        }
        self.last_sent = Some(Instant::now());
    }

    /// The address this link is aimed at, for the line that says so.
    pub fn target(&self) -> String {
        self.target.to_string()
    }

    /// Pause or resume sending, without closing the socket.
    ///
    /// For "only while I am on track": a session spent in the menus otherwise
    /// sends a reading thirty times a second saying nothing is happening, and
    /// a watcher cannot tell a driver in the pits from one who has quit.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    pub fn sent(&self) -> u64 {
        self.sent
    }
}

/// What a screen needs to know about a link, taken in one look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    /// The address being listened on, so it can be read out to the driver.
    pub listening_on: String,
    /// Who is sending, by the name they chose.
    pub from: Option<String>,
    /// Nothing has arrived for a while. Distinct from never having heard
    /// anybody, which is what an absent `from` says.
    pub quiet: bool,
    /// Something arrived and was not usable.
    pub trouble: Option<&'static str>,
    /// Readings a second actually arriving, measured rather than configured.
    pub rate_hz: f32,
    /// How many have been accepted since this link opened.
    pub seen: u64,
    /// How old the picture is, in milliseconds.
    pub age_ms: u32,
    /// The worst it has been over the last few seconds.
    ///
    /// **The number that tells a bad link from a busy one.** A picture that is
    /// 30 ms old right now and was 900 ms old a second ago is a link somebody
    /// should look at; the instantaneous age never shows that, because it is
    /// read at the moment a reading has just arrived.
    pub worst_age_ms: u32,
    /// Readings the sender numbered and this never saw.
    pub lost: u64,
}

/// What a listener says while a second driver is sending to it.
const TWO_SENDERS: &str =
    "somebody else is sending here as well — following whoever was first until they stop";

/// The receiving half: somebody else's session, arriving.
pub struct Listener {
    socket: UdpSocket,
    buffer: Vec<u8>,
    listening_on: String,
    from: Option<String>,
    /// Where the session being followed comes from.
    ///
    /// **One driver at a time.** Two copies sharing to the same watcher — two
    /// friends who both picked the one spare laptop from their lists — had
    /// their readings interleaved into one analysis: two cars' laps spliced
    /// into one, the map drawn between two places on the circuit, the name on
    /// the strip flickering between them and every other datagram counted as
    /// lost because the sequence numbers were two different counts. The first
    /// one heard is followed until it goes quiet, and the other is said out
    /// loud rather than drawn.
    following: Option<SocketAddr>,
    /// When somebody other than the one followed was last heard.
    interloper: Option<Instant>,
    last_arrival: Option<Instant>,
    seen: u64,
    lost: u64,
    last_sequence: Option<u64>,
    rate_from: Option<(Instant, u64)>,
    rate_hz: f32,
    worst_age: (Instant, u32),
    trouble: Option<&'static str>,
    quiet_after: Duration,
}

impl Listener {
    /// Start listening, if there is an address to listen on.
    ///
    /// `0.0.0.0:9001` hears the network; `127.0.0.1:9001` hears only this
    /// machine, which is what somebody trying it out with two copies wants.
    /// An empty address is not an error and not a link: it is nobody having
    /// asked for one.
    pub fn open(address: &str, quiet_after_s: f32) -> Result<Option<Self>, String> {
        let wanted = address.trim();
        if wanted.is_empty() {
            return Ok(None);
        }
        let socket_address = wanted
            .to_socket_addrs()
            .map_err(|error| format!("{wanted}: {error}"))?
            .next()
            .ok_or_else(|| format!("{wanted}: no address"))?;
        let socket =
            UdpSocket::bind(socket_address).map_err(|error| format!("{wanted}: {error}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|error| format!("{wanted}: {error}"))?;
        let listening_on = socket
            .local_addr()
            .map(|address| address.to_string())
            .unwrap_or_else(|_| socket_address.to_string());
        Ok(Some(Self {
            socket,
            buffer: vec![0; MAX_DATAGRAM],
            listening_on,
            from: None,
            following: None,
            interloper: None,
            last_arrival: None,
            seen: 0,
            lost: 0,
            last_sequence: None,
            rate_from: None,
            rate_hz: 0.0,
            worst_age: (Instant::now(), 0),
            trouble: None,
            quiet_after: Duration::from_secs_f32(quiet_after_s.max(0.5)),
        }))
    }

    /// Everything that has arrived since the last look, in the order it was
    /// sent.
    ///
    /// **Every one of them, not the newest.** A lap's line, its traces and its
    /// splits are built out of the readings themselves, so one dropped because
    /// a fresher had arrived is a hole in the picture rather than a saving.
    pub fn poll(&mut self) -> Vec<Reading> {
        let mut arrived = Vec::new();
        while let Ok((size, sender)) = self.socket.recv_from(&mut self.buffer) {
            let datagram = &self.buffer[..size];
            let Ok(mut envelope) = serde_json::from_slice::<Envelope>(datagram) else {
                // Whose it was, if it says. An older copy of this program is a
                // different answer from a stranger's datagram, and only one of
                // the two is worth doing something about.
                self.trouble = match serde_json::from_slice::<Header>(datagram) {
                    Ok(header) if header.is_ours_and_not_a_session() => continue,
                    Ok(header) if header.what == WHAT_WAS => {
                        Some("that copy is older than v0.4.5 — both sides need updating")
                    }
                    _ => Some("something arrived on this port that is not a session"),
                };
                continue;
            };
            if envelope.what != WHAT && envelope.what != WHAT_WAS {
                self.trouble = Some("something arrived on this port that is not a session");
                continue;
            }
            if envelope.schema != SCHEMA {
                self.trouble = Some("the sender speaks a different version of this protocol");
                continue;
            }
            // Somebody else, while the one being followed is still talking.
            // Once they have gone quiet the newcomer is followed instead — a
            // driver who restarted their program comes back from another
            // port, and is the same person.
            let followed_is_alive = self
                .last_arrival
                .is_some_and(|when| when.elapsed() <= self.quiet_after);
            match self.following {
                Some(followed) if followed != sender && followed_is_alive => {
                    self.interloper = Some(Instant::now());
                    self.trouble = Some(TWO_SENDERS);
                    continue;
                }
                Some(followed) if followed == sender => {}
                _ => {
                    self.following = Some(sender);
                    // Their count, not the last driver's: a gap between two
                    // people's sequence numbers is not a reading that was lost.
                    self.last_sequence = None;
                }
            }
            // Said for as long as the other one keeps sending, rather than
            // cleared by the very next datagram from this one.
            self.trouble = self
                .interloper
                .is_some_and(|when| when.elapsed() <= self.quiet_after)
                .then_some(TWO_SENDERS);
            // **Counted, not ordered.** A sequence that went backwards is a
            // datagram that overtook another on the way, which is normal and
            // is not worth reordering for at thirty a second; a gap is a
            // reading that never came, and that is worth saying out loud on
            // the screen that reports the link.
            if let Some(last) = self.last_sequence {
                // Saturating: the number is the sender's, and the largest one
                // there is has nothing after it.
                let missed = envelope.sequence.saturating_sub(last).saturating_sub(1);
                self.lost = self.lost.saturating_add(missed);
            }
            self.last_sequence = Some(envelope.sequence);
            super::shorten(&mut envelope.from, super::LONGEST_NAME);
            self.from = Some(envelope.from);
            self.seen += 1;
            // How stale the picture had become before this arrived, kept over
            // a window: see `Link::worst_age_ms`.
            let now = Instant::now();
            let age = self
                .last_arrival
                .map(|when| now.duration_since(when).as_millis().min(60_000) as u32)
                .unwrap_or(0);
            let (since, worst) = self.worst_age;
            self.worst_age = if now.duration_since(since) > Duration::from_secs(5) {
                (now, age)
            } else {
                (since, worst.max(age))
            };
            self.last_arrival = Some(now);
            arrived.push(envelope.reading.held_to_a_game(super::LONGEST_NAME));
        }
        self.measure_rate();
        arrived
    }

    /// The arriving rate, over a window rather than between two frames.
    ///
    /// Two consecutive arrivals give a number that swings between 12 and 900
    /// and is unreadable; a second of them gives one somebody can act on.
    fn measure_rate(&mut self) {
        let (since, count) = *self.rate_from.get_or_insert((Instant::now(), self.seen));
        let elapsed = since.elapsed();
        if elapsed >= Duration::from_secs(1) {
            self.rate_hz = (self.seen - count) as f32 / elapsed.as_secs_f32();
            self.rate_from = Some((Instant::now(), self.seen));
        }
    }

    /// What to say about the link.
    pub fn link(&self) -> Link {
        let quiet = self
            .last_arrival
            .is_none_or(|when| when.elapsed() > self.quiet_after);
        Link {
            listening_on: self.listening_on.clone(),
            from: self.from.clone(),
            quiet,
            trouble: self.trouble,
            rate_hz: if quiet { 0.0 } else { self.rate_hz },
            seen: self.seen,
            age_ms: self
                .last_arrival
                .map(|when| when.elapsed().as_millis().min(60_000) as u32)
                .unwrap_or(0),
            worst_age_ms: self.worst_age.1,
            lost: self.lost,
        }
    }

    /// The address actually bound, which is not always the one asked for:
    /// port zero means "any free one", and a screen has to be able to say
    /// which one it got.
    pub fn listening_on(&self) -> &str {
        &self.listening_on
    }
}

#[cfg(test)]
mod tests {
    use super::super::udp::ETHERNET_PAYLOAD;
    use super::*;

    /// **The whole feature, end to end, over a real socket**: a driver's
    /// reading, sent, received, and identical on the far side — which is what
    /// makes every screen work rather than one tab.
    #[test]
    fn a_reading_sent_by_a_driver_arrives_whole() {
        let mut listener = Listener::open("127.0.0.1:0", 3.0)
            .expect("an ephemeral port")
            .expect("a link");
        let to = listener.listening_on().to_string();

        let mut reading = Reading::default();
        reading.car.speed_kmh = 213.5;
        reading.car.tyre_temp_inner_c = [95.0, 92.0, 88.0, 87.0];
        reading.session.completed_laps = 7;
        reading.session.car_position_m = [120.0, 3.0, -40.0];
        reading.session.compound = "semislick".into();
        reading.fixed.car_model = "ferrari_488_gt3_evo".to_string();
        reading.capabilities.tyre_edge_temps = true;

        let mut sender = Sender::open(&to, "Kimi", 0.0).expect("a sender");
        sender.send(&reading);

        let mut arrived = Vec::new();
        for _ in 0..50 {
            arrived = listener.poll();
            if !arrived.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }

        let heard = arrived
            .into_iter()
            .next()
            .expect("the reading that was sent");
        assert_eq!(
            heard, reading,
            "a watcher's screens are only as good as this"
        );
        assert_eq!(heard.session.compound.as_str(), "semislick");
        let link = listener.link();
        assert!(!link.quiet);
        assert_eq!(link.from.as_deref(), Some("Kimi"));
        assert_eq!(link.seen, 1);
        assert_eq!(sender.sent(), 1);
    }

    /// **Two drivers sending to one watcher are not one car.** The first is
    /// followed; the second is said out loud and not drawn.
    #[test]
    fn a_second_driver_is_not_spliced_into_the_first() {
        let mut listener = Listener::open("127.0.0.1:0", 3.0)
            .expect("an ephemeral port")
            .expect("a link");
        let to = listener.listening_on().to_string();
        let mut kimi = Sender::open(&to, "Kimi", 0.0).expect("a sender");
        let mut lewis = Sender::open(&to, "Lewis", 0.0).expect("another");

        let mut first = Reading::default();
        first.car.speed_kmh = 100.0;
        kimi.send(&first);
        let mut arrived = Vec::new();
        for _ in 0..50 {
            arrived.extend(listener.poll());
            if !arrived.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(arrived.len(), 1, "the first driver is heard");

        let mut second = Reading::default();
        second.car.speed_kmh = 250.0;
        lewis.send(&second);
        std::thread::sleep(Duration::from_millis(20));
        let after = listener.poll();
        assert!(after.is_empty(), "the second car is not drawn as the first");

        let link = listener.link();
        assert_eq!(link.from.as_deref(), Some("Kimi"));
        assert_eq!(link.lost, 0, "two counts are not one count with holes");
        assert!(
            link.trouble
                .is_some_and(|said| said.contains("somebody else")),
            "and the second one is said, not hidden: {:?}",
            link.trouble
        );
    }

    /// The coordinates are the two fields nothing else would miss: a map with
    /// no line on it is not an error anywhere, it is an empty panel.
    #[test]
    fn the_map_has_somewhere_to_draw() {
        let mut listener = Listener::open("127.0.0.1:0", 3.0)
            .expect("an ephemeral port")
            .expect("a link");
        let to = listener.listening_on().to_string();
        let mut sender = Sender::open(&to, "Kimi", 0.0).expect("a sender");

        let mut reading = Reading::default();
        reading.session.car_position_m = [120.0, 3.0, -40.0];
        reading.session.track_position = 0.42;
        sender.send(&reading);

        let mut arrived = Vec::new();
        for _ in 0..50 {
            arrived = listener.poll();
            if !arrived.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let heard = arrived.into_iter().next().expect("a reading");
        assert_eq!(heard.session.car_position_m, [120.0, 3.0, -40.0]);
        assert!((heard.session.track_position - 0.42).abs() < f32::EPSILON);
    }

    /// **What this costs on somebody's connection**, held against the number
    /// the documentation quotes.
    ///
    /// Half a megabit a second at thirty readings a second is the figure in
    /// `docs/lan.md` and on the site, and it is what decides whether somebody
    /// tries this across a mesh VPN at all. A field added carelessly would
    /// make it a lie quietly — the feature would still work, and the answer to
    /// "will this fit down my line" would be wrong.
    #[test]
    fn a_reading_costs_what_the_documentation_says_it_does() {
        // A full one: every array filled, the compound named, a driver and a
        // track. An empty `Reading` would flatter the number.
        let mut reading = Reading::default();
        reading.car.tyre_temp_inner_c = [95.5; 4];
        reading.car.tyre_temp_middle_c = [94.5; 4];
        reading.car.tyre_temp_outer_c = [93.5; 4];
        reading.car.tyre_wear = [88.125; 4];
        reading.car.brake_temp_c = [512.75; 4];
        reading.car.suspension_travel = [0.0321; 4];
        reading.car.camber_rad = [-0.0612; 4];
        reading.session.compound = "semislick".into();
        reading.fixed.car_model = "ks_lamborghini_huracan_gt3_evo".to_string();
        reading.fixed.track = "ks_nordschleife".to_string();
        reading.fixed.driver_name = "Somebody With A Long Name".to_string();

        let envelope = Envelope {
            what: WHAT.to_string(),
            schema: SCHEMA,
            from: "Alex".to_string(),
            sequence: 123_456,
            reading,
        };
        let bytes = serde_json::to_vec(&envelope).expect("serialise").len();

        assert!(
            bytes < 3_000,
            "a reading is {bytes} bytes; the documented cost of half a megabit \
             a second at 30 Hz assumes about two thousand"
        );
        // **It does not fit one Ethernet frame, and that is worth knowing
        // rather than hiding.** At about 1900 bytes IP splits it in two, and
        // losing either half discards the whole reading — on a switched LAN
        // that is nothing, and over a mesh VPN it is why the rate is a
        // setting and why the LAN screen counts what never came. The frame
        // `broadcast::udp` sends *does* fit one, which is the trade: a panel's
        // worth of finished numbers against everything the game said.
        assert!(
            bytes > ETHERNET_PAYLOAD,
            "a reading now fits one Ethernet frame at {bytes} bytes — good \
             news, and `docs/lan.md` says it takes two"
        );
        assert!(
            bytes < ETHERNET_PAYLOAD * 2,
            "a reading is {bytes} bytes, which is three fragments rather than two"
        );
        println!("a full reading is {bytes} bytes on the wire");
    }

    /// A rate is a rate: at ten a second, a tick every couple of milliseconds
    /// must not put out five hundred."""
    #[test]
    fn the_rate_is_honoured() {
        let mut sender = Sender::open("127.0.0.1:9199", "x", 10.0).expect("a sender");
        let reading = Reading::default();
        for _ in 0..50 {
            sender.send(&reading);
        }
        assert_eq!(sender.sent(), 1, "one went out; the rest were not due");
    }

    /// Nobody asked for a link, so there is not one — and that is not an error
    /// to report on a screen.
    #[test]
    fn nothing_listens_unless_an_address_was_given() {
        assert!(
            Listener::open("", 3.0)
                .expect("empty is not an error")
                .is_none()
        );
        assert!(
            Listener::open("   ", 3.0)
                .expect("blank is blank")
                .is_none()
        );
    }

    /// **The summary feed is not a stranger.** It goes to the address the
    /// session goes to, from the same program, and is no reason to tell a
    /// watcher something is wrong.
    #[test]
    fn our_own_summary_on_the_same_port_is_not_trouble() {
        use super::super::Sink;
        let mut listener = Listener::open("127.0.0.1:0", 3.0)
            .expect("an ephemeral port")
            .expect("a link");
        let to = listener.listening_on().to_string();
        let address: SocketAddr = to.parse().expect("the address it bound");
        let mut sender = Sender::open(&to, "Kimi", 0.0).expect("a sender");
        let mut summary = super::super::udp::UdpSink::new(address, "assetto_corsa", "Kimi", 0.0)
            .expect("a summary sink");

        sender.send(&Reading::default());
        summary
            .publish(&crate::overlay::frame::OverlayFrame::empty())
            .expect("loopback always accepts");
        // And an announcement, which has a port of its own but the same
        // network to go astray on.
        let astray = format!("{{\"what\":\"{}\"}}", super::super::discovery::WHAT);
        UdpSocket::bind("127.0.0.1:0")
            .expect("a socket")
            .send_to(astray.as_bytes(), address)
            .expect("loopback always accepts");
        std::thread::sleep(Duration::from_millis(50));

        assert_eq!(listener.poll().len(), 1);
        assert_eq!(listener.link().trouble, None);
    }

    /// A datagram from something else on the port is thrown away with a reason
    /// somebody can read, rather than parsed into a session of zeroes.
    #[test]
    fn somebody_elses_datagram_is_not_a_session() {
        let mut listener = Listener::open("127.0.0.1:0", 3.0)
            .expect("an ephemeral port")
            .expect("a link");
        let to: SocketAddr = listener
            .listening_on()
            .parse()
            .expect("the address it bound");
        let noise = UdpSocket::bind("0.0.0.0:0").expect("a socket to be a nuisance from");
        noise
            .send_to(b"{\"hello\":1}", to)
            .expect("one datagram of nonsense");

        for _ in 0..50 {
            if listener.link().trouble.is_some() {
                break;
            }
            let _ = listener.poll();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            listener.link().trouble.is_some(),
            "and it says what happened"
        );
        assert_eq!(listener.link().seen, 0);
    }

    /// **A datagram anybody can send, and nothing it says is fatal.** Names
    /// as long as the datagram, numbers past every type here, a count that has
    /// nowhere left to go, arrays of the wrong length, and half a message.
    #[test]
    fn a_hostile_datagram_is_shortened_or_refused() {
        let mut listener = Listener::open("127.0.0.1:0", 3.0)
            .expect("an ephemeral port")
            .expect("a link");
        let socket = UdpSocket::bind("127.0.0.1:0").expect("a socket");
        let mut heard = |bytes: &[u8]| {
            socket
                .send_to(bytes, listener.listening_on())
                .expect("loopback accepts");
            std::thread::sleep(Duration::from_millis(20));
            listener.poll()
        };
        let envelope = |sequence: u64| Envelope {
            what: WHAT.to_string(),
            schema: SCHEMA,
            from: "é".repeat(5_000),
            sequence,
            reading: Reading {
                fixed: crate::games::Fixed {
                    car_model: "c".repeat(9_000),
                    track: "é".repeat(5_000),
                    track_config: "l".repeat(9_000),
                    driver_name: "d".repeat(9_000),
                    car_class: "k".repeat(1_000),
                    ..Default::default()
                },
                ..Default::default()
            },
        };
        let json = |sequence| serde_json::to_value(envelope(sequence)).expect("it serialises");
        // The other cars are not sent: sixty of them are not a datagram, and
        // an older copy at the far end has never heard of them.
        let mut full = envelope(2);
        full.reading.around = Some(crate::games::Around {
            cars: vec![crate::games::OtherCar::default(); 60],
            ..Default::default()
        });
        let full = serde_json::to_value(full).expect("it serialises");
        assert!(full["reading"].get("around").is_none());

        for sequence in [0, u64::MAX, u64::MAX, 0, u64::MAX] {
            let arrived = heard(json(sequence).to_string().as_bytes());
            let fixed = &arrived.first().expect("it is a session").fixed;
            for name in [
                &fixed.car_model,
                &fixed.track,
                &fixed.track_config,
                &fixed.driver_name,
                &fixed.car_class,
            ] {
                assert_eq!(name.len(), super::super::LONGEST_NAME);
            }
        }

        let mut huge = json(1);
        huge["reading"]["car"]["speed_kmh"] = serde_json::json!(1e300);
        assert_eq!(heard(huge.to_string().as_bytes()).len(), 1);
        for (key, wrong) in [
            ("rpm", serde_json::json!(1e300)),
            ("rpm", serde_json::json!(i64::MAX)),
            ("speed_kmh", serde_json::json!("NaN")),
            ("wheel_slip", serde_json::json!([1.0, 2.0])),
            ("wheel_slip", serde_json::json!([1.0, 2.0, 3.0, 4.0, 5.0])),
        ] {
            let mut bad = json(1);
            bad["reading"]["car"][key] = wrong;
            assert!(heard(bad.to_string().as_bytes()).is_empty(), "{key}");
        }
        let whole = json(1).to_string();
        for cut in [0, 1, 20, whole.len() / 2, whole.len() - 1] {
            assert!(heard(&whole.as_bytes()[..cut]).is_empty());
        }
        let bare = whole.replacen("\"speed_kmh\":0.0", "\"speed_kmh\":NaN", 1);
        assert_ne!(bare, whole);
        assert!(heard(bare.as_bytes()).is_empty());
        assert_eq!(listener.link().from.map(|name| name.len()), Some(128));
    }
}
