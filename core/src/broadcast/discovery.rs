//! Finding the other copies of this program on the network.
//!
//! **Nobody should have to read an IP address out loud.** Typing one works and
//! is still there, but the ordinary case — two people in a house, or a driver
//! and a spare laptop — is two machines that can simply announce themselves and
//! be picked from a list.
//!
//! # Multicast to find, unicast to stream
//!
//! Discovery is a couple of hundred bytes every two seconds to a group every
//! copy joins. Telemetry is *not*: a reading goes to one address, the one
//! somebody chose. That split is the whole design and it is deliberate —
//! multicast is broadcast to a switch, so putting thirty readings a second on
//! it means every machine on the network handles the traffic whether or not it
//! wants any. Discovery is small, rare and idempotent; a stream is none of the
//! three.
//!
//! # What travels, and what does not
//!
//! An announcement says: a name somebody chose, whether they are driving or
//! watching, which port they listen on, the car, the track and the release.
//! **No telemetry, ever** — `an_announcement_says_nothing_about_the_lap` holds
//! that. It is an offer to be found, and a machine with no business here
//! should be able to read every packet on the group and learn a name and a
//! port.
//!
//! # Off is a real answer
//!
//! Announcing is a switch of its own. Somebody on a shared network — a hotel,
//! an office, a LAN party — may want to watch a friend without telling the
//! room their name, and the way to have that is not to send. It does not stop
//! them *seeing* anybody: listening is free and says nothing.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

/// The group every copy joins.
///
/// 239.x.x.x is the administratively scoped range — routers do not forward it
/// off the local network, which is exactly the reach this wants: the people who
/// can already see each other's machines.
pub const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 99);

/// The port announcements are sent to and heard on.
///
/// Not the port a session travels on. One is a group everybody shares; the
/// other is a socket one machine owns, and giving them the same number would
/// mean a watcher's own telemetry arriving in the discovery reader.
pub const PORT: u16 = 9002;

/// The magic an announcement carries.
pub const WHAT: &str = "pro-engineer/announce";

/// What the window called this before the two programs shared one protocol.
///
/// Accepted on the way in and never sent, for the same reason
/// [`super::session::WHAT_WAS`] is: a driver who updates one machine before
/// the other should not find that the two have stopped seeing each other.
pub const WHAT_WAS: &str = "rg-pro-engineer/announce";

/// The shape of an announcement.
pub const SCHEMA: u32 = 1;

/// How often a copy says it is here.
const EVERY: Duration = Duration::from_secs(2);

/// How long a machine stays in the list after its last announcement.
///
/// Three missed announcements. A laptop that was closed, a program that was
/// quit and a cable that was pulled all look the same from here, and all three
/// should leave the list rather than sit in it being unreachable.
const FORGET_AFTER: Duration = Duration::from_secs(7);

/// How often the interfaces are asked for again, and the group joined on them.
///
/// **The network a copy started on is not the network it is on an hour later.**
/// A laptop that slept wakes on another address; a desktop that started this
/// program before the Wi-Fi came up had only loopback to join. Either way the
/// membership taken at `open` was for interfaces that no longer carry anything,
/// and the copy could see nobody and be seen by nobody until it was restarted.
/// Ten seconds is a handful of system calls, and a friend appears within one
/// announcement of the network coming back.
const REJOIN_EVERY: Duration = Duration::from_secs(10);

/// The most an announcement may be. They are a couple of hundred bytes; this is
/// the ceiling past which something is not ours.
const MAX_ANNOUNCEMENT: usize = 2048;

