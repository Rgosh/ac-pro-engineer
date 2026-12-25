//! Knowing which `shm-bridge.exe` is in play, and whether it is old enough to
//! break the overlay.
//!
//! On Linux the application publishes [`OverlayFrame`] into a plain file under
//! `/dev/shm`, and `shm-bridge.exe` — a Windows binary running inside the Proton
//! prefix — wraps that file in the Win32 named mapping CSP can open. Three
//! pieces have to agree about the frame: this application, the panel, and the
//! bridge. The first two are checked already; this is the third, and it was the
//! one that could not be checked at all.
//!
//! The symptom of a bridge built before the frame grew is not an error. CSP
//! refuses to open a mapping smaller than the struct the panel declares, so the
//! panel says "waiting for Pro Engineer" while `/dev/shm` holds the file, at
//! the right size, with the application running. Two evenings went to that.
//!
//! Two ways to ask, because neither works on its own:
//!
//! * a **running** bridge writes [`BRIDGE_INFO_FILE`] next to the mappings, so
//!   [`status`] can name the version currently serving the game;
//! * a bridge sitting on disk and **not** running is read with
//!   [`version_in_executable`], which scans the file for a marker the bridge
//!   compiles into itself. The application cannot run a Windows binary to ask
//!   it, and this is the only answer that does not require Wine.
//!
//! None of this exists on Windows: there the application creates the named
//! mapping itself and no bridge is involved. [`status`] says so rather than
//! reporting a missing component.

use crate::overlay::frame::{OVERLAY_MMF_NAME, OverlayFrame};
use std::path::{Path, PathBuf};

/// Shape of [`BRIDGE_INFO_FILE`]'s contents.
///
/// **Taken from the bridge rather than restated here.** These four constants
/// used to be written down twice — once in this file and once in the bridge's
/// own source, with a comment on each saying "must match". They agreed
/// because somebody remembered. The bridge is its own crate now, so the
/// agreement is a `use` and cannot rot.
pub const BRIDGE_PROTOCOL: u32 = wineshm::announce::FORMAT;

/// What a running bridge calls itself, in `/dev/shm`.
pub const BRIDGE_INFO_FILE: &str = wineshm::announce::FILE;

/// Filename of the bridge as it is built and shipped.
pub const BRIDGE_EXE: &str = "wineshm.exe";

/// The bridge version this build was compiled against.
///
/// **It is no longer this application's version, and that is the change.**
/// The bridge used to be a crate in this workspace, so the two numbers moved
/// together and "is the bridge current" was "does it say what I say". It is
/// its own project now, on its own release cycle, and a driver whose bridge
/// reads 0.1.0 beside an application reading 0.5.0 has a matched pair.
///
/// Taken from the library this links, which is built from the same tag as the
/// `.exe` it is asking about.
pub const BRIDGE_VERSION: &str = wineshm::VERSION;

/// The prefix the bridge compiles into its own binary, ahead of its version.
pub const VERSION_MARKER_PREFIX: &str = wineshm::VERSION_MARKER_PREFIX;

/// Every block this program needs out of the prefix, and how big each is.
///
/// Four that Assetto Corsa and Competizione publish, and one that runs the
/// other way — the application writes it and the in-game panel reads it, which
/// is the same mechanism with the arrow reversed and so costs one more entry
/// rather than a second bridge.
///
/// **The one list.** It is what the bridge is started with, what the note is
/// checked against, and what a diagnostic quotes.
pub fn pages() -> Vec<wineshm::Page> {
    let mut pages = wineshm::page::preset("assetto-corsa").unwrap_or_default();
    pages.push(wineshm::Page {
        name: super::frame::OVERLAY_MMF_NAME.to_string(),
        bytes: size_of::<super::frame::OverlayFrame>(),
    });
    pages
}

/// Whether this game's telemetry has to be carried out of its prefix at all.
///
/// Not for one that sends UDP: a game under Proton shares this machine's
/// network. Starting a bridge for it would hold Assetto Corsa's pages in
/// another game's prefix.
pub fn needed_for(app_id: u32) -> bool {
    cfg!(not(target_os = "windows")) && !crate::games::drafts::by_network(app_id)
}

/// The blocks to serve for the game with this Steam appid.
///
/// Assetto Corsa's list for Assetto Corsa and Competizione — they publish
/// under the same names — and rFactor 2's own for rFactor 2: the nine
/// sections its shared-memory plugin opens, at the sizes it opens them, and
/// no overlay page, because the in-game panel is a CSP app.
///
/// **All nine, though the engineer reads two.** The plugin opens every one at
/// startup and gives up at the first it cannot, silently; serving only
/// telemetry and scoring publishes nothing at all. And the sizes include the
/// eight-byte version block ahead of each struct — a section that much short
/// is the same silence. `wineshm`'s own `rfactor2` preset is one page of a
/// megabyte and gets both wrong, so the list is this program's until a
/// release of the bridge carries it.
pub fn pages_for(app_id: u32) -> Vec<wineshm::Page> {
    if app_id == crate::games::rfactor2::APP_ID {
        return crate::games::rfactor2::layout::pages::ALL
            .iter()
            .map(|&(name, bytes)| wineshm::Page {
                name: name.to_string(),
                bytes,
            })
            .collect();
    }
    // A game that sends to a port has no page for a bridge to hold.
    if crate::games::drafts::by_network(app_id) {
        return Vec::new();
    }
    // The games whose readers are drafts: their own pages, and nothing else.
    let drafted = crate::games::drafts::pages_of(app_id);
    if !drafted.is_empty() {
        return drafted
            .into_iter()
            .map(|(name, bytes)| wineshm::Page {
                name: name.to_string(),
                bytes,
            })
            .collect();
    }
    pages()
}

/// Whether this game shares Assetto Corsa's pages, rather than having its own.
#[cfg(unix)]
fn on_the_kunos_pages(app_id: u32) -> bool {
    app_id != crate::games::rfactor2::APP_ID
        && crate::games::drafts::pages_of(app_id).is_empty()
        && !crate::games::drafts::by_network(app_id)
}

/// The block that moves while the game for this appid is running.
#[cfg(unix)]
fn heartbeat_for(app_id: u32) -> Option<String> {
    // **None for rFactor 2: a quiet page there is a paused game.** rFactor 2
    // pauses itself when its window loses focus ("Pause If Focus Lost" is on
    // by default), and its telemetry stops with it. With a heartbeat, five
    // seconds of Alt+Tab blanked every page, every screen emptied, and coming
    // back filled them again — the overlay and the radio "turning on at
    // random". A game that has exited is noticed by its process going
    // instead: the front ends stop the bridge, which takes its pages with it.
    //
    // And none for a game nobody has recorded yet: which of its pages stops
    // when it is paused is one of the things a recording says.
    if !on_the_kunos_pages(app_id) {
        return None;
    }
    wineshm::page::preset_heartbeat("assetto-corsa").map(str::to_string)
}

/// Whether this set of pages may be left in the game's hands.
///
/// Only when every one of them is written by the *game*. A page this program
/// writes — the overlay frame the in-game panel reads — may have no other
/// handle on it, and handing over closes the last one and destroys the
/// section. See the note in [`dressed`].
///
/// A predicate rather than a constant `false`, because the day the overlay
/// page stops being published for a driver who does not use the panel, this
/// says so by itself instead of somebody remembering to.
#[cfg(unix)]
fn hands_over(pages: &[wineshm::Page]) -> bool {
    !pages.iter().any(written_by_us)
}

/// Whether this program is the one that fills a page.
#[cfg(unix)]
fn written_by_us(page: &wineshm::Page) -> bool {
    page.name == super::frame::OVERLAY_MMF_NAME
}

/// Where the mappings live on Linux. Wine sees it as `Z:\dev\shm\…`.
const SHM_DIR: &str = "/dev/shm";

