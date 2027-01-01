pub mod keys;
pub mod platform;
pub mod ui;

use crate::ui::UIState;
use ac_core::RingBuffer;
use ac_core::analyzer::{AnalysisResult, TelemetryAnalyzer};
use ac_core::config::AppConfig;
use ac_core::content_manager::ContentManager;
use ac_core::engineer::{Engineer, Recommendation};
use ac_core::games::{Capabilities, Car, Fixed, Game, Reading, Session, Source, Status};
use ac_core::process::ProcessWatcher;
use ac_core::records::RecordManager;
use ac_core::session_info::SessionInfo;
use ac_core::setup_manager::SetupManager;
use ac_core::updater::Updater;

use clap::ValueEnum;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use tracing::metadata::LevelFilter;
use tracing::{error, info, warn};
use tracing_subscriber::Layer;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Create a log file, making its directory first.
fn open_log_file(path: &PathBuf) -> Result<File, std::io::Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    File::create(path)
}

pub fn setup_logging(
    file: Option<&PathBuf>,
    level: AppLogLevel,
) -> Result<(), Box<dyn std::error::Error>> {
    // The app data directory first: "logs" relative to the working directory
    // is not writable when the app is launched from a shortcut or installed
    // under Program Files, and a failure here used to abort startup before
    // the TUI was ever drawn.
    let default_path = ac_core::config::app_dir()
        .join("logs")
        .join("ac_engineer.log");
    let fallback_path = PathBuf::from("logs").join("ac_engineer.log");

    let file = match file {
        Some(explicit) => open_log_file(explicit)?,
        None => match open_log_file(&default_path) {
            Ok(file) => file,
            Err(error) => {
                eprintln!(
                    "Could not open {}: {error}. Falling back to {}.",
                    default_path.display(),
                    fallback_path.display()
                );
                open_log_file(&fallback_path)?
            }
        },
    };

    let debug_log = tracing_subscriber::fmt::layer()
        .with_writer(file)
        .with_line_number(true)
        .with_thread_ids(true)
        .with_file(true)
        .with_span_events(FmtSpan::ACTIVE)
        .with_ansi(false)
        .compact();

    tracing_subscriber::registry()
        .with(debug_log.with_filter(LevelFilter::from(level)))
        .init();

    info!(
        "Pro Engineer v{} Logger Initialized",
        ac_core::updater::CURRENT_VERSION
    );
    Ok(())
}

pub trait SafeLock<T> {
    fn safe_lock(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> SafeLock<T> for Mutex<T> {
    fn safe_lock(&self) -> std::sync::MutexGuard<'_, T> {
        match self.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Dashboard,
    Telemetry,
    Engineer,
    Setup,
    Analysis,
    Strategy,
    Ffb,
    Settings,
    Guide,
    /// Sharing this session, and watching somebody else's.
    Lan,
}

impl AppTab {
    pub fn next(&self) -> Self {
        match self {
            AppTab::Dashboard => AppTab::Telemetry,
            AppTab::Telemetry => AppTab::Engineer,
            AppTab::Engineer => AppTab::Setup,
            AppTab::Setup => AppTab::Analysis,
            AppTab::Analysis => AppTab::Strategy,
            AppTab::Strategy => AppTab::Ffb,
            AppTab::Ffb => AppTab::Settings,
            AppTab::Settings => AppTab::Guide,
            AppTab::Guide => AppTab::Lan,
            AppTab::Lan => AppTab::Dashboard,
        }
    }

    pub fn previous(&self) -> Self {
        match self {
            AppTab::Dashboard => AppTab::Lan,
            AppTab::Lan => AppTab::Guide,
            AppTab::Guide => AppTab::Settings,
            AppTab::Settings => AppTab::Ffb,
            AppTab::Ffb => AppTab::Strategy,
            AppTab::Strategy => AppTab::Analysis,
            AppTab::Analysis => AppTab::Setup,
            AppTab::Setup => AppTab::Engineer,
            AppTab::Engineer => AppTab::Telemetry,
            AppTab::Telemetry => AppTab::Dashboard,
        }
    }
}

/// An address being typed, and which box it belongs to.
///
/// Two fields rather than a free-for-all: what a person types is an address,
/// and the two things an address can be here are where a session goes and
/// where one is listened for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typing {
    pub what: TypingInto,
    /// What has been typed so far. Kept apart from the wish until Enter, so a
    /// half-typed host does not tear a working link down on every keystroke.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypingInto {
    /// `host:port` — where this session is sent.
    SendTo,
    /// `ip:port` — where somebody else's session is listened for.
    ListenOn,
}

impl TypingInto {
    pub fn label(self) -> &'static str {
        match self {
            TypingInto::SendTo => "send to",
            TypingInto::ListenOn => "listen on",
        }
    }

    /// What to show somebody who has typed nothing yet.
    pub fn hint(self) -> &'static str {
        match self {
            TypingInto::SendTo => "192.168.1.42:9001",
            TypingInto::ListenOn => "0.0.0.0:9001",
        }
    }
}

/// What a confirmation is about to do to the game folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayAction {
    Install,
    Uninstall,
}

/// The first-run overlay offer: ask once, install if wanted, then say how to
/// use it. Anything past that is the ordinary status card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayOnboarding {
    Offer,
    Tips,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppStage {
    Launcher,
    Running,
}

/// Sector count to assume until the reading says otherwise. AC's own tracks are
/// almost all three-sector.
pub const DEFAULT_SECTOR_COUNT: i32 = 3;

/// Frame and tick timing, for the footer readout.
#[derive(Debug, Clone, Copy)]
pub struct PerfStats {
    /// Duration of the last completed render.
    pub frame_time: std::time::Duration,
    /// When the background tick last finished.
    pub last_tick: Instant,
}

impl Default for PerfStats {
    fn default() -> Self {
        Self {
            frame_time: std::time::Duration::ZERO,
            last_tick: Instant::now(),
        }
    }
}

impl PerfStats {
    /// Frames per second implied by the last frame's duration.
    ///
    /// Zero while nothing has been drawn yet, rather than dividing by zero and
    /// reporting infinity.
    pub fn fps(&self) -> f32 {
        let secs = self.frame_time.as_secs_f32();
        if secs > 0.0 { 1.0 / secs } else { 0.0 }
    }

    /// How long since the background tick last completed.
    pub fn tick_age(&self) -> std::time::Duration {
        self.last_tick.elapsed()
    }
}

/// The car catalogue of the game this build reads.
///
/// The game is asked for its own scan rather than named here. Detection used
/// to be four hardcoded Windows drive letters, which found nothing on Linux —
/// so the catalogue was always empty, every lookup returned None, and
/// everything downstream silently did nothing. An empty catalogue is still a
/// normal state, so it is logged rather than treated as a failure.
fn scan_installed_cars(game: &Game, configured: Option<&std::path::Path>) -> ContentManager {
    let Some(backend) = game.backend() else {
        return ContentManager::new();
    };
    let cars = (backend.scan_cars)(configured);
    if cars.is_empty() {
        tracing::info!(
            game = game.name,
            "No installation found; car specs unavailable"
        );
    }
    ContentManager::from_cars(cars)
}

pub struct AppState {
    /// Which game this run is reading, out of the registry.
    ///
    /// The driver's choice, made on the launcher and kept in the
    /// configuration — not a guess from what is running. A field rather than
    /// a call so that it is decided in one place instead of being re-decided
    /// by every screen that needs to know, and changed only through
    /// [`select_game`](Self::select_game), which rebuilds everything hanging
    /// off it.
    pub game: &'static Game,
    /// The live connection to it, behind the trait rather than in front of it.
    ///
    /// This was an `AssettoCorsa` until v0.3.7, and every screen reached
    /// through it into AC's own shared-memory structs — which is how a folder
    /// per game ended up carrying no data across its own boundary.
    pub source: Option<Box<dyn Source + Send>>,
    /// This machine's own game, read only to be sent on while the screens
    /// follow somebody else — see [`AppState::relay_own_game`].
    ///
    /// **A connection of its own.** Opening `source` here would leave it
    /// open when watching stops, and the tick only fills in the session's
    /// car and track when it opens that one itself.
    relay_source: Option<Box<dyn Source + Send>>,
    /// The most recent reading, and the only thing the screens draw from.
    ///
    /// A demo run and a screenshot run put a made-up one here, which is why
    /// there is no separate mock: above this field a reading somebody invented
    /// and a reading the game published are the same thing.
    pub reading: Option<Reading>,
    pub setup_manager: SetupManager,
    pub content_manager: ContentManager,
    pub record_manager: RecordManager,
    pub updater: Updater,
    pub engineer: Engineer,
    pub analyzer: TelemetryAnalyzer,
    pub ui_state: UIState,
    /// Publishes frames to the in-game Lua overlay, when the shared block
    /// could be opened. `None` is not worth stopping for — the overlay simply
    /// never appears, and everything else works.
    pub overlay_writer: Option<ac_core::overlay::shared_writer::OverlayWriter>,
    /// Everywhere else the computed frame goes.
    ///
    /// Beside the writer rather than replacing it for now: the mapping is on a
    /// path with a great deal of behaviour hanging off it — the launcher card,
    /// the diagnostics screen, the backing-file probe — and moving that into a
    /// sink is its own change. What this adds is everything that is *not* the
    /// in-game panel, which is what had no way in at all.
    pub broadcast: ac_core::broadcast::Broadcaster,
    pub stage: AppStage,
    pub launcher_selection: usize,
    pub is_game_running: bool,
    /// Cached "is AC (or the simulator) running" check. The uncached scan
    /// reads every process on the system, and the launcher used to ask twice
    /// per frame.
    pub game_watcher: ProcessWatcher,
    pub is_connected: bool,
    pub active_tab: AppTab,
    pub session_info: SessionInfo,
    pub car_history: RingBuffer<Car>,
    pub session_history: RingBuffer<Session>,
    pub current_lap_cars: Vec<Car>,
    /// Where the car was round the lap at the last reading, and how many
    /// samples there were when it passed a line no lap was counted for.
    last_position: f32,
    uncounted_line: Option<usize>,
    pub current_lap_sessions: Vec<Session>,
    pub current_lap_number: i32,
    pub current_lap_sectors: [i32; 3],
    pub last_sector_index: i32,
    /// How many sectors this track publishes, from the reading. Not every track
    /// runs three — mods use two or four — and assuming three left the extra
    /// slots permanently zero, which `theoretical_best_lap_ms` reads as "no
    /// data" and so never produced a result on those tracks.
    pub track_sector_count: i32,
    pub recommendations: Vec<Recommendation>,
    /// The engineer on the radio: what to say, said, and its subtitle. See
    /// `ac_core::radio::Station`.
    pub radio: ac_core::radio::Station,
    /// The whole race: its plans, and how the one followed is holding. See
    /// `ac_core::race_plan`.
    pub race_plan: ac_core::race_plan::live::Planner,
    /// What the driver typed about the race, and the file it is typed into.
    /// `None` reads nothing off this machine, which is what a test wants.
    pub race_typed: ac_core::race_plan::Typed,
    pub race_file: Option<ac_core::race_plan::store::Store>,
    race_file_looked: Option<Instant>,
    /// The port the stream overlay is being served on, as last applied.
    obs_applied: Option<u16>,
    /// What the engineer said last session in this car at this track, so it
    /// can follow up on itself. `None` until there is one.
    pub last_time: Option<ac_core::followup::store::Remembered>,
    /// Where that is kept, and where this session is written down for the next
    /// one. In the core, so the window and the terminal answer the question
    /// the same way rather than each having their own idea of it.
    pub followup: ac_core::followup::store::Store,
    /// The driver's journal: one page a session, the same pages the window
    /// writes. See `ac_core::journal`.
    pub journal: ac_core::journal::store::Keeper,
    /// The car and track the lookup was done for, so it happens once and not
    /// on every reading.
    looked_back: Option<(String, String)>,
    /// When this session started, as it is written down. Its first lap sets
    /// it, which is also when there is anything worth remembering.
    session_started: String,
    pub analysis_results: Vec<AnalysisResult>,
    pub last_update: Instant,
    pub config: AppConfig,
    pub show_update_success: bool,
    pub show_first_run_prompt: bool,
    pub first_run_selection: usize,

    /// The overlay install card shown at startup: what was found in the game
    /// folder, and what the last install attempt did.
    /// Where the first-run overlay offer has got to.
    pub onboarding: OverlayOnboarding,
    pub show_overlay_card: bool,
    pub overlay_card_selection: usize,
    pub overlay_report: ac_core::overlay::install::InstallReport,
    /// Which `wineshm.exe` is serving the mapping, and whether it can.
    ///
    /// The third of the three pieces that have to agree about a frame, and the
    /// one that used to be unknowable: a bridge older than the struct maps too
    /// few bytes, CSP silently refuses to open it, and the panel sits saying
    /// "waiting for Pro Engineer" beside a mapping that is right there.
    pub bridge_status: ac_core::overlay::bridge::BridgeStatus,
    /// What the last fetch-a-newer-bridge attempt said. Empty until one is
    /// asked for.
    pub bridge_fetch_status: String,
    /// Whether this machine is ready to drive each game, and what the last
    /// set-up did — asked on a thread, drawn on the launcher.
    pub readiness: Arc<Mutex<ReadinessHeld>>,
    /// A bridge on the release page worth taking, found by the startup check.
    ///
    /// Filled by a background thread and never acted on by one: the check is
    /// automatic, the download is not. Pressing [B] is what spends bandwidth
    /// and replaces a binary, and doing that unasked to a file the user cannot
    /// rebuild is not a thing to do quietly.
    pub bridge_offer: Arc<Mutex<Option<ac_core::overlay::bridge_update::RemoteBridge>>>,
    pub overlay_install_status: String,
    /// Who is being watched, for the status line. `None` until one arrives.
    pub remote_sender: Option<String>,
    /// What the driver has asked the network to do.
    ///
    /// The wish, in `ac_core::lan`, so the window and this agree about every
    /// rule; the sockets below are reconciled against it once a tick, which is
    /// what makes a keypress mean something without a restart.
    pub lan: ac_core::lan::LanWish,
    /// The wish the sockets were last built from. Compared rather than
    /// applied: nothing is torn down that has not changed.
    pub lan_applied: ac_core::lan::LanWish,
    /// Somebody else's session, arriving whole.
    pub watching: Option<ac_core::broadcast::session::Listener>,
    /// This session, going out whole, to one address.
    pub sharing: Option<ac_core::broadcast::session::Sender>,
    /// Everybody on this network who is running the program.
    pub finder: Option<ac_core::broadcast::discovery::Discovery>,
    /// The list as of the last poll, for the screen to draw.
    pub peers: Vec<ac_core::broadcast::discovery::Peer>,
    /// Which of them the cursor is on.
    pub peer_cursor: usize,
    /// What the link is doing, for the screen that reports it.
    pub link: ac_core::broadcast::session::Link,
    /// An address being typed on the LAN tab, and nothing yet if nobody is.
    ///
    /// **The half the terminal did not have.** Its LAN screen could only aim
    /// at a machine picked out of the discovered list — which is fine until
    /// the list is empty, and it is empty on every network that does not carry
    /// multicast: guest Wi-Fi, an access point with client isolation, a mesh
    /// VPN, plenty of ordinary home routers. The window has had two text boxes
    /// since it got the feature; here there was no way in at all, so "it does
    /// not send to the other person" was the correct behaviour of a screen
    /// with no way to say who the other person is.
    pub typing: Option<Typing>,
    /// Why the network is not doing what was asked, when it is not.
    ///
    /// A port another program already holds is the ordinary failure, and it
    /// has to reach a screen: a tab that simply stayed empty would be the
    /// hardest way to find that out.
    pub lan_trouble: Option<String>,
    /// The last few finished laps and what the engineer made of each, ready
    /// for the frame.
    ///
    /// Kept rather than computed per frame: a debrief is a whole lap's worth of
    /// averages and it changes once a lap, while the frame goes out sixty times
    /// a second. Newest first, which is the order the panel draws them in.
    pub overlay_debrief: Vec<ac_core::overlay::frame::DebriefLap>,
    /// A result worth showing: the install or removal was asked for from the
    /// Settings tab, where a status line at the bottom of a card nobody is
    /// looking at is the same as no answer at all.
    pub overlay_result_popup: bool,
    /// The bridge report, and whether it is on screen.
    ///
    /// Held rather than computed per frame: it reads a file in `/dev/shm` and
    /// scans a binary for a version marker, which is not work to do sixty
    /// times a second behind a screen nobody has opened.
    pub show_overlay_diagnosis: bool,
    pub overlay_diagnosis: ac_core::overlay::diagnosis::Report,
    /// Asked for, not yet done. Writing into someone's game folder is worth a
    /// second keystroke — [U] and [I] are neighbours on the keyboard, and one
    /// of them deletes.
    pub overlay_confirm: Option<OverlayAction>,
    pub overlay_confirm_selection: usize,
    pub is_demo_mode: bool,
    /// Whether the reading being processed arrived from somebody else.
    ///
    /// Set around `process_tick_logic` while a watched session is pumped in,
    /// so what outlives the session — `records.json`, and what the engineer
    /// remembers for next time — can refuse it. A friend's lap is not this
    /// driver's personal best.
    watched_tick: bool,
    /// Whether the laps held now are somebody else's.
    ///
    /// The other half of `watched_tick`: once a friend goes quiet their laps
    /// are still in the list, and the first of this driver's own would be
    /// written down in the middle of them.
    laps_are_watched: bool,
    /// The one corner being worked on, across laps — see `ac_core::coach`.
    coach: ac_core::coach::Coach,
    /// What the coach said after the last lap, and which lap that was.
    pub focus: Option<(i32, ac_core::coach::Focus)>,
    pub demo_tick_counter: u64,
    pub show_help: bool,
    /// How long the last rendered frame took, and how long ago the background
    /// tick last completed.
    ///
    /// The render loop and the tick thread contend for the same state mutex,
    /// so when one stalls it is usually because the other is holding the lock.
    /// Neither was observable, which made that a guess.
    pub perf: PerfStats,
}