/// What this copy tells the network about itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Announcement {
    /// So a datagram from something else on this port is not mistaken for one
    /// of ours.
    pub what: String,
    /// Bumped when this shape changes, so an older copy is told rather than
    /// silently misread.
    pub schema: u32,
    /// Stable for as long as the program runs, so a machine that changes its
    /// name stays one entry rather than becoming two.
    pub id: String,
    /// What to show in the list.
    pub name: String,
    /// Driving, watching, or just here.
    pub role: Role,
    /// The port this copy listens for a session on, when it does. Zero is
    /// somebody nobody can send to, and a list should say as much.
    pub port: u16,
    /// What is being driven, when something is.
    pub car: String,
    pub track: String,
    /// This program's release, so a mismatch can be said out loud.
    pub version: String,
    /// Which front end this is — the terminal or the window.
    ///
    /// **Not for deciding anything**, and it must never become that: both
    /// speak the same protocol and either can watch either. It is there so a
    /// list of four entries on a LAN-party table can be read at a glance.
    #[serde(default)]
    pub front_end: String,
    /// The id of the copy this one would like to watch, or empty.
    ///
    /// **Asking rather than waiting to be found.** A driver who only shares
    /// is not listening, so a watcher cannot send them anything — not even a
    /// request — and until this the only way to be watched was for the driver
    /// to find the watcher in their own list and know that was who wanted to
    /// watch. Now the watcher names the driver here, and the driver's list says
    /// so beside the button that answers it. It is a name in a list, never a
    /// connection: nothing is sent anywhere until the driver chooses to.
    ///
    /// `serde(default)`, so an older copy's announcement reads as asking
    /// nobody and an older copy ignores the field in ours.
    #[serde(default)]
    pub asks_to_watch: String,
}

/// What a copy is doing, as far as anybody else needs to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    /// Reading a game and willing to be watched.
    Driving,
    /// Listening for somebody else's session.
    Watching,
    /// Neither, but here.
    Idle,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::Driving => "driving",
            Role::Watching => "watching",
            Role::Idle => "idle",
        }
    }
}

/// Somebody else, as this copy sees them.
#[derive(Clone, Debug, PartialEq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub role: Role,
    /// Where to send a session: the address the datagram came from, and the
    /// port they said they listen on.
    ///
    /// **Their own idea of their address is not asked for.** A machine behind
    /// two interfaces does not know which one reached us; the source address of
    /// the packet that arrived does, because it is the one that worked.
    pub reachable_at: SocketAddr,
    pub car: String,
    pub track: String,
    pub version: String,
    pub front_end: String,
    /// They have asked to watch this copy — see [`Announcement::asks_to_watch`].
    pub asks_to_watch_me: bool,
    pub last_seen: Instant,
}

impl Peer {
    /// What to put in the "send to" box.
    pub fn address(&self) -> String {
        self.reachable_at.to_string()
    }

    /// One line for a list.
    pub fn summary(&self) -> String {
        let what = match (self.car.is_empty(), self.track.is_empty()) {
            (false, false) => format!("{} at {}", self.car, self.track),
            (false, true) => self.car.clone(),
            _ => self.role.label().to_string(),
        };
        format!("{} · {}", self.address(), what)
    }

    /// Whether this peer can be sent to at all.
    ///
    /// Somebody who is not listening announces port zero. Offering to stream
    /// at them produces a link that never carries anything and a driver who
    /// cannot tell why.
    pub fn reachable(&self) -> bool {
        self.reachable_at.port() != 0
    }
}

/// The multicast half: announces this copy and collects everybody else's.
pub struct Discovery {
    socket: UdpSocket,
    /// The interfaces to announce out of: loopback, so copies on this machine
    /// find each other, and every address this machine has on the network.
    interfaces: Vec<Ipv4Addr>,
    to_group: SocketAddr,
    /// Everybody heard from lately, **keyed by where they can be reached**.
    ///
    /// Not by [`Announcement::id`], which is what this was and which is fresh
    /// on every run: a driver who restarted their program appeared in
    /// everybody else's list twice, as two identical rows, until the older one
    /// aged out seven seconds later. Restart it again and there were three.
    ///
    /// The address is what identifies somebody for every purpose this list has
    /// — it is what a session is sent to, and two rows pointing at one address
    /// are two rows that do the same thing. Two copies on one machine still
    /// appear twice and should: they listen on different ports, because
    /// otherwise only one of them works.
    peers: HashMap<SocketAddr, Peer>,
    last_announced: Option<Instant>,
    /// When the interfaces were last asked for — see [`REJOIN_EVERY`].
    rejoined: Instant,
    id: String,
    buffer: Vec<u8>,
}

