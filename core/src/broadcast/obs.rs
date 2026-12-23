//! The engineer on a stream: a page for OBS's browser source.
//!
//! ```text
//! http://127.0.0.1:7878/
//! ```
//!
//! **Every stream with the engineer on it shows the engineer.** A streamer
//! adds one browser source in OBS — the address above, transparent — and
//! their viewers see what the engineer says on the radio as a subtitle, with
//! the speed, the gear and the delta beside it, and the program's name in
//! the corner. Nothing is sent anywhere: the page is served by this program
//! on this machine, to OBS on this machine.
//!
//! **A sink like any other** ([`super::Sink`]): the tick hands over the frame
//! and never waits. The frame is kept as the same JSON the UDP sink sends;
//! a thread of its own answers OBS's requests — the page once, the frame a
//! few times a second — and the tick never sees a socket.
//!
//! Only the loopback address is bound: a page that showed a driver's
//! telemetry to anybody on the network who guessed the port is not a page
//! anybody asked for. And only a request *for* this machine is answered: a
//! web page open in the driver's browser can point a name of its own at
//! 127.0.0.1 and read the answer as its own, but the browser still says that
//! name in `Host` — see [`asked_for_here`].

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::Sink;
use crate::overlay::frame::OverlayFrame;

/// Where OBS finds the page unless told otherwise.
pub const DEFAULT_PORT: u16 = 7878;

/// The page OBS draws. Transparent, so only the subtitle and the chip are
/// over the stream; it asks for the frame five times a second.
const PAGE: &str = include_str!("obs.html");

/// Serves the stream overlay and keeps the newest frame for it.
/// The parts of the page that can be left out, by the name the address uses
/// for each: `?hide=speed,gear`.
pub const PARTS: [&str; 4] = ["radio", "speed", "gear", "delta"];

/// The page's address on this machine, leaving out `hide`.
pub fn address(port: u16, hide: &[String]) -> String {
    let hide: Vec<&str> = PARTS
        .iter()
        .copied()
        .filter(|part| hide.iter().any(|h| h == part))
        .collect();
    match hide.is_empty() {
        true => format!("http://127.0.0.1:{port}/"),
        false => format!("http://127.0.0.1:{port}/?hide={}", hide.join(",")),
    }
}

pub struct ObsSink {
    latest: Arc<Mutex<Vec<u8>>>,
    stop: Arc<AtomicBool>,
    address: SocketAddr,
    game: String,
    driver: String,
}

impl ObsSink {
    /// Listen on the loopback address at `port`.
    pub fn start(port: u16, game: &str, driver: &str) -> std::io::Result<ObsSink> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let address = listener.local_addr()?;
        let latest = Arc::new(Mutex::new(b"{}".to_vec()));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopped) = (Arc::clone(&latest), Arc::clone(&stop));
        std::thread::Builder::new()
            .name("obs".to_string())
            .spawn(move || serve(&listener, address.ip(), &shared, &stopped))?;
        Ok(ObsSink {
            latest,
            stop,
            address,
            game: game.to_string(),
            driver: driver.to_string(),
        })
    }

    /// The address to give OBS.
    pub fn url(&self) -> String {
        format!("http://{}/", self.address)
    }
}

impl Sink for ObsSink {
    fn name(&self) -> &str {
        "obs"
    }

    fn publish(&mut self, frame: &OverlayFrame) -> std::io::Result<()> {
        let json = serde_json::to_vec(&super::udp::message(frame, &self.game, &self.driver))
            .map_err(std::io::Error::other)?;
        *self.latest.lock().unwrap_or_else(|p| p.into_inner()) = json;
        Ok(())
    }

    /// A viewer cannot tell ten frames a second from sixty, and the page asks
    /// five times a second.
    fn min_interval(&self) -> Duration {
        Duration::from_millis(100)
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // The accept loop is blocked on a connection; this is one.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(200));
    }
}

