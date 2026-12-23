//! Where the pages live, and what turns laps into them.
//!
//! **One file per session**, in `journal/` beside the settings. It is the shape
//! that makes the promises cheap to keep: a page that is damaged is one page,
//! two copies of the program write two different files and never the same one,
//! and deleting a session is deleting a file.
//!
//! # The order
//!
//! Each file's name starts with a number one higher than the highest there was
//! when the session began, and that is the order the sessions were driven in.
//! Not the date: a machine whose clock was set back, or whose battery died
//! and woke up in 1970, would otherwise file tonight before last year — and
//! drop it first when the journal is full.
//!
//! # What is dropped
//!
//! [`MAX_SESSIONS`] are kept — a session a day is more than a year and a half
//! of them. Past that **the oldest goes first**, by that number, and nothing
//! else is weighed: a rule a driver can say in one sentence is one they can
//! rely on.
//!
//! # Two copies at once
//!
//! The window and the terminal open together are both reading the same game,
//! and both write down the same drive. Neither can see that while it is
//! writing, so it is settled where the pages are read: two pages of one car at
//! one circuit, at the same time, with the same lap times in them are one
//! session — see [`same_drive`] — and the fuller one is shown.

use super::{MAX_FINDINGS, Place, Session, Stamp, VERSION, Whose, summarise};
use crate::analyzer::LapData;
use crate::engineer::Recommendation;
use crate::followup::Said;
use crate::games::Capabilities;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// How many sessions are kept.
pub const MAX_SESSIONS: usize = 600;

/// Larger than any page this program writes, and small enough that a folder
/// of them cannot fill memory.
const MAX_BYTES: u64 = 256 * 1024;

/// A pause this long between two laps is two sessions, even in one car at one
/// circuit with the program left open: dinner is not part of a stint.
const NEW_SESSION_AFTER_S: i64 = 60 * 60;

/// How long a half-written file is left before it is somebody's crash rather
/// than another copy's write in progress.
const ABANDONED: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// One session, and the file or files it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub session: Session,
    /// The file's own name; what [`Store::delete`] takes.
    pub file: String,
    /// The other copy's pages of this same drive. Deleted with it, or it would
    /// come back as itself.
    twins: Vec<String>,
}

/// Everything kept, newest first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Journal {
    pub entries: Vec<Entry>,
    /// Pages that would not open. Left where they are — one brace short is a
    /// file somebody can mend — and counted, so the screen can say so.
    pub damaged: usize,
    /// Pages a newer version of this program wrote.
    pub newer: usize,
}

impl Journal {
    /// Every car and circuit in it, the most recently driven first, and how
    /// many sessions each has.
    pub fn places(&self) -> Vec<(Place, usize)> {
        let mut found: Vec<(Place, usize)> = Vec::new();
        for entry in &self.entries {
            let place = entry.session.place();
            match found.iter_mut().find(|(there, _)| *there == place) {
                Some((_, count)) => *count += 1,
                None => found.push((place, 1)),
            }
        }
        found
    }

    /// The sessions of one place, oldest first — the way a trend is read.
    pub fn at(&self, place: &Place) -> Vec<&Session> {
        self.entries
            .iter()
            .rev()
            .map(|entry| &entry.session)
            .filter(|session| {
                session.game == place.game
                    && session.car == place.car
                    && session.circuit == place.circuit
                    && session.layout == place.layout
            })
            .collect()
    }

    /// Made from sessions already in hand, oldest first — for the tests and
    /// for a picture of a screen.
    pub fn of(sessions: Vec<Session>) -> Self {
        let mut entries: Vec<Entry> = sessions
            .into_iter()
            .enumerate()
            .map(|(at, mut session)| {
                session.seq = at as u64 + 1;
                Entry {
                    file: file_name(session.seq, at as u64),
                    session,
                    twins: Vec::new(),
                }
            })
            .collect();
        entries.reverse();
        Self {
            entries,
            ..Default::default()
        }
    }
}

/// The folder the pages are in.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

impl Store {
    pub fn new() -> Self {
        Self::in_dir(crate::config::app_dir())
    }