impl Discovery {
    /// Join the group and start listening.
    ///
    /// `SO_REUSEADDR` before the bind, because two copies on one machine is
    /// exactly how somebody tries this out and both have to hold the same port.
    /// Failure is not fatal anywhere: a network that refuses multicast still
    /// carries a typed address, which is the path this only ever shortens.
    pub fn open() -> Result<Self, String> {
        use socket2::{Domain, Protocol, Socket, Type};

        let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
            .map_err(|error| format!("cannot make a socket: {error}"))?;
        socket
            .set_reuse_address(true)
            .map_err(|error| format!("cannot share the port: {error}"))?;
        socket
            .bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT)).into())
            .map_err(|error| format!("cannot bind {PORT}: {error}"))?;

        let socket: UdpSocket = socket.into();

        // **Joined on every interface, not on "any".** `INADDR_ANY` leaves the
        // choice to the routing table, which picks the one that reaches the
        // network — and two copies on *this* machine then never hear each
        // other. Measured, not guessed: with `ANY` neither of two local copies
        // saw the other; joining and announcing on loopback as well, both do,
        // and that is the case somebody tries first.
        let interfaces = interfaces();
        let joined = interfaces
            .iter()
            .filter(|address| socket.join_multicast_v4(&GROUP, address).is_ok())
            .count();
        if joined == 0 {
            return Err(format!("cannot join {GROUP} on any interface"));
        }
        socket
            .set_nonblocking(true)
            .map_err(|error| format!("cannot set non-blocking: {error}"))?;
        // **On**, and it has to be: this is how a second copy on the same
        // machine hears the first. Our own announcements come back too, and are
        // dropped by id.
        let _ = socket.set_multicast_loop_v4(true);

        Ok(Self {
            socket,
            interfaces,
            to_group: SocketAddrV4::new(GROUP, PORT).into(),
            peers: HashMap::new(),
            last_announced: None,
            rejoined: Instant::now(),
            id: fresh_id(),
            buffer: vec![0; MAX_ANNOUNCEMENT],
        })
    }

    /// This copy's own id, so its own announcements can be ignored.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Say we are here, if it is time, and take in whatever has arrived.
    ///
    /// `announce` is `None` for somebody who does not want to be found: they
    /// still see everybody else, which is the asymmetry a shared network wants.
    pub fn poll(&mut self, announce: Option<&Announcement>) {
        if self.rejoined.elapsed() >= REJOIN_EVERY {
            self.rejoin(interfaces());
        }
        if let Some(mine) = announce {
            let due = self
                .last_announced
                .is_none_or(|when| when.elapsed() >= EVERY);
            if due && let Ok(bytes) = serde_json::to_vec(mine) {
                // One datagram per interface. A couple of hundred bytes every
                // two seconds each, and the alternative is choosing between
                // being found on this machine and being found on the network.
                for address in &self.interfaces {
                    let _ = set_interface(&self.socket, address);
                    let _ = self.socket.send_to(&bytes, self.to_group);
                }
                self.last_announced = Some(Instant::now());
            }
        }

        while let Ok((size, from)) = self.socket.recv_from(&mut self.buffer) {
            let datagram = self.buffer[..size].to_vec();
            self.accept(&datagram, from);
        }

        self.peers
            .retain(|_, peer| peer.last_seen.elapsed() < FORGET_AFTER);
    }

    /// Join the group on the interfaces this machine has now, and announce out
    /// of those from here on.
    ///
    /// **Joined again on all of them, not only the new ones.** An interface
    /// that went down and came back with the same address has lost its
    /// membership as surely as one that changed address, and nothing says
    /// which happened; joining one that is already joined is refused and
    /// harmless. An address that has gone is left, so the kernel stops
    /// holding a membership for something that is not there.
    fn rejoin(&mut self, found: Vec<Ipv4Addr>) {
        self.rejoined = Instant::now();
        for address in &found {
            let _ = self.socket.join_multicast_v4(&GROUP, address);
        }
        for gone in self.interfaces.iter().filter(|old| !found.contains(old)) {
            let _ = self.socket.leave_multicast_v4(&GROUP, gone);
        }
        // Somebody who has just arrived on a network says so at once, rather
        // than up to two seconds later.
        if found
            .iter()
            .any(|address| !self.interfaces.contains(address))
        {
            self.last_announced = None;
        }
        self.interfaces = found;
    }

    /// Take one datagram. Public for the tests, which need no network to
    /// exercise the part that decides anything.
    pub fn accept(&mut self, datagram: &[u8], from: SocketAddr) {
        let Ok(mut heard) = serde_json::from_slice::<Announcement>(datagram) else {
            return;
        };
        if (heard.what != WHAT && heard.what != WHAT_WAS)
            || heard.schema != SCHEMA
            || heard.id == self.id
        {
            return;
        }
        for name in [
            &mut heard.id,
            &mut heard.name,
            &mut heard.car,
            &mut heard.track,
            &mut heard.version,
            &mut heard.front_end,
        ] {
            super::shorten(name, super::LONGEST_NAME);
        }
        // Their port, our idea of their address: the one the packet came from
        // is the one that reached us.
        let reachable_at = SocketAddr::new(from.ip(), heard.port);
        // **And one row per machine, not per interface.** A machine with Wi-Fi
        // and Ethernet — or a VPN, or a container bridge — announces out of
        // each, and the datagrams arrive from different source addresses with
        // the same id. Keyed by address alone that is one person listed twice
        // again, by a different route. The newest arrival wins, which is the
        // interface that most recently reached us.
        self.peers
            .retain(|at, peer| *at == reachable_at || peer.id != heard.id);
        self.peers.insert(
            reachable_at,
            Peer {
                id: heard.id,
                name: heard.name,
                role: heard.role,
                reachable_at,
                car: heard.car,
                track: heard.track,
                version: heard.version,
                front_end: heard.front_end,
                asks_to_watch_me: !heard.asks_to_watch.is_empty() && heard.asks_to_watch == self.id,
                last_seen: Instant::now(),
            },
        );
    }

    /// Everybody heard from lately, driving first and then by name — a list
    /// that reorders itself while somebody is reading it is a list nobody can
    /// choose from.
    pub fn peers(&self) -> Vec<Peer> {
        let mut found: Vec<Peer> = self.peers.values().cloned().collect();
        found.sort_by(|a, b| {
            let rank = |role: Role| match role {
                Role::Driving => 0,
                Role::Watching => 1,
                Role::Idle => 2,
            };
            rank(a.role)
                .cmp(&rank(b.role))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });
        found
    }
}

