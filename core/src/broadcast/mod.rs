//! The core publishes; anything at all subscribes.
//!
//! One producer, many sinks, and the producer never waits for any of them. The
//! application computes a frame per tick and hands it here; where it goes is a
//! list of sinks and not a property of the application.
//!
//! What that buys, in the order it was asked for:
//!
//! * the in-game panel reads a shared-memory mapping, as it always has —
//!   [`shm::SharedMemorySink`]
//! * anything else on the machine reads UDP on localhost, which is a socket and
//!   fifty lines rather than a mapping and a bridge — [`udp::UdpSink`]
//! * a friend on another machine, or a relay for a championship, is the same
//!   UDP sink with a different address
//!
//! And beside all three, because it answers a different question: another copy
//! of *this program* watching a driver is sent the whole [`games::Reading`]
//! rather than the finished frame — [`session`] — and finds the driver without
//! anybody reading an address out loud — [`discovery`]. A frame is a panel's
//! worth of data; a watcher wants the map, the traces and its own units, and
//! none of the three survive a summary. See `session`'s own header for the
//! table.
//!
//! [`games::Reading`]: crate::games::Reading
//!
//! ## The rule that shapes all of it
//!
//! **A sink is allowed to be slow, to fail, and to go away, and the tick must
//! not notice.** A remote peer on a bad connection, a relay that is down, a
//! subscriber that stopped reading — none of those may stall the loop that is
//! also feeding the driver's own overlay. So `publish` takes what it is given
//! and returns; a sink that errs is logged and, if it keeps erring, dropped.
//!
//! ## What travels
//!
//! The computed frame, not raw telemetry. The driver's machine reads its game,
//! analyses, advises, and sends the *result* — so a receiver renders and does
//! nothing else, and needs to know nothing about which simulator produced it.
//! That is what makes the format game-neutral without any work: an
//! [`OverlayFrame`] has speed, gear, four corners, lap times and advice text in
//! it, and nothing of any one simulator's own layout anywhere.

pub mod discovery;
pub mod obs;
pub mod receiver;
pub mod session;
pub mod shm;
pub mod subscribe;
pub mod udp;

use crate::overlay::frame::OverlayFrame;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tracing::{info, warn};

/// The longest name taken from the network, in bytes: a car, a track, a driver.
///
/// Past anything a game publishes — the Kunos pages hold 33 characters, rFactor
/// 2's 64 bytes. A name is kept on every lap, in every log line and on every
/// screen, and a datagram has room for sixty-four kilobytes of one.
pub const LONGEST_NAME: usize = 128;

/// Cut text that arrived down to `most` bytes, on a character boundary.
pub(crate) fn shorten(text: &mut String, most: usize) {
    let mut end = most.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

/// The time between two sends at `rate_hz`; zero or less is every one.
///
/// Floored, because a rate can come from a subscriber: a small enough one is
/// a wait longer than a `Duration` holds, and making that panics.
pub(crate) fn interval(rate_hz: f32) -> Duration {
    if rate_hz > 0.0 {
        Duration::from_secs_f32(1.0 / rate_hz.max(SLOWEST_HZ))
    } else {
        Duration::ZERO
    }
}

/// The slowest anything is sent, in times a second.
pub const SLOWEST_HZ: f32 = 0.01;

/// Somewhere a frame can go.
pub trait Sink: Send {
    /// For logs and for the diagnostics screen.
    fn name(&self) -> &str;

    /// Take this frame. Must not block for long — see the rule above.
    fn publish(&mut self, frame: &OverlayFrame) -> std::io::Result<()>;

    /// How often this sink wants a frame, at most.
    ///
    /// The local mapping wants every one: it is a memcpy and the panel reads
    /// whatever is there. A remote subscriber does not — a spectator stops
    /// noticing above about ten a second, and twenty cars at tick rate is
    /// megabytes a second at a relay. Overriding this is how a sink says so.
    fn min_interval(&self) -> Duration {
        Duration::ZERO
    }

    /// Last words, if the sink has any. Called on a clean shutdown so a panel
    /// hides at once rather than waiting out its liveness timeout.
    fn shutdown(&mut self) {}
}

/// How many consecutive failures before a sink is dropped.
///
/// Not one: a UDP send can fail transiently while an interface comes back, and
/// tearing the sink down for that would mean a driver loses their friend's feed
/// over a hiccup. Not unbounded either — a sink erring every tick writes a log
/// line every 16 ms.
const FAILURES_BEFORE_DROP: u32 = 60;

struct Entry {
    sink: Box<dyn Sink>,
    last_sent: Option<Instant>,
    failures: u32,
}

/// Where a run of this program starts counting its frames.
///
/// **From the clock and not from one.** A reader is told to drop a message
/// numbered below the last, and one that outlives a restart of this program
/// would drop everything until the new count overtook the old. Two hundred and
/// fifty-six a second is faster than any tick, so a later start is always a
/// larger number — but for the once in six months that a `u32` comes round.
fn first_sequence() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| (since.as_secs() * 256) as u32)
}

