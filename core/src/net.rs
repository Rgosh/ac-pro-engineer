//! Where a blocking HTTP request is allowed to run.
//!
//! `reqwest::blocking` builds a private tokio runtime and drops it while
//! constructing a client. Dropping a runtime from a thread that is already
//! inside one panics — *"Cannot drop a runtime in a context where blocking is
//! not allowed"* — and takes the application with it.
//!
//! That is not a theoretical hazard. Pressing `[B]` on the launcher's overlay
//! card called [`crate::overlay::bridge_update::latest_published`] straight
//! from the terminal's key handler, which ran inside `#[tokio::main]`, and the
//! application died before drawing another frame. Every other blocking request
//! in this crate happened to be made from a `thread::spawn`, which is why only
//! this one key crashed.
//!
//! A plain OS thread carries no runtime context, so running the request on one
//! is correct wherever the caller happens to be. One thread spawn against a
//! network round trip is not a cost worth reasoning about, and it means a
//! future caller cannot reintroduce the crash by calling from the wrong place.
//!
//! **Every blocking request in this crate goes through here**, except the
//! updater's two — those are the first thing inside a `thread::spawn` of their
//! own, and are long closures reporting progress and writing files rather than
//! one request that returns a value. A new one belongs here unless it is
//! demonstrably already on a fresh thread.

use std::io::Read;
use std::thread;

/// Run `work` on a thread that is not inside any async runtime, and hand back
/// what it returned.
///
/// Scoped, so `work` may borrow — the caller blocks until it finishes either
/// way. A panic inside `work` is resumed on this thread rather than swallowed,
/// so the failure looks exactly as it would have without the hop.
pub fn off_runtime<T, F>(work: F) -> T
where
    F: FnOnce() -> T + Send,
    T: Send,
{
    match thread::scope(|scope| scope.spawn(work).join()) {
        Ok(value) => value,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

/// Read a body to its end, refusing one longer than `cap` bytes.
///
/// **A timeout is not a limit on size.** Most of what this crate asks is a
/// stranger's server off the lobby's list, and one that streams for as long as
/// it is allowed to would fill this machine's memory inside the few seconds it
/// is given. Refused rather than cut short: half a list reads as a whole one.
pub fn read_capped(body: impl Read, cap: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    // One past the cap, so a body of exactly `cap` is told from a longer one.
    body.take(cap.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|why| format!("the answer broke off: {why}"))?;
    if bytes.len() as u64 > cap {
        return Err(format!("the answer is longer than {cap} bytes"));
    }
    Ok(bytes)
}

/// [`read_capped`], as text. A byte-order mark is taken off, as reqwest's own
/// `text()` does — some servers write one and no JSON reader accepts it.
pub fn text_capped(body: impl Read, cap: u64) -> Result<String, String> {
    let bytes = read_capped(body, cap)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

/// A server on this machine for tests that need one to answer.
#[cfg(test)]
pub(crate) mod testing {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpListener};

    /// Answer every request with `body` for as long as the tests run, and say
    /// where. No length is given, as a server that means to flood would not.
    pub(crate) fn serve(body: Vec<u8>) -> String {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
                let _ = stream.write_all(&body);
            }
        });
        format!("http://{address}")
    }

    /// The port in what [`serve`] gave back.
    pub(crate) fn port(url: &str) -> u16 {
        url.rsplit(':')
            .next()
            .and_then(|port| port.parse().ok())
            .expect("a port")
    }

    /// `json`, still valid, and longer than `cap`: only a limit refuses it.
    pub(crate) fn padded(json: &str, cap: u64) -> Vec<u8> {
        let mut body = json.as_bytes().to_vec();
        body.resize(cap as usize + 1, b' ');
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_hands_back_what_the_work_returned() {
        assert_eq!(off_runtime(|| 2 + 2), 4);
    }

    /// It has to be able to borrow, or every caller has to clone its arguments
    /// to make a request with them.
    #[test]
    fn the_work_can_borrow_from_the_caller() {
        let url = String::from("https://example.invalid/releases");
        let length = off_runtime(|| url.len());
        assert_eq!(length, url.len());
    }

    #[test]
    fn a_body_is_read_up_to_its_limit_and_refused_past_it() {
        assert_eq!(read_capped(&b"1234"[..], 4), Ok(b"1234".to_vec()));
        assert!(read_capped(&b"12345"[..], 4).is_err());
        // One that never ends is given up on rather than read for ever.
        assert!(read_capped(std::io::repeat(b' '), 1 << 20).is_err());
        assert_eq!(
            text_capped("\u{feff}{}".as_bytes(), 16).as_deref(),
            Ok("{}")
        );
    }

    /// The crash this exists to prevent, reproduced without a network: simply
    /// *building* a blocking client is what drops the private runtime, so this
    /// test panics on the direct call and passes through the hop.
    #[test]
    fn a_blocking_client_can_be_built_from_inside_an_async_runtime() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("build a runtime");

        let built = runtime.block_on(async {
            off_runtime(|| reqwest::blocking::Client::builder().build().is_ok())
        });

        assert!(
            built,
            "the client built, and dropping its runtime did not panic"
        );
    }
}