/// Every address this machine has on a network, loopback aside.
///
/// **Asked of the routing table rather than of an interface list**: connecting
/// a UDP socket sends nothing and tells the kernel to choose the source
/// address it would use to reach that destination, which is the one a peer
/// will see. Two well-known private ranges and one public address, so the
/// answer is the interface a home network actually uses rather than whichever
/// happens to be listed first.
pub fn local_addresses() -> Vec<String> {
    let enumerated = enumerated_addresses();
    if !enumerated.is_empty() {
        return enumerated;
    }
    probed_addresses()
}

/// Every IPv4 address this machine actually has, asked of the system.
///
/// **Asking beats guessing, and [`probed_addresses`] is a guess.** A probe
/// returns one address per destination — whichever the routing table picks —
/// so a machine with two ways onto the same network reveals only one of them,
/// and which one it reveals can change between runs. That is exactly the shape
/// of "it works sometimes" on a desktop with Wi-Fi and Ethernet both up.
///
/// Measured on the machine this was written on: it has `192.168.1.15` on
/// wireless and `100.124.46.50` on a Tailscale interface, and the probes found
/// only the first — so a friend on the same mesh could not be discovered at
/// all, on the very feature the release notes recommend a mesh for.
///
/// Loopback is left out here and added by [`interfaces`], which wants it first.
#[cfg(unix)]
fn enumerated_addresses() -> Vec<String> {
    let mut found = Vec::new();
    // `getifaddrs` is the POSIX way and `libc` is already in this tree. The
    // pointer walk is the whole of the unsafety: every dereference is of a
    // node the list itself linked, the family is checked before the cast, and
    // the list is freed on the one exit.
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return found;
        }
        let mut at = list;
        while !at.is_null() {
            let entry = &*at;
            at = entry.ifa_next;

            if entry.ifa_addr.is_null()
                || (*entry.ifa_addr).sa_family != libc::AF_INET as libc::sa_family_t
                || entry.ifa_flags & libc::IFF_UP as u32 == 0
                || entry.ifa_flags & libc::IFF_LOOPBACK as u32 != 0
            {
                continue;
            }
            let sin = &*(entry.ifa_addr as *const libc::sockaddr_in);
            let address = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
            if address.is_unspecified() || address.is_loopback() {
                continue;
            }
            let text = address.to_string();
            if !found.contains(&text) {
                found.push(text);
            }
        }
        libc::freeifaddrs(list);
    }
    found
}