/// The producer side: hand it a frame, forget about it.
pub struct Broadcaster {
    entries: Vec<Entry>,
    /// The number the last frame went out under.
    ///
    /// Here rather than with whoever fills the frame in: the panel's mapping
    /// keeps a count of its own and every caller left this at zero, so nothing
    /// on the network could tell a late frame from a new one.
    sequence: u32,
    /// Programs that asked for the feed themselves — see [`subscribe`].
    subscriptions: Option<subscribe::Subscriptions>,
}

impl Default for Broadcaster {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            sequence: first_sequence(),
            subscriptions: None,
        }
    }
}

impl Broadcaster {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a sink. Order is not significant; nothing here depends on another.
    pub fn add(&mut self, sink: Box<dyn Sink>) {
        info!(sink = sink.name(), "Broadcasting to a new sink");
        self.entries.push(Entry {
            sink,
            last_sent: None,
            failures: 0,
        });
    }

    /// Keep the sinks whose names `keep` accepts, and drop the rest.
    ///
    /// **A front end whose switch moved cannot just rebuild the list.** The
    /// panel's shared mapping is a sink too, and dropping every one of them to
    /// change where a *network* sink points would blank the driver's own
    /// windscreen for a tick. By name because that is what a sink offers —
    /// see [`Sink::name`] and [`Self::sink_names`] — and because a caller that
    /// added `udp 192.168.1.42:9001` may only know it wanted "the network
    /// one": the address it typed was a hostname and what the sink is called
    /// is what that resolved to.
    pub fn retain_sinks(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.entries.retain(|entry| {
            let wanted = keep(entry.sink.name());
            if !wanted {
                info!(sink = entry.sink.name(), "Stopped broadcasting to a sink");
            }
            wanted
        });
    }