/// What a running bridge says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeInfo {
    /// [`BRIDGE_PROTOCOL`] as the bridge understands it.
    pub protocol: u32,
    /// The bridge's crate version, e.g. `0.3.3`.
    pub version: String,
    /// How many bytes it sized the overlay mapping to. The number that
    /// actually decides whether CSP will open it.
    pub frame_bytes: usize,
    /// The mapping name it created for the overlay.
    pub mmf: String,
    /// The bridge's process id — a *Wine* pid, so it is a diagnostic to quote
    /// back at the user and never a liveness check.
    pub pid: u32,
}

impl BridgeInfo {
    /// Read what a running bridge published about itself.
    ///
    /// The bridge writes a note listing every block it is serving, its own
    /// version and its pid. What this program needs from it is narrower — the
    /// overlay mapping's name and size, because that is the number that
    /// decides whether CSP will open it — so the note is read by the crate
    /// that defines it and the interesting part is picked out here.
    ///
    /// `None` when the file is not a note, or is one from a format this build
    /// does not understand, or does not carry the overlay block at all: all
    /// three mean "a bridge that cannot serve this application", which is what
    /// the caller is asking about.
    pub fn parse(text: &str) -> Option<Self> {
        Self::parse_serving(text, super::frame::OVERLAY_MMF_NAME)
    }

    /// The same, for a bridge judged by another of its blocks.
    ///
    /// A bridge for rFactor 2 serves no overlay page — the in-game panel is
    /// Assetto Corsa's — so the block that says whether it can serve this
    /// program is the plugin's telemetry section, and its size is what decides
    /// whether the plugin opened it.
    pub fn parse_serving(text: &str, block: &str) -> Option<Self> {
        let note = wineshm::Note::parse(text)?;
        let (page, _) = note.pages.iter().find(|(page, _)| page.name == block)?;
        Some(Self {
            protocol: note.format,
            version: note.version,
            frame_bytes: page.bytes,
            mmf: page.name.clone(),
            pid: note.pid,
        })
    }
}

/// Why a bridge cannot serve this application's frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Complaint {
    /// The mapping is not the size of the struct the panel declares, so CSP
    /// will refuse to open it. This is the one that presents as silence.
    FrameBytes { found: usize, expected: usize },
    /// The note itself is in a shape this application cannot read.
    Protocol { found: u32, expected: u32 },
    /// The bridge is mapping some other block.
    MappingName { found: String, expected: String },
}

impl Complaint {
    /// One sentence, for a card that has one line to spend.
    pub fn describe(&self) -> String {
        match self {
            Self::FrameBytes { found, expected } => format!(
                "maps {found} bytes, this build's frame is {expected} — CSP will not open it"
            ),
            Self::Protocol { found, expected } => {
                format!("speaks bridge protocol {found}, this build expects {expected}")
            }
            Self::MappingName { found, expected } => {
                format!("maps {found}, this build publishes {expected}")
            }
        }
    }
}

/// What the application knows about the bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeStatus {
    /// Windows: the application makes the named mapping itself, and there is no
    /// bridge to be out of date.
    NotRequired,
    /// No bridge has announced itself. Either it was never started, or it was
    /// and has exited.
    NotRunning,
    /// No announcement, but AC's own pages are mapped — so *something* made
    /// them, and a bridge too old to announce itself is the likely answer.
    ///
    /// This is the state every release up to and including v0.3.3 leaves a
    /// Linux driver in, and it is worth its own case because the remedy is the
    /// opposite of [`Self::NotRunning`]'s. That one says "start the bridge";
    /// this one has a bridge running and still no overlay, because a bridge
    /// built before the overlay existed maps AC's four pages and nothing else.
    /// Told to start it, the driver starts the same one again.
    Unannounced,
    /// A note is there but cannot be read.
    Unreadable(String),
    /// A note is there, and nothing has touched it for long enough that the
    /// bridge behind it is gone.
    ///
    /// **The state that used to read as health.** A bridge killed rather than
    /// closed leaves its note and its pages exactly as they were, so this used
    /// to come back [`Self::Current`] — and the pages beside it hold a session
    /// that ended whenever the process died. Every number in them is real and
    /// none of it is now, which is this project's worst class of fault: a
    /// Huracán at Spa reported as a Ferrari at Monza with the speed correct.
    ///
    /// The bridge touches its note every couple of seconds now, so its age is
    /// a pulse — see `wineshm::liveness`.
    Abandoned(Box<BridgeInfo>),
    /// Running, and it cannot serve this build's frames.
    Incompatible {
        info: Box<BridgeInfo>,
        complaint: Complaint,
    },
    /// Running and compatible, but built from a different release than this
    /// application. Nothing is broken; it is worth saying before something is.
    Behind {
        info: Box<BridgeInfo>,
        expected_version: String,
    },
    /// Running, compatible, same release.
    Current(Box<BridgeInfo>),
}

impl BridgeStatus {
    /// Whether the overlay can work as things stand.
    ///
    /// [`Self::Behind`] is fine: a bridge from another release that maps the
    /// right number of bytes under the right name serves frames correctly.
    pub fn is_workable(&self) -> bool {
        matches!(
            self,
            Self::NotRequired | Self::Current(_) | Self::Behind { .. }
        )
    }

    /// The version currently serving the game, if one is.
    pub fn running_version(&self) -> Option<&str> {
        match self {
            Self::Current(info) | Self::Behind { info, .. } | Self::Incompatible { info, .. } => {
                Some(info.version.as_str())
            }
            _ => None,
        }
    }
}

/// Everything needed to start the bridge inside a game's Proton prefix.
///
/// The pieces rather than a `Command`, because the two front ends build
/// different ones — one of them `tokio`'s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    /// What to run.
    pub program: PathBuf,
    /// Its arguments, in order.
    pub args: Vec<String>,
    /// Environment to set for it.
    pub env: Vec<(String, String)>,
    /// What to make the working directory, when it matters.
    pub working_dir: Option<PathBuf>,
    /// How this was decided, for the log line and for the settings card.
    pub how: How,
}

/// Which of the three ways of reaching a Proton prefix this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// `AC_PROTON_PATH`, which the driver set themselves.
    Chosen,
    /// Steam's own Proton, found in the prefix it built.
    Steam,
    /// `protontricks-launch`, and hoping it is installed.
    Protontricks,
}

/// **Steam's own Proton first, and protontricks only if it cannot be found.**
///
/// The bridge has to run as a Windows process inside the game's prefix, and
/// for four releases the only way this offered was `protontricks-launch`.
/// That is a dependency, and on an immutable distribution — Bazzite,
/// Silverblue, the Steam Deck — it is one that usually arrives as a Flatpak.
/// A Flatpak has a `/dev/shm` of its own, so the bridge inside one creates
/// its pages in a tmpfs that exists only in that sandbox: it reports success,
/// and nothing outside can see a byte of it. Reported from Bazzite as
/// "running shm-bridge.exe does nothing", by somebody who then could not
/// install protontricks any other way without rebuilding their OS image.
///
/// Nothing needs to be installed. Steam already ships the Proton the game is
/// set to use and writes which one into the prefix it built, so the bridge
/// can be started with that directly — see [`crate::steam::proton_wine`].
///
/// `AC_PROTON_PATH` still wins where it is set: it is documented, somebody is
/// relying on it, and it takes the protontricks command line.
#[cfg(unix)]
pub fn how_to_start(app_id: u32, exe: &Path) -> Invocation {
    let chosen = std::env::var("AC_PROTON_PATH")
        .ok()
        .filter(|program| !program.is_empty());
    if let Some(program) = chosen {
        return dressed(
            app_id,
            wineshm::launch::Launch::Protontricks { app_id },
            PathBuf::from(program),
            exe,
            How::Chosen,
        );
    }

    // **Through Proton's own entry point, the way the game itself is
    // started.** This is not a preference: it was measured.
    //
    // Started with the `wine` inside Proton — which is what `how_to_launch`
    // answers — the bridge runs, reports nothing wrong, and publishes **no
    // pages at all**. Wine says why in passing: "Server is running with
    // WINEFSYNC but this process is not". The game was started through
    // `proton run`, which sets that environment up; a bare `wine` joins the
    // same prefix under different rules and cannot see the game's sections.
    //
    // The symptom is a game running, an engineer running, and no telemetry,
    // with nothing anywhere saying why — which is exactly how it was
    // reported. Started through `proton run` against the same live game, all
    // four `acpmf_*` pages appeared and `acpmf_static` read back the car that
    // was loaded.
    //
    // It is the same trap as the one that left the game itself untextured,
    // and it is written down in the launcher's plan in as many words:
    // `proton run`, not `files/bin/wine`.
    if let Some(through_proton) = wineshm::launch::game::how_to_start(app_id) {
        let (program, args) = through_proton.command(exe);
        let mut args = as_a_helper(args);
        args.extend(what_to_tell_it(app_id, exe));
        return Invocation {
            program,
            args,
            env: helper_env(through_proton.env()),
            working_dir: wineshm::launch::Launch::working_dir(exe),
            how: How::Steam,
        };
    }

    // **Which Proton, and where, is the bridge crate's question.** See
    // `wineshm::launch` for the layouts it covers — native, Flatpak, Snap, the
    // Deck, and libraries on other disks.
    let plan = wineshm::launch::how_to_launch(app_id);
    let how = match plan {
        wineshm::launch::Launch::Proton { .. } => How::Steam,
        wineshm::launch::Launch::Protontricks { .. } => How::Protontricks,
    };
    let (program, _) = plan.command(exe);
    dressed(app_id, plan, program, exe, how)
}