impl Drop for ObsSink {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// How long a client has to say what it wants, and to take the answer.
///
/// Two seconds: OBS asks at once, and a machine busy with the game can be slow
/// to — a request read too early was answered as if it were empty, and the
/// answer arrived before the question had been sent.
const PATIENCE: Duration = Duration::from_secs(2);

/// How many clients are answered at once. OBS is one or two.
const CLIENTS: usize = 16;

/// **Each client on a thread of its own.** One that connects and says nothing
/// — a browser opens such connections on speculation — held the only thread
/// for its whole two seconds, and the subtitle on the stream stood still.
fn serve(listener: &TcpListener, bound: IpAddr, latest: &Mutex<Vec<u8>>, stop: &AtomicBool) {
    let busy = AtomicUsize::new(0);
    let busy = &busy;
    std::thread::scope(|scope| {
        for stream in listener.incoming() {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let Ok(stream) = stream else { continue };
            if busy.load(Ordering::Relaxed) >= CLIENTS {
                continue;
            }
            busy.fetch_add(1, Ordering::Relaxed);
            let started = std::thread::Builder::new()
                .name("obs-client".to_string())
                .spawn_scoped(scope, move || {
                    answer(stream, bound, latest);
                    busy.fetch_sub(1, Ordering::Relaxed);
                });
            if started.is_err() {
                busy.fetch_sub(1, Ordering::Relaxed);
            }
        }
    });
}

/// **Read to the end of the request's head**, not one read's worth: a request
/// may arrive in pieces, and answering the first piece closes the connection
/// under the rest of it.
///
/// [`PATIENCE`] is for the whole of it. As a limit on each read alone, a byte
/// every second held the connection for hours.
fn read_head(stream: &mut TcpStream) -> Vec<u8> {
    let until = Instant::now() + PATIENCE;
    let mut request = Vec::with_capacity(512);
    let mut chunk = [0u8; 512];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") && request.len() < 8192 {
        let left = until.saturating_duration_since(Instant::now());
        // A zero timeout is an error, not "no wait".
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            break;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => request.extend_from_slice(chunk.get(..n).unwrap_or(&[])),
        }
    }
    request
}

/// Whether the request's `Host` is this machine: `localhost`, a loopback
/// address, or the address `bound` to. The port is not looked at — a forwarded
/// one is still this machine — and a request without a `Host` is refused, as
/// every browser sends one.
fn asked_for_here(head: &str, bound: IpAddr) -> bool {
    let mut hosts = head
        .lines()
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case("host"))
        .map(|(_, value)| value.trim());
    let (Some(host), None) = (hosts.next(), hosts.next()) else {
        return false;
    };
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    };
    name.eq_ignore_ascii_case("localhost")
        || name
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip == bound)
}