    /// Which sinks are live, for the diagnostics screen.
    pub fn sink_names(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| entry.sink.name().to_string())
            .collect()
    }

    /// Whether a frame has nowhere to go. Listening for subscribers counts
    /// as somewhere: a frame has to be offered for one to be answered.
    /// Whether a sink of this name is in the list.
    pub fn has(&self, name: &str) -> bool {
        self.entries.iter().any(|entry| entry.sink.name() == name)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.subscriptions.is_none()
    }

    /// Let programs subscribe to the feed themselves, on [`subscribe::PORT`]
    /// — this machine's always, the local network's when `allow_lan`.
    ///
    /// A port already taken — a second copy of this program — is logged and
    /// leaves everything else as it was: the first copy answers.
    pub fn accept_subscriptions(
        &mut self,
        port: u16,
        allow_lan: bool,
        game: &str,
        driver: &str,
    ) -> std::io::Result<std::net::SocketAddr> {
        self.stop_subscriptions();
        let subscriptions = subscribe::Subscriptions::open(port, allow_lan, game, driver)?;
        let at = subscriptions.listening_on()?;
        info!(%at, allow_lan, "Listening for programs that want the feed");
        self.subscriptions = Some(subscriptions);
        Ok(at)
    }

    /// Stop listening, and stop sending to everyone who subscribed.
    pub fn stop_subscriptions(&mut self) {
        if self.subscriptions.take().is_some() {
            self.retain_sinks(|name| !name.starts_with(subscribe::SINK_PREFIX));
        }
    }

    /// How many programs are subscribed, when listening at all.
    pub fn subscribers(&self) -> Option<usize> {
        self.subscriptions.as_ref().map(|s| s.count())
    }

    /// Send a frame to every sink that is due one.
    ///
    /// Never returns an error: there is no useful reaction here to a sink
    /// failing, and the caller is a telemetry loop that must keep running for
    /// the sake of every other sink.
    pub fn publish(&mut self, frame: &OverlayFrame) {
        let now = Instant::now();

        if let Some(subscriptions) = self.subscriptions.as_mut() {
            let live: Vec<String> = self
                .entries
                .iter()
                .map(|entry| entry.sink.name().to_string())
                .collect();
            for change in subscriptions.poll(now, |name| live.iter().any(|n| n == name)) {
                match change {
                    subscribe::Change::Add(sink) => {
                        let name = sink.name().to_string();
                        self.entries.retain(|entry| entry.sink.name() != name);
                        self.add(Box::new(sink));
                    }
                    subscribe::Change::Drop(name) => self.retain_sinks(|n| n != name),
                }
            }
        }

        if self.entries.is_empty() {
            return;
        }
        self.sequence = self.sequence.wrapping_add(1);
        let mut frame = *frame;
        frame.sequence = self.sequence;

        self.entries.retain_mut(|entry| {
            let interval = entry.sink.min_interval();
            if let Some(last) = entry.last_sent
                && now.duration_since(last) < interval
            {
                return true;
            }

            match entry.sink.publish(&frame) {
                Ok(()) => {
                    entry.last_sent = Some(now);
                    entry.failures = 0;
                    true
                }
                Err(error) => {
                    entry.failures += 1;
                    // Logged once at each end rather than every tick: a sink
                    // failing sixty times a second would be the only thing in
                    // the log file.
                    if entry.failures == 1 {
                        warn!(sink = entry.sink.name(), error = ?error, "Sink failed");
                    }
                    if entry.failures >= FAILURES_BEFORE_DROP {
                        warn!(
                            sink = entry.sink.name(),
                            "Sink failed {FAILURES_BEFORE_DROP} times running; dropping it"
                        );
                        return false;
                    }
                    true
                }
            }
        });
    }

    /// Tell every sink we are going away.
    pub fn shutdown(&mut self) {
        for entry in &mut self.entries {
            entry.sink.shutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Counting {
        sent: Arc<AtomicU32>,
        fail: bool,
        interval: Duration,
    }

    impl Sink for Counting {
        fn name(&self) -> &str {
            "counting"
        }
        fn publish(&mut self, _frame: &OverlayFrame) -> std::io::Result<()> {
            if self.fail {
                return Err(std::io::Error::other("no"));
            }
            self.sent.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        fn min_interval(&self) -> Duration {
            self.interval
        }
    }

    fn counting(sent: Arc<AtomicU32>, fail: bool, interval: Duration) -> Box<dyn Sink> {
        Box::new(Counting {
            sent,
            fail,
            interval,
        })
    }

    /// **Every frame that leaves is numbered**, or a reader dropping what
    /// arrives late has nothing to go by. All of them went out as zero.
    #[test]
    fn every_frame_is_numbered_above_the_last() {
        struct Numbers(Arc<std::sync::Mutex<Vec<u32>>>);
        impl Sink for Numbers {
            fn name(&self) -> &str {
                "numbers"
            }
            fn publish(&mut self, frame: &OverlayFrame) -> std::io::Result<()> {
                self.0.lock().expect("one thread").push(frame.sequence);
                Ok(())
            }
        }

        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut broadcaster = Broadcaster::new();
        // Away from where the count comes round, whatever the date is.
        broadcaster.sequence = 41;
        broadcaster.add(Box::new(Numbers(seen.clone())));
        for _ in 0..3 {
            broadcaster.publish(&OverlayFrame::empty());
        }
        assert_eq!(*seen.lock().expect("one thread"), [42, 43, 44]);
    }

    /// The whole point: one sink failing must not cost another its frames.
    #[test]
    fn a_failing_sink_does_not_starve_the_others() {
        let good = Arc::new(AtomicU32::new(0));
        let mut broadcaster = Broadcaster::new();
        broadcaster.add(counting(Arc::new(AtomicU32::new(0)), true, Duration::ZERO));
        broadcaster.add(counting(good.clone(), false, Duration::ZERO));

        let frame = OverlayFrame::empty();
        for _ in 0..10 {
            broadcaster.publish(&frame);
        }

        assert_eq!(good.load(Ordering::Relaxed), 10);
    }

    /// A sink that never recovers is eventually let go, or it writes a log line
    /// every sixteen milliseconds for the rest of the session.
    #[test]
    fn a_sink_that_never_recovers_is_dropped() {
        let mut broadcaster = Broadcaster::new();
        broadcaster.add(counting(Arc::new(AtomicU32::new(0)), true, Duration::ZERO));

        let frame = OverlayFrame::empty();
        for _ in 0..FAILURES_BEFORE_DROP {
            broadcaster.publish(&frame);
        }

        assert!(
            broadcaster.is_empty(),
            "a sink failing {FAILURES_BEFORE_DROP} times running should have gone"
        );
    }

    /// A remote sink asks for a slower rate, and gets it. Twenty cars at tick
    /// rate is megabytes a second at a relay; a spectator cannot tell.
    #[test]
    fn a_sink_can_ask_for_a_slower_rate() {
        let slow = Arc::new(AtomicU32::new(0));
        let mut broadcaster = Broadcaster::new();
        broadcaster.add(counting(slow.clone(), false, Duration::from_secs(3600)));

        let frame = OverlayFrame::empty();
        for _ in 0..50 {
            broadcaster.publish(&frame);
        }

        assert_eq!(
            slow.load(Ordering::Relaxed),
            1,
            "the first frame goes, and nothing else for an hour"
        );
    }
}