/// `proton runinprefix` rather than `proton run`, for the bridge.
///
/// **`run` starts the program as the game.** Proton wraps it in its own
/// `steam.exe`, which tells the Steam client that app `<appid>` is running.
/// For a helper that is a lie with two consequences, both seen with rFactor 2
/// on 11 December: Steam refuses to start the real game while the bridge is
/// up ("waiting for the previous process", then AppError_16), and a game
/// already running is closed within seconds of the bridge connecting — the
/// client now has two copies of one app. `runinprefix` runs the same binary
/// in the same prefix with the same environment and no `steam.exe` around it.
#[cfg(unix)]
fn as_a_helper(mut args: Vec<String>) -> Vec<String> {
    if args.first().is_some_and(|verb| verb == "run") {
        args[0] = "runinprefix".to_string();
    }
    args
}

/// The environment the game is started with, less what makes Steam take the
/// bridge for the game: its app and game ids. The compat paths stay — Proton
/// will not start without them.
#[cfg(unix)]
fn helper_env(env: Vec<(String, String)>) -> Vec<(String, String)> {
    env.into_iter()
        .filter(|(key, _)| !matches!(key.as_str(), "SteamAppId" | "SteamGameId"))
        .collect()
}

/// Turn the bridge crate's plan into this program's [`Invocation`], with the
/// blocks it wants added to the command line.
#[cfg(unix)]
fn dressed(
    app_id: u32,
    plan: wineshm::launch::Launch,
    program: PathBuf,
    exe: &Path,
    how: How,
) -> Invocation {
    let (_, mut args) = plan.command(exe);
    args.extend(what_to_tell_it(app_id, exe));

    Invocation {
        program,
        args,
        env: plan.env(),
        // **The folder the bridge is in, and it matters.** Wine resolves the
        // path against the prefix's drive mappings, and a folder that is not
        // mapped — `/tmp` is the one that bit during testing — comes back as
        // "failed to open" with the file plainly there.
        working_dir: wineshm::launch::Launch::working_dir(exe),
        how,
    }
}

/// Everything the bridge is told, whichever way it is reached.
///
/// **One list, because there are two ways in.** The arguments were built
/// inside the one that knows how to reach the prefix, and adding a second way
/// meant rebuilding them from the first — which dropped a `--page` in the
/// splicing and was caught only by reading the command line that came out.
/// What the bridge is told has nothing to do with how it is started.
#[cfg(unix)]
fn what_to_tell_it(app_id: u32, exe: &Path) -> Vec<String> {
    let pages = pages_for(app_id);
    let mut args = Vec::new();
    for page in &pages {
        args.push("--page".to_string());
        args.push(format!("{}:{}", page.name, page.bytes));
    }
    // **The block that proves the game is still there.** Assetto Corsa
    // rewrites its physics page three hundred times a second while a session
    // is live and stops entirely when it exits — and the pages outlive it,
    // because the bridge is holding the sections. Without this the file goes
    // on holding the last frame: a car at some speed on some circuit, real
    // numbers from a session that ended, and the first thing read after the
    // game is started again. That is the Huracán at Spa, at its source.
    //
    // Named rather than guessed: `acpmf_static` is written once a session and
    // is constant afterwards, so "blank what has not changed" would wipe the
    // car and the track of a session that is still running.
    // Which block that is, is the bridge crate's knowledge — it ships the
    // preset these pages come from, so it knows which of them moves. Naming
    // it here as well would be the same fact in two places, and the wrong
    // answer is not an error anybody sees: pick the static block, which
    // carries the car and the track, and a live session gets blanked.
    if let Some(beat) = heartbeat_for(app_id) {
        args.push("--heartbeat".to_string());
        args.push(beat);
    }

    // **Handing the sections over, when it can be done at all.** The bridge
    // can leave once the game holds the sections itself: a named section is a
    // counted object, so the game's own handle keeps it alive and its writes
    // go on landing in /dev/shm with no Wine process left running. That is
    // about forty megabytes and a wineserver client that this program would
    // otherwise keep resident for a whole session.
    //
    // It cannot be done while a page in the set is one *this* program writes.
    // The overlay page goes the other way — this side fills it, CSP inside the
    // prefix reads it — so the only handle on it may be the bridge's, and a
    // section whose last handle closes is destroyed. Hand that over before the
    // panel has loaded and the name is gone: the panel never appears, and
    // nothing anywhere reports an error.
    //
    // There is no way to ask. The overlay protocol is deliberately one-way, so
    // the panel cannot say it has attached, and "the game is writing" — which
    // is what the bridge waits for — says nothing about CSP.
    //
    // rFactor 2's set is all the game's, so the predicate would allow it —
    // and it has not been tried: whether the plugin's handles keep the
    // sections alive after the bridge leaves is a question for a session,
    // not for a comment. Until one says so, the bridge stays.
    if on_the_kunos_pages(app_id) && hands_over(&pages) {
        args.push("--handoff".to_string());
    }

    // **Out of sight, which is also silent.** Under Wine a console binary is
    // given a console, and that console is a window with a title — one called
    // `Z:\…\wineshm.exe` sat in the taskbar beside the game for a whole
    // session before anybody noticed it was this. Nothing was ever written to
    // it: the launcher card and the diagnostics read the note in `/dev/shm`
    // instead.
    //
    // **Only to a bridge that knows the word.** An unrecognised flag is a hard
    // refusal there, and rightly so — but that means sending this to an older
    // bridge turns "a window nobody wanted" into "no telemetry at all", which
    // is much the worse of the two and would look like this fix breaking the
    // program. The version is compiled into the binary precisely so it can be
    // asked without running it.
    args.push(
        match knows_about_hiding(exe) {
            true => "--background",
            false => "--quiet",
        }
        .to_string(),
    );

    args
}

/// Where a running bridge would have left its note.
pub fn info_path() -> PathBuf {
    Path::new(SHM_DIR).join(BRIDGE_INFO_FILE)
}

/// One of AC's own pages, which every bridge ever built maps.
///
/// Its presence without an announcement is what separates "no bridge" from "a
/// bridge older than the announcement".
#[cfg(not(target_os = "windows"))]
const AC_PAGE: &str = "acpmf_physics";

/// Has *something* mapped AC's pages?
///
/// Deliberately a hint and not a verdict. The simulator writes these too, and a
/// bridge killed outright leaves them behind, so this only chooses which of two
/// sentences to show — never whether the overlay works.
#[cfg(not(target_os = "windows"))]
fn ac_pages_present() -> bool {
    Path::new(SHM_DIR).join(AC_PAGE).exists()
}