    /// For the tests, and for anything that keeps its data somewhere else.
    pub fn in_dir(data_dir: PathBuf) -> Self {
        Self {
            dir: data_dir.join("journal"),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Every page's name, newest first. Anything in the folder that is not one
    /// of ours is not ours to read, to count or to delete.
    fn names(&self) -> Vec<(u64, String)> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut found: Vec<(u64, String)> = entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                Some((seq_of(&name)?, name))
            })
            .collect();
        found.sort_by(|a, b| b.cmp(a));
        found
    }

    /// Read everything. It opens every file, so it belongs off the thread
    /// that draws.
    pub fn read(&self) -> Journal {
        let mut journal = Journal::default();
        let mut found = Vec::new();
        for (seq, file) in self.names().into_iter().take(MAX_SESSIONS * 2) {
            match read_page(&self.dir.join(&file)) {
                Ok(mut session) => {
                    session.seq = seq;
                    found.push(Entry {
                        session,
                        file,
                        twins: Vec::new(),
                    });
                }
                Err(Unreadable::Newer) => journal.newer += 1,
                Err(Unreadable::Damaged) => journal.damaged += 1,
                Err(Unreadable::Gone) => {}
            }
        }
        journal.entries = without_twins(found);
        journal
    }

    /// Delete one session, and the other copy's page of it.
    pub fn delete(&self, entry: &Entry) -> std::io::Result<()> {
        for name in std::iter::once(&entry.file).chain(&entry.twins) {
            // A name this module gave out — and still the one place a string
            // becomes a path that is about to be deleted.
            if seq_of(name).is_none() {
                return Err(std::io::Error::other(format!("{name} is not a session")));
            }
            remove(&self.dir.join(name))?;
        }
        Ok(())
    }

    /// Delete every session, readable or not. Says how many went.
    pub fn delete_all(&self) -> std::io::Result<usize> {
        let names = self.names();
        for (_, name) in &names {
            remove(&self.dir.join(name))?;
        }
        Ok(names.len())
    }

    /// The number the next session gets.
    fn next_seq(&self) -> u64 {
        self.names()
            .first()
            .map_or(1, |(seq, _)| seq.saturating_add(1).min(LAST_SEQ))
    }

    /// Drop the oldest past [`MAX_SESSIONS`], and what a crash left behind.
    fn prune(&self) {
        for (_, name) in self.names().iter().skip(MAX_SESSIONS) {
            // Another copy may have dropped it first.
            let _ = remove(&self.dir.join(name));
        }
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let abandoned = || {
                entry
                    .metadata()
                    .and_then(|about| about.modified())
                    .ok()
                    .and_then(|at| at.elapsed().ok())
                    .is_some_and(|age| age > ABANDONED)
            };
            if name.starts_with('.') && name.ends_with(".tmp") && abandoned() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    fn write(&self, file: &str, session: &Session) -> std::io::Result<()> {
        let text = serde_json::to_vec(session)?;
        crate::atomic_file::write_atomic(&self.dir.join(file), &text)
    }
}

/// Already gone is gone: two copies of the program can be asked to delete the
/// same thing.
fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(()),
        answer => answer,
    }
}

enum Unreadable {
    Damaged,
    Newer,
    Gone,
}

fn read_page(path: &Path) -> Result<Session, Unreadable> {
    use std::io::Read as _;
    let file = std::fs::File::open(path).map_err(|why| match why.kind() {
        std::io::ErrorKind::NotFound => Unreadable::Gone,
        _ => Unreadable::Damaged,
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Unreadable::Damaged)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Unreadable::Damaged);
    }

    /// The version alone, asked first: a newer page may not have the shape of
    /// this build's, and that is not damage.
    #[derive(serde::Deserialize)]
    struct Header {
        #[serde(default)]
        version: u32,
    }
    let header: Header = serde_json::from_slice(&bytes).map_err(|_| Unreadable::Damaged)?;
    if header.version > VERSION {
        return Err(Unreadable::Newer);
    }
    let mut session: Session = serde_json::from_slice(&bytes).map_err(|_| Unreadable::Damaged)?;
    session.tidy();
    if session.car.trim().is_empty() || session.circuit.trim().is_empty() {
        return Err(Unreadable::Damaged);
    }
    Ok(session)
}

/// The highest number ten digits hold.
const LAST_SEQ: u64 = 9_999_999_999;