/// Windows has no `getifaddrs`, and the call that replaces it —
/// `GetAdaptersAddresses` — is unsafe code that cannot be run from here.
/// Guessing with a wider net is the honest half of the fix until it can be
/// written and driven on the system it is for.
#[cfg(not(unix))]
fn enumerated_addresses() -> Vec<String> {
    Vec::new()
}

/// One address per destination, from the routing table.
///
/// The fallback, and what this used to be on its own. Each probe connects
/// nothing — a connected UDP socket sends no packet — and reports which of
/// this machine's addresses the kernel would send from.
///
/// **All three private ranges, and the link-local one.** The list was missing
/// `172.16/12` entirely, which is a range Docker's default bridge and plenty
/// of routers use: on such a network the only answer came from the public
/// probe, so a machine whose default route is a VPN announced on the VPN and
/// was never seen on the LAN it was sitting on.
fn probed_addresses() -> Vec<String> {
    [
        "10.255.255.255:1",
        "172.31.255.255:1",
        "192.168.255.255:1",
        "169.254.255.255:1",
        "8.8.8.8:80",
    ]
    .iter()
    .filter_map(|probe| {
        let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect(probe).ok()?;
        let address = socket.local_addr().ok()?.ip();
        (!address.is_loopback() && !address.is_unspecified()).then(|| address.to_string())
    })
    .fold(Vec::new(), |mut found, address| {
        if !found.contains(&address) {
            found.push(address);
        }
        found
    })
}

/// Which interfaces to join and announce on.
///
/// Loopback first, because two copies on one machine is how somebody tries
/// this out and it has to work before any network does; then whatever
/// addresses this machine has on the network.
fn interfaces() -> Vec<Ipv4Addr> {
    let mut found = vec![Ipv4Addr::LOCALHOST];
    for address in local_addresses() {
        if let Ok(parsed) = address.parse::<Ipv4Addr>()
            && !found.contains(&parsed)
        {
            found.push(parsed);
        }
    }
    found
}

/// Choose the interface the next multicast send leaves by.
///
/// `std` has no such option and `socket2` does — the whole of why that
/// dependency is here. The socket is borrowed, never owned: building a
/// `socket2::Socket` that owns the descriptor and dropping it would close the
/// socket this is about to send on.
#[cfg(unix)]
fn set_interface(socket: &UdpSocket, address: &Ipv4Addr) -> std::io::Result<()> {
    use std::os::fd::{AsRawFd, FromRawFd};
    let borrowed =
        std::mem::ManuallyDrop::new(unsafe { socket2::Socket::from_raw_fd(socket.as_raw_fd()) });
    borrowed.set_multicast_if_v4(address)
}

#[cfg(windows)]
fn set_interface(socket: &UdpSocket, address: &Ipv4Addr) -> std::io::Result<()> {
    use std::os::windows::io::{AsRawSocket, FromRawSocket};
    let borrowed = std::mem::ManuallyDrop::new(unsafe {
        socket2::Socket::from_raw_socket(socket.as_raw_socket())
    });
    borrowed.set_multicast_if_v4(address)
}