/// Judge a note against what this build needs.
///
/// Split from [`status`] so it can be tested without a bridge, a Wine prefix or
/// a `/dev/shm` to write into.
pub fn judge(info: BridgeInfo, expected_version: &str) -> BridgeStatus {
    judge_against(
        info,
        OVERLAY_MMF_NAME,
        size_of::<OverlayFrame>(),
        expected_version,
    )
}

/// [`judge`], against whichever block the game this bridge was started for
/// is judged by.
fn judge_against(
    info: BridgeInfo,
    block: &str,
    expected_bytes: usize,
    expected_version: &str,
) -> BridgeStatus {
    // Size first. It is the only mismatch that presents as nothing happening
    // at all, so it is the one worth naming before the others.
    if info.frame_bytes < expected_bytes {
        let complaint = Complaint::FrameBytes {
            found: info.frame_bytes,
            expected: expected_bytes,
        };
        return BridgeStatus::Incompatible {
            info: Box::new(info),
            complaint,
        };
    }

    if info.protocol != BRIDGE_PROTOCOL {
        let complaint = Complaint::Protocol {
            found: info.protocol,
            expected: BRIDGE_PROTOCOL,
        };
        return BridgeStatus::Incompatible {
            info: Box::new(info),
            complaint,
        };
    }

    if info.mmf != block {
        let complaint = Complaint::MappingName {
            found: info.mmf.clone(),
            expected: block.to_string(),
        };
        return BridgeStatus::Incompatible {
            info: Box::new(info),
            complaint,
        };
    }

    if info.version != expected_version {
        return BridgeStatus::Behind {
            expected_version: expected_version.to_string(),
            info: Box::new(info),
        };
    }

    BridgeStatus::Current(Box::new(info))
}

/// Ask the bridge who it is.
///
/// The note is removed on a clean exit, so its absence means "not running".
/// A bridge killed outright leaves it behind and this reports a bridge that is
/// no longer there — which is why the panel's liveness comes from the frame's
/// sequence and never from here.
#[cfg(not(target_os = "windows"))]
pub fn status(expected_version: &str) -> BridgeStatus {
    let path = info_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // No note. Whether that means "no bridge" or "a bridge from before
            // notes existed" decides which remedy to offer, and offering the
            // wrong one sends the driver to start the bridge that is already
            // running and already cannot serve the overlay.
            return if ac_pages_present() {
                BridgeStatus::Unannounced
            } else {
                BridgeStatus::NotRunning
            };
        }
        Err(error) => return BridgeStatus::Unreadable(error.to_string()),
    };

    match BridgeInfo::parse(&text) {
        Some(info) => {
            // Before anything else about it: is the bridge that wrote this
            // still there? A note outlives the process that made it, and the
            // pages beside it outlive the session.
            let store = wineshm::Store::at(SHM_DIR);
            if wineshm::reader::pulse(&store).is_some_and(|pulse| !pulse.is_worth_reading()) {
                return BridgeStatus::Abandoned(Box::new(info));
            }
            judge(info, expected_version)
        }
        None => BridgeStatus::Unreadable(format!(
            "{} is missing a key this build needs",
            path.display()
        )),
    }
}

/// On Windows the application creates the named mapping itself.
#[cfg(target_os = "windows")]
pub fn status(_expected_version: &str) -> BridgeStatus {
    BridgeStatus::NotRequired
}

/// [`status`], for the game with this Steam appid.
///
/// **Not the same question for every game.** [`status`] judges a bridge by
/// the overlay page, because for Assetto Corsa that is the block that fails
/// silently. A bridge for rFactor 2 serves no overlay page at all, so
/// [`status`] reads its note as one that cannot be parsed — and the window,
/// which starts a bridge whenever the one it sees is not current, started a
/// second one beside it. For rFactor 2 the block is the plugin's telemetry
/// section, at the plugin's size.
#[cfg(not(target_os = "windows"))]
pub fn status_for(app_id: u32, expected_version: &str) -> BridgeStatus {
    if !needed_for(app_id) {
        return BridgeStatus::NotRequired;
    }
    let pages = pages_for(app_id);
    if pages.iter().any(|page| page.name == OVERLAY_MMF_NAME) {
        return status(expected_version);
    }
    let Some(block) = pages.first() else {
        return status(expected_version);
    };
    let path = info_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return BridgeStatus::NotRunning;
        }
        Err(error) => return BridgeStatus::Unreadable(error.to_string()),
    };
    let store = wineshm::Store::at(SHM_DIR);
    let gone = wineshm::reader::pulse(&store).is_some_and(|pulse| !pulse.is_worth_reading());
    match judge_note(&text, &block.name, block.bytes, expected_version) {
        BridgeStatus::Current(info) | BridgeStatus::Behind { info, .. } if gone => {
            BridgeStatus::Abandoned(info)
        }
        verdict => verdict,
    }
}

/// A bridge's note, judged by one block — [`status_for`] without the disk.
#[cfg(not(target_os = "windows"))]
fn judge_note(text: &str, block: &str, bytes: usize, expected_version: &str) -> BridgeStatus {
    if let Some(info) = BridgeInfo::parse_serving(text, block) {
        return judge_against(info, block, bytes, expected_version);
    }
    let Some(note) = wineshm::Note::parse(text) else {
        return BridgeStatus::Unreadable(format!(
            "{} is not a bridge's note",
            info_path().display()
        ));
    };
    // A note, but from a bridge serving some other game's pages — one
    // started for Assetto Corsa, say. Not this game's bridge.
    BridgeStatus::Incompatible {
        info: Box::new(BridgeInfo {
            protocol: note.format,
            version: note.version,
            frame_bytes: 0,
            mmf: String::new(),
            pid: note.pid,
        }),
        complaint: Complaint::MappingName {
            found: "another game's pages".to_string(),
            expected: block.to_string(),
        },
    }
}

/// On Windows the game's own mappings are read directly, for every game.
#[cfg(target_os = "windows")]
pub fn status_for(_app_id: u32, _expected_version: &str) -> BridgeStatus {
    BridgeStatus::NotRequired
}

/// The version compiled into a `shm-bridge.exe` on disk.
///
/// Scanned out of the file rather than asked for: this is a Windows binary and
/// the application asking may well be a Linux process, so there is no running
/// it to find out. Returns `None` for a bridge built before the marker existed,
/// which is itself the answer — it is older than this check.
pub fn version_in_executable(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    version_in_bytes(&bytes)
}

/// [`version_in_executable`] against bytes already in hand.
pub fn version_in_bytes(bytes: &[u8]) -> Option<String> {
    // The marker is the bridge's, so reading it is the bridge crate's job.
    // This used to be a second implementation of the same scan, which is one
    // more place for the terminator or the cap to be got subtly wrong.
    wineshm::version_in_binary(bytes)
}

/// Every place a bridge might be, in the order they are preferred
/// when none of them is the right version.
///
/// Beside the application first, because that is where the release bundle puts
/// it and where the README tells people to keep it; then the working directory,
/// for a run straight out of a checkout.
fn candidate_executables() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(BRIDGE_EXE));
        // The bundle ships the Linux binary and the bridge in one folder, but
        // a checkout has the bridge under its build target.
        candidates.push(dir.join("Linux").join(BRIDGE_EXE));
    }

    // Relative to the *executable*, not just to the working directory.
    //
    // Running a checkout means `target/release/ac_pro_engineer`, and the
    // cross-compiled bridge is its sibling at
    // `target/x86_64-pc-windows-gnu/release/shm-bridge.exe`. Searching only
    // `cwd/target/...` finds that when the shell happens to be at the root of
    // the repository and finds nothing at all when it is not — which is what
    // "I ran it out of the target folder and it does not see the bridge" is.
    // Where the binary is does not depend on where you were standing when you
    // started it.
    if let Ok(exe) = std::env::current_exe() {
        candidates.extend(cross_build_candidates(&exe));
    }

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(BRIDGE_EXE));
        for profile in ["release", "debug"] {
            candidates.push(
                cwd.join("target")
                    .join("x86_64-pc-windows-gnu")
                    .join(profile)
                    .join(BRIDGE_EXE),
            );
        }
    }

    candidates.retain(|path| path.is_file());
    // The same file can be reached by more than one of the routes above, and a
    // duplicate would be probed and reported twice.
    let mut seen = std::collections::HashSet::new();
    candidates.retain(|path| {
        let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        seen.insert(key)
    });
    candidates
}