/// `0000000042-9f86d081884c7d65.json`: the order, and something no other copy
/// of the program will have picked.
fn file_name(seq: u64, id: u64) -> String {
    format!("{seq:010}-{id:016x}.json")
}

/// The number in a page's name, or `None` for a file that is not a page.
fn seq_of(name: &str) -> Option<u64> {
    let (seq, id) = name.strip_suffix(".json")?.split_once('-')?;
    let ours = seq.len() == 10
        && id.len() == 16
        && seq.bytes().all(|b| b.is_ascii_digit())
        && id.bytes().all(|b| b.is_ascii_hexdigit());
    ours.then(|| seq.parse().ok()).flatten()
}

/// Something two copies started in the same second will not both pick.
fn fresh_id() -> u64 {
    static NTH: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos() as u64)
        .unwrap_or(0);
    let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
    for part in [
        nanos,
        std::process::id() as u64,
        NTH.fetch_add(1, Ordering::Relaxed) as u64,
    ] {
        for byte in part.to_le_bytes() {
            digest ^= byte as u64;
            digest = digest.wrapping_mul(0x100_0000_01b3);
        }
    }
    digest
}

/// Whether two pages are one drive, written down by two copies.
///
/// The same car at the same place, at the same time, and at least half of the
/// shorter page's laps on the longer one to the thousandth. The time alone
/// would not do: a clock set back an hour puts two evenings on top of each
/// other, and they are still two evenings.
fn same_drive(a: &Session, b: &Session) -> bool {
    let overlap = a.started.unix <= b.ended.unix && b.started.unix <= a.ended.unix;
    if !overlap
        || a.game != b.game
        || a.car != b.car
        || a.circuit != b.circuit
        || a.layout != b.layout
    {
        return false;
    }
    let (short, long) = if a.times.len() <= b.times.len() {
        (a, b)
    } else {
        (b, a)
    };
    let mut left: Vec<i32> = long.times.iter().map(|lap| lap.ms).collect();
    let shared = short
        .times
        .iter()
        .filter(|lap| {
            left.iter()
                .position(|ms| *ms == lap.ms)
                .map(|at| left.swap_remove(at))
                .is_some()
        })
        .count();
    shared > 0 && shared * 2 >= short.times.len()
}

/// One entry per drive, keeping the page with more laps on it.
fn without_twins(found: Vec<Entry>) -> Vec<Entry> {
    let mut kept: Vec<Entry> = Vec::with_capacity(found.len());
    for mut entry in found {
        match kept
            .iter_mut()
            .find(|there| same_drive(&there.session, &entry.session))
        {
            Some(there) => {
                // The place in the order is the one already taken; only what
                // the page says is swapped for the fuller one.
                if entry.session.laps > there.session.laps {
                    entry.session.seq = there.session.seq;
                    std::mem::swap(there, &mut entry);
                }
                there.twins.push(entry.file);
                there.twins.append(&mut entry.twins);
            }
            None => kept.push(entry),
        }
    }
    kept
}

/// A finished lap, and what a front end knows about it.
pub struct Drive<'a> {
    pub whose: Whose,
    /// The game's id — `registry::Game::id`.
    pub game: &'a str,
    pub car: &'a str,
    pub circuit: &'a str,
    pub layout: &'a str,
    pub measured: Capabilities,
    /// The analyser's list, the lap just finished last.
    pub laps: &'a [LapData],
    /// What the engineer was saying as it finished.
    pub findings: &'a [Recommendation],
}

/// The session being written now.
struct Current {
    place: Place,
    file: String,
    /// Where it begins in the caller's list, which can hold laps from before.
    from: usize,
    /// How long that list was last time.
    seen: usize,
    started: Stamp,
    last: Stamp,
    written: bool,
    /// How many laps finished while each finding was being said.
    said: Vec<(Said, usize)>,
    finished: usize,
}

/// Turns laps into pages, a lap at a time.
///
/// **There is no end of a session to wait for.** It ends when somebody closes
/// the window, switches the machine off or crashes, and a program is told
/// about none of the three. So the whole page is written again as each lap
/// finishes, through [`crate::atomic_file`], and the most a crash costs is the
/// lap that was being driven.
pub struct Keeper {
    store: Store,
    now: Option<Current>,
}