fn answer(mut stream: TcpStream, bound: IpAddr, latest: &Mutex<Vec<u8>>) {
    let _ = stream.set_write_timeout(Some(PATIENCE));
    let request = read_head(&mut stream);
    if request.is_empty() {
        return;
    }
    let head = String::from_utf8_lossy(&request);
    let path = head.split_whitespace().nth(1).unwrap_or("/");
    let path = path.split('?').next().unwrap_or("/");
    let (status, kind, body): (&str, &str, Vec<u8>) = match path {
        _ if !asked_for_here(&head, bound) => {
            ("403 Forbidden", "text/plain", b"not for you".to_vec())
        }
        "/" | "/index.html" => (
            "200 OK",
            "text/html; charset=utf-8",
            PAGE.as_bytes().to_vec(),
        ),
        "/frame.json" => (
            "200 OK",
            "application/json",
            latest.lock().unwrap_or_else(|p| p.into_inner()).clone(),
        ),
        _ => ("404 Not Found", "text/plain", b"not here".to_vec()),
    };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(&body);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_address_carries_what_is_left_out_in_a_fixed_order() {
        assert_eq!(address(9500, &[]), "http://127.0.0.1:9500/");
        let hide = vec![
            "gear".to_string(),
            "radio".to_string(),
            "nonsense".to_string(),
        ];
        assert_eq!(
            address(9500, &hide),
            "http://127.0.0.1:9500/?hide=radio,gear"
        );
    }

    #[test]
    fn every_part_the_address_names_is_on_the_page() {
        for part in PARTS {
            assert!(PAGE.contains(&format!("data-part=\"{part}\"")), "{part}");
        }
    }
    use crate::overlay::frame::flags;

    fn get(address: &str, path: &str) -> String {
        get_as(address, path, address)
    }

    fn get_as(address: &str, path: &str, host: &str) -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        out
    }

    /// **OBS gets the page and then the frame**, and the frame carries what
    /// the engineer is saying.
    #[test]
    fn obs_gets_the_page_and_the_line() {
        let mut sink = ObsSink::start(0, "assetto_corsa", "Rgosh").unwrap();
        let address = sink.address.to_string();
        let page = get(&address, "/");
        assert!(page.starts_with("HTTP/1.1 200 OK"));
        assert!(page.contains("frame.json"), "the page asks for the frame");

        let mut frame = OverlayFrame::empty();
        frame.speed_kmh = 212.0;
        frame.set_flag(flags::CONNECTED, true);
        frame.set_radio(Some(("Box this lap.", "fuel 1.2 laps", true)));
        sink.publish(&frame).unwrap();
        let json = get(&address, "/frame.json?t=1");
        assert!(json.contains("\"said\":\"Box this lap.\""), "{json}");
        assert!(json.contains("\"critical\":true"), "{json}");

        assert!(get(&address, "/anything-else").starts_with("HTTP/1.1 404"));
        sink.shutdown();
    }

    /// **A page on the internet cannot read the telemetry** by pointing its own
    /// name at this machine: the browser still says whose page it is.
    #[test]
    fn a_request_under_another_name_is_refused() {
        let sink = ObsSink::start(0, "g", "d").unwrap();
        let address = sink.address.to_string();
        let port = sink.address.port();
        for host in [
            "evil.example",
            "localhost.evil.example",
            "127.0.0.1.evil.example",
        ] {
            for path in ["/frame.json", "/"] {
                let said = get_as(&address, path, &format!("{host}:{port}"));
                assert!(said.starts_with("HTTP/1.1 403"), "{host}: {said}");
            }
        }
        for host in ["localhost", "LOCALHOST:7878", "127.0.0.1", "[::1]:7878"] {
            let said = get_as(&address, "/frame.json", host);
            assert!(said.starts_with("HTTP/1.1 200"), "{host}: {said}");
        }
    }

    #[test]
    fn the_host_is_this_machine_or_the_address_bound() {
        let bound: IpAddr = "192.168.1.20".parse().unwrap();
        let here = |head: &str| asked_for_here(head, bound);
        assert!(here("GET / HTTP/1.1\r\nhost: 192.168.1.20:7878\r\n\r\n"));
        assert!(!here("GET / HTTP/1.1\r\nHost: 192.168.1.21:7878\r\n\r\n"));
        assert!(!here("GET / HTTP/1.1\r\n\r\n"), "no host at all");
        assert!(
            !here("GET / HTTP/1.1\r\nHost: localhost\r\nHost: evil\r\n\r\n"),
            "two hosts"
        );
        assert!(
            !here("GET / HTTP/1.1\r\n\r\nHost: localhost"),
            "a host in the body is not one"
        );
    }

    /// One client that never finishes asking does not hold up OBS, and is let
    /// go of even when it keeps sending a little.
    #[test]
    fn a_client_that_says_nothing_holds_nobody_up() {
        let sink = ObsSink::start(0, "g", "d").unwrap();
        let address = sink.address.to_string();
        let _silent = [(); 3].map(|()| TcpStream::connect(&address).unwrap());
        let asked = Instant::now();
        assert!(get(&address, "/frame.json").starts_with("HTTP/1.1 200"));
        assert!(asked.elapsed() < PATIENCE / 2, "{:?}", asked.elapsed());

        let mut slow = TcpStream::connect(&address).unwrap();
        let mut trickle = slow.try_clone().unwrap();
        std::thread::spawn(move || {
            while trickle.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let started = Instant::now();
        slow.set_read_timeout(Some(PATIENCE * 4)).unwrap();
        let _ = slow.read_to_end(&mut Vec::new());
        assert!(started.elapsed() < PATIENCE * 3, "{:?}", started.elapsed());
    }

    /// Nobody on the network can read a driver's telemetry off this.
    #[test]
    fn only_this_machine_can_reach_it() {
        let sink = ObsSink::start(0, "g", "d").unwrap();
        assert!(sink.address.ip().is_loopback());
        assert!(sink.url().starts_with("http://127.0.0.1:"));
    }
}