/// Where a cross-compiled bridge sits relative to a binary in a checkout.
///
/// Pure, and separate from the search above, so it can be checked against made
/// up paths rather than against whatever this machine happens to have.
fn cross_build_candidates(exe: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for ancestor in exe.ancestors().take(4) {
        for profile in ["release", "debug"] {
            out.push(
                ancestor
                    .join("x86_64-pc-windows-gnu")
                    .join(profile)
                    .join(BRIDGE_EXE),
            );
            out.push(
                ancestor
                    .join("target")
                    .join("x86_64-pc-windows-gnu")
                    .join(profile)
                    .join(BRIDGE_EXE),
            );
        }
    }
    out
}

/// Find the `shm-bridge.exe` this installation would run.
///
/// **A bridge carrying this build's version wins, wherever it is.** The order
/// above decides only between copies that are all the wrong version.
///
/// Without that rule a checkout is very hard to test in: the working directory
/// is searched before the build target, so one stale `shm-bridge.exe` left at
/// the root of the repository shadows the one you just cross-compiled, and the
/// application spawns it, reports it as out of date, and offers to download a
/// third. Deleting the stale copy is not obvious, because nothing on screen
/// says which of the three files it is talking about.
///
/// Matching on the version rather than on the path also does the right thing
/// for a user with an old bridge next to the application and a current one
/// somewhere else, which is the same situation with different directories.
pub fn installed_executable() -> Option<PathBuf> {
    choose_executable(&candidate_executables(), BRIDGE_VERSION)
}

/// What the bridge used to be called.
///
/// **It was renamed, and every install from before that has the old one.** The
/// bridge became its own project under a name of its own; an application
/// looking only for the new name beside itself finds nothing at all in a
/// folder that plainly contains a bridge, and says "none found" — which is
/// true, useless, and indistinguishable from never having installed one.
pub const OLDER_BRIDGE_EXE: &str = "shm-bridge.exe";

/// A bridge under its old name, where the new one would have been.
///
/// Only for saying so. It is not run: it is the bridge from before the
/// overlay, the handoff and the supervision, and pretending otherwise would
/// trade a clear refusal for a session that quietly does not work.
pub fn older_bridge_beside_us() -> Option<PathBuf> {
    candidate_executables()
        .iter()
        .map(|at| at.with_file_name(OLDER_BRIDGE_EXE))
        .find(|at| at.is_file())
}

/// The rule above, with the search and the version handed in so it can be
/// tested against real files rather than against whatever is on this machine.
fn choose_executable(candidates: &[PathBuf], wanted: &str) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|path| version_in_executable(path).as_deref() == Some(wanted))
        .or_else(|| candidates.first())
        .cloned()
}

#[cfg(test)]
mod tests {

    /// A game that sends UDP has nothing a bridge could carry, and one started
    /// for it anyway would hold Assetto Corsa's pages in the wrong prefix.
    #[cfg(unix)]
    #[test]
    fn a_game_that_sends_needs_no_bridge() {
        for app_id in [
            crate::games::beamng::APP_ID,
            crate::games::forza_horizon::APP_ID_4,
            crate::games::forza_horizon::APP_ID_5,
            crate::games::dirt_rally::APP_ID,
        ] {
            assert!(!super::needed_for(app_id));
            assert!(super::pages_for(app_id).is_empty());
            assert!(!super::on_the_kunos_pages(app_id));
            assert!(matches!(
                super::status_for(app_id, super::BRIDGE_VERSION),
                super::BridgeStatus::NotRequired
            ));
        }
        for app_id in [
            crate::games::rfactor2::APP_ID,
            crate::games::iracing::APP_ID,
            244_210,
        ] {
            assert!(super::needed_for(app_id));
        }
    }

    /// **The page this program writes is why the bridge has to stay.**
    ///
    /// A named section dies with its last handle. The overlay page goes the
    /// other way round from the rest — this side fills it and CSP reads it —
    /// so the bridge's handle may be the only one there is. Letting the bridge
    /// leave destroys the section, the panel never appears, and nothing
    /// reports an error anywhere. The overlay protocol is one-way, so there is
    /// no way to ask whether CSP has attached yet.
    #[cfg(unix)]
    #[test]
    fn the_pages_this_program_publishes_are_never_handed_over() {
        assert!(
            !super::hands_over(&super::pages()),
            "the overlay page is in the set, so the bridge has to keep holding it"
        );
    }

    /// And the game's own pages would be, which is what makes this a
    /// predicate rather than a `false` somebody has to remember to change.
    #[cfg(unix)]
    #[test]
    fn a_set_of_only_the_games_own_pages_may_be_handed_over() {
        let game_only: Vec<wineshm::Page> = super::pages()
            .into_iter()
            .filter(|page| !super::written_by_us(page))
            .collect();
        assert!(!game_only.is_empty(), "the game publishes pages of its own");
        assert!(super::hands_over(&game_only));
    }

    /// The flag must not reach the command line while the overlay page is in
    /// the set — this is the assertion that would actually catch somebody
    /// turning it on by hand.
    #[cfg(unix)]
    #[test]
    fn the_command_line_does_not_ask_for_a_handover_today() {
        let plan = super::how_to_start(244210, std::path::Path::new("/tmp/wineshm.exe"));
        assert!(
            !plan.args.iter().any(|arg| arg == "--handoff"),
            "{:?}",
            plan.args
        );
    }

    /// **Steam's own Proton, and what it is instead of.**
    #[cfg(unix)]
    ///
    /// The shapes rather than the discovery: whether a prefix exists on the
    /// machine running the test is not something a test may depend on.
    #[test]
    fn the_bridge_is_started_through_steams_own_proton_when_there_is_one() {
        let exe = Path::new("/home/someone/pro-engineer/wineshm.exe");
        let through = dressed(
            244210,
            wineshm::launch::Launch::Proton {
                wine: PathBuf::from("/steam/Proton - Experimental/files/bin/wine"),
                prefix: PathBuf::from("/steam/steamapps/compatdata/244210/pfx"),
            },
            PathBuf::from("/steam/Proton - Experimental/files/bin/wine"),
            exe,
            How::Steam,
        );

        assert_eq!(through.how, How::Steam);
        assert!(through.program.ends_with("bin/wine"));
        assert!(
            through.env.iter().any(|(key, value)| key == "WINEPREFIX"
                && value == "/steam/steamapps/compatdata/244210/pfx"),
            "the prefix is how wine knows which game it is joining: {:?}",
            through.env
        );
        // The folder, because wine resolves a path against the prefix's drive
        // mappings and a folder that is not mapped reads as "file not found".
        assert_eq!(
            through.working_dir.as_deref(),
            Some(Path::new("/home/someone/pro-engineer"))
        );

        // And the fallback still speaks protontricks' command line.
        let tricks = dressed(
            244210,
            wineshm::launch::Launch::Protontricks { app_id: 244210 },
            PathBuf::from("protontricks-launch"),
            exe,
            How::Protontricks,
        );
        assert!(
            tricks.args.starts_with(&[
                "--appid".to_string(),
                "244210".to_string(),
                exe.to_string_lossy().into_owned()
            ]),
            "{:?}",
            tricks.args
        );
        assert!(
            !tricks.env.iter().any(|(k, _)| k == "WINEPREFIX"),
            "protontricks finds the prefix itself"
        );
    }