impl Default for Keeper {
    fn default() -> Self {
        Self::new(Store::new())
    }
}

impl Keeper {
    pub fn new(store: Store) -> Self {
        Self { store, now: None }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The next lap starts a new page.
    pub fn close(&mut self) {
        self.now = None;
    }

    /// Take in a lap that has just finished, and write the page.
    ///
    /// Says whether anything was written. Nothing is for anybody but this
    /// driver, and nothing is before a lap has a time.
    pub fn lap_finished(&mut self, drive: &Drive<'_>, now: Stamp) -> std::io::Result<bool> {
        if drive.whose != Whose::Driver {
            self.close();
            return Ok(false);
        }
        let place = Place {
            game: drive.game.trim().to_string(),
            car: drive.car.trim().to_string(),
            circuit: drive.circuit.trim().to_string(),
            layout: drive.layout.trim().to_string(),
        };
        let Some(newest) = drive.laps.last() else {
            return Ok(false);
        };
        // A dash is what a front end shows for a name it was not given.
        if [&place.car, &place.circuit]
            .iter()
            .any(|name| matches!(name.as_str(), "" | "-"))
        {
            return Ok(false);
        }

        let goes_on = self.now.as_ref().is_some_and(|current| {
            current.place == place
                && drive.laps.len() > current.from
                && drive.laps.len() >= current.seen
                // The clock going back is not a pause.
                && now.unix.saturating_sub(current.last.unix) < NEW_SESSION_AFTER_S
                // **Deleted while it was being driven**, here or in the other
                // copy: what was deleted stays deleted, and the page begins
                // again from this lap.
                && (!current.written || self.store.dir.join(&current.file).exists())
        });
        if !goes_on {
            self.now = Some(Current {
                place: place.clone(),
                file: file_name(self.store.next_seq(), fresh_id()),
                from: drive.laps.len() - 1,
                seen: 0,
                started: now.before(newest.lap_time_ms.max(0) as i64),
                last: now,
                written: false,
                said: Vec::new(),
                finished: 0,
            });
        }
        let Some(current) = self.now.as_mut() else {
            return Ok(false);
        };
        current.seen = drive.laps.len();
        current.last = now;
        current.finished += 1;
        current.hear(drive.findings);

        let Some(mut session) = summarise(&place, &drive.laps[current.from..], drive.measured)
        else {
            return Ok(false);
        };
        session.started = current.started;
        // Never before it began, whatever the clock did meanwhile.
        session.ended = Stamp {
            unix: now.unix.max(current.started.unix),
            ..now
        };
        session.findings = current.stood();
        session.tidy();
        self.store.write(&current.file, &session)?;
        if !current.written {
            current.written = true;
            self.store.prune();
        }
        Ok(true)
    }
}

impl Current {
    fn hear(&mut self, findings: &[Recommendation]) {
        // The coach's lesson for the next lap is not a finding about the car
        // or the session; the corners on the page are where that belongs.
        let findings: Vec<Recommendation> = findings
            .iter()
            .filter(|said| said.category != crate::coach::Focus::CATEGORY)
            .cloned()
            .collect();
        for mut said in crate::followup::worst_of(&findings) {
            // Named in English whatever the screens are in, so a session in
            // one language and a session in the other are about one thing.
            if let Some(english) = crate::i18n::english_of(&said.component) {
                said.component = english.to_string();
            }
            match self
                .said
                .iter_mut()
                .find(|(there, _)| there.same_thing_as(&said))
            {
                Some((there, laps)) => {
                    *there = said;
                    *laps += 1;
                }
                None => self.said.push((said, 1)),
            }
        }
    }

    /// The findings that stood: still being said as at least half of the laps
    /// finished. A tyre that was cold on the first lap is not what a session
    /// is remembered by.
    fn stood(&self) -> Vec<Said> {
        let mut stood: Vec<Said> = self
            .said
            .iter()
            .filter(|(_, laps)| laps * 2 >= self.finished)
            .map(|(said, _)| said.clone())
            .collect();
        stood.sort_by(|a, b| {
            b.severity
                .partial_cmp(&a.severity)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        stood.truncate(MAX_FINDINGS);
        stood
    }
}

#[cfg(test)]
mod tests;