/// The launcher's last answer to "is this machine ready", and the set-up.
#[derive(Default)]
pub struct ReadinessHeld {
    pub asked: Option<std::time::Instant>,
    pub asking: bool,
    pub answer: Option<ac_core::readiness::Readiness>,
    pub fixing: bool,
    pub done: Vec<ac_core::readiness::Done>,
}

/// So `AppState::default()` and `AppState::new()` mean the same thing, which
/// is what a reader assumes and what clippy insists on.
impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let mut config = AppConfig::load().unwrap_or_default();
        let mut show_success = false;
        let is_first_run = config.last_run_version == "0.0.0" || config.last_run_version.is_empty();

        if config.last_run_version != ac_core::updater::CURRENT_VERSION {
            if !is_first_run {
                show_success = true;
            }
            config.last_run_version = ac_core::updater::CURRENT_VERSION.to_string();
            let _res = config.save();
        }

        // Which game this build reads: the one the driver chose, out of the
        // registry, so everything below asks the entry rather than naming a
        // simulator. Not "whichever is running" — two games publish under the
        // same three page names, and a confident wrong answer there costs a
        // bridge in the wrong Proton prefix and an engineer running the other
        // game's thresholds.
        let game = ac_core::games::registry::chosen(&config.game);

        let setup_manager = SetupManager::new(game.backend().and_then(|b| b.setups.as_ref()));
        setup_manager.set_documents_override(&config.ac_documents_path);

        // Built before the struct literal, where `config` is still ours to
        // read: it is moved into the state below.
        let broadcast = {
            let mut broadcaster = ac_core::broadcast::Broadcaster::new();
            // Configured, and off unless it is. This is telemetry about a
            // person; it leaves the machine because they said so.
            let target = config.overlay.broadcast_to.trim();
            // The switch as well as the address: a front end with a toggle
            // turns sharing off without losing where it was going, and this
            // has to mean the same thing on both of them.
            if !target.is_empty() && config.overlay.broadcast_enabled {
                match target.parse() {
                    Ok(address) => match ac_core::broadcast::udp::UdpSink::new(
                        address,
                        game.id,
                        config.overlay.broadcast_name.clone(),
                        config.overlay.broadcast_hz,
                    ) {
                        Ok(sink) => broadcaster.add(Box::new(sink)),
                        Err(error) => {
                            warn!(error = ?error, "Could not open the broadcast socket")
                        }
                    },
                    Err(error) => warn!(
                        target,
                        error = ?error,
                        "broadcast_to is not a host:port address"
                    ),
                }
            }
            // Anything on this machine may ask for the feed itself — see
            // `broadcast::subscribe`. A port already taken is a second copy
            // of this program, and the first one answers.
            if config.overlay.subscriptions
                && let Err(error) = broadcaster.accept_subscriptions(
                    ac_core::broadcast::subscribe::PORT,
                    config.overlay.subscriptions_from_lan,
                    game.id,
                    &config.overlay.broadcast_name,
                )
            {
                warn!(error = ?error, "Could not listen for feed subscriptions");
            }
            broadcaster
        };

        // What the network has been asked to do. Read here, acted on by
        // `reconcile_lan` on the first tick — see the field.
        let lan = ac_core::lan::LanWish::from_config(&config);

        let mut state = Self {
            game,
            source: None,
            relay_source: None,
            reading: None,
            is_demo_mode: false,
            watched_tick: false,
            laps_are_watched: false,
            coach: ac_core::coach::Coach::default(),
            focus: None,
            demo_tick_counter: 0,
            setup_manager,
            content_manager: scan_installed_cars(game, config.ac_install_override()),
            record_manager: RecordManager::new(),
            updater: Updater::new(),
            engineer: Engineer::new(&config),
            analyzer: TelemetryAnalyzer::new(),
            ui_state: UIState::new(),
            // Installed from the binary that writes the struct it reads, so
            // the two can never be out of step. Cheap and idempotent: it only
            // writes when the files differ.
            //
            // This is no longer the only attempt — see `ensure_overlay_installed`.
            // It used to be, and a first run that could not reach the game
            // folder for any reason left the panel uninstalled for the whole
            // session with nothing on screen to say so.
            overlay_writer: {
                ac_core::overlay::install::install_on_startup(config.ac_install_override());
                match ac_core::overlay::shared_writer::OverlayWriter::open() {
                    Ok(writer) => Some(writer),
                    Err(error) => {
                        info!(error = ?error, "In-game overlay unavailable");
                        None
                    }
                }
            },
            stage: AppStage::Launcher,
            launcher_selection: 0,
            is_game_running: false,
            game_watcher: match game.backend() {
                Some(backend) => ProcessWatcher::new(backend.processes)
                    .corroborated_by(backend.telemetry_is_reachable),
                None => ProcessWatcher::new(&[]),
            },
            is_connected: false,
            active_tab: AppTab::Dashboard,
            session_info: SessionInfo::default(),
            car_history: RingBuffer::new(config.history_size),
            session_history: RingBuffer::new(config.history_size),
            current_lap_cars: Vec::with_capacity(36000),
            last_position: 0.0,
            uncounted_line: None,
            current_lap_sessions: Vec::with_capacity(36000),
            current_lap_number: -1,
            current_lap_sectors: [0; 3],
            last_sector_index: 0,
            track_sector_count: DEFAULT_SECTOR_COUNT,
            recommendations: Vec::new(),
            radio: ac_core::radio::Station::new(),
            race_plan: ac_core::race_plan::live::Planner::new(),
            race_typed: ac_core::race_plan::Typed::default(),
            race_file: (!cfg!(test)).then(ac_core::race_plan::store::Store::new),
            race_file_looked: None,
            obs_applied: None,
            last_time: None,
            followup: ac_core::followup::store::Store::new(),
            // Never the driver's own journal under a test: a made-up lap in
            // it would be in every comparison after it.
            journal: ac_core::journal::store::Keeper::new(if cfg!(test) {
                ac_core::journal::store::Store::in_dir(
                    std::env::temp_dir().join(format!("acpe-journal-{}", std::process::id())),
                )
            } else {
                ac_core::journal::store::Store::new()
            }),
            looked_back: None,
            session_started: String::new(),
            analysis_results: Vec::new(),
            last_update: Instant::now(),
            config,
            show_update_success: show_success,
            show_first_run_prompt: is_first_run,
            first_run_selection: 0,
            onboarding: OverlayOnboarding::Done,
            show_overlay_card: false,
            overlay_card_selection: 0,
            overlay_report: ac_core::overlay::install::InstallReport {
                game_root: None,
                app_path: None,
                current: false,
                csp_present: false,
                panel_version: None,
                panel_release: None,
            },
            bridge_status: ac_core::overlay::bridge::BridgeStatus::NotRunning,
            bridge_fetch_status: String::new(),
            readiness: Arc::new(Mutex::new(ReadinessHeld::default())),
            bridge_offer: Arc::new(Mutex::new(None)),
            overlay_install_status: String::new(),
            overlay_debrief: Vec::new(),
            remote_sender: None,
            // **Nothing is opened here.** The wish is read from the
            // configuration and the sockets are built on the first tick by the
            // same reconciliation that handles every later change — one path
            // rather than two, so a copy that starts with sharing already on
            // and one that has it switched on afterwards behave identically.
            lan,
            lan_applied: ac_core::lan::LanWish::default(),
            watching: None,
            sharing: None,
            finder: None,
            peers: Vec::new(),
            peer_cursor: 0,
            typing: None,
            link: ac_core::broadcast::session::Link::default(),
            lan_trouble: None,
            broadcast,
            overlay_result_popup: false,
            show_overlay_diagnosis: false,
            overlay_diagnosis: ac_core::overlay::diagnosis::report(),
            overlay_confirm: None,
            overlay_confirm_selection: 1,
            show_help: false,
            perf: PerfStats::default(),
        };

        state.refresh_overlay_report();
        state.check_for_bridge_update();

        // A new install gets the offer; everyone else gets the status card, if
        // they have left it on. Neither happens on a game with no panel —
        // there is nothing to offer and nothing to report on.
        if !state.game_has_a_panel() {
            state.onboarding = OverlayOnboarding::Done;
        } else if state.config.overlay.onboarding_done {
            state.show_overlay_card = state.config.overlay.startup_card;
        } else {
            state.onboarding = OverlayOnboarding::Offer;
        }

        // A bridge that cannot serve the overlay overrides "do not show this at
        // startup". That preference means "stop telling me things are fine";
        // it cannot reasonably mean "stay quiet while the panel is broken", and
        // the alternative is a driver hunting through the game for a fault that
        // is not there.
        //
        // **Not running is not broken.** The bridge follows the game now, so
        // at startup it is not running at all — the ordinary state, and the
        // one that lets Steam start the game. Counted as broken, it put this
        // card over the launcher on every start, "do not show" or not.
        if state.game_has_a_panel()
            && !state.bridge_status.is_workable()
            && !matches!(
                state.bridge_status,
                ac_core::overlay::bridge::BridgeStatus::NotRunning
            )
            && state.overlay_report.current
            && state.onboarding == OverlayOnboarding::Done
        {
            state.show_overlay_card = true;
        }
        state
    }

    /// What kind of car is being driven, for the thresholds that depend on it.
    ///
    /// The catalogue's tags first — Assetto Corsa publishes them per car and
    /// they are the game's own answer — then the car id, which Competizione
    /// names exhaustively and Assetto Corsa names well enough. An unrecognised
    /// car comes back `Unknown`, and the engineer then keeps the driver's own
    /// thresholds rather than pressing a mod into a class it may not be in.
    /// What the car says its own hot pressure is, front and rear.
    ///
    /// Off the same catalogue entry the class comes from, so the two always
    /// describe one car. `None` on Competizione, which ships no such file, and
    /// for a car whose data could not be read.
    pub fn car_tyres(&self) -> Option<(f32, f32)> {
        let id = self
            .reading
            .as_ref()
            .map(|reading| reading.fixed.car_model.clone())
            .unwrap_or_default();
        self.content_manager
            .get_car_specs(&id)
            .and_then(|specs| specs.ideal_pressure)
    }

    /// Which adjustments this car's setup screen actually offers.
    ///
    /// Off the same catalogue entry the class and the pressures come from, so
    /// all three describe one car. `None` on Competizione and for a car whose
    /// data could not be read — the engineer asks the class then.
    pub fn car_adjustables(&self) -> Option<ac_core::games::catalogue::Adjustables> {
        let id = self
            .reading
            .as_ref()
            .map(|reading| reading.fixed.car_model.clone())
            .unwrap_or_default();
        self.content_manager
            .get_car_specs(&id)
            .and_then(|specs| specs.adjustable)
    }

    pub fn car_class(&self) -> ac_core::games::CarClass {
        let id = self
            .reading
            .as_ref()
            .map(|reading| reading.fixed.car_model.clone())
            .unwrap_or_default();
        let mut tags = self
            .content_manager
            .get_car_specs(&id)
            .map(|specs| vec![specs.class.clone()])
            .unwrap_or_default();
        // The game's own word for the class, where it publishes one —
        // rFactor 2 does, and keeps no `ui_car.json` to read it from.
        if let Some(class) = self
            .reading
            .as_ref()
            .map(|reading| reading.fixed.car_class.clone())
            .filter(|class| !class.is_empty())
        {
            tags.push(class);
        }
        ac_core::games::CarClass::identify(&id, &tags)
    }

    /// Whether the chosen game can run the in-game panel at all.
    ///
    /// It is a Custom Shaders Patch app and CSP is an Assetto Corsa mod, so on
    /// any other game the offer to install it, the status card and the install
    /// itself are all offering something that cannot work — and the card would
    /// then report the panel as missing for ever, in a game that has nowhere
    /// to put it.
    pub fn game_has_a_panel(&self) -> bool {
        self.game
            .backend()
            .is_some_and(|backend| backend.capabilities.in_game_panel)
    }

    /// Look at the game folder again and remember what is there.
    pub fn refresh_overlay_report(&mut self) {
        self.overlay_report =
            ac_core::overlay::install::describe(self.config.ac_install_override());
        self.bridge_status =
            ac_core::overlay::bridge::status(ac_core::overlay::bridge::BRIDGE_VERSION);
    }

    /// Put the panel in the game folder if it is not already there.
    ///
    /// The install used to happen once, while the application was being
    /// constructed, and never again. Every reason that attempt can fail — the
    /// game not installed yet, Steam not unpacked, a folder that briefly could
    /// not be written — therefore meant no panel for the whole session, with
    /// the failure recorded in a log file and nowhere a user would look. The
    /// report on screen said the panel was missing without ever saying that
    /// putting it there had been tried and had not worked.
    ///
    /// So: try again whenever the game folder is looked at afresh, and keep
    /// what happened. `install` compares the files first, so the normal case
    /// is a read of nineteen small files and no write at all.
    pub fn ensure_overlay_installed(&mut self) {
        use ac_core::overlay::install::{InstallOutcome, install};

        if !self.game_has_a_panel() {
            return;
        }
        self.refresh_overlay_report();
        if self.overlay_report.game_root.is_none() || self.overlay_report.current {
            return;
        }

        match install(self.config.ac_install_override()) {
            Ok(InstallOutcome::Installed { updated }) => {
                info!("Installed the in-game overlay ({updated} file(s) written)");
                self.overlay_install_status = format!("installed, {updated} file(s) written");
                // The report above was taken before the files were written, so
                // leaving it would have the card still reading "not installed"
                // over a panel that is now there.
                self.refresh_overlay_report();
            }
            Ok(InstallOutcome::AlreadyCurrent) => {}
            Ok(InstallOutcome::NoGameFound) => {}
            // The one that used to be silent. A game folder that cannot be
            // written to is the likeliest cause and the least guessable: it
            // looks exactly like the panel never having been installed.
            Err(error) => {
                warn!(error = ?error, "Could not install the in-game overlay");
                self.overlay_install_status = format!("could not install: {error}");
            }
        }
    }

    /// Recompute the debrief the panel is shown, newest lap first.
    ///
    /// `DEBRIEF_LAPS` of them, because that is what the frame carries — the
    /// panel cannot ask for a lap that was not published, so what it can show
    /// is decided here.
    pub fn rebuild_overlay_debrief(&mut self) {
        use ac_core::overlay::frame::{DEBRIEF_LAPS, DebriefLap};

        self.overlay_debrief = self
            .analyzer
            .laps
            .iter()
            .rev()
            .take(DEBRIEF_LAPS)
            .map(|lap| DebriefLap {
                lap_number: lap.lap_number.max(0) as u32,
                lap_time_ms: lap.lap_time_ms.max(0) as u32,
                sectors: [
                    lap.sectors[0].max(0) as u32,
                    lap.sectors[1].max(0) as u32,
                    lap.sectors[2].max(0) as u32,
                ],
                advice: {
                    let mut said = ac_core::debrief::debrief(lap, &self.config);
                    // The lap the coach looked at opens with what it said.
                    if let Some((_, focus)) = self
                        .focus
                        .as_ref()
                        .filter(|(number, _)| *number == lap.lap_number)
                    {
                        let ru = self.config.language == ac_core::config::Language::Russian;
                        said.insert(0, focus.as_recommendation(ru));
                    }
                    said
                },
            })
            .collect();
    }

    /// The best each sector has been this session.
    ///
    /// Theoretical: the best first sector and the best third need not have come
    /// from the same lap, and that is the comparison a driver makes anyway.
    fn best_sectors(&self) -> [u32; ac_core::overlay::frame::SECTORS] {
        let mut best = [0u32; ac_core::overlay::frame::SECTORS];
        for lap in &self.analyzer.laps {
            for (sector, time) in lap.sectors.iter().enumerate() {
                if *time <= 0 {
                    continue;
                }
                let time = *time as u32;
                if best[sector] == 0 || time < best[sector] {
                    best[sector] = time;
                }
            }
        }
        best
    }

    /// Ask the release page whether there is a bridge worth taking.
    ///
    /// Runs once at startup, on its own thread, and only *looks*. The overlay
    /// is dead on Linux without a bridge that matches the frame, and expecting
    /// people to know that and to check by hand is how a beta produces reports
    /// about a panel that never appears. Nothing is downloaded here — the card
    /// says what it found and [B] is what acts on it.
    ///
    /// Skipped on Windows, where there is no bridge, and skipped when the one
    /// already running is current — the common case should cost nothing.
    /// Ask all three pieces again. What `[R]` on the diagnostics screen does.
    pub fn refresh_overlay_diagnosis(&mut self) {
        self.overlay_diagnosis = ac_core::overlay::diagnosis::report();
    }

    pub fn check_for_bridge_update(&self) {
        use ac_core::overlay::bridge::{self, BridgeStatus};
        use ac_core::overlay::bridge_update;

        if cfg!(target_os = "windows") || matches!(self.bridge_status, BridgeStatus::NotRequired) {
            return;
        }

        // A bridge from this release, running and serving: nothing to offer,
        // and no reason to reach the network for it.
        if matches!(&self.bridge_status, BridgeStatus::Current(_)) {
            return;
        }

        let offer = self.bridge_offer.clone();
        let wanted = bridge::BRIDGE_VERSION;
        thread::spawn(move || {
            // This release's own bridge if it is published, and only otherwise
            // the newest. Asking for "the newest" offered a v0.3.4 bridge to a
            // v0.3.5 application, which is the version that cannot serve it.
            let Ok(remote) = bridge_update::best_for(wanted) else {
                // Offline, rate-limited, no release with a bridge in it. None
                // of those is worth a message on a card about the overlay.
                return;
            };

            let local = bridge::installed_executable()
                .as_deref()
                .and_then(bridge::version_in_executable);

            if bridge_update::should_fetch(&remote.version, local.as_deref(), wanted) {
                info!(
                    "A published bridge v{} is worth taking over the one here ({})",
                    remote.version,
                    local.as_deref().unwrap_or("unknown")
                );
                *offer.lock().unwrap_or_else(|e| e.into_inner()) = Some(remote);
            }
        });
    }

    /// The bridge the startup check found worth taking, if it found one.
    pub fn bridge_offer(&self) -> Option<ac_core::overlay::bridge_update::RemoteBridge> {
        self.bridge_offer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Fetch the published `wineshm.exe` and put it where this application
    /// looks for one.
    ///
    /// Blocking, and deliberately: it is one small file behind an explicit
    /// keystroke, and a spinner on a card that exists for ten seconds buys
    /// nothing. The card says what happened when it returns.
    ///
    /// Nothing here starts the bridge. Replacing a binary that is running is
    /// how you get a half-written executable, and the user has to restart it
    /// through protontricks anyway.
    /// Ask the core whether every game is ready to drive, on a thread, when
    /// the last answer is older than a few seconds.
    ///
    /// **Not on the drawing path.** The answer walks Steam's libraries, reads
    /// the panel's files and scans the bridge for its version; the launcher
    /// draws the last one and this keeps it fresh.
    pub fn refresh_readiness(&self) {
        let mut held = self
            .readiness
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let stale = held
            .asked
            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(6));
        if !stale || held.asking || held.fixing {
            return;
        }
        held.asking = true;
        held.asked = Some(std::time::Instant::now());
        let ru = self.config.language == ac_core::config::Language::Russian;
        let slot = Arc::clone(&self.readiness);
        let started = std::thread::Builder::new()
            .name("readiness".to_string())
            .spawn(move || {
                let answer = ac_core::readiness::survey(ru);
                let mut held = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                held.answer = Some(answer);
                held.asking = false;
            });
        if started.is_err() {
            held.asking = false;
        }
    }

    /// Put right everything the readiness list calls fixable, on a thread:
    /// the bridge, Assetto Corsa's panel, rFactor 2's plugin. On a keypress,
    /// never on its own.
    pub fn set_up_everything(&self) {
        let mut held = self
            .readiness
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if held.fixing {
            return;
        }
        held.fixing = true;
        held.done.clear();
        let ru = self.config.language == ac_core::config::Language::Russian;
        let slot = Arc::clone(&self.readiness);
        let started = std::thread::Builder::new()
            .name("set-up-everything".to_string())
            .spawn(move || {
                let done = ac_core::readiness::fix_all(ru);
                let mut held = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                held.done = done;
                held.fixing = false;
                held.asked = None;
            });
        if started.is_err() {
            held.fixing = false;
        }
    }

    pub fn fetch_bridge_now(&mut self) {
        use ac_core::overlay::bridge;
        use ac_core::overlay::bridge_update;

        if cfg!(target_os = "windows") {
            self.bridge_fetch_status =
                "Windows makes the mapping itself — there is no bridge to fetch".to_string();
            return;
        }

        // The bridge published with *this* release, not merely the newest one
        // there is. The two are usually different, because the bridge is not
        // republished every time.
        let wanted = bridge::BRIDGE_VERSION;
        let remote = match bridge_update::best_for(wanted) {
            Ok(remote) => remote,
            Err(error) => {
                self.bridge_fetch_status = format!("could not check GitHub: {error}");
                return;
            }
        };

        // Where the one already here is, or where one would go: beside the
        // running executable, which is where the release bundle puts it.
        let destination = bridge::installed_executable().or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|dir| dir.join(bridge::BRIDGE_EXE)))
        });
        let Some(destination) = destination else {
            self.bridge_fetch_status = "could not work out where to put the bridge".to_string();
            return;
        };

        let local = bridge::version_in_executable(&destination);
        if !bridge_update::should_fetch(&remote.version, local.as_deref(), wanted) {
            let here = local.as_deref().unwrap_or("?");
            // Naming which of the two situations it is. "Nothing to fetch"
            // used to be the answer both when everything was fine and when
            // the bridge was too old and no replacement existed — and in the
            // second case the panel does not work, so the message read as the
            // application refusing to help.
            self.bridge_fetch_status = if here == wanted {
                format!("the bridge here is v{here}, the one this application needs")
            } else {
                format!(
                    "the bridge here is v{here} and the newest published is v{} —                      no bridge for v{wanted} has been published yet, so build one:                      cargo build --release --target x86_64-pc-windows-gnu in the wineshm checkout",
                    remote.version
                )
            };
            return;
        }

        self.bridge_fetch_status = match bridge_update::download_to(&remote, &destination) {
            Ok(path) => format!(
                "fetched the bridge v{}{} into {} — restart it to pick it up",
                remote.version,
                if remote.version == wanted {
                    ""
                } else {
                    " (not this release's own; no bridge for it is published yet)"
                },
                path.display()
            ),
            Err(error) => format!("could not fetch v{}: {error}", remote.version),
        };
        self.refresh_overlay_report();
    }

    /// Remember that the offer has been made, whichever way it was answered.
    pub fn finish_onboarding(&mut self) {
        self.onboarding = OverlayOnboarding::Done;
        self.config.overlay.onboarding_done = true;
        let _ = self.config.save();
    }

    /// Take the overlay back out of the game folder.
    ///
    /// The panel's settings are CSP's, kept outside the app folder, so this is
    /// reversible: installing again finds them where they were.
    pub fn uninstall_overlay_now(&mut self) {
        self.overlay_install_status =
            match ac_core::overlay::install::uninstall(self.config.ac_install_override()) {
                Ok(0) => "nothing to remove".to_string(),
                Ok(removed) => format!("removed, {removed} file(s) — settings kept"),
                Err(error) => format!("could not remove: {error}"),
            };
        self.refresh_overlay_report();
    }

    /// Write the overlay app into the game folder now, and say what happened.
    /// Returns whether the panel is in the game afterwards.
    ///
    /// The application already does this at startup; this is the button for
    /// when the game moved, the files were deleted, or the panel is being
    /// installed for a copy of AC that was not there at launch.
    pub fn install_overlay_now(&mut self) -> bool {
        use ac_core::overlay::install::{InstallOutcome, install};

        let (said, there) = match install(self.config.ac_install_override()) {
            Ok(InstallOutcome::Installed { updated }) => {
                (format!("installed, {updated} file(s) written"), true)
            }
            Ok(InstallOutcome::AlreadyCurrent) => ("already up to date".to_string(), true),
            Ok(InstallOutcome::NoGameFound) => (
                "no Assetto Corsa found — set ac_install_path in config.json".to_string(),
                false,
            ),
            Err(error) => (format!("failed: {error}"), false),
        };
        self.overlay_install_status = said;
        self.refresh_overlay_report();
        there
    }

    /// Work with another game from now on.
    ///
    /// Everything that was built from the old entry is rebuilt or dropped:
    /// the live connection, because it is attached to the other game's pages
    /// and would keep reading them; the process watcher, because it is
    /// looking for the other game's executable; the setup store, because the
    /// two games keep setups in different places and one of them keeps none
    /// this program can read.
    ///
    /// The reading goes too. It is the last frame of a car in another
    /// simulator, and leaving it on screen under a new game's name is exactly
    /// the kind of quietly wrong that this project spends its tests on.
    pub fn select_game(&mut self, game: &'static Game) {
        if game.id == self.game.id {
            return;
        }
        self.config.game = game.id.to_string();
        let _res = self.config.save();
        self.apply_game(game);
    }

    /// The same, without writing the choice down.
    ///
    /// Split out because saving is a side effect on the *user's* configuration
    /// file, and a test that exercised `select_game` wrote a game into it and
    /// then every other test in the process started up as that game. Tests use
    /// this; the launcher uses the one above.
    fn apply_game(&mut self, game: &'static Game) {
        info!("Working with {} from now on", game.name);
        self.game = game;

        self.source = None;
        self.reading = None;
        self.is_connected = false;
        self.is_game_running = false;
        self.game_watcher = match game.backend() {
            Some(backend) => ProcessWatcher::new(backend.processes)
                .corroborated_by(backend.telemetry_is_reachable),
            None => ProcessWatcher::new(&[]),
        };

        self.setup_manager = SetupManager::new(game.backend().and_then(|b| b.setups.as_ref()));
        self.setup_manager
            .set_documents_override(&self.config.ac_documents_path);

        // The panel belongs to one game. Switching to a game that cannot run
        // it takes the card and the offer away rather than leaving a driver
        // looking at the state of an overlay their simulator has nowhere to
        // load.
        if !self.game_has_a_panel() {
            self.show_overlay_card = false;
            self.onboarding = OverlayOnboarding::Done;
        }
    }

    pub fn enable_demo_simulation(&mut self) {
        self.is_demo_mode = true;
        self.is_connected = true;
        self.is_game_running = true;

        self.session_info = SessionInfo {
            car_name: "Ferrari SF70H".to_string(),
            track_name: "Autodromo Nazionale Monza".to_string(),
            track_config: "GP".to_string(),
            player_name: "Pro Sim Racer".to_string(),
            session_type: "Practice".to_string(),
            lap_count: 6,
            session_time_left: 1_800_000.0,
            max_rpm: 12500,
            max_fuel: 110.0,
        };

        // The half of the demo reading that does not move. `update_demo_tick`
        // fills in the car and the session sixty times a second on top of it.
        self.reading = Some(Reading {
            // The demo stands in for a running Assetto Corsa, so it reports
            // what one reports.
            capabilities: Capabilities::all(),
            fixed: Fixed {
                max_rpm: 12500,
                max_fuel_litres: 110.0,
                car_model: "ks_ferrari_sf70h".to_string(),
                track: "monza".to_string(),
                ..Default::default()
            },
            ..Default::default()
        });

        // **Five laps, not one.** The demo is what somebody opens before
        // they have driven anything, and the Analysis tab is the half of this
        // program that is *about* comparing: with one lap there is no
        // reference to overlay, the lap picker has a single entry, the corner
        // table has nothing to subtract and the delta is flat. Every one of
        // those screens photographed as empty, which is what a driver saw and
        // reported as the tab "not being in the demo".
        //
        // They differ the way real laps do — a second or so apart, and quicker
        // where the driving is quicker — so the corner report has a genuine
        // loss to name rather than a rounding error.
        const DEMO_LAPS: i32 = 5;
        if self.analyzer.laps.is_empty() {
            for lap in 0..DEMO_LAPS {
                // Lap 3 is the quick one; the others give away up to a second and
                // a half, and give it away in the corners rather than everywhere.
                let off_the_pace = (lap - 2).abs() as f32 * 0.6;
                let mut trace_points = Vec::with_capacity(300);
                for i in 0..300 {
                    let t = i as f32 * 0.05;
                    let spd = 180.0 + (t * 2.0).sin() * 70.0
                        - off_the_pace * (t * 2.0).sin().max(0.0) * 6.0;
                    let px = (t * 0.8).cos() * 150.0;
                    let py = (t * 0.8).sin() * 80.0;
                    trace_points.push(ac_core::analyzer::TelemetryPoint {
                        rpms: 4000,
                        time_ms: i * 50,
                        distance: i as f32 * 10.0,
                        speed: spd,
                        gas: 0.9,
                        brake: 0.0,
                        steer: (t * 0.8).sin() * 0.4,
                        gear: 6,
                        lat_g: (t * 0.8).sin() * 1.5,
                        lon_g: (t * 1.5).cos() * 1.2,
                        x: px,
                        y: py,
                        slip_avg: 0.02,
                        detail: Default::default(),
                    });
                }

                let lap_time_ms = 81452 + (off_the_pace * 1000.0) as i32;
                let mock_lap = ac_core::analyzer::LapData {
                    lap_number: lap + 1,
                    lap_time_ms,
                    windows_unproven: false,
                    z_south: true,
                    no_wheel_slip: false,
                    no_front_slide: false,
                    no_steering: false,
                    // The three add up to the lap, which is what the sector table
                    // checks and what a driver adds up by eye.
                    sectors: [
                        24120 + (off_the_pace * 300.0) as i32,
                        28350 + (off_the_pace * 400.0) as i32,
                        lap_time_ms - 24120 - 28350 - (off_the_pace * 700.0) as i32,
                    ],
                    valid: true,
                    car_model: "Ferrari SF70H".to_string(),
                    track_name: "Autodromo Nazionale Monza".to_string(),
                    // Monza, so the corner report has real metres to work in.
                    track_length_m: 5793.0,
                    // Monza's own figure, as the game would publish it.
                    track_length_measured: false,
                    save_date: "2026-07-31".to_string(),
                    from_file: false,
                    air_temp: 22.5,
                    road_temp: 34.0,
                    track_grip: 98.0,
                    timestamp: "14:32:05".to_string(),
                    max_speed: 342.5 - off_the_pace * 2.0,
                    avg_speed: 254.2 - off_the_pace * 3.0,
                    avg_pressure: Some(27.4),
                    min_corner_speed_avg: 78.5,
                    fuel_used: 2.85,
                    energy_used: 0.0,
                    gear_shifts: 42,
                    peak_lat_g: 2.45,
                    peak_brake_g: 4.85,
                    avg_tyre_temp: [88.5, 87.2, 91.0, 89.4],
                    max_brake_temp: [580.0, 565.0, 490.0, 485.0],
                    pressure_deviation: Some(0.15),
                    suspension_travel_hist: [12.4, 11.8, 14.2, 13.9],
                    avg_wheels_pressure: [27.4, 27.6, 27.5, 27.3],
                    avg_tyre_temp_i: [89.2, 88.0, 92.1, 90.5],
                    avg_tyre_temp_m: [86.4, 85.2, 89.0, 87.8],
                    avg_tyre_temp_o: [82.1, 81.0, 85.2, 84.0],
                    avg_brake_temp: [450.0, 442.0, 380.0, 375.0],
                    // Metres, as AC publishes them. The renderer scales to mm.
                    avg_ride_height: [0.025, 0.055],
                    damper_histograms: [[25.0, 35.0, 20.0, 20.0]; 4],
                    throttle_smoothness: 94.2,
                    steering_smoothness: 91.8,
                    trail_braking_score: 88.4,
                    coasting_percent: 4.2,
                    pedal_overlap_percent: 1.1,
                    full_throttle_percent: 68.5,
                    grip_usage_percent: 94.8,
                    oversteer_count: 1,
                    understeer_count: 2,
                    lockup_count: 0,
                    scrubbing_incidents: 0,
                    max_steering_over_rotation: 0.0,
                    radar_stats: ac_core::analyzer::RadarStats {
                        consistency: 94.0,
                        aggression: 88.0,
                        smoothness: 93.0,
                        tyre_mgmt: 91.0,
                    },
                    telemetry_trace: trace_points,
                    bounds_min_x: -160.0,
                    bounds_max_x: 160.0,
                    bounds_min_y: -90.0,
                    bounds_max_y: 90.0,
                };

                self.analyzer.laps.push(mock_lap);
            }
            // The quickest, found rather than assumed — the loop above may be
            // reordered and this must not become a lie about which lap is the
            // reference every other screen compares against.
            self.analyzer.best_lap_index = self
                .analyzer
                .laps
                .iter()
                .enumerate()
                .min_by_key(|(_, lap)| lap.lap_time_ms)
                .map(|(index, _)| index);
        }

        self.update_demo_tick();
    }

    pub fn update_demo_tick(&mut self) {
        self.demo_tick_counter = self.demo_tick_counter.wrapping_add(1);
        let t = (self.demo_tick_counter as f32) * 0.05;

        let speed = 180.0 + (t * 1.5).sin() * 90.0;
        let rpm = (8500.0 + (t * 1.5).sin() * 3200.0) as i32;
        let gear = ((speed / 45.0) as i32).clamp(0, 6);
        let gas = (0.5 + (t * 1.2).cos() * 0.5).clamp(0.0, 1.0);
        let brake = if (t * 1.2).cos() < -0.4 { 0.75 } else { 0.0 };
        let steer = (t * 0.7).sin() * 0.35;
        let lat_g = (t * 0.7).sin() * 1.6;
        let lon_g = (t * 1.2).cos() * 1.3;

        let car = Car {
            speed_kmh: speed,
            rpm,
            gear,
            fuel_litres: 34.2,
            throttle: gas,
            brake,
            clutch: 0.0,
            steer_angle: steer,
            acc_g: [lat_g, 0.0, lon_g],
            tyre_pressure_psi: [27.4, 27.6, 27.5, 27.3],
            tyre_temp_inner_c: [89.2 + (t.sin() * 2.0), 88.0, 92.1, 90.5],
            tyre_temp_middle_c: [86.4 + (t.sin() * 2.0), 85.2, 89.0, 87.8],
            tyre_temp_outer_c: [82.1 + (t.sin() * 2.0), 81.0, 85.2, 84.0],
            brake_temp_c: [450.0 + (t.cos() * 30.0), 442.0, 380.0, 375.0],
            air_temp_c: 22.5,
            road_temp_c: 34.0,
            tc: 3.0,
            abs: 2.0,
            ..Default::default()
        };

        let session = Session {
            status: Status::Live,
            surface_grip: 0.98,
            completed_laps: 5,
            current_lap_ms: ((t * 1000.0) as i32) % 81452,
            last_lap_ms: 81452,
            best_lap_ms: 81452,
            position: 2,
            fuel_per_lap: 2.85,
            ..Default::default()
        };

        let reading = self.reading.get_or_insert_with(Reading::default);
        reading.car = car;
        reading.session = session;
        self.plan_the_race();
    }

    /// Keep the race plan level with the driving, and tell the radio.
    ///
    /// The planner answers at once unless something it rests on changed. What
    /// was typed is looked for every couple of seconds rather than every tick:
    /// the window writes that file, and this is how it reaches here without a
    /// restart.
    pub fn plan_the_race(&mut self) {
        const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(2);
        if self
            .race_file_looked
            .is_none_or(|when| when.elapsed() >= LOOK_EVERY)
        {
            self.race_file_looked = Some(Instant::now());
            if let Some(typed) = self.race_file.as_mut().and_then(|file| file.changed()) {
                self.race_typed = typed;
            }
        }
        let unproven = self.windows_unproven();
        let settings = ac_core::race_plan::facts::Settings::of(&self.config, unproven);
        // The demo's laps carry names a person can read, and its reading the
        // game's own: the same car under two names.
        let demo = self.is_demo_mode.then(|| {
            self.reading.clone().map(|mut reading| {
                reading.fixed.car_model = self.session_info.car_name.clone();
                reading.fixed.track = self.session_info.track_name.clone();
                reading
            })
        });
        let reading = match &demo {
            Some(posed) => posed.as_ref(),
            None => self.reading.as_ref(),
        };
        self.race_plan
            .observe(reading, &self.analyzer.laps, &self.race_typed, &settings);
        self.radio.set_plan(self.race_plan.call());
        self.radio
            .set_coach(self.focus.as_ref().map(|(_, focus)| focus));
    }

    /// Whether this program's own numbers for tyres and brakes were never held
    /// against the game being read, or, with nothing read yet, the chosen one.
    pub fn windows_unproven(&self) -> bool {
        self.capabilities()
            .or_else(|| {
                let game = ac_core::games::registry::chosen(&self.config.game);
                game.backend().map(|backend| backend.capabilities)
            })
            .is_some_and(|measures| measures.windows_unproven)
    }

    pub fn car(&self) -> Option<&Car> {
        self.reading.as_ref().map(|reading| &reading.car)
    }

    pub fn session(&self) -> Option<&Session> {
        self.reading.as_ref().map(|reading| &reading.session)
    }

    pub fn fixed(&self) -> Option<&Fixed> {
        self.reading.as_ref().map(|reading| &reading.fixed)
    }

    /// What the game being read can measure, if one is being read at all.
    ///
    /// `None` is **not** "nothing measured": it is "no game", which answers a
    /// different question. A lap loaded from a file has sector times in it
    /// whether or not a simulator is running, so a screen drawing saved data
    /// must not be told the game does not publish them.
    pub fn capabilities(&self) -> Option<ac_core::games::Capabilities> {
        self.reading.as_ref().map(|reading| reading.capabilities)
    }

    pub fn process_tick_logic(&mut self, reading: Reading) {
        // Both are `Copy`, so the reading can be kept whole for the screens
        // while the tick works from its two halves.
        let (car, session) = (reading.car, reading.session);
        let track_length_m = reading.fixed.track_length_m;
        // The sector count was read by nothing, so every track was treated as
        // three-sector.
        let sector_count = reading.fixed.sector_count;
        if sector_count > 0 && sector_count as usize <= self.current_lap_sectors.len() {
            self.track_sector_count = sector_count;
        }
        let capabilities = reading.capabilities;

        // **The car and the track can change without this program restarting.**
        // They were read once, in `connect_memory`, and the shared memory stays
        // mapped when a driver goes back to the menu and picks something else —
        // so every lap after that was recorded under the previous car's name,
        // written into the previous car's record, and compared against a
        // reference set in a different car on a different circuit. The measured
        // circuit length carried over too, stamping Spa's 7004 m onto laps of
        // Monza.
        //
        // **An empty name is not a different car.** Both games publish nothing
        // for a frame or two between sessions and at the menu, and treating
        // that as a change would throw away the session's laps every time the
        // driver looked at a menu. Blank is "nothing reported this instant",
        // which is the distinction this whole program is built on.
        //
        // The demo is skipped: it sets names a person can read, and it is not
        // a game changing under us.
        let reported_car = reading.fixed.car_model.trim();
        let reported_track = reading.fixed.track.trim();
        if !self.is_demo_mode && !reported_car.is_empty() && !reported_track.is_empty() {
            let changed = self.session_info.car_name != reported_car
                || self.session_info.track_name != reported_track
                || self.session_info.track_config != reading.fixed.track_config;
            if changed {
                // Nothing to throw away the first time a car is seen: the
                // connection has only just been made and the laps are this
                // session's.
                let had_one = !self.session_info.car_name.is_empty();
                self.session_info.car_name = reported_car.to_string();
                self.session_info.track_name = reported_track.to_string();
                self.session_info.track_config = reading.fixed.track_config.clone();
                self.session_info.player_name = reading.fixed.driver_name.clone();
                self.session_info.max_rpm = reading.fixed.max_rpm;
                self.session_info.max_fuel = reading.fixed.max_fuel_litres;
                if had_one {
                    info!(
                        "Now {} at {}; the laps before this belonged to another car",
                        self.session_info.car_name, self.session_info.track_name
                    );
                    self.forget_the_laps();
                }
            }
        }

        // **And so can the driver.** The same car at the same track is not a
        // change the block above can see, and it is the usual case between two
        // friends: without this one list held both people's laps.
        if !self.is_demo_mode && self.laps_are_watched != self.watched_tick {
            self.laps_are_watched = self.watched_tick;
            if !self.analyzer.laps.is_empty() || !self.current_lap_cars.is_empty() {
                self.forget_the_laps();
                self.analyzer.set_track_length(track_length_m);
            }
            self.engineer.reset_fuel_tracking();
            self.session_started.clear();
            self.looked_back = None;
            self.last_time = None;
        }

        self.reading = Some(reading);

        self.update_live_buffers(&car, &session);
        self.update_session_info(&session);
        self.engineer.update_config(&self.config);
        // Beside the config, and for the same reason: it is a property of the
        // run rather than of the tick, and the engineer withholds everything
        // until it is told. A tick that forgot this would produce an engineer
        // with nothing to say, which is loud — the alternative default is a
        // wrong verdict, which is not.
        self.engineer.update_capabilities(capabilities);
        // And what kind of car it is, which decides what those measurements
        // are supposed to look like. The game's own tags where there are any —
        // Assetto Corsa ships them beside each car — and the car's id
        // otherwise, which is descriptive in both games.
        self.engineer.update_car_class(self.car_class());
        self.engineer.update_car_tyres(self.car_tyres());
        self.engineer.update_car_adjustables(self.car_adjustables());
        self.engineer.update(&car, &session, &self.session_info);

        // The engineer sets `current_delta` from AC's own performance meter,
        // which is measured against whatever reference the game picked. With
        // the ghost delta enabled, compare against our own recorded best lap
        // instead — `calculate_ghost_delta` existed for this and had no caller
        // outside its unit test, which is also why the Settings toggle did
        // nothing at all.
        if self.config.show_ghost_delta
            && let Some(best) = self
                .analyzer
                .best_lap_index
                .and_then(|i| self.analyzer.laps.get(i))
            && let Some(delta) = ac_core::analyzer::calculate_ghost_delta(
                best,
                session.track_position,
                session.current_lap_ms as f32 / 1000.0,
            )
        {
            self.engineer.stats.current_delta = delta;
        }

        self.plan_the_race();
        // Put away above; borrowed back from there, a field apart from the
        // radio's own.
        if let Some(reading) = &self.reading {
            self.radio.look(reading);
            self.radio.tick(
                &self.config.radio,
                &reading.fixed,
                &car,
                &session,
                &self.engineer,
                &self.recommendations,
            );
        }
        self.publish_overlay_frame(&car, &session);

        // Sector splits are captured on the transition *out* of a sector,
        // when AC publishes the one just finished in `last_sector_time`. The
        // final sector is the exception: its transition is the lap rollover,
        // which races the `completed_laps` increment handled below. Whichever
        // AC publishes first decides whether the last split lands in this lap
        // or the next one, so it is derived from the lap time at lap close
        // instead — see `close_current_lap_sectors`.
        let current_sector = session.current_sector;
        if current_sector != self.last_sector_index {
            let finished = self.last_sector_index;
            let is_final_sector = finished == self.track_sector_count - 1;
            if finished >= 0
                && (finished as usize) < self.current_lap_sectors.len()
                && !is_final_sector
            {
                self.current_lap_sectors[finished as usize] = session.last_sector_ms;
            }
            self.last_sector_index = current_sector;
        }

        let completed_laps = session.completed_laps;
        if self.current_lap_number == -1 {
            self.current_lap_number = completed_laps;
        }

        if completed_laps != self.current_lap_number {
            if completed_laps == self.current_lap_number + 1 {
                let last_lap_time = session.last_lap_ms;
                if last_lap_time > 10000 && !self.current_lap_cars.is_empty() {
                    self.close_current_lap_sectors(last_lap_time);
                    if let Some(game) = self.capabilities() {
                        self.analyzer.driven_in(game);
                    }
                    let laps_before = self.analyzer.laps.len();
                    self.analyzer.process_lap(
                        self.current_lap_number,
                        last_lap_time,
                        &self.current_lap_cars,
                        &self.current_lap_sessions,
                        self.current_lap_sectors,
                        self.session_info.car_name.clone(),
                        self.session_info.track_name.clone(),
                        // The class's own figure where there is one, so a lap's
                        // pressure deviation is measured against the pressure
                        // the car is meant to run at rather than a GT3's.
                        ac_core::engineer::hot_pressure(
                            &self.config,
                            self.car_class(),
                            self.car_tyres(),
                            0,
                        ),
                        self.config.update_rate,
                    );
                    // The lap the analyser has just closed is the one the panel
                    // wants to hear about, so the debrief is built here and not
                    // in the publisher: once a lap rather than sixty times a
                    // second, and the sentences are identical every frame in
                    // between.
                    // **The one thing, against the session's best.** Once a
                    // lap, here, where the lap has just been closed — and
                    // before the debrief is built, so the panel's debrief of
                    // this lap opens with it.
                    let ru = self.config.language == ac_core::config::Language::Russian;
                    // A ghost the driver loaded is the lap to learn from, when
                    // it is of this car at this track.
                    if let (Some(latest), Some(best)) = (
                        self.analyzer.laps.last(),
                        ac_core::coach::reference(
                            &self.analyzer.laps,
                            self.analyzer.best_lap_index,
                            self.analyzer.reference_lap.as_ref(),
                        ),
                    ) {
                        let lap_number = latest.lap_number;
                        self.focus = self
                            .coach
                            .after_lap(latest, best, ru)
                            .map(|focus| (lap_number, focus));
                    }
                    self.rebuild_overlay_debrief();

                    // Car specs sharpen the *estimated* reference time, but
                    // they are an enrichment, not a precondition. This whole
                    // block used to be nested inside `if let Some(car_specs)`,
                    // so on any machine where the AC install could not be
                    // found — every Linux machine, before ac_paths — no
                    // record was ever created, compared or saved, and the
                    // analyzer's world record stayed None, silently disabling
                    // the off-pace advice as well.
                    let car_specs = self
                        .content_manager
                        .get_car_specs(&self.session_info.car_name);
                    let reference = self.record_manager.get_or_calculate_record(
                        &self.session_info.car_name,
                        &self.session_info.track_name,
                        &self.session_info.track_config,
                        car_specs,
                        track_length_m,
                    );

                    // The driver's own best is tracked against their own
                    // history, not against the world record. Comparing to the
                    // WR meant `records.json` only ever gained an entry from
                    // someone who had beaten it, so for every normal driver
                    // the personal best was never saved at all.
                    // **Only a lap that counted.** `records.json` outlives the
                    // session and is what the off-pace advice measures against
                    // later, so a lap Competizione called invalid — a wheel
                    // over the line, a cut — would sit there as this driver's
                    // best for ever. The analyser has just decided that
                    // question for the lap it closed; ask it rather than
                    // computing validity a second way. Assetto Corsa reports no
                    // validity at all, so every lap there is valid and this
                    // reads exactly as it did.
                    //
                    // **And only this driver's, measured.** A lap watched over
                    // the network is somebody else's, and a demo lap is
                    // nobody's — both were written here as "User Best", where
                    // the off-pace advice then measured this driver against a
                    // friend's pace or a made-up one for good. The window has
                    // refused both since it was written.
                    let counted = self.analyzer.laps.last().is_some_and(|lap| lap.valid)
                        && !self.is_demo_mode
                        && !self.watched_tick;
                    if counted {
                        let mut personal = reference.clone();
                        personal.time_ms = last_lap_time;
                        personal.source = "User Best".to_string();
                        self.record_manager.update_if_faster(personal);
                    }

                    self.analyzer.set_world_record(reference);

                    // Only for a lap the analyser took: one it refused is not
                    // a second copy of the last.
                    if self.analyzer.laps.len() > laps_before {
                        self.write_the_journal();
                    }
                }
            }
            self.current_lap_cars.clear();
            self.current_lap_sessions.clear();
            self.current_lap_sectors = [0; 3];
            self.current_lap_number = completed_laps;
            self.uncounted_line = None;
        }
        self.drop_an_uncounted_lap(session.track_position);

        let driven = matches!(session.status, Status::Live | Status::Paused);
        if !driven && !self.is_demo_mode && car.speed_kmh > 20.0 {
            // The game's own driver has the car, or a replay is on. What is
            // left of the lap after that is a lap joined halfway.
            self.current_lap_cars.clear();
            self.current_lap_sessions.clear();
            self.uncounted_line = None;
        }
        if (driven || self.is_demo_mode)
            && (car.speed_kmh > 1.0 || car.rpm > 1000)
            && self.current_lap_cars.len() < 36000
        {
            self.current_lap_cars.push(car);
            self.current_lap_sessions.push(session);
        }

        if !self.session_info.car_name.is_empty() && self.session_info.car_name != "-" {
            self.setup_manager
                .set_context(&self.session_info.car_name, &self.session_info.track_name);
            self.setup_manager.detect_current(
                car.fuel_litres,
                car.brake_bias / 100.0,
                &car.tyre_pressure_psi,
                &car.tyre_temp_middle_c,
            );
        }

        let active_setup = self.setup_manager.get_active_setup();
        self.recommendations = self
            .engineer
            .analyze_live(&car, &session, active_setup.as_ref());
        self.follow_up();
        // After the follow-up has written its findings down: a lesson for the
        // next lap is not a fault of the car to compare with next week. First,
        // because it is the one thing to do.
        if let Some((_, focus)) = &self.focus {
            let ru = self.config.language == ac_core::config::Language::Russian;
            self.recommendations.insert(0, focus.as_recommendation(ru));
        }
    }

    /// The lap just finished, into the driver's journal — unless they turned
    /// it off, which ends the page: turned on again, it is a new one.
    ///
    /// Whose lap it is goes along with it, and the core refuses anybody's but
    /// this driver's.
    fn write_the_journal(&mut self) {
        if !self.config.keep_journal {
            self.journal.close();
            return;
        }
        let measured = self
            .reading
            .as_ref()
            .map(|reading| reading.capabilities)
            .unwrap_or_default();
        let wrote = self.journal.lap_finished(
            &ac_core::journal::store::Drive {
                whose: ac_core::journal::Whose::of(!self.is_demo_mode, self.watched_tick),
                game: self.game.id,
                car: &self.session_info.car_name,
                circuit: &self.session_info.track_name,
                layout: &self.session_info.track_config,
                measured,
                laps: &self.analyzer.laps,
                findings: &self.recommendations,
            },
            ac_core::journal::Stamp::now(),
        );
        match wrote {
            Ok(true) => self.ui_state.analysis.progress.borrow_mut().read_again(),
            Ok(false) => {}
            Err(error) => warn!(error = ?error, "Could not write the session to the journal"),
        }
    }

    /// iRacing counts nothing at the line that ends a lap out of the pits, and
    /// the lap after it then had both laps' samples. A game counts a lap within
    /// a moment of the line or not at all.
    fn drop_an_uncounted_lap(&mut self, position: f32) {
        let was = std::mem::replace(&mut self.last_position, position);
        if was > 0.9 && position < 0.1 && self.current_lap_cars.len() > 30 {
            self.uncounted_line = Some(self.current_lap_cars.len());
        }
        let counted_by = 3_000 / self.config.update_rate.max(1) as usize;
        if let Some(line) = self.uncounted_line
            && self.current_lap_cars.len() >= line + counted_by
        {
            self.current_lap_cars.drain(..line);
            self.current_lap_sessions
                .drain(..line.min(self.current_lap_sessions.len()));
            self.uncounted_line = None;
        }
    }

    /// Start the lap list again: the laps in it belong to another car, another
    /// circuit or another person.
    fn forget_the_laps(&mut self) {
        self.analyzer.start_new_session();
        // Another car's corner is not this one's lesson.
        self.coach.forget();
        self.focus = None;
        self.current_lap_cars.clear();
        self.current_lap_sessions.clear();
        self.current_lap_sectors = [0; 3];
        self.current_lap_number = -1;
        self.uncounted_line = None;
    }

    /// Read what the engineer said last time, and write down what it says now.
    ///
    /// **The lookup happens once per car and track**, because it opens a file;
    /// the write happens whenever a lap finishes, because a program that is
    /// killed should keep what it knew up to the last lap, and the session
    /// most worth remembering is the one where something went wrong.
    ///
    /// **Only this driver's own session**, the rule `records.json` has: a
    /// friend's faults written down here came back next time as this driver's,
    /// and a demo's as anybody's.
    fn follow_up(&mut self) {
        if self.is_demo_mode || self.watched_tick {
            return;
        }
        let Some(reading) = self.reading.as_ref() else {
            return;
        };
        let (car, track) = (reading.fixed.car_model.clone(), reading.fixed.track.clone());
        if car.is_empty() || track.is_empty() {
            return;
        }

        // The first finished lap stamps the session, the same way the window
        // does: before that there is nothing to write and nothing to be told
        // apart from.
        if self.session_started.is_empty()
            && let Some(first) = self.analyzer.laps.first()
        {
            self.session_started = format!(
                "{} {}",
                first.save_date,
                first.timestamp.chars().take(5).collect::<String>()
            );
        }

        let here = (car.clone(), track.clone());
        if self.looked_back.as_ref() != Some(&here) {
            self.looked_back = Some(here);
            self.last_time = self.followup.last_time(&car, &track, &self.session_started);
        }

        if self.session_started.is_empty() {
            return;
        }
        let best_ms = self
            .analyzer
            .laps
            .iter()
            .map(|lap| lap.lap_time_ms)
            .filter(|ms| *ms > 0)
            .min()
            .unwrap_or(0);
        let _ = self
            .followup
            .remember(&ac_core::followup::store::Remembered {
                started: self.session_started.clone(),
                car,
                track,
                laps: self.analyzer.laps.len(),
                best_ms,
                findings: ac_core::followup::worst_of(&self.recommendations),
            });
    }

    pub fn tick(&mut self) {
        self.ui_state.update_blink();
        self.ui_state.analysis.tick_status();
        self.reconcile_obs();

        // The sockets, against what the screens asked for. First, so a key
        // pressed on the LAN tab means something on this very tick.
        self.reconcile_lan();
        self.pump_discovery();

        // Somebody else driving takes the screens over entirely. Before the
        // game is read, not after: the point of watching a friend is that the
        // numbers on screen are theirs, and letting the local tick run
        // underneath would have the two fighting for the same mapping.
        if self.pump_watched_session() {
            if self.lan.mode.sends() {
                self.relay_own_game();
            }
            return;
        }
        self.relay_source = None;
        if self.is_demo_mode {
            self.update_demo_tick();
            if let Some(reading) = self.reading.clone() {
                self.share_reading(&reading);
                self.process_tick_logic(reading);
            }
            return;
        }

        if self.active_tab == AppTab::Setup {
            let mut tick = self.setup_manager.loading_tick.safe_lock();
            *tick = (*tick + 1) % 100;
        }

        // Kept above the early return so the launcher can read
        // `is_game_running` rather than running its own scan on every frame.
        let process_active = self.game_watcher.is_running();
        let game_just_started = process_active && !self.is_game_running;
        self.is_game_running = process_active;

        // A second piece of evidence, because the process name is evidence and
        // not proof. Under Proton the command line is a Windows path handed
        // through a launcher — Competizione's `acc.exe` starts
        // `AC2-Win64-Shipping.exe` — and a name this build has not been told
        // about means a driver sitting in the car watching an application that
        // says the game is not running.
        //
        // Telemetry being *reachable* is not the same claim: on Linux the
        // bridge creates those files whether or not a game ever writes to
        // them. So this only opens the connection; what decides that a game is
        // there is a reading with a car in it, below.
        let telemetry_reachable = self
            .game
            .backend()
            .is_some_and(|backend| (backend.telemetry_is_reachable)());

        // Assetto Corsa starting is the one moment worth looking again: it is
        // when a game installed since this application opened has certainly
        // finished unpacking, and it is the last point at which writing the
        // panel still helps — AC reads `apps/lua` while it loads, so a panel
        // written now is in the list the *next* time the game starts rather
        // than never. Once per start, not per frame.
        if game_just_started {
            self.ensure_overlay_installed();
        }

        if self.stage != AppStage::Running {
            // The launcher is where the application spends the minutes before
            // a race, and it published nothing from here — so a driver who
            // opened the panel in the garage was told the application was not
            // running while looking at it.
            self.publish_overlay_idle();
            return;
        }

        // **Connected to somebody who has stopped sending is not connected.**
        // Watching sets the flag with no source behind it, and nobody is being
        // watched by the time this line is reached. Kept, neither branch below
        // could fire: the driver's own game ran and was never opened.
        let left_over = self.is_connected && self.source.is_none();
        if left_over || (!process_active && !telemetry_reachable && self.is_connected) {
            self.disconnect();
        }
        if (process_active || telemetry_reachable)
            && !self.is_connected
            && let Err(error) = self.connect_memory()
        {
            // Every tick, and deliberately quiet about it in the normal case:
            // "the pages are not there yet" is what the seconds before a
            // session look like. The connection refusing because they belong
            // to the *other* game is the one worth reading, and it says so.
            error!(error = ?error, "Cannot connect to shared memory");
        }

        if !self.is_connected {
            // AC running with nothing in its shared memory yet: the menus, the
            // loading screen, the seconds in the garage before the session
            // starts. The application is fine, and now says so.
            self.publish_overlay_idle();
            return;
        }

        let Some(source) = self.source.as_mut() else {
            self.publish_overlay_idle();
            return;
        };

        // A tick that reads nothing is the game being closed or between
        // sessions, which is a state and not a failure — the panel is told the
        // application is alive and has no car, which is the distinction v0.3.5
        // added.
        let Some(reading) = source.poll() else {
            // **And the connection is opened again on the next tick.** A
            // reading of zeros is still a reading, so `None` is the page set
            // refusing: another game's pages, or pages the bridge made afresh
            // when it was started again. Kept, the second one is a mapping of
            // a file nobody writes — the panel waited for a car that was on
            // track until somebody restarted this program. Nothing else is
            // thrown away: a new session announces itself when it arrives.
            //
            // One that waits on a port says it only when its game has closed.
            if source.listens() {
                self.disconnect();
            }
            self.source = None;
            self.is_connected = false;
            self.publish_overlay_idle();
            return;
        };

        // A car on track is proof the game is up, whatever the process table
        // was asked. This is the half that makes the connection above safe to
        // open on telemetry alone: an empty mapping left by the bridge reads
        // as `Status::Off`, and nothing here claims a game from that.
        if reading.session.status.is_on_track() {
            self.is_game_running = true;
        }

        self.share_reading(&reading);
        self.process_tick_logic(reading);
    }

    /// Fill in the final sector split from the lap time.
    ///
    /// The earlier splits come from AC's `last_sector_time` on each sector
    /// transition, but the final one's transition *is* the lap rollover — the
    /// same tick that increments `completed_laps`. Which of the two AC
    /// publishes first is not guaranteed, and when the lap count won the race
    /// the split was written after this lap had already been processed and
    /// its array cleared, so it landed in the *next* lap instead. The symptom
    /// was an occasional lap with a zero final sector and a following lap
    /// whose splits did not add up.
    ///
    /// The lap time minus the sectors already known is not subject to that
    /// ordering at all, so it is used instead. Left at zero if the earlier
    /// splits are missing or do not leave a plausible remainder — a wrong
    /// split is worse than a missing one, since `theoretical_best_lap_ms`
    /// would take it as a personal best.
    fn close_current_lap_sectors(&mut self, lap_time_ms: i32) {
        let final_idx = (self.track_sector_count - 1).max(0) as usize;
        if final_idx == 0 || final_idx >= self.current_lap_sectors.len() {
            return;
        }

        let earlier: i32 = self.current_lap_sectors[..final_idx].iter().sum();
        if self.current_lap_sectors[..final_idx]
            .iter()
            .any(|s| *s <= 0)
        {
            return;
        }

        let remainder = lap_time_ms - earlier;
        if remainder > ac_core::analyzer::MIN_VALID_SECTOR_MS && remainder < lap_time_ms {
            self.current_lap_sectors[final_idx] = remainder;
        }
    }

    /// The part of a frame that does not come from the car.
    ///
    /// Versions, which sections the driver asked for, which language to speak,
    /// and whether there is a car at all. Split out because this is the whole
    /// frame when there is no session: see [`Self::publish_overlay_idle`].
    fn overlay_frame_shell(&self) -> ac_core::overlay::frame::OverlayFrame {
        use ac_core::overlay::frame::{OverlayFrame, flags};

        let mut frame = OverlayFrame::empty();

        // Class-aware, so the in-game panel colours a corner against the same
        // target the engineer is advising towards. See
        // `ac_core::engineer::hot_pressure`.
        let (class, own) = (self.car_class(), self.car_tyres());
        frame.target_pressure_front = ac_core::engineer::hot_pressure(&self.config, class, own, 0);
        frame.target_pressure_rear = ac_core::engineer::hot_pressure(&self.config, class, own, 2);

        frame.set_flag(flags::CONNECTED, self.is_connected);
        // What the driver asked for in the Settings tab, and nothing else.
        // These used to be ANDed with a second pair of switches on the old
        // desktop-overlay manager, which nothing ever set to false — so a
        // block the driver had switched off in the config could still be
        // published, and the reason lived two structs away.
        frame.set_flag(flags::SHOW_TELEMETRY, self.config.overlay.show_telemetry);
        frame.set_flag(flags::SHOW_ENGINEER, self.config.overlay.show_engineer);
        frame.set_flag(flags::SHOW_SESSION, self.config.overlay.show_session);
        frame.set_flag(flags::SHOW_TIMING, self.config.overlay.show_timing);
        frame.set_flag(
            flags::RUSSIAN,
            self.config.language == ac_core::config::Language::Russian,
        );
        frame.set_flag(flags::SHOW_FUEL, self.config.overlay.show_fuel);

        frame
    }

    /// Take an address somebody typed, and switch on what they meant by it.
    ///
    /// **Typing an address is asking to use it.** Making somebody type a
    /// hostname and then press another key to turn sharing on is a second step
    /// for a decision already made, and it is the step people forget — the
    /// screen then shows an address and sends nothing to it.
    ///
    /// Returns whether the wish changed, so the caller knows to write it down.
    pub fn address_typed(&mut self, typed: &Typing) -> bool {
        let mut wish = self.lan.clone();
        let address = typed.text.trim().to_string();
        match typed.what {
            TypingInto::SendTo => {
                wish.share_to = address;
                if !wish.share_to.is_empty() && !wish.mode.sends() {
                    let name = match wish.share_as.trim().is_empty() {
                        true => self.session_info.player_name.clone(),
                        false => wish.share_as.clone(),
                    };
                    wish.share_simply(&name);
                }
            }
            TypingInto::ListenOn => {
                wish.listen_on = address;
                if !wish.listen_on.is_empty() && !wish.mode.receives() {
                    wish.watch_simply();
                }
            }
        }
        let changed = wish != self.lan;
        self.lan = wish;
        changed
    }

    /// Open, close and re-aim the sockets so they match what was asked for.
    ///
    /// **Compared rather than applied.** Nothing is torn down that has not
    /// changed: a driver who edits their name mid-session must not lose the
    /// link while they type, and re-binding a port on every tick would be a
    /// socket a second. This is the only place any of the three is built.
    fn reconcile_lan(&mut self) {
        use ac_core::broadcast::session::{Listener, Sender};

        if self.lan == self.lan_applied {
            return;
        }
        let wish = self.lan.clone();
        self.lan_trouble = None;

        if wish.listening_on() != self.lan_applied.listening_on()
            || wish.quiet_after_s != self.lan_applied.quiet_after_s
        {
            self.watching = None;
            self.link = ac_core::broadcast::session::Link::default();
            self.remote_sender = None;
            if let Some(address) = wish.listening_on() {
                match Listener::open(address, wish.quiet_after_s) {
                    Ok(listener) => self.watching = listener,
                    Err(why) => {
                        warn!(why, "Not listening for a shared session");
                        self.lan_trouble = Some(why);
                    }
                }
            }
        }

        if wish.sending_to() != self.lan_applied.sending_to()
            || wish.share_as != self.lan_applied.share_as
            || wish.share_hz != self.lan_applied.share_hz
        {
            self.sharing = None;
            if let Some(target) = wish.sending_to() {
                match Sender::open(target, &wish.share_as, wish.share_hz) {
                    Ok(sender) => self.sharing = Some(sender),
                    Err(why) => {
                        warn!(why, "Not sharing this session");
                        self.lan_trouble = Some(why);
                    }
                }
            }
        }

        // **The group is joined the first time somebody wants the network at
        // all**, and not at startup. Binding a multicast port on a machine
        // whose owner never uses this is a firewall prompt for nothing.
        if self.finder.is_none() && (wish.mode != ac_core::lan::Mode::Off || wish.announce) {
            match ac_core::broadcast::discovery::Discovery::open() {
                Ok(found) => self.finder = Some(found),
                Err(why) => {
                    // A network that refuses multicast is a normal state:
                    // typing an address still works, and this only ever
                    // shortened that.
                    warn!(why, "Not looking for others on this network");
                    self.lan_trouble.get_or_insert(why);
                }
            }
        }

        // The summary sink follows the same switch, so one flag does not turn
        // half of it on. It is the frame rather than the session — see the
        // `receiver` field — and it costs a kilobyte at ten a second.
        // Only the network one: the panel's own mapping is in this list too
        // and blanking a driver's windscreen because they typed in a name box
        // is not a thing to do.
        self.broadcast
            .retain_sinks(|name| !name.starts_with("udp "));
        if let Some(target) = wish.sending_to()
            && let Ok(address) = target.parse()
        {
            match ac_core::broadcast::udp::UdpSink::new(
                address,
                self.game.id,
                wish.share_as.clone(),
                self.config.overlay.broadcast_hz,
            ) {
                Ok(sink) => self.broadcast.add(Box::new(sink)),
                Err(error) => warn!(error = ?error, "Could not open the summary socket"),
            }
        }

        self.lan_applied = wish;
    }

    /// Say we are here, and take in everybody who said the same.
    fn pump_discovery(&mut self) {
        use ac_core::broadcast::discovery::{Announcement, Role, SCHEMA, WHAT};

        let Some(finder) = self.finder.as_mut() else {
            return;
        };
        // Built from what is on screen rather than from the settings: the car
        // and the track are what makes an entry in somebody else's list worth
        // choosing.
        let announcement = self.lan.announce.then(|| {
            let (car, track) = self
                .reading
                .as_ref()
                .map(|reading| (reading.fixed.car_model.clone(), reading.fixed.track.clone()))
                .unwrap_or_default();
            let role = if self.is_connected && self.lan.mode.sends() {
                Role::Driving
            } else if self.lan.mode.receives() {
                Role::Watching
            } else {
                Role::Idle
            };
            Announcement {
                what: WHAT.to_string(),
                schema: SCHEMA,
                id: finder.id().to_string(),
                name: if self.lan.share_as.trim().is_empty() {
                    "somebody".to_string()
                } else {
                    self.lan.share_as.trim().to_string()
                },
                role,
                port: self.lan.listening_port(),
                car,
                track,
                version: env!("CARGO_PKG_VERSION").to_string(),
                front_end: "terminal".to_string(),
                asks_to_watch: self.lan.ask_to_watch.clone(),
            }
        });
        finder.poll(announcement.as_ref());
        self.peers = finder.peers();
        self.peer_cursor = self.peer_cursor.min(self.peers.len().saturating_sub(1));
    }

    /// Somebody else's session, into the screens that draw this one.
    ///
    /// **Through `process_tick_logic`, exactly as a local game's reading is.**
    /// Laps are detected here, the traces are filled here, the engineer runs
    /// here — so every tab works and speaks this machine's own units and
    /// language. A watcher used to be handed the finished frame and could see
    /// it only through the in-game panel.
    ///
    /// Returns whether the local game should be left alone this tick.
    fn pump_watched_session(&mut self) -> bool {
        let Some(listener) = self.watching.as_mut() else {
            return false;
        };
        let arrived = listener.poll();
        self.link = listener.link();
        self.remote_sender = self.link.from.clone();
        if arrived.is_empty() {
            // Nothing this tick is not the end of a session: at thirty a
            // second most ticks see nothing, and blanking the screens between
            // two readings would flicker the whole thing.
            return !self.link.quiet;
        }
        // **Every one of them, in order.** A lap's splits and its trace are
        // built out of the readings themselves, so one skipped because a newer
        // had arrived is a hole in the picture.
        for reading in arrived {
            // The same rule the local game gets: a reading with no car loaded
            // is somebody whose game is not up, and the screens should say
            // they are waiting rather than draw a nameless car at 0 km/h.
            // Their link is still live — `link.from` says who it is — which is
            // the distinction between "nobody is sending" and "they have not
            // started yet".
            self.is_connected = reading.car_is_loaded();
            // This driver's own connection is opened afresh afterwards. Kept,
            // it was a source with the flag clear whenever the friend had no
            // car loaded, and `connect_memory` leaves a source it has alone.
            self.source = None;
            self.watched_tick = true;
            self.process_tick_logic(reading);
            self.watched_tick = false;
        }
        true
    }

    /// **What `Both` says it does: send this session while watching another.**
    ///
    /// A watching copy leaves its own game alone so two cars do not
    /// interleave in one set of screens — and so in `Both` nothing of this
    /// driver's was ever sent. Their game is read here, not analysed, and goes
    /// out whole; the far end analyses it as it would any other.
    fn relay_own_game(&mut self) {
        if self.is_demo_mode {
            return;
        }
        if self.relay_source.is_none() {
            self.relay_source = self
                .game
                .backend()
                .and_then(|backend| (backend.connect)().ok());
        }
        let Some(reading) = self.relay_source.as_mut().and_then(|source| source.poll()) else {
            // Refused — another game's pages, or pages made again. The next
            // tick opens them afresh.
            self.relay_source = self.relay_source.take().filter(|source| source.listens());
            return;
        };
        if reading.car_is_loaded() {
            self.share_reading(&reading);
        }
    }

    /// Send this reading to whoever is watching.
    ///
    /// Called with the *local* feed's readings only. Sending one that arrived
    /// from somebody else would put two copies in a loop with each other.
    fn share_reading(&mut self, reading: &Reading) {
        let Some(sender) = self.sharing.as_mut() else {
            return;
        };
        // "Only while I am on track": a session spent in the menus otherwise
        // sends thirty readings a second saying nothing is happening, and a
        // watcher cannot tell a driver in the pits from one who has quit.
        sender.hold(self.lan.only_on_track && !reading.session.status.is_on_track());
        sender.send(reading);
    }

    /// Publish a frame with no car in it.
    ///
    /// The panel used to go dead in three situations that are not failures:
    /// the application sitting on its launcher screen, AC running with nothing
    /// in shared memory yet, and the driver in the pit garage before a session
    /// starts. In every one of them the panel showed "Pro Engineer is not
    /// running" — which is both wrong and the exact message that sends someone
    /// hunting through the bridge, the install and the Proton prefix for a
    /// problem that is not there.
    ///
    /// The application is running, so it says so. The sequence keeps advancing,
    /// which is how the panel knows; `CONNECTED` stays clear, which is how it
    /// knows not to draw zeroes as telemetry. Settings, versions and the link
    /// state are all reachable in that state, which is when they are most
    /// likely to be wanted.
    pub fn publish_overlay_idle(&mut self) {
        let frame = self.overlay_frame_shell();
        if let Some(writer) = self.overlay_writer.as_mut() {
            writer.publish(&frame);
        }
        self.broadcast.publish(&frame);
    }

    /// Pack the current state into an overlay frame and publish it.
    ///
    /// Everything here is a copy of an already-computed value: the overlay
    /// draws on AC's render thread, so no work that can be done on this side
    /// belongs on that one.
    /// The stream overlay for OBS, on or off as the configuration says.
    ///
    /// Checked every tick and costs a flag comparison when nothing changed;
    /// a port somebody else holds is said once in the log and not retried
    /// until the setting is changed, rather than every sixteen milliseconds.
    fn reconcile_obs(&mut self) {
        let wanted = self
            .config
            .overlay
            .obs_enabled
            .then_some(self.config.overlay.obs_port);
        if wanted == self.obs_applied {
            return;
        }
        self.obs_applied = wanted;
        self.broadcast.retain_sinks(|name| name != "obs");
        if let Some(port) = wanted {
            match ac_core::broadcast::obs::ObsSink::start(
                port,
                self.game.id,
                &self.config.overlay.broadcast_name,
            ) {
                Ok(sink) => {
                    info!(url = %sink.url(), "Stream overlay for OBS");
                    self.broadcast.add(Box::new(sink));
                }
                Err(error) => warn!(error = ?error, port, "Could not serve the stream overlay"),
            }
        }
    }

    fn publish_overlay_frame(&mut self, car: &Car, session: &Session) {
        use ac_core::overlay::frame::flags;

        // Nowhere for it to go. Both are usually present, and checking is
        // cheaper than filling in a frame that is dropped on the next line.
        if self.overlay_writer.is_none() && self.broadcast.is_empty() {
            return;
        }

        let mut frame = self.overlay_frame_shell();

        let best_sectors = self.best_sectors();

        frame.speed_kmh = car.speed_kmh;
        frame.rpm = car.rpm;
        // As a driver says it already: turned round where the game was read.
        frame.gear = car.gear;
        frame.fuel_litres = car.fuel_litres;
        frame.air_temp_c = car.air_temp_c;
        frame.road_temp_c = car.road_temp_c;
        frame.surface_grip = session.surface_grip;

        frame.tyre_pressure_psi = car.tyre_pressure_psi;
        frame.tyre_wear_percent = car.tyre_wear;
        frame.brake_temp_c = car.brake_temp_c;
        for (i, slot) in frame.tyre_temp_c.iter_mut().enumerate().take(4) {
            *slot = car.avg_tyre_temp_c(i);
        }

        frame.last_lap_ms = session.last_lap_ms;
        frame.best_lap_ms = session.best_lap_ms;
        frame.current_lap_ms = session.current_lap_ms;
        frame.position = session.position;

        frame.fuel_laps_remaining = self.engineer.stats.fuel_laps_remaining;
        frame.fuel_per_lap = self.engineer.stats.fuel_consumption_rate;
        frame.delta_seconds = self.engineer.stats.current_delta;

        frame.apply_session(&self.session_info);

        frame.set_flag(flags::PIT_LIMITER, car.pit_limiter);
        frame.set_flag(
            flags::FUEL_WARNING,
            self.engineer.stats.fuel_laps_remaining > 0.0
                && self.engineer.stats.fuel_laps_remaining < self.config.alerts.fuel_warning_laps,
        );

        // Capped here rather than in the panel: the number is a setting on
        // this side, and publishing four lines to draw one is work the render
        // thread does not need to do.
        frame.set_messages_capped(
            &self.recommendations,
            self.config.overlay.engineer_lines as usize,
        );
        // After the advice, which gives up the slots the subtitle rides in.
        frame.set_radio(
            self.radio
                .subtitle(&self.config.radio)
                .map(|s| (s.text.as_str(), s.detail.as_str(), s.critical)),
        );
        frame.set_debrief(
            &self.overlay_debrief,
            self.config.overlay.debrief_lines as usize,
        );
        frame.set_sectors(&self.overlay_debrief, best_sectors);

        // The tyre's edges, which the panel needs to show whether a tyre is
        // leaning the right way rather than only how hot it is — the middle one
        // has been going across since the first frame.
        frame.tyre_temp_inner_c = car.tyre_temp_inner_c;
        frame.tyre_temp_outer_c = car.tyre_temp_outer_c;
        frame.tyre_laps_remaining = self.engineer.stats.tyre_laps_remaining;
        frame.stint_laps = self.engineer.stats.stint_laps.max(0) as u32;

        // The mapping is one place a frame goes and not the only one, so a
        // missing writer skips the writer rather than the whole publish — the
        // same shape as `publish_overlay_idle`. Written the other way round,
        // an absent mapping silenced the UDP feed as well, which is exactly
        // the case of somebody who wants the feed and not the in-game panel.
        if let Some(writer) = self.overlay_writer.as_mut() {
            writer.publish(&frame);
        }
        // Everything that is not the in-game panel gets the same frame: a
        // second front end here, a friend watching from another machine, a
        // relay for a championship. The core computes once and hands it out.
        self.broadcast.publish(&frame);
    }

    /// Tell the overlay we are going away, so it hides at once rather than
    /// holding the last frame until its liveness timeout expires.
    pub fn shutdown_overlay(&mut self) {
        if let Some(writer) = self.overlay_writer.as_mut() {
            writer.publish_shutdown();
        }
        self.broadcast.shutdown();
    }

    pub fn disconnect(&mut self) {
        self.source = None;
        // Left behind, the screens would keep drawing the last numbers of a
        // session that has ended as though the car were still on track.
        self.reading = None;
        self.is_connected = false;
        self.session_info = SessionInfo::default();
        self.recommendations.clear();
        self.car_history.clear();
        self.session_history.clear();
        self.current_lap_cars.clear();
        self.current_lap_sessions.clear();
        self.current_lap_number = -1;
        // These were left behind on disconnect, so the first sector
        // transition after reconnecting was measured against the previous
        // session's state.
        self.current_lap_sectors = [0; 3];
        self.last_sector_index = -1;
        self.track_sector_count = DEFAULT_SECTOR_COUNT;
        // Fuel burn measured in the previous session says nothing about the
        // next one.
        self.engineer.reset_fuel_tracking();
    }

    pub fn connect_memory(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if self.source.is_none() || !self.is_connected {
            let backend = self
                .game
                .backend()
                .ok_or("this build cannot read the selected game")?;
            let mut source = match self.source.take() {
                Some(waiting) if waiting.listens() => waiting,
                _ => (backend.connect)()?,
            };
            // One reading before anything is believed: connecting only proves
            // the mappings exist, and on Linux they can exist with nothing in
            // them yet — the bridge creates them before the game has published.
            let Some(reading) = source.poll() else {
                // A port has to stay open for something to arrive at it, and
                // a game that has not sent yet is no error.
                if source.listens() {
                    self.source = Some(source);
                    return Ok(());
                }
                return Err(format!("connected to {} but read nothing", self.game.name).into());
            };

            let fixed = &reading.fixed;
            self.session_info.car_name = fixed.car_model.clone();
            self.session_info.track_name = fixed.track.clone();
            self.session_info.track_config = fixed.track_config.clone();
            self.session_info.player_name = fixed.driver_name.clone();
            self.session_info.max_rpm = fixed.max_rpm;
            self.session_info.max_fuel = fixed.max_fuel_litres;

            let specs = self
                .content_manager
                .get_car_specs(&self.session_info.car_name)
                .cloned();
            let rec = self.record_manager.get_or_calculate_record(
                &self.session_info.car_name,
                &self.session_info.track_name,
                &self.session_info.track_config,
                specs.as_ref(),
                fixed.track_length_m,
            );
            self.analyzer.set_world_record(rec);
            // Stamped onto every lap from here, so a corner report can say
            // "14 m later on the brakes" rather than a fraction of a lap.
            self.analyzer.set_track_length(fixed.track_length_m);
            // And where the game publishes no length — Competizione does not —
            // the car measures the circuit itself over a lap. Called on every
            // game: a published length is never replaced, so this costs a
            // comparison on the one that has one.
            if let Some(metres) = self.analyzer.observe_distance(
                reading.session.track_position,
                reading.session.distance_travelled_m,
            ) {
                info!("Measured the circuit over a lap: {metres:.0} m");
            }
            self.is_connected = true;

            self.reading = Some(reading);
            self.source = Some(source);
        }
        Ok(())
    }

    pub fn apply_config(&mut self) {
        let cap = self.config.history_size;
        self.car_history.set_capacity(cap);
        self.session_history.set_capacity(cap);
        self.engineer.update_config(&self.config);
        // **And the network, which is also a setting now.** The SHARING
        // category writes into the configuration; without this the rate a
        // driver just changed would take effect on the next launch, which is
        // the failure the comment above this function was written about.
        // The mode and the addresses are not re-read from here — those are
        // the LAN tab's, and it has already written them into the same
        // configuration, so what comes back is what is on screen.
        self.lan = ac_core::lan::LanWish::from_config(&self.config);
    }

    pub fn update_live_buffers(&mut self, car: &Car, session: &Session) {
        self.car_history.push(*car);
        self.session_history.push(*session);
    }

    pub fn update_session_info(&mut self, session: &Session) {
        self.session_info.lap_count = session.completed_laps;
        self.session_info.session_time_left = session.session_time_left_ms;
        // The table this used to hold moved into the game folder, which is
        // where knowing that a race is session number three belongs.
        self.session_info.session_type = session.kind.label().to_string();
    }
}