    /// **A bridge that was killed is not a bridge.**
    ///
    /// It leaves its note and its pages exactly as they were, so this used to
    /// come back `Current` and the pages beside it held a session that ended
    /// whenever the process did. Checked here on a directory of its own, with
    /// the note's age set by hand, because a test may not wait six seconds and
    /// may not touch `/dev/shm`.
    #[cfg(unix)]
    #[test]
    fn a_note_nothing_is_maintaining_is_not_a_running_bridge() {
        use wineshm::liveness::{Pulse, pulse};

        // The rule the status depends on, stated where it can be seen: a note
        // older than the window is abandoned, and one touched now is not.
        assert_eq!(
            pulse(
                std::time::Duration::from_secs(60),
                false,
                wineshm::liveness::STALE
            ),
            Pulse::Abandoned
        );
        assert_eq!(
            pulse(std::time::Duration::ZERO, false, wineshm::liveness::STALE),
            Pulse::Beating
        );
        assert!(!Pulse::Abandoned.is_worth_reading());

        // And the status this crate builds on it says so rather than judging
        // the version of something that is gone.
        let info = BridgeInfo {
            protocol: BRIDGE_PROTOCOL,
            version: BRIDGE_VERSION.to_string(),
            frame_bytes: size_of::<OverlayFrame>(),
            mmf: OVERLAY_MMF_NAME.to_string(),
            pid: 7,
        };
        let abandoned = BridgeStatus::Abandoned(Box::new(info.clone()));
        assert!(!abandoned.is_workable(), "its pages are not a live session");
        // The same bridge, still beating, is the one that works.
        assert!(judge(info, BRIDGE_VERSION).is_workable());
    }

    /// **Every block this program needs is on the command line.**
    #[cfg(unix)]
    ///
    /// The bridge publishes what it is asked for and nothing else, so a block
    /// missing here is a mapping that never exists — and the failure is a
    /// panel waiting for ever rather than an error.
    #[test]
    fn the_blocks_this_program_needs_are_asked_for_by_name_and_size() {
        let exe = Path::new("/somewhere/wineshm.exe");
        let plan = dressed(
            244210,
            wineshm::launch::Launch::Protontricks { app_id: 244210 },
            PathBuf::from("protontricks-launch"),
            exe,
            How::Protontricks,
        );
        let said = plan.args.join(" ");

        for page in pages() {
            assert!(
                said.contains(&format!("--page {}:{}", page.name, page.bytes)),
                "{} is not asked for: {said}",
                page.name
            );
        }
        // The overlay block above all: it is the one this program writes and
        // the in-game panel reads, and its size is what CSP checks.
        assert!(
            said.contains(&format!(
                "--page {}:{}",
                super::super::frame::OVERLAY_MMF_NAME,
                size_of::<super::super::frame::OverlayFrame>()
            )),
            "{said}"
        );
        // **Out of sight, which is also silent.** Under Wine a console binary
        // is given a console window, and one sat in the taskbar beside the
        // game for a whole session before anybody worked out it was this.
        //
        // Either word, because which one is sent depends on the bridge that is
        // actually on this machine — and one too old to know `--background`
        // refuses it outright, which would trade an unwanted window for no
        // telemetry at all.
        assert!(
            said.contains("--background") || said.contains("--quiet"),
            "it would talk to a terminal nobody is watching: {said}"
        );
        // The heartbeat has to name a block that is actually published, and
        // one that moves — the bridge refuses a name it is not serving, and a
        // static block would have it blank a live session.
        assert!(
            said.contains("--heartbeat acpmf_physics"),
            "without this the pages outlive the game: {said}"
        );
        assert!(
            pages().iter().any(|page| page.name == "acpmf_physics"),
            "the heartbeat must be one of the blocks being published"
        );
    }

    /// rFactor 2's bridge serves the plugin's nine sections at the plugin's
    /// sizes, beats on telemetry, and serves no overlay page — and stays.
    #[cfg(unix)]
    #[test]
    fn rfactor_2_is_given_the_plugins_nine_sections_and_no_panel() {
        let app_id = crate::games::rfactor2::APP_ID;
        let plan = dressed(
            app_id,
            wineshm::launch::Launch::Protontricks { app_id },
            PathBuf::from("protontricks-launch"),
            Path::new("/somewhere/wineshm.exe"),
            How::Protontricks,
        );
        let said = plan.args.join(" ");
        // The figures from the plugin's own log on the owner's machine, with
        // the version block counted.
        for wanted in [
            "$rFactor2SMMP_Telemetry$:241680",
            "$rFactor2SMMP_Scoring$:75312",
            "$rFactor2SMMP_Rules$:45272",
            "$rFactor2SMMP_MultiRules$:39792",
            "$rFactor2SMMP_ForceFeedback$:16",
            "$rFactor2SMMP_Graphics$:272",
            "$rFactor2SMMP_PitInfo$:340",
            "$rFactor2SMMP_Weather$:632",
            "$rFactor2SMMP_Extended$:10152",
        ] {
            assert!(
                said.contains(&format!("--page {wanted}")),
                "{wanted}: {said}"
            );
        }
        assert_eq!(said.matches("--page ").count(), 9, "{said}");
        assert!(!said.contains("acpmf_"), "{said}");
        assert!(
            !said.contains(super::super::frame::OVERLAY_MMF_NAME),
            "{said}"
        );
        assert!(
            !said.contains("--heartbeat"),
            "a paused rFactor 2 is not a closed one: {said}"
        );
        assert!(!said.contains("--handoff"), "{said}");
    }

    /// The five are the four the games publish and the one that runs back.
    #[test]
    fn the_page_list_is_the_games_four_and_the_panel_one() {
        let pages = pages();
        assert_eq!(pages.len(), 5, "{pages:?}");
        for wanted in [
            "acpmf_physics",
            "acpmf_graphics",
            "acpmf_static",
            "acpmf_crewchief",
        ] {
            assert!(pages.iter().any(|page| page.name == wanted), "{wanted}");
        }
        assert!(
            pages
                .iter()
                .any(|page| page.name == super::super::frame::OVERLAY_MMF_NAME)
        );
    }
    use super::*;

    /// "I built it and ran it out of the target folder and it does not see the
    /// bridge."
    ///
    /// The binary is `target/release/ac_pro_engineer` and the cross-compiled
    /// bridge is its sibling at `target/x86_64-pc-windows-gnu/release/`. The
    /// search used to look under the *working directory*, which finds that only
    /// when the shell happens to be at the root of the repository — and a
    /// checkout is very often run from somewhere else. Where the binary is does
    /// not depend on where you were standing when you started it.
    #[test]
    fn the_cross_compiled_bridge_is_found_from_the_binary() {
        let exe = Path::new("/home/someone/project/target/release/ac_pro_engineer");
        let candidates = cross_build_candidates(exe);

        assert!(
            candidates.contains(&PathBuf::from(
                "/home/someone/project/target/x86_64-pc-windows-gnu/release/wineshm.exe"
            )),
            "the sibling of the binary it was built beside: {candidates:?}"
        );
    }

    /// A debug build finds its own bridge too, rather than only a release one.
    #[test]
    fn a_debug_build_looks_for_a_debug_bridge() {
        let exe = Path::new("/w/target/debug/ac_pro_engineer");
        let candidates = cross_build_candidates(exe);
        assert!(candidates.contains(&PathBuf::from(
            "/w/target/x86_64-pc-windows-gnu/debug/wineshm.exe"
        )));
    }

    fn good_info() -> BridgeInfo {
        BridgeInfo {
            protocol: BRIDGE_PROTOCOL,
            version: "0.3.3".to_string(),
            frame_bytes: size_of::<OverlayFrame>(),
            mmf: OVERLAY_MMF_NAME.to_string(),
            pid: 42,
        }
    }

    /// A note the bridge actually writes, rendered by the crate that writes
    /// it rather than typed out here — which is the point of the two sharing
    /// a definition.
    fn a_real_note() -> String {
        wineshm::Note {
            version: "0.1.0".to_string(),
            format: BRIDGE_PROTOCOL,
            pid: 1234,
            pages: pages()
                .into_iter()
                .map(|page| (page, wineshm::Mode::Owned))
                .collect(),
        }
        .render()
    }