/// An id that is stable for this run and unlike anybody else's.
///
/// The clock and the process, which is enough: it has to survive a rename, not
/// a determined collision.
fn fresh_id() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    format!("{:x}-{:x}", std::process::id(), now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn announcement(id: &str, name: &str, role: Role, port: u16) -> Announcement {
        Announcement {
            what: WHAT.to_string(),
            schema: SCHEMA,
            id: id.to_string(),
            name: name.to_string(),
            role,
            port,
            car: "bmw_z4_gt3".to_string(),
            track: "spa".to_string(),
            version: "0.4.5".to_string(),
            front_end: "terminal".to_string(),
            asks_to_watch: String::new(),
        }
    }

    /// The datagram one machine sends, as it arrives here.
    fn heard_from(id: &str, name: &str, port: u16, at: &str) -> (Vec<u8>, SocketAddr) {
        (
            serde_json::to_vec(&announcement(id, name, Role::Driving, port))
                .expect("an announcement serialises"),
            at.parse().expect("a source address"),
        )
    }

    /// A driver who restarts their program appeared in everybody else's list
    /// twice — two identical rows, until the older aged out seven seconds
    /// later. Restart again and there were three. The id is fresh on every run
    /// and was the key; the address is what actually identifies somebody, and
    /// it is what a session is sent to.
    #[test]
    fn somebody_who_restarted_replaces_themselves_rather_than_joining_twice() {
        let mut discovery = quiet();
        let (first, from) = heard_from("run-one", "Alex", 9001, "192.168.1.20:41000");
        discovery.accept(&first, from);
        // The same machine, the same listening port, a new process.
        let (again, from) = heard_from("run-two", "Alex", 9001, "192.168.1.20:41733");
        discovery.accept(&again, from);

        assert_eq!(discovery.peers().len(), 1, "one person, one row");
        assert_eq!(discovery.peers()[0].id, "run-two", "the live one");
    }

    /// A machine with two interfaces announces out of each, and the datagrams
    /// arrive from different source addresses with one id. Keyed by address
    /// alone that is the same person listed twice by a different route.
    #[test]
    fn one_machine_on_two_interfaces_is_one_row() {
        let mut discovery = quiet();
        let (wifi, from) = heard_from("one-run", "Alex", 9001, "192.168.1.20:41000");
        discovery.accept(&wifi, from);
        let (wired, from) = heard_from("one-run", "Alex", 9001, "10.0.0.7:41000");
        discovery.accept(&wired, from);

        assert_eq!(discovery.peers().len(), 1);
        assert_eq!(
            discovery.peers()[0].address(),
            "10.0.0.7:9001",
            "the interface that most recently reached us"
        );
    }

    /// Two copies on one machine still appear twice, and should: they listen
    /// on different ports, because otherwise only one of them works.
    #[test]
    fn two_copies_on_one_machine_are_two_rows() {
        let mut discovery = quiet();
        let (window, from) = heard_from("window", "Alex", 9001, "192.168.1.20:41000");
        discovery.accept(&window, from);
        let (terminal, from) = heard_from("terminal", "Alex", 9002, "192.168.1.20:41001");
        discovery.accept(&terminal, from);

        assert_eq!(discovery.peers().len(), 2);
    }

    /// A discovery that never touches the group, for the half that decides
    /// things. The network is exercised by the round trip at the end.
    fn quiet() -> Discovery {
        Discovery {
            socket: UdpSocket::bind("127.0.0.1:0").expect("an ephemeral socket"),
            interfaces: vec![Ipv4Addr::LOCALHOST],
            to_group: SocketAddrV4::new(GROUP, PORT).into(),
            peers: HashMap::new(),
            last_announced: None,
            rejoined: Instant::now(),
            id: "me".to_string(),
            buffer: vec![0; MAX_ANNOUNCEMENT],
        }
    }

    /// **Asking to watch reaches the driver it names, and nobody else.**
    #[test]
    fn a_driver_sees_who_asks_to_watch_them() {
        let mut driver = quiet();
        let mut asking = announcement("watcher", "Lewis", Role::Watching, 9001);
        asking.asks_to_watch = "me".to_string();
        driver.accept(
            &serde_json::to_vec(&asking).expect("serialises"),
            from("192.168.1.20:9002"),
        );
        let mut elsewhere = announcement("other", "Max", Role::Watching, 9001);
        elsewhere.asks_to_watch = "somebody-else".to_string();
        driver.accept(
            &serde_json::to_vec(&elsewhere).expect("serialises"),
            from("192.168.1.21:9002"),
        );

        let peers = driver.peers();
        let lewis = peers
            .iter()
            .find(|peer| peer.name == "Lewis")
            .expect("listed");
        let max = peers
            .iter()
            .find(|peer| peer.name == "Max")
            .expect("listed");
        assert!(lewis.asks_to_watch_me);
        assert!(
            !max.asks_to_watch_me,
            "asking another driver is not asking this one"
        );
    }

    /// An announcement from a copy older than the question reads as asking
    /// nobody, rather than failing to read.
    #[test]
    fn an_older_announcement_asks_nobody() {
        let mut driver = quiet();
        let mut older =
            serde_json::to_value(announcement("old", "Kimi", Role::Watching, 9001)).expect("json");
        older
            .as_object_mut()
            .expect("an object")
            .remove("asks_to_watch");
        driver.accept(
            &serde_json::to_vec(&older).expect("serialises"),
            from("192.168.1.22:9002"),
        );
        let peers = driver.peers();
        assert_eq!(peers.len(), 1, "an older copy is still listed");
        assert!(!peers[0].asks_to_watch_me);
    }

    /// **A machine that changed networks is still findable.** The address it
    /// started on is dropped, the one it has now is announced on, and the
    /// first announcement goes out at once rather than on the next beat.
    #[test]
    fn a_network_that_changed_underneath_is_joined_again() {
        let mut discovery = quiet();
        discovery.interfaces = vec![Ipv4Addr::LOCALHOST, Ipv4Addr::new(10, 0, 0, 9)];
        discovery.last_announced = Some(Instant::now());

        let woke_on = Ipv4Addr::new(192, 168, 1, 15);
        discovery.rejoin(vec![Ipv4Addr::LOCALHOST, woke_on]);

        assert_eq!(discovery.interfaces, vec![Ipv4Addr::LOCALHOST, woke_on]);
        assert_eq!(
            discovery.last_announced, None,
            "a copy that has just arrived on a network says so at once"
        );

        // Nothing new: the next beat is kept, and nothing is announced early.
        discovery.last_announced = Some(Instant::now());
        discovery.rejoin(vec![Ipv4Addr::LOCALHOST, woke_on]);
        assert!(discovery.last_announced.is_some());
    }

    fn from(address: &str) -> SocketAddr {
        address.parse().expect("a well-formed address")
    }

    /// **Where to send is where it came from.** A machine behind two
    /// interfaces does not know which of its addresses reached us; the source
    /// of the packet does, because it is the one that worked.
    #[test]
    fn a_peer_is_reachable_where_its_packet_came_from() {
        let mut discovery = quiet();
        let heard = announcement("them", "Kimi", Role::Driving, 9001);
        discovery.accept(
            &serde_json::to_vec(&heard).expect("serialise"),
            from("192.168.1.42:51000"),
        );

        let peers = discovery.peers();
        assert_eq!(peers.len(), 1);
        // Their listening port, our idea of their address — not the ephemeral
        // port their announcement happened to leave from.
        assert_eq!(peers[0].address(), "192.168.1.42:9001");
        assert_eq!(peers[0].name, "Kimi");
        assert!(peers[0].reachable());
    }

    /// Somebody who is not listening cannot be sent to, and the list has to be
    /// able to say so rather than offering a link that carries nothing.
    #[test]
    fn a_peer_with_no_port_is_not_reachable() {
        let mut discovery = quiet();
        discovery.accept(
            &serde_json::to_vec(&announcement("them", "Ann", Role::Idle, 0)).expect("serialise"),
            from("192.168.1.42:51000"),
        );
        assert!(!discovery.peers()[0].reachable());
    }

    #[test]
    fn our_own_announcement_is_not_somebody_else() {
        let mut discovery = quiet();
        let mine = announcement("me", "me", Role::Driving, 9001);
        discovery.accept(
            &serde_json::to_vec(&mine).expect("serialise"),
            from("127.0.0.1:51000"),
        );
        assert!(
            discovery.peers().is_empty(),
            "a copy that lists itself offers to stream to itself"
        );
    }

    /// The window before v0.4.5 announced under its own name. A driver who
    /// updates one machine first still finds the other.
    #[test]
    fn the_name_the_window_used_before_is_still_heard() {
        let mut discovery = quiet();
        let mut older = announcement("them", "Kimi", Role::Driving, 9001);
        older.what = WHAT_WAS.to_string();
        discovery.accept(
            &serde_json::to_vec(&older).expect("serialise"),
            from("192.168.1.42:51000"),
        );
        assert_eq!(discovery.peers().len(), 1);
    }

    /// Anything else on the port, and any release that speaks a different
    /// shape, is ignored rather than half-read.
    #[test]
    fn a_datagram_that_is_not_ours_is_ignored() {
        let mut discovery = quiet();
        discovery.accept(b"hello?", from("192.168.1.9:5000"));
        discovery.accept(b"{\"what\":\"something-else\"}", from("192.168.1.9:5000"));

        let mut wrong_schema = announcement("them", "Kimi", Role::Driving, 9001);
        wrong_schema.schema = SCHEMA + 1;
        discovery.accept(
            &serde_json::to_vec(&wrong_schema).expect("serialise"),
            from("192.168.1.9:5000"),
        );

        assert!(discovery.peers().is_empty());
    }

    #[test]
    fn hearing_from_somebody_twice_keeps_one_entry() {
        let mut discovery = quiet();
        let first = announcement("them", "Kimi", Role::Driving, 9001);
        let mut renamed = first.clone();
        renamed.name = "Kimi Räikkönen".to_string();

        discovery.accept(
            &serde_json::to_vec(&first).expect("serialise"),
            from("192.168.1.42:51000"),
        );
        discovery.accept(
            &serde_json::to_vec(&renamed).expect("serialise"),
            from("192.168.1.42:51000"),
        );

        let peers = discovery.peers();
        assert_eq!(
            peers.len(),
            1,
            "an id is what identifies somebody, not a name"
        );
        assert_eq!(peers[0].name, "Kimi Räikkönen");
    }

    /// Drivers first: the list is read by somebody looking for a session to
    /// watch, and everybody else is noise until they are not.
    #[test]
    fn the_list_puts_drivers_first() {
        let mut discovery = quiet();
        // **Three people are three machines.** They shared one source address
        // and one listening port here, which cannot happen: only one process
        // on a machine can bind 9001. It passed while peers were keyed by an
        // id that is fresh per run, and stopped the moment they were keyed by
        // where a session is actually sent.
        for (id, name, role, at) in [
            ("c", "Zoe", Role::Idle, "192.168.1.42:51000"),
            ("b", "Ann", Role::Watching, "192.168.1.43:51000"),
            ("a", "Yuri", Role::Driving, "192.168.1.44:51000"),
        ] {
            discovery.accept(
                &serde_json::to_vec(&announcement(id, name, role, 9001)).expect("serialise"),
                from(at),
            );
        }
        let names: Vec<String> = discovery.peers().into_iter().map(|p| p.name).collect();
        assert_eq!(names, vec!["Yuri", "Ann", "Zoe"]);
    }

    /// **An announcement carries nothing about anybody's driving.** A machine
    /// with no business here should be able to read every packet on the group
    /// and learn a name, a role and a port.
    #[test]
    fn an_announcement_says_nothing_about_the_lap() {
        let text = serde_json::to_string(&announcement("them", "Kimi", Role::Driving, 9001))
            .expect("serialise");
        for secret in ["speed", "lap_time", "tyre", "fuel", "advice", "brake"] {
            assert!(
                !text.contains(secret),
                "an announcement carried {secret}: {text}"
            );
        }
    }

    /// The one test that uses a real socket: a group, two copies, and one of
    /// them finding the other.
    ///
    /// Multicast needs a route, and a machine in a container may not have one —
    /// so a failure to join is skipped rather than failed. What must not happen
    /// is joining and then not hearing.
    #[test]
    fn two_copies_on_one_machine_find_each_other() {
        let (mut driver, mut watcher) = match (Discovery::open(), Discovery::open()) {
            (Ok(one), Ok(two)) => (one, two),
            // No multicast here. Typing an address still works, which is the
            // path this only ever shortens.
            _ => return,
        };

        let mut mine = announcement(driver.id(), "Kimi", Role::Driving, 9001);
        mine.id = driver.id().to_string();

        for _ in 0..40 {
            driver.poll(Some(&mine));
            watcher.poll(None);
            if !watcher.peers().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
            // `poll` only announces every couple of seconds; the loop above
            // would otherwise wait one out.
            driver.last_announced = None;
        }

        let found = watcher.peers();
        assert_eq!(found.len(), 1, "the driver announced and was not found");
        assert_eq!(found[0].name, "Kimi");
        assert_eq!(found[0].reachable_at.port(), 9001);
    }

    #[test]
    fn a_name_as_long_as_the_datagram_is_cut() {
        let mut discovery = quiet();
        let (heard, from) = heard_from("one", &"é".repeat(800), 9001, "192.168.1.20:41000");
        discovery.accept(&heard, from);
        assert_eq!(
            discovery.peers()[0].name.len(),
            crate::broadcast::LONGEST_NAME
        );
    }
}