#[derive(Debug, Default, Clone, ValueEnum)]
#[value(rename_all = "kebab-case")]
pub enum AppLogLevel {
    Trace,
    #[cfg_attr(debug_assertions, default)]
    Debug,
    #[cfg_attr(not(debug_assertions), default)]
    Info,
    Warn,
    Error,
}

impl From<AppLogLevel> for tracing::metadata::LevelFilter {
    fn from(value: AppLogLevel) -> Self {
        match value {
            AppLogLevel::Trace => Self::TRACE,
            AppLogLevel::Debug => Self::DEBUG,
            AppLogLevel::Info => Self::INFO,
            AppLogLevel::Warn => Self::WARN,
            AppLogLevel::Error => Self::ERROR,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel goes into the game folder without anyone asking, and it has
    /// to go in on a game that appeared *after* the application started.
    ///
    /// The install used to run once, while `AppState` was being built, and
    /// never again — so a first attempt that found nothing, or could not
    /// write, left the panel missing for the whole session however long the
    /// application then sat there with the game running. This is the retry,
    /// **The demo has to fill the Analysis tab, because that tab is the
    /// reason somebody opens the demo.**
    ///
    /// It built one lap, so the lap picker had a single entry, there was no
    /// reference to overlay, the sector table had nothing to subtract and the
    /// delta was flat. Reported from the outside as the tab "not being there
    /// in the demo", which is what an analysis screen with nothing to compare
    /// looks like.
    #[test]
    fn the_demo_gives_the_analysis_tab_something_to_compare() {
        let mut app = AppState::new();
        app.enable_demo_simulation();

        let laps = &app.analyzer.laps;
        assert!(
            laps.len() >= 4,
            "the demo produced {} laps; the analysis screens want several",
            laps.len()
        );
        assert!(
            laps.iter().any(|lap| !lap.telemetry_trace.is_empty()),
            "a lap with no trace draws no map and no plot"
        );

        // Laps a driver could tell apart, which is what makes a comparison
        // mean anything: all five identical would photograph as working and
        // answer nothing.
        let quickest = laps.iter().map(|lap| lap.lap_time_ms).min().unwrap_or(0);
        let slowest = laps.iter().map(|lap| lap.lap_time_ms).max().unwrap_or(0);
        assert!(
            slowest - quickest > 500,
            "only {} ms between the quickest and the slowest",
            slowest - quickest
        );

        // And the reference every other screen compares against is the
        // quickest of them, not whichever was pushed first.
        let best = app
            .analyzer
            .best_lap_index
            .and_then(|index| laps.get(index))
            .expect("the demo names a best lap");
        assert_eq!(best.lap_time_ms, quickest);

        // Each lap's splits add up to its own time; the sector table subtracts
        // them from the best and a driver adds them up by eye.
        for lap in laps {
            let summed: i32 = lap.sectors.iter().sum();
            assert_eq!(
                summed, lap.lap_time_ms,
                "lap {} splits into {:?}, which is {summed} ms",
                lap.lap_number, lap.sectors
            );
        }
    }

    /// **A typed address is the only way in on a network with no multicast**,
    /// and it has to switch sharing on by itself.
    ///
    /// The terminal could aim only at a machine picked out of the discovered
    /// list. That list is empty on guest Wi-Fi, on an access point with client
    /// isolation and across any mesh VPN — and there was no other way to say
    /// who the other person is, so "it does not send to the other person" was
    /// the correct behaviour of a screen with no way to be told.
    #[test]
    fn an_address_typed_by_hand_is_a_link() {
        let mut app = AppState::new();
        app.session_info.player_name = "Rgosh".to_string();
        // Off and empty, said here rather than inherited: `AppState::new`
        // reads this machine's configuration, and a test that passes or fails
        // by what somebody set up last week is a test that says nothing.
        app.lan = ac_core::lan::LanWish::default();

        let changed = app.address_typed(&Typing {
            what: TypingInto::SendTo,
            text: "  198.51.100.42:9001  ".to_string(),
        });

        assert!(
            changed,
            "the wish has to change, or nothing is written down"
        );
        assert_eq!(
            app.lan.share_to, "198.51.100.42:9001",
            "trimmed, because a trailing space is not part of an address"
        );
        assert!(
            app.lan.mode.sends(),
            "typing where to send is asking to send there"
        );
        assert_eq!(
            app.lan.share_as, "Rgosh",
            "and the name a watcher sees defaults to the one the game knows"
        );
        assert_eq!(
            app.lan.complaint(),
            None,
            "nothing is left missing: {:?}",
            app.lan.complaint()
        );

        // The sockets follow on the next tick, which is what actually sends.
        app.reconcile_lan();
        assert!(app.sharing.is_some(), "no link was opened for that address");

        // And the other box behaves the same way round.
        let mut watcher = AppState::new();
        watcher.lan = ac_core::lan::LanWish::default();
        watcher.address_typed(&Typing {
            what: TypingInto::ListenOn,
            text: "127.0.0.1:0".to_string(),
        });
        assert!(watcher.lan.mode.receives());
        watcher.reconcile_lan();
        assert!(
            watcher.watching.is_some(),
            "no port was opened to listen on"
        );
    }

    /// **A friend's lap is not this driver's personal best.** Watched laps
    /// went through the same lap pipeline as local ones — which is right, it
    /// is what fills the screens — and into `records.json` as "User Best".
    #[test]
    fn a_watched_lap_is_never_a_personal_best() {
        use ac_core::games::{Reading, Status};

        let scratch = std::env::temp_dir().join(format!("acpe-watched-{}", std::process::id()));
        let mut watcher = AppState::new();
        watcher.record_manager = ac_core::records::RecordManager::with_data_dir(scratch.clone());
        watcher.stage = AppStage::Running;
        watcher.lan.watch_simply();
        watcher.lan.listen_on = "127.0.0.1:0".to_string();
        watcher.reconcile_lan();
        let listening_on = watcher
            .watching
            .as_ref()
            .expect("the watcher opened a port")
            .listening_on()
            .to_string();

        let mut driver = AppState::new();
        driver.lan.share_simply("Kimi");
        driver.lan.share_to = listening_on;
        driver.lan.share_hz = 0.0;
        driver.reconcile_lan();

        for step in 0..400 {
            let round = (step % 200) as f32 / 200.0;
            let mut reading = Reading::default();
            reading.session.status = Status::Live;
            reading.session.track_position = round;
            reading.session.completed_laps = step / 200;
            reading.session.last_lap_ms = if step >= 200 { 95_000 } else { 0 };
            reading.session.lap_is_valid = true;
            reading.car.speed_kmh = 150.0;
            reading.car.rpm = 6000;
            reading.fixed.car_model = "bmw_z4_gt3".to_string();
            reading.fixed.track = "spa".to_string();
            driver.share_reading(&reading);
            watcher.pump_watched_session();
        }

        assert!(
            watcher.analyzer.laps.len() + watcher.current_lap_cars.len() > 0,
            "the watched session reached the lap pipeline at all"
        );
        assert!(
            !watcher
                .record_manager
                .records
                .values()
                .any(|record| record.source == "User Best"),
            "the friend's 1:35 was written down as this driver's best"
        );
        let _ = std::fs::remove_dir_all(&scratch);
    }

    /// A reading of a car on track, for the tests that share one.
    fn on_track(completed_laps: i32, track_position: f32) -> ac_core::games::Reading {
        let mut reading = ac_core::games::Reading::default();
        reading.session.status = ac_core::games::Status::Live;
        reading.session.track_position = track_position;
        reading.session.completed_laps = completed_laps;
        reading.session.last_lap_ms = if completed_laps > 0 { 95_000 } else { 0 };
        reading.session.lap_is_valid = true;
        reading.car.speed_kmh = 150.0;
        reading.car.rpm = 6000;
        reading.fixed.car_model = "bmw_z4_gt3".to_string();
        reading.fixed.track = "spa".to_string();
        reading
    }

    /// iRacing counts nothing at the end of the lap out of the pits.
    #[test]
    fn a_lap_has_no_samples_of_the_uncounted_one_before_it() {
        let mut app = AppState::new();
        app.race_file = None;
        app.config.auto_save = false;
        app.config.keep_journal = false;
        for step in 0..799 {
            // Out of the pits, and one whole lap.
            let round = (step % 400) as f32 / 400.0;
            app.process_tick_logic(on_track(0, round));
        }
        let samples = app.current_lap_cars.len();
        assert!((395..=400).contains(&samples), "{samples} for a lap of 400");
        assert_eq!(app.current_lap_sessions.len(), samples);
        let began = app.current_lap_sessions[0].track_position;
        assert!(began < 0.01, "from the line, not {began}");

        app.process_tick_logic(on_track(1, 0.0));
        assert_eq!(app.analyzer.laps.len(), 1);
    }

    /// **A friend who stops sending gives the screens back.** The flag they
    /// set stayed set with nothing behind it, and the driver's own game — the
    /// one running on this machine — was neither opened nor let go.
    #[test]
    fn a_friend_who_goes_quiet_does_not_hold_the_screens() {
        /// A game that is running and always on track.
        struct Own;
        impl Source for Own {
            fn id(&self) -> &'static str {
                "own"
            }
            fn capabilities(&self) -> ac_core::games::Capabilities {
                ac_core::games::Capabilities::default()
            }
            fn poll(&mut self) -> Option<Reading> {
                Some(on_track(0, 0.5))
            }
        }

        let mut app = AppState::new();
        app.lan = ac_core::lan::LanWish::default();
        app.lan_applied = app.lan.clone();
        app.stage = AppStage::Running;
        // A process certain to be running: this one.
        let me = std::env::current_exe().expect("this test has a name");
        let me = me.file_name().and_then(|name| name.to_str()).expect("text");
        app.game_watcher = ProcessWatcher::new(&[me]);
        assert!(app.game_watcher.is_running(), "this test is running");

        // As the last watched reading leaves it.
        app.is_connected = true;
        app.source = None;
        app.tick();
        assert!(
            !app.is_connected || app.source.is_some(),
            "connected to nobody"
        );

        // While a source that is there is left alone.
        app.is_connected = true;
        app.source = Some(Box::new(Own));
        app.tick();
        assert!(app.is_connected && app.source.is_some());
    }

    /// **A friend's session is not what this driver is told next time.** The
    /// engineer's memory took whatever was on the screens, and a watched
    /// session — or the demo — came back as "since last time" about somebody
    /// who was not there. And once they stop, their laps are not the start of
    /// this driver's session.
    #[test]
    fn only_a_session_of_our_own_is_remembered() {
        let scratch = std::env::temp_dir().join(format!("acpe-memory-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        let mut app = AppState::new();
        app.record_manager = ac_core::records::RecordManager::with_data_dir(scratch.clone());
        app.followup = ac_core::followup::store::Store::in_dir(scratch.clone());
        let journal = ac_core::journal::store::Store::in_dir(scratch.clone());
        app.journal = ac_core::journal::store::Keeper::new(journal.clone());
        // The file rather than `last_time`, which has nothing to say about a
        // session the engineer found no fault with.
        let remembered = |app: &AppState| {
            let file = std::fs::read_dir(app.followup.at()).ok()?.next()?.ok()?;
            let bytes = std::fs::read(file.path()).ok()?;
            serde_json::from_slice::<ac_core::followup::store::Remembered>(&bytes).ok()
        };
        let lap = |app: &mut AppState, laps: std::ops::Range<i32>| {
            for step in laps.start * 100..laps.end * 100 {
                let round = (step % 100) as f32 / 100.0;
                app.process_tick_logic(on_track(step / 100, round));
            }
        };

        app.watched_tick = true;
        lap(&mut app, 0..4);
        app.watched_tick = false;
        assert!(app.analyzer.laps.len() >= 2, "the friend drove some laps");
        assert!(remembered(&app).is_none(), "and none of it was ours");

        app.is_demo_mode = true;
        lap(&mut app, 4..6);
        app.is_demo_mode = false;
        assert!(remembered(&app).is_none(), "nor is a demo");
        assert_eq!(journal.read().entries.len(), 0, "nor in the journal");

        lap(&mut app, 0..3);
        let ours = remembered(&app).expect("our own session is kept");
        assert_eq!(ours.laps, 2, "our two laps, and none of the friend's");
        let kept = journal.read();
        assert_eq!(kept.entries.len(), 1, "one page for one session");
        assert_eq!(kept.entries[0].session.laps, 2);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    /// **Two copies of this program, over a socket, and every screen filled.**
    ///
    /// The terminal could not watch anybody at all until v0.4.5, and the
    /// window could — which is the whole reason the protocol moved into the
    /// core. What this holds is the part that no unit test on either side
    /// covers: that a reading sent by one copy comes out of the other's
    /// `pump_watched_session` and through `process_tick_logic`, which is what
    /// makes the dashboard, the traces and the engineer draw somebody else's
    /// driving rather than a summary of it.
    #[test]
    fn one_copy_watches_another_and_fills_its_own_screens() {
        use ac_core::games::{Reading, Status};

        let mut watcher = AppState::new();
        watcher.stage = AppStage::Running;
        watcher.lan.watch_simply();
        // Port zero: the kernel picks a free one, so this test cannot fail
        // because a driver happens to be sharing on this machine right now.
        watcher.lan.listen_on = "127.0.0.1:0".to_string();
        watcher.reconcile_lan();
        let listening_on = watcher
            .watching
            .as_ref()
            .expect("the watcher opened a port")
            .listening_on()
            .to_string();

        let mut driver = AppState::new();
        driver.lan.share_simply("Kimi");
        driver.lan.share_to = listening_on;
        // Every reading, because this loop is faster than any interval and the
        // pacing has a test of its own in the core.
        driver.lan.share_hz = 0.0;
        driver.reconcile_lan();
        assert!(driver.sharing.is_some(), "the driver opened no link");

        // Two laps of a very simple circuit: enough for the position to fall
        // twice, which is what a completed lap is made of.
        let mut sent = 0;
        for step in 0..400 {
            let round = (step % 200) as f32 / 200.0;
            let mut reading = Reading::default();
            reading.session.status = Status::Live;
            reading.session.track_position = round;
            reading.session.car_position_m = [round * 1000.0, 0.0, round * -500.0];
            reading.session.completed_laps = step / 200;
            reading.car.speed_kmh = 100.0 + round * 100.0;
            reading.car.rpm = 6000;
            reading.car.tyre_core_temp_c = [88.0; 4];
            reading.fixed.car_model = "bmw_z4_gt3".to_string();
            reading.fixed.track = "spa".to_string();
            driver.share_reading(&reading);
            sent += 1;
            watcher.pump_watched_session();
        }

        assert_eq!(
            driver.sharing.as_ref().map(|link| link.sent()),
            Some(sent),
            "the driver's link did not send every reading"
        );
        assert_eq!(
            watcher.link.from.as_deref(),
            Some("Kimi"),
            "the watcher cannot say whose numbers are on its screen"
        );
        let heard = watcher
            .reading
            .as_ref()
            .expect("the watcher has no reading, so every screen says it is waiting");
        assert_eq!(heard.fixed.car_model, "bmw_z4_gt3");
        assert!(heard.car.speed_kmh > 100.0);
        assert!(
            watcher.car_history.len() > 100,
            "the traces are drawn from this and it holds {}",
            watcher.car_history.len()
        );
        assert!(
            watcher.is_connected,
            "a watcher with a session on screen is not disconnected"
        );
    }

    /// driven the way the running application drives it.
    #[test]
    fn a_game_that_appears_later_still_gets_the_panel() {
        let game = std::env::temp_dir().join("acpe-late-game");
        let _ = std::fs::remove_dir_all(&game);
        std::fs::create_dir_all(game.join("apps").join("lua")).expect("game folder");

        let mut app = AppState::new();
        app.config.ac_install_path = game.clone();
        // The panel is one game's, so this test is about that game — said
        // here rather than inherited from whatever this machine's
        // configuration happens to select, which is a state a test must not
        // depend on.
        app.game = ac_core::games::registry::chosen("assetto_corsa");

        // Nothing there yet, which is what the first attempt saw.
        app.refresh_overlay_report();
        assert!(
            !app.overlay_report.current,
            "the folder was just created empty"
        );

        app.ensure_overlay_installed();

        let panel = game.join("apps").join("lua").join("ac_pro_engineer");
        assert!(
            panel.join("ac_pro_engineer.lua").is_file(),
            "the entry point is what CSP looks for"
        );
        assert!(
            panel.join("acpe").join("frame.lua").is_file(),
            "and the modules it requires"
        );
        assert!(app.overlay_report.current, "the report agrees afterwards");

        // And it is idempotent: a second pass writes nothing and says nothing.
        app.overlay_install_status.clear();
        app.ensure_overlay_installed();
        assert!(
            app.overlay_install_status.is_empty(),
            "an up-to-date panel is not news: {}",
            app.overlay_install_status
        );

        let _ = std::fs::remove_dir_all(&game);
    }

    /// A driver going back to the menu and picking another car does not
    /// restart this program. Everything the analyser holds belonged to the car
    /// they left, and the record about to be written is keyed on its name.
    #[test]
    fn a_new_car_ends_the_session_the_old_one_was_in() {
        let mut app = AppState::new();
        app.stage = AppStage::Running;

        let reading = |car: &str, track: &str| Reading {
            capabilities: Capabilities::all(),
            fixed: Fixed {
                car_model: car.to_string(),
                track: track.to_string(),
                ..Default::default()
            },
            ..Default::default()
        };

        app.process_tick_logic(reading("ks_mazda_mx5", "spa"));
        app.analyzer.laps.push(ac_core::analyzer::LapData {
            lap_time_ms: 120_000,
            valid: true,
            ..Default::default()
        });
        app.analyzer.set_track_length(7_004.0);

        // The same car again: nothing is disturbed.
        app.process_tick_logic(reading("ks_mazda_mx5", "spa"));
        assert_eq!(app.analyzer.laps.len(), 1);

        // **A frame with nothing in it is not a different car.** Both games
        // publish blank between sessions, and treating that as a change threw
        // the session away every time the driver opened a menu.
        app.process_tick_logic(reading("", ""));
        assert_eq!(app.analyzer.laps.len(), 1);
        assert_eq!(app.session_info.car_name, "ks_mazda_mx5");

        // Another car: the laps, the reference and the circuit length go.
        app.process_tick_logic(reading("ferrari_488_gt3_evo", "monza"));
        assert!(app.analyzer.laps.is_empty());
        assert_eq!(app.analyzer.track_length_m, 0.0);
        assert_eq!(app.session_info.car_name, "ferrari_488_gt3_evo");
        assert_eq!(app.session_info.track_name, "monza");
    }

    #[test]
    fn demo_mode_executes_full_telemetry_pipeline() {
        let mut app = AppState::new();
        app.is_demo_mode = true;
        // The demo tick fills the car and the session in; what it needs to
        // find already there is a reading to fill them into.
        app.reading = Some(Reading {
            capabilities: Capabilities::all(),
            ..Default::default()
        });
        app.stage = AppStage::Running;

        assert_eq!(app.car_history.len(), 0);

        for _ in 0..10 {
            app.tick();
        }

        assert_eq!(app.car_history.len(), 10);
        assert_eq!(app.session_history.len(), 10);
        assert!(app.car_history.last().is_some_and(|p| p.speed_kmh > 0.0));
        assert_ne!(app.session_info.car_name, "");
        assert_ne!(app.session_info.track_name, "");
    }

    /// The tick is what tells the engineer which game it is reading, and
    /// nothing else does.
    ///
    /// Everything else about the capability flags is tested where the rules
    /// are; this is the wire between the game's answer and the engineer's ear.
    /// It is the one link whose failure is silent in the other direction — an
    /// engineer never told anything withholds every tyre verdict, which looks
    /// like a quiet session rather than like a bug.
    #[test]
    fn the_tick_tells_the_engineer_what_the_game_measures() {
        let mut app = AppState::new();

        let complete = Reading {
            capabilities: Capabilities::all(),
            ..Default::default()
        };
        app.process_tick_logic(complete);
        assert_eq!(app.engineer.capabilities(), Capabilities::all());

        // And it is the *reading* that decides, not a value latched once: a
        // game swapped underneath — reconnecting to another simulator — has to
        // narrow what the engineer will say.
        let partial = Capabilities {
            tyre_wear: false,
            ..Capabilities::all()
        };
        app.process_tick_logic(Reading {
            capabilities: partial,
            ..Default::default()
        });
        assert_eq!(app.engineer.capabilities(), partial);
    }

    /// The panel has to be reachable before a session starts.
    ///
    /// `tick` used to return before publishing anything whenever the
    /// application was on its launcher screen — which is where it sits for the
    /// minutes before a race — so a driver who opened the panel in the garage
    /// was told the application was not running while looking at it. The frame
    /// says the opposite of that now: the sequence advances, and CONNECTED
    /// stays clear so the panel knows not to draw zeroes as telemetry.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn the_launcher_still_publishes_a_frame() {
        use ac_core::overlay::frame::{OverlayFrame, flags};

        let mut app = AppState::new();
        app.overlay_writer =
            ac_core::overlay::shared_writer::OverlayWriter::open_named("acpe-test-idle").ok();
        let Some(path) = app.overlay_writer.as_ref().map(|w| w.backing_path()) else {
            eprintln!("no shared memory here; skipping");
            return;
        };
        app.stage = AppStage::Launcher;

        app.tick();
        app.tick();

        let bytes = std::fs::read(&path).expect("read the published frame");
        assert!(bytes.len() >= size_of::<OverlayFrame>());
        // SAFETY: the file is at least struct-sized and was written by
        // OverlayWriter from exactly this type. Unaligned because nothing
        // guarantees the buffer's alignment.
        let frame: OverlayFrame =
            unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const OverlayFrame) };

        assert_ne!(
            frame.sequence, 0,
            "a sequence of zero reads as never written, which is what the panel \
             was seeing"
        );
        assert!(
            !frame.has_flag(flags::CONNECTED),
            "there is no car on the launcher screen"
        );
        assert_eq!(frame.speed_kmh, 0.0, "and no telemetry to go with it");

        // **Taken away again.** Every name a test opens becomes a file in
        // `/dev/shm`, and this one was still sitting there weeks later. That
        // directory is where this project's worst class of bug lives — a page
        // left behind by something that has stopped reads as a live session —
        // so leaving clutter in the one place somebody looks when they are
        // already confused is not a small thing.
        drop(app);
        let _ = std::fs::remove_file(&path);
    }

    /// The final split is derived from the lap time rather than read off the
    /// sector transition, because that transition races the lap-count
    /// increment and could land the split in the following lap.
    #[test]
    fn final_sector_is_derived_from_the_lap_time() {
        let mut app = AppState::new();
        app.track_sector_count = 3;
        app.current_lap_sectors = [30_000, 35_000, 0];

        app.close_current_lap_sectors(95_500);

        assert_eq!(
            app.current_lap_sectors[2], 30_500,
            "the remainder of the lap time is the final sector"
        );
        assert_eq!(
            app.current_lap_sectors.iter().sum::<i32>(),
            95_500,
            "the splits add up to the lap time"
        );
    }

    /// A wrong split is worse than a missing one: theoretical_best_lap_ms
    /// would take it as a personal best and never let go of it.
    #[test]
    fn final_sector_stays_empty_when_earlier_splits_are_missing() {
        let mut app = AppState::new();
        app.track_sector_count = 3;
        app.current_lap_sectors = [30_000, 0, 0];

        app.close_current_lap_sectors(95_500);

        assert_eq!(app.current_lap_sectors[2], 0);
    }

    /// An implausible remainder means the earlier splits came from a
    /// different lap, so it is discarded rather than recorded.
    #[test]
    fn final_sector_rejects_an_implausible_remainder() {
        let mut app = AppState::new();
        app.track_sector_count = 3;
        // The two known splits already exceed the lap time.
        app.current_lap_sectors = [60_000, 50_000, 0];

        app.close_current_lap_sectors(95_500);

        assert_eq!(app.current_lap_sectors[2], 0);
    }

    /// Two-sector mod tracks exist, and the reading says so.
    #[test]
    fn final_sector_honours_a_two_sector_track() {
        let mut app = AppState::new();
        app.track_sector_count = 2;
        app.current_lap_sectors = [45_000, 0, 0];

        app.close_current_lap_sectors(95_500);

        assert_eq!(app.current_lap_sectors[1], 50_500);
        assert_eq!(app.current_lap_sectors[2], 0, "the third slot is unused");
    }

    #[test]
    fn fps_is_derived_from_the_frame_time() {
        let perf = PerfStats {
            frame_time: std::time::Duration::from_millis(16),
            ..Default::default()
        };
        assert!(
            (perf.fps() - 62.5).abs() < 0.5,
            "16ms is about 62fps, got {}",
            perf.fps()
        );
    }

    /// Before the first frame there is no duration to divide by, and
    /// reporting infinity in the footer would be worse than reporting nothing.
    #[test]
    fn fps_is_zero_before_anything_is_drawn() {
        assert_eq!(PerfStats::default().fps(), 0.0);
    }

    /// The connection opens on telemetry that is there, even when the process
    /// table says nothing.
    ///
    /// Ignored because it needs a stand-in publishing pages, which no test can
    /// start for itself. Run it against one:
    ///
    /// ```text
    /// cp target/release/simulator /tmp/notagame && /tmp/notagame acc &
    /// cargo test -p ac_tui --lib reads_a_game_the_process_table_cannot_see -- --ignored --nocapture
    /// ```
    ///
    /// The name matters: `/tmp/notagame` is deliberately not one of the
    /// processes the registry watches for, which is the case this guards. Under
    /// Proton a game arrives as a Windows path through a launcher — ACC's
    /// `acc.exe` starts `AC2-Win64-Shipping.exe` — and a name this build has
    /// not been told about used to mean a driver sitting in the car reading
    /// "the game is not running".
    #[test]
    #[ignore = "needs a stand-in publishing shared memory; see the doc comment"]
    fn reads_a_game_the_process_table_cannot_see() {
        let mut app = AppState::new();
        app.apply_game(ac_core::games::registry::chosen(
            "assetto_corsa_competizione",
        ));
        app.stage = AppStage::Running;

        // Three ticks: one to connect, two to read. The watcher caches its
        // answer, and the point is that its answer is "no".
        for _ in 0..3 {
            app.tick();
        }

        assert!(
            app.is_connected,
            "the pages are there and parse as this game, so the connection opens"
        );
        let reading = app.reading.as_ref().expect("a reading arrived");
        assert!(
            reading.car.speed_kmh > 0.0,
            "and it is telemetry, not an empty mapping: {} km/h",
            reading.car.speed_kmh
        );
        assert!(
            app.is_game_running,
            "a car on track is proof the game is up, whatever the process table said"
        );
        println!(
            "connected: {} km/h, gear {}, {:.0} °C tyres",
            reading.car.speed_kmh,
            reading.car.gear,
            reading.car.avg_tyre_temp_c(0)
        );
    }

    /// The panel is one game's, and the launcher stops offering it on the
    /// others.
    ///
    /// Without this an ACC driver is asked "Assetto Corsa and CSP are both
    /// here, shall I install it?" about a game that is Unreal Engine and has
    /// nothing to load a Custom Shaders Patch app with — and then gets a card
    /// reporting the panel as missing for the rest of the session.
    #[test]
    fn a_game_with_no_panel_is_not_offered_one() {
        let with_panel = ac_core::games::registry::chosen("assetto_corsa");
        let without = ac_core::games::registry::chosen("assetto_corsa_competizione");
        assert!(
            with_panel
                .backend()
                .is_some_and(|b| b.capabilities.in_game_panel),
            "Assetto Corsa is the game the panel is written for"
        );
        assert!(
            without
                .backend()
                .is_some_and(|b| !b.capabilities.in_game_panel),
            "Competizione has no Custom Shaders Patch"
        );

        let mut app = AppState::new();
        app.game = without;
        app.show_overlay_card = true;
        app.onboarding = OverlayOnboarding::Offer;
        assert!(!app.game_has_a_panel());

        // Switching to it puts both away; switching back does not force them
        // on, because that is the driver's setting rather than ours.
        //
        // `apply_game` rather than `select_game`: the latter writes the choice
        // to the configuration file, and a test has no business changing what
        // game somebody's application starts up as.
        app.game = with_panel;
        app.apply_game(without);
        assert!(!app.show_overlay_card, "the card went with the game");
        assert_eq!(app.onboarding, OverlayOnboarding::Done);

        // And the install is a no-op rather than a write into a game folder
        // that cannot use it.
        app.overlay_install_status.clear();
        app.ensure_overlay_installed();
        assert!(
            app.overlay_install_status.is_empty(),
            "nothing was installed into a game with no panel: {}",
            app.overlay_install_status
        );
    }

    /// **A reading is whatever the sender says it is.** A watcher takes one
    /// from anybody who knows its address, so every number in it is driven to
    /// the end of its type — an `f32` too large on the wire arrives as an
    /// infinity — and the whole tick has to come through.
    #[test]
    fn a_hostile_reading_goes_through_the_tick() {
        use ac_core::games::Reading;

        fn push(value: &mut serde_json::Value, float: f64, whole: i64) {
            match value {
                serde_json::Value::Number(number) if number.is_f64() => {
                    *value = serde_json::json!(float);
                }
                serde_json::Value::Number(_) => *value = serde_json::json!(whole),
                serde_json::Value::Array(all) => {
                    all.iter_mut().for_each(|one| push(one, float, whole));
                }
                serde_json::Value::Object(all) => {
                    all.values_mut().for_each(|one| push(one, float, whole));
                }
                _ => {}
            }
        }

        let mut reading = Reading::default();
        reading.session.status = ac_core::games::Status::Live;
        reading.fixed.car_model = "../../outside".to_string();
        reading.fixed.track = "\\\\host\\share".to_string();
        let plain = serde_json::to_value(&reading).expect("it serialises");

        let mut watcher = AppState::new();
        watcher.stage = AppStage::Running;
        watcher.lan.watch_simply();
        watcher.lan.listen_on = "127.0.0.1:0".to_string();
        watcher.reconcile_lan();
        let listening_on = watcher
            .watching
            .as_ref()
            .expect("the watcher opened a port")
            .listening_on()
            .to_string();
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").expect("a socket");
        for round in 0..20 {
            for (float, whole) in [
                (1e300, i64::from(i32::MAX)),
                (-1e300, i64::from(i32::MIN)),
                (0.5, 1),
                (3.4e38, i64::from(i32::MAX) - round),
                (-3.4e38, -1),
                (1e-45, 0),
            ] {
                let mut wire = plain.clone();
                push(&mut wire, float, whole);
                let envelope = serde_json::json!({
                    "what": ac_core::broadcast::session::WHAT,
                    "schema": ac_core::broadcast::session::SCHEMA,
                    "from": "nobody",
                    "sequence": u64::MAX,
                    "reading": wire,
                });
                socket
                    .send_to(envelope.to_string().as_bytes(), &listening_on)
                    .expect("loopback accepts");
                std::thread::sleep(std::time::Duration::from_millis(2));
                watcher.pump_watched_session();
            }
        }
        assert_eq!(watcher.link.seen, 20 * 6, "every one of them was read");
    }
}