    /// The bridge is a helper, not the game: Proton must not wrap it in the
    /// `steam.exe` that registers an app with the Steam client, and it must
    /// not carry the game's Steam ids. Started as the game, it kept rFactor 2
    /// from launching and closed a running one within seconds.
    #[cfg(unix)]
    #[test]
    fn the_bridge_is_not_started_as_the_game() {
        let args = as_a_helper(vec!["run".to_string(), "/x/wineshm.exe".to_string()]);
        assert_eq!(args, ["runinprefix", "/x/wineshm.exe"]);
        let env = helper_env(vec![
            (
                "STEAM_COMPAT_DATA_PATH".to_string(),
                "/c/365960".to_string(),
            ),
            (
                "STEAM_COMPAT_CLIENT_INSTALL_PATH".to_string(),
                "/steam".to_string(),
            ),
            ("SteamAppId".to_string(), "365960".to_string()),
            ("SteamGameId".to_string(), "365960".to_string()),
        ]);
        let keys: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            ["STEAM_COMPAT_DATA_PATH", "STEAM_COMPAT_CLIENT_INSTALL_PATH"]
        );
    }

    /// A drafted game's bridge holds that game's pages and stays: no page of
    /// Assetto Corsa's, no heartbeat nobody has measured, no handing over.
    #[cfg(unix)]
    #[test]
    fn a_drafted_game_is_given_its_own_pages() {
        for (app_id, wanted) in [
            (crate::games::le_mans_ultimate::APP_ID, "LMU_Data:324824"),
            (crate::games::automobilista2::APP_ID, "$pcars2$:20700"),
            (crate::games::iracing::APP_ID, "IRSDKMemMapFileName:1191936"),
            (
                crate::games::assetto_corsa_evo::APP_ID,
                "acevo_pmf_graphics:4900",
            ),
            (crate::games::raceroom::APP_ID, "$R3E:44024"),
        ] {
            let said = what_to_tell_it(app_id, Path::new("/somewhere/wineshm.exe")).join(" ");
            assert!(said.contains(&format!("--page {wanted}")), "{said}");
            for never in ["acpmf_", "--heartbeat", "--handoff"] {
                assert!(!said.contains(never), "{never}: {said}");
            }
        }
    }

    /// A bridge for rFactor 2 is judged by the plugin's telemetry section,
    /// not by an overlay page it does not serve — read as unparseable, it
    /// had the window start a second bridge beside it.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn an_rfactor_2_bridge_is_judged_by_the_plugins_block() {
        let app_id = crate::games::rfactor2::APP_ID;
        let note = |pages: Vec<wineshm::Page>| {
            wineshm::Note {
                version: BRIDGE_VERSION.to_string(),
                format: BRIDGE_PROTOCOL,
                pid: 1234,
                pages: pages
                    .into_iter()
                    .map(|page| (page, wineshm::Mode::Owned))
                    .collect(),
            }
            .render()
        };
        let (name, bytes) = crate::games::rfactor2::layout::pages::TELEMETRY;

        let rf2 = note(pages_for(app_id));
        assert!(BridgeInfo::parse(&rf2).is_none(), "no overlay page in it");
        assert!(matches!(
            judge_note(&rf2, name, bytes, BRIDGE_VERSION),
            BridgeStatus::Current(_)
        ));

        // Eight bytes short: the plugin would not have opened it.
        let short = note(vec![wineshm::Page {
            name: name.to_string(),
            bytes: bytes - 8,
        }]);
        assert!(matches!(
            judge_note(&short, name, bytes, BRIDGE_VERSION),
            BridgeStatus::Incompatible {
                complaint: Complaint::FrameBytes { .. },
                ..
            }
        ));

        // Assetto Corsa's bridge is not rFactor 2's.
        assert!(matches!(
            judge_note(&a_real_note(), name, bytes, BRIDGE_VERSION),
            BridgeStatus::Incompatible {
                complaint: Complaint::MappingName { .. },
                ..
            }
        ));
    }

    #[test]
    fn a_note_from_the_bridge_parses_field_for_field() {
        let info = BridgeInfo::parse(&a_real_note()).expect("a complete note parses");
        assert_eq!(info.protocol, BRIDGE_PROTOCOL);
        assert_eq!(info.version, "0.1.0");
        assert_eq!(info.frame_bytes, size_of::<OverlayFrame>());
        assert_eq!(info.mmf, OVERLAY_MMF_NAME);
        assert_eq!(info.pid, 1234);
    }

    /// A newer bridge adding a line must stay readable here, or the check
    /// breaks in the one situation it exists for.
    #[test]
    fn an_unknown_key_is_ignored_rather_than_fatal() {
        let text = a_real_note() + "something_new=yes\n";
        assert!(BridgeInfo::parse(&text).is_some());
    }

    #[test]
    fn a_note_missing_a_required_key_is_not_a_bridge_report() {
        assert!(BridgeInfo::parse("format=1\nversion=0.1.0\n").is_none());
        assert!(BridgeInfo::parse("").is_none());
    }

    /// **A bridge serving everything except the block the panel reads.**
    ///
    /// It is running, its note is valid, every other mapping is there — and
    /// the panel waits for ever. That has to read as "no usable bridge"
    /// rather than as a healthy one.
    #[test]
    fn a_note_without_the_overlay_block_is_not_a_bridge_this_can_use() {
        let text = wineshm::Note {
            version: "0.1.0".to_string(),
            format: BRIDGE_PROTOCOL,
            pid: 1,
            pages: wineshm::page::preset("assetto-corsa")
                .unwrap_or_default()
                .into_iter()
                .map(|page| (page, wineshm::Mode::Owned))
                .collect(),
        }
        .render();
        assert!(BridgeInfo::parse(&text).is_none());
    }

    /// The failure that presents as silence: CSP will not open a mapping
    /// smaller than the struct the panel declares.
    #[test]
    fn a_bridge_that_maps_too_few_bytes_is_incompatible() {
        let mut info = good_info();
        info.frame_bytes = 256;

        let status = judge(info, "0.3.3");
        let complaint = match &status {
            BridgeStatus::Incompatible { complaint, .. } => Some(complaint.clone()),
            _ => None,
        };

        assert_eq!(
            complaint,
            Some(Complaint::FrameBytes {
                found: 256,
                expected: size_of::<OverlayFrame>()
            }),
            "a bridge mapping too few bytes must be called incompatible, got {status:?}"
        );
        assert!(
            complaint.is_some_and(|complaint| complaint.describe().contains("will not open")),
            "the complaint has to say what happens, not just that it differs"
        );
    }

    /// A bridge built after the frame shrank maps more than it needs to, and
    /// that is harmless — the panel reads the first 424 bytes either way.
    #[test]
    fn a_bridge_that_maps_more_than_enough_is_accepted() {
        let mut info = good_info();
        info.frame_bytes = size_of::<OverlayFrame>() + 1024;
        assert!(matches!(judge(info, "0.3.3"), BridgeStatus::Current(_)));
    }

    #[test]
    fn a_bridge_mapping_another_block_is_incompatible() {
        let mut info = good_info();
        info.mmf = "AcTools.CSP.Limited.SomethingElse".to_string();
        assert!(matches!(
            judge(info, "0.3.3"),
            BridgeStatus::Incompatible { .. }
        ));
    }

    /// A different release that still maps the right bytes under the right
    /// name works. Saying so is a warning, not an error, and the difference
    /// matters: telling people to rebuild when they do not have to is how a
    /// check stops being read.
    #[test]
    fn a_bridge_from_another_release_still_works() {
        let mut info = good_info();
        info.version = "0.3.1".to_string();

        let status = judge(info, "0.3.3");
        assert!(status.is_workable(), "an older compatible bridge serves");

        let expected = match &status {
            BridgeStatus::Behind {
                expected_version, ..
            } => Some(expected_version.as_str()),
            _ => None,
        };
        assert_eq!(
            expected,
            Some("0.3.3"),
            "a working bridge from another release is Behind, not broken: {status:?}"
        );
        assert_eq!(status.running_version(), Some("0.3.1"));
    }

    #[test]
    fn the_same_release_reports_current() {
        let status = judge(good_info(), "0.3.3");
        assert!(status.is_workable());
        assert_eq!(status.running_version(), Some("0.3.3"));
        assert!(matches!(status, BridgeStatus::Current(_)));
    }

    #[test]
    fn an_incompatible_bridge_is_not_workable() {
        let mut info = good_info();
        info.protocol = BRIDGE_PROTOCOL + 1;
        assert!(!judge(info, "0.3.3").is_workable());
    }

    #[test]
    fn the_marker_is_read_back_out_of_surrounding_noise() {
        let mut bytes = vec![0xAB; 4096];
        bytes.extend_from_slice(format!("{VERSION_MARKER_PREFIX}1.2.3;").as_bytes());
        bytes.extend_from_slice(&[0xCD; 4096]);

        assert_eq!(version_in_bytes(&bytes).as_deref(), Some("1.2.3"));
    }

    /// A binary from before the marker existed is older than this check, and
    /// saying nothing is the honest answer.
    #[test]
    fn a_binary_without_the_marker_reports_nothing() {
        assert_eq!(version_in_bytes(&[0u8; 8192]), None);
    }

    /// Without the cap, a marker whose terminator was stripped would read the
    /// rest of the executable as a version string.
    #[test]
    fn a_marker_without_its_terminator_is_refused_not_run_away_with() {
        let mut bytes = VERSION_MARKER_PREFIX.as_bytes().to_vec();
        bytes.extend_from_slice(&[b'9'; 4096]);
        assert_eq!(version_in_bytes(&bytes), None);
    }

    /// Windows has no bridge, and reporting a missing one there would send
    /// people looking for a component that does not apply to them.
    #[cfg(target_os = "windows")]
    #[test]
    fn windows_needs_no_bridge() {
        assert_eq!(status("0.3.3"), BridgeStatus::NotRequired);
        assert!(BridgeStatus::NotRequired.is_workable());
    }

    /// The marker has to survive the toolchain that actually builds the bridge
    /// — release LTO, `strip = "debuginfo"`, and a linker that is free to drop
    /// a static nothing reads. `#[used]` is what keeps it, and asserting that
    /// on a hand-made byte array proves nothing about the real thing.
    ///
    /// Skipped where the bridge has not been cross-built, so a checkout without
    /// a mingw toolchain is unaffected:
    ///
    /// ```text
    /// cargo build --release -p shm-bridge --target x86_64-pc-windows-gnu
    /// ```
    #[test]
    fn the_marker_survives_a_real_release_build_of_the_bridge() {
        let built = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
            .join("target/x86_64-pc-windows-gnu/release")
            .join(BRIDGE_EXE);

        if !built.is_file() {
            eprintln!(
                "{} has not been cross-built; skipping the marker check",
                built.display()
            );
            return;
        }

        assert_eq!(
            version_in_executable(&built).as_deref(),
            Some(BRIDGE_VERSION),
            "{} does not announce the version this build needs. `None` means the linker \
             dropped the marker despite `#[used]`, and the application can no \
             longer tell how old a bridge on disk is",
            built.display()
        );
    }

    /// Whatever a bridge left behind, an empty file is not a report.
    #[test]
    fn an_empty_note_is_not_a_bridge_report() {
        assert!(BridgeInfo::parse("").is_none());
        assert!(BridgeInfo::parse("garbage without any equals sign").is_none());
    }
}

#[cfg(test)]
mod renamed_tests {
    #![allow(clippy::expect_used)]

    use super::*;

    /// **The rename left every existing install without a bridge.**
    ///
    /// It became its own project under a name of its own, and an application
    /// looking only for the new name beside itself finds nothing in a folder
    /// that plainly contains a bridge. "None found" is true, useless, and
    /// indistinguishable from never having installed one — which is exactly
    /// what somebody reported: a game running, an engineer running, and no
    /// telemetry, with nothing on screen saying why.
    #[test]
    fn the_two_names_are_not_the_same_file() {
        assert_ne!(BRIDGE_EXE, OLDER_BRIDGE_EXE);
        assert_eq!(BRIDGE_EXE, "wineshm.exe");
        assert_eq!(OLDER_BRIDGE_EXE, "shm-bridge.exe");
    }

    /// An old bridge is found so it can be *named*, and is never chosen to
    /// run: it predates the overlay, the handoff and the supervision, and
    /// running it would trade a clear refusal for a session that quietly does
    /// not work.
    #[test]
    fn an_old_bridge_is_named_and_not_used() {
        let dir = std::env::temp_dir().join(format!("acpe-renamed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let older = dir.join(OLDER_BRIDGE_EXE);
        std::fs::write(&older, b"MZ").expect("a fixture");

        // What `older_bridge_beside_us` does, against a folder under this
        // test's control rather than against wherever this happens to run.
        let looked = [dir.join(BRIDGE_EXE)]
            .iter()
            .map(|at| at.with_file_name(OLDER_BRIDGE_EXE))
            .find(|at| at.is_file());
        assert_eq!(looked.as_deref(), Some(older.as_path()));

        // **And nothing this application searches is ever the old name.**
        // `choose_executable` judges a path it is handed and does not look at
        // what the file is called — hand it an old bridge and it will take it.
        // What keeps that from happening is that every candidate is built
        // from `BRIDGE_EXE`, so this is the assertion that matters.
        assert!(
            candidate_executables()
                .iter()
                .all(|at| at.file_name().is_some_and(|name| name == BRIDGE_EXE)),
            "something in the search is not {BRIDGE_EXE}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Whether a bridge on disk understands being asked to hide its console.
///
/// **Asked of the file, and the older answer is the safe one.** A bridge that
/// does not know a flag refuses to start at all — which is right of it, and
/// means sending this blind would turn a window nobody wanted into no
/// telemetry whatsoever. A binary too old to carry a version marker is treated
/// as too old to know, which it is.
#[cfg(unix)]
fn knows_about_hiding(exe: &Path) -> bool {
    /// The release it arrived in.
    const SINCE: &str = "0.6.3";

    version_in_executable(exe)
        .is_some_and(|said| crate::overlay::bridge_update::compare_versions(&said, SINCE).is_ge())
}

#[cfg(all(test, unix))]
mod hiding_tests {
    #![allow(clippy::expect_used)]

    use super::*;

    /// A bridge carrying a version marker, as one does.
    fn a_bridge(dir: &Path, version: Option<&str>) -> PathBuf {
        let at = dir.join(BRIDGE_EXE);
        let mut bytes = b"MZ".to_vec();
        bytes.extend_from_slice(&[0u8; 64]);
        if let Some(version) = version {
            bytes.extend_from_slice(format!("{VERSION_MARKER_PREFIX}{version};").as_bytes());
        }
        std::fs::write(&at, bytes).expect("a fixture");
        at
    }

    /// **An old bridge must not be asked.** An unrecognised flag is a hard
    /// refusal there — rightly — so asking blind turns a window nobody wanted
    /// into no telemetry at all, which is much the worse of the two.
    #[test]
    fn only_a_bridge_that_knows_the_word_is_asked_to_hide() {
        let dir = std::env::temp_dir().join(format!("acpe-hiding-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");

        assert!(knows_about_hiding(&a_bridge(&dir, Some("0.6.3"))));
        assert!(knows_about_hiding(&a_bridge(&dir, Some("0.7.0"))));
        assert!(!knows_about_hiding(&a_bridge(&dir, Some("0.6.2"))));
        assert!(!knows_about_hiding(&a_bridge(&dir, Some("0.6.1"))));
        // No marker at all is a bridge older than the marker, which is older
        // than this.
        assert!(!knows_about_hiding(&a_bridge(&dir, None)));
        assert!(!knows_about_hiding(&dir.join("not-there.exe")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// And one of the two words is always sent: the bridge has no terminal
    /// anybody is watching either way.
    #[test]
    fn something_is_always_said_about_the_terminal() {
        let dir = std::env::temp_dir().join(format!("acpe-hiding-said-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");

        for version in [Some("0.6.3"), Some("0.6.1"), None] {
            let at = a_bridge(&dir, version);
            let said = what_to_tell_it(244210, &at);
            assert!(
                said.iter()
                    .any(|arg| arg == "--background" || arg == "--quiet"),
                "{version:?} got neither: {said:?}"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
