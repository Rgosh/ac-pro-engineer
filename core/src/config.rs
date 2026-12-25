use directories_next::ProjectDirs;

/// Whether this is a program `cargo test` built: `deps/<crate>-<16 hex>`.
///
/// **Asked while running, because `cfg(test)` is only true of the crate under
/// test**: to the terminal's tests, and to the window's, this one is an
/// ordinary library, and it handed them the driver's own folder. Laps nobody
/// drove were found in it.
fn is_a_test() -> bool {
    static ANSWER: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::current_exe().is_ok_and(|exe| built_as_a_test(&exe)));
    *ANSWER
}

fn built_as_a_test(exe: &std::path::Path) -> bool {
    let in_deps = exe.parent().and_then(|dir| dir.file_name()) == Some("deps".as_ref());
    let hash = exe
        .file_stem()
        .and_then(|name| name.to_str()?.rsplit_once('-'))
        .is_some_and(|(_, hash)| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
    in_deps && hash
}

pub fn app_dir() -> PathBuf {
    if is_a_test() {
        return std::env::temp_dir().join(format!("pro-engineer-test-{}", std::process::id()));
    }
    if let Some(proj) = ProjectDirs::from("com", "RaceEngineer", "RaceEngineer") {
        proj.config_dir().to_path_buf()
    } else {
        PathBuf::from("./data")
    }
}

pub fn app_config_path() -> PathBuf {
    app_dir().join("config.json")
}

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tracing::{error, info, warn};

/// Current config schema version. Increment when adding fields.
const CONFIG_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum Language {
    English,
    Russian,
}

impl Language {
    /// The language this computer is used in, which is what the very first
    /// start speaks. Asked only where nobody has chosen one yet: every later
    /// start reads the choice out of the settings.
    fn of_the_system() -> Self {
        // What a test expects to read does not depend on whose computer it is.
        if is_a_test() {
            return Self::English;
        }
        #[cfg(windows)]
        {
            // The language Windows itself is shown in, not the format of its
            // dates, which many people set to another country.
            // SAFETY: takes nothing and returns a plain number.
            let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
            Self::of_windows(id)
        }
        #[cfg(not(windows))]
        Self::of_locale(|name| std::env::var(name).ok())
    }

    /// The first of the three that says anything decides, in the order every
    /// program on Linux asks them.
    #[cfg(any(not(windows), test))]
    fn of_locale(value: impl Fn(&str) -> Option<String>) -> Self {
        let said = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|name| value(name).filter(|value| !value.is_empty()))
            .unwrap_or_default();
        // `ru`, `ru_RU.UTF-8`, `ru_UA@something`; and `run` is not Russian.
        match said.split(['_', '-', '.', '@']).next() {
            Some(code) if code.eq_ignore_ascii_case("ru") => Self::Russian,
            _ => Self::English,
        }
    }

    /// The low ten bits are the language, the rest the country it is spoken
    /// in.
    #[cfg(any(windows, test))]
    fn of_windows(id: u16) -> Self {
        const RUSSIAN: u16 = 0x19;
        match id & 0x3ff {
            RUSSIAN => Self::Russian,
            _ => Self::English,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum PressureUnit {
    Psi,
    Bar,
    Kpa,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum TempUnit {
    Celsius,
    Fahrenheit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Schema version for migration. Defaults to 1 for old configs.
    #[serde(default = "default_config_version")]
    pub config_version: u32,

    #[serde(default = "default_language")]
    pub language: Language,
    #[serde(default = "default_update_rate")]
    pub update_rate: u64,
    #[serde(default = "default_history_size")]
    pub history_size: usize,
    #[serde(default = "default_true")]
    pub auto_save: bool,

    #[serde(default)]
    pub last_run_version: String,

    #[serde(default = "default_pressure_unit")]
    pub pressure_unit: PressureUnit,
    #[serde(default = "default_temp_unit")]
    pub temp_unit: TempUnit,

    #[serde(default = "default_shift_point_offset")]
    pub shift_point_offset: u32,
    #[serde(default = "default_fuel_safety_margin")]
    pub fuel_safety_margin: f32,
    #[serde(default = "default_target_tyre_pressure")]
    pub target_tyre_pressure: f32,
    #[serde(default = "default_target_hot_pressure_front")]
    pub target_hot_pressure_front: f32,
    #[serde(default = "default_target_hot_pressure_rear")]
    pub target_hot_pressure_rear: f32,
    #[serde(default = "default_true")]
    pub show_ghost_delta: bool,

    #[serde(default)]
    pub review_banner_hidden: bool,

    /// Whether finished sessions go into the driver's journal — see
    /// [`crate::journal`]. Off stops the writing; what is already kept stays
    /// until the driver deletes it.
    #[serde(default = "default_true")]
    pub keep_journal: bool,

    #[serde(default)]
    pub alerts: AlertsConfig,

    /// What each key does. See [`KeyBindings`].
    #[serde(default)]
    pub keys: KeyBindings,

    /// What the in-game overlay shows. Published as flags on every frame, so a
    /// change here reaches the panel on the next tick without a restart.
    #[serde(default)]
    pub overlay: OverlayConfig,

    /// What the driver has asked the network to do.
    ///
    /// The addresses live in [`OverlayConfig`] and always have; this is
    /// everything a mode needs besides them. **Both front ends read it**, so a
    /// person who set sharing up in one does not set it up again in the other
    /// — see [`crate::lan`].
    #[serde(default)]
    pub lan: LanConfig,

    /// The engineer on the radio — see [`crate::radio`]. **Both front ends
    /// read it**, so the voice a driver chose in one is the voice in the other.
    #[serde(default)]
    pub radio: RadioConfig,

    #[serde(default = "default_data_path")]
    pub data_path: PathBuf,

    /// Where Assetto Corsa is installed. Empty means auto-detect.
    ///
    /// The escape hatch for an install `ac_paths` cannot find on its own: a
    /// non-Steam copy, a library Steam's own metadata does not describe, or a
    /// Proton prefix somewhere unusual.
    #[serde(default)]
    pub ac_install_path: PathBuf,

    /// The Documents folder AC reads setups from. Empty means auto-detect.
    ///
    /// Under Proton this is inside the prefix, not the host's ~/Documents.
    #[serde(default)]
    pub ac_documents_path: PathBuf,

    /// Which simulator this program is working with, as a
    /// [`games::GameId`](crate::games::GameId).
    ///
    /// **Chosen, not detected.** Two games publish under the same three
    /// shared-memory names and mirror into the same `/dev/shm` files on
    /// Linux, so "which game is running" is a question with a confident wrong
    /// answer — and every consequence of getting it wrong lands somewhere
    /// expensive: the bridge started in the other game's Proton prefix, the
    /// engineer's thresholds tuned for the other tyre model, a stint analysed
    /// against capabilities the running game does not have.
    ///
    /// So it is a setting on the launcher, and it is the setting that decides
    /// which prefix the bridge runs in as well. Empty, or naming a game this
    /// build cannot read, means the default entry in `games::registry` —
    /// which is what every configuration written before this field existed
    /// says.
    #[serde(default)]
    pub game: String,
}

// Serde default helpers
fn default_config_version() -> u32 {
    1
}
fn default_update_rate() -> u64 {
    16
}
fn default_history_size() -> usize {
    300
}
fn default_true() -> bool {
    true
}
fn default_pressure_unit() -> PressureUnit {
    PressureUnit::Psi
}
fn default_temp_unit() -> TempUnit {
    TempUnit::Celsius
}
fn default_shift_point_offset() -> u32 {
    200
}
fn default_fuel_safety_margin() -> f32 {
    1.0
}
fn default_target_tyre_pressure() -> f32 {
    27.5
}
fn default_target_hot_pressure_front() -> f32 {
    27.5
}
fn default_target_hot_pressure_rear() -> f32 {
    27.0
}
/// All eight by default. A debrief only appears when a lap has just ended, so
/// unlike the live advice it is not competing for the screen continuously —
/// and a lap that went wrong in six ways should say so rather than stopping at
/// four and leaving the driver to wonder what else there was.
fn default_debrief_lines() -> u8 {
    8
}

fn default_engineer_lines() -> u8 {
    4
}
fn default_data_path() -> PathBuf {
    app_dir()
}

/// The in-game overlay's sections.
///
/// These are the application's side of the decision. The Lua app has its own
/// switches for the same sections, and both have to agree before anything is
/// drawn: this one means "there is nothing worth showing", the app's means
/// "the driver does not want to see it".
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayConfig {
    #[serde(default = "default_true")]
    pub show_telemetry: bool,
    #[serde(default = "default_true")]
    pub show_engineer: bool,
    #[serde(default = "default_true")]
    pub show_session: bool,
    #[serde(default = "default_true")]
    pub show_timing: bool,
    #[serde(default = "default_true")]
    pub show_fuel: bool,
    /// How many engineer lines reach the overlay at once, 0 to
    /// [`crate::overlay::frame::MESSAGE_SLOTS`].
    ///
    /// The default stays at four, which is what fits in the corner of a
    /// windscreen. Anyone with the advice window on a second monitor can ask
    /// for all eight.
    #[serde(default = "default_engineer_lines")]
    pub engineer_lines: u8,
    /// How many lines of each finished lap's debrief reach the overlay, 0 to
    /// [`crate::overlay::frame::DEBRIEF_LINES`].
    ///
    /// Its own setting rather than sharing `engineer_lines`: live advice is
    /// read at speed and wants to be short, a debrief is read stopped. Zero
    /// turns the whole thing off, which is what a driver who only wants the
    /// live panel will do.
    #[serde(default = "default_debrief_lines")]
    pub debrief_lines: u8,
    /// Show what was found and installed when the application starts.
    #[serde(default = "default_true")]
    pub startup_card: bool,
    /// The overlay has been offered once. Nobody wants to be asked twice.
    #[serde(default)]
    pub onboarding_done: bool,
    /// Where else to send the computed frame, as `host:port`. Empty is off.
    ///
    /// Off by default and staying that way: this is telemetry about a person,
    /// and it leaves the machine only because they said so. `127.0.0.1:9001`
    /// feeds another front end on the same computer; an address on the network
    /// feeds a friend watching, or a relay for a championship.
    #[serde(default)]
    pub broadcast_to: String,
    /// Whether that address is being used.
    ///
    /// **A switch of its own, so turning sharing off does not lose where it
    /// was going.** Clearing the address would do it and would make a person
    /// type it again every time; a front end with a toggle needs somewhere to
    /// put the answer. Defaults to true so a configuration written before this
    /// existed keeps behaving exactly as it did: the address is what decided,
    /// and an empty one is still off.
    #[serde(default = "default_true")]
    pub broadcast_enabled: bool,
    /// How many times a second to send there.
    ///
    /// Ten by default, not the tick rate. A spectator cannot tell the
    /// difference above about that, and twenty cars at tick rate is megabytes a
    /// second arriving at a relay.
    #[serde(default = "default_broadcast_hz")]
    pub broadcast_hz: f32,
    /// The name that travels with it, so a receiver watching several drivers
    /// can tell whose numbers are on screen. Empty sends an empty name: the
    /// sink is built once at startup, before any session, and the game's own
    /// player name is not known then.
    #[serde(default)]
    pub broadcast_name: String,
    /// Serve the stream overlay for OBS on this machine — see
    /// [`crate::broadcast::obs`]. Off until a streamer asks for it.
    #[serde(default)]
    pub obs_enabled: bool,
    /// The port OBS's browser source reads, on 127.0.0.1.
    #[serde(default = "default_obs_port")]
    pub obs_port: u16,
    /// What the stream overlay leaves out: any of `radio`, `speed`, `gear`,
    /// `delta`. Carried in the page's address, so two OBS scenes can show
    /// two different sets from one program.
    #[serde(default)]
    pub obs_hide: Vec<String>,
    /// Listen here for frames another machine is broadcasting, as `ip:port`.
    /// Empty is off.
    ///
    /// The other end of `broadcast_to`: a friend is driving, sets that, and
    /// this shows their telemetry and their engineer's advice in your own
    /// panel. What arrives is the finished frame, so the sentences are in the
    /// sender's language and units — see `broadcast::receiver`.
    ///
    /// `0.0.0.0:9001` accepts from anywhere on the network; `127.0.0.1:9001`
    /// only from this machine, which is what a second front end wants.
    #[serde(default)]
    pub receive_from: String,
    /// Whether that address is being listened on. Same reasoning as
    /// [`Self::broadcast_enabled`].
    #[serde(default = "default_true")]
    pub receive_enabled: bool,
    /// Whether a program on this machine may ask for the feed itself, on
    /// `broadcast::subscribe::PORT`, with nothing typed here.
    ///
    /// On by default because what it sends never leaves the machine: a
    /// dashboard, a stream overlay or a button box asks and gets the same
    /// JSON `broadcast_to` sends, at the rate it asked for, until it stops
    /// asking.
    #[serde(default = "default_true")]
    pub subscriptions: bool,
    /// Whether a machine on the local network may ask as well. Off unless
    /// set: telemetry about a person crosses a wire because they said so.
    #[serde(default)]
    pub subscriptions_from_lan: bool,
}

/// The half of the streaming settings that is not an address.
///
/// Its own section rather than four more fields on [`OverlayConfig`]: those
/// are about what the *panel* draws, and these are about what the network
/// does. A configuration written before this existed has no `lan` key and gets
/// the defaults, which is off — nothing starts leaving a machine because
/// somebody updated.
/// What the driver chose about the engineer's radio.
///
/// **On by default.** It is the engineer the program is named for, speaking;
/// a driver who would rather read has one switch for the voice and keeps the
/// subtitles, and one more for those.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RadioConfig {
    /// The engineer speaks.
    #[serde(default = "default_true")]
    pub voice_on: bool,
    /// What was said is shown — in the window and in the game.
    #[serde(default = "default_true")]
    pub subtitles: bool,
    #[serde(default)]
    pub voice: crate::radio::pack::Voice,
    /// 0..2. Above 1 the voice is made louder and held under a limiter, so
    /// it carries over an engine without clipping.
    #[serde(default = "default_radio_volume")]
    pub volume: f32,
    /// The team-radio effect; off is the voice plainly.
    #[serde(default = "default_true")]
    pub effect: bool,
    /// The spotter: a car alongside, clear, a faster class behind.
    ///
    /// On by default. It says nothing at all until another car is within a
    /// length, and that is the moment a driver cannot look for one.
    #[serde(default = "default_true")]
    pub spotter: bool,
}

fn default_obs_port() -> u16 {
    crate::broadcast::obs::DEFAULT_PORT
}

fn default_radio_volume() -> f32 {
    1.0
}

impl Default for RadioConfig {
    fn default() -> Self {
        Self {
            voice_on: true,
            subtitles: true,
            voice: crate::radio::pack::Voice::default(),
            volume: default_radio_volume(),
            effect: true,
            spotter: true,
        }
    }
}

impl RadioConfig {
    /// As the radio's player takes it.
    pub fn sound(&self) -> crate::radio::voice::Sound {
        crate::radio::voice::Sound {
            voice: self.voice,
            volume: self.volume.clamp(0.0, crate::radio::voice::LOUDEST),
            radio: self.effect,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanConfig {
    #[serde(default)]
    pub mode: crate::lan::Mode,
    /// How many whole readings a second to send to another copy of this
    /// program.
    ///
    /// **Its own number, not [`OverlayConfig::broadcast_hz`].** That one paces
    /// the *summary* — a panel's worth of finished numbers, where ten a second
    /// is more than a spectator can tell apart. What travels here is the
    /// reading, and the watching machine builds laps, traces and the map's
    /// line out of it, so the rate is how finely their picture of the driving
    /// is drawn. Sharing one field meant somebody who had set the summary to
    /// ten got a map drawn from ten samples a second and no way to know why.
    #[serde(default = "default_share_hz")]
    pub share_hz: f32,
    /// Only send while the car is on track. See [`crate::lan::LanWish`].
    #[serde(default)]
    pub only_on_track: bool,
    /// How long a link may be silent before a screen says so.
    #[serde(default = "default_quiet_after")]
    pub quiet_after_s: f32,
    /// Say on the network that this copy is here.
    #[serde(default = "default_true")]
    pub announce: bool,
}

impl Default for LanConfig {
    fn default() -> Self {
        Self {
            mode: crate::lan::Mode::default(),
            share_hz: default_share_hz(),
            only_on_track: false,
            quiet_after_s: default_quiet_after(),
            announce: true,
        }
    }
}

fn default_quiet_after() -> f32 {
    3.0
}

fn default_share_hz() -> f32 {
    30.0
}

fn default_broadcast_hz() -> f32 {
    10.0
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            show_telemetry: true,
            show_engineer: true,
            show_session: true,
            show_timing: true,
            show_fuel: true,
            engineer_lines: default_engineer_lines(),
            debrief_lines: default_debrief_lines(),
            startup_card: true,
            onboarding_done: false,
            broadcast_to: String::new(),
            broadcast_enabled: true,
            broadcast_hz: default_broadcast_hz(),
            broadcast_name: String::new(),
            obs_enabled: false,
            obs_port: default_obs_port(),
            obs_hide: Vec::new(),
            receive_from: String::new(),
            receive_enabled: true,
            subscriptions: true,
            subscriptions_from_lan: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertsConfig {
    #[serde(default = "default_tyre_pressure_min")]
    pub tyre_pressure_min: f32,
    #[serde(default = "default_tyre_pressure_max")]
    pub tyre_pressure_max: f32,
    #[serde(default = "default_tyre_temp_min")]
    pub tyre_temp_min: f32,
    #[serde(default = "default_tyre_temp_max")]
    pub tyre_temp_max: f32,
    #[serde(default = "default_brake_temp_max")]
    pub brake_temp_max: f32,
    #[serde(default = "default_fuel_warning_laps")]
    pub fuel_warning_laps: f32,
    /// Life left below which a tyre is "going off", as a percentage.
    #[serde(default = "default_wear_warning")]
    pub wear_warning: f32,
    /// Life left below which it is a critical problem, as a percentage.
    ///
    /// Separate from [`Self::wear_warning`] because it used to be derived from
    /// it: anything under `wear_warning - 2` was reported as WORN OUT, so with
    /// the default of 96 a tyre at 93.9 % life — which is a tyre most of the
    /// way through a first stint — came back as a critical alert. Advice that
    /// cries wolf on lap three is advice nobody reads on lap thirty.
    #[serde(default = "default_wear_critical")]
    pub wear_critical: f32,
    /// Whether to say anything about force feedback.
    ///
    /// **Because not everybody has a wheel.** The clipping rule reads a
    /// signal Assetto Corsa computes whether or not there is anything to feel
    /// it, so a driver on a pad or a keyboard was told to lower a gain they
    /// do not have — every lap, in a slot that could have carried something
    /// they can act on. Nothing in shared memory says what is plugged in, so
    /// this is asked rather than guessed.
    ///
    /// On by default: a wheel is what most of this program's drivers use, and
    /// clipping is worth knowing about when there is one.
    #[serde(default = "default_ffb_advice")]
    pub ffb_advice: bool,
}

fn default_language() -> Language {
    Language::English
}
fn default_tyre_pressure_min() -> f32 {
    26.0
}
fn default_tyre_pressure_max() -> f32 {
    28.5
}
fn default_tyre_temp_min() -> f32 {
    70.0
}
fn default_tyre_temp_max() -> f32 {
    105.0
}
fn default_brake_temp_max() -> f32 {
    800.0
}
fn default_fuel_warning_laps() -> f32 {
    3.0
}
fn default_wear_warning() -> f32 {
    96.0
}
fn default_ffb_advice() -> bool {
    true
}

fn default_wear_critical() -> f32 {
    85.0
}

/// What each key in the terminal application does.
///
/// Strings rather than key codes, and in this crate rather than in `ac_tui`,
/// for two reasons. This crate does not depend on crossterm and should not
/// start — a config file is data, and turning that data into a `KeyCode` is
/// the terminal's business. And a config full of `"ctrl+s"` is a config
/// someone can edit in a text editor when the key they bound turns out to be
/// the one their terminal swallows.
///
/// The spelling is what `ac_tui::keys` parses and prints back: an optional
/// `ctrl+`, `shift+` or `alt+`, then a name (`f1`, `esc`, `tab`, `enter`,
/// `space`, `up`, `pgup`, `del`, …) or a single character. Case does not
/// matter. Anything unparseable leaves that action unbound rather than
/// crashing, and the Settings screen says so.
///
/// Every field is `#[serde(default)]`, so a config written before this existed
/// gains the defaults rather than failing to load.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyBindings {
    #[serde(default = "key_help")]
    pub help: String,
    #[serde(default = "key_quit")]
    pub quit: String,
    #[serde(default = "key_screenshot")]
    pub screenshot: String,
    #[serde(default = "key_overlay_install")]
    pub overlay_install: String,
    #[serde(default = "key_overlay_uninstall")]
    pub overlay_uninstall: String,
    #[serde(default = "key_overlay_diagnostics")]
    pub overlay_diagnostics: String,
    #[serde(default = "key_language")]
    pub language: String,
    /// The engineer's voice on the radio, on and off. The subtitles stay.
    #[serde(default = "key_radio")]
    pub radio: String,
    #[serde(default = "key_next_tab")]
    pub next_tab: String,
    #[serde(default = "key_prev_tab")]
    pub prev_tab: String,

    #[serde(default = "key_tab_1")]
    pub tab_dashboard: String,
    #[serde(default = "key_tab_2")]
    pub tab_telemetry: String,
    #[serde(default = "key_tab_3")]
    pub tab_engineer: String,
    #[serde(default = "key_tab_4")]
    pub tab_setup: String,
    #[serde(default = "key_tab_5")]
    pub tab_analysis: String,
    #[serde(default = "key_tab_6")]
    pub tab_strategy: String,
    #[serde(default = "key_tab_7")]
    pub tab_ffb: String,
    #[serde(default = "key_tab_8")]
    pub tab_settings: String,
    #[serde(default = "key_tab_9")]
    pub tab_guide: String,
    #[serde(default = "key_tab_10")]
    pub tab_lan: String,

    #[serde(default = "key_analysis_save")]
    pub analysis_save: String,
    #[serde(default = "key_analysis_load")]
    pub analysis_load: String,
    #[serde(default = "key_analysis_compare")]
    pub analysis_compare: String,
    #[serde(default = "key_analysis_export")]
    pub analysis_export: String,
    /// Every lap of the session as one MoTeC log.
    #[serde(default = "key_analysis_motec")]
    pub analysis_motec: String,
    /// Show only the corners that cost real time, on the Corners sub-tab.
    #[serde(default = "key_analysis_filter")]
    pub analysis_filter: String,
    /// Write the session down as a report somebody can post.
    #[serde(default = "key_analysis_report")]
    pub analysis_report: String,

    #[serde(default = "key_setup_browser")]
    pub setup_browser: String,
    #[serde(default = "key_setup_download")]
    pub setup_download: String,

    /// Start sharing this session, or stop.
    #[serde(default = "key_lan_share")]
    pub lan_share: String,
    /// Start watching, or stop.
    #[serde(default = "key_lan_watch")]
    pub lan_watch: String,
    /// Send to whoever the cursor is on.
    #[serde(default = "key_lan_pick")]
    pub lan_pick: String,
    /// Everything off, keeping every address where it was.
    #[serde(default = "key_lan_off")]
    pub lan_off: String,
    /// Say on the network that this copy is here, or stop saying it.
    #[serde(default = "key_lan_announce")]
    pub lan_announce: String,
    /// Type an address by hand, for a network that does not carry multicast.
    #[serde(default = "key_lan_type")]
    pub lan_type: String,
}

fn key_help() -> String {
    "f1".to_string()
}
fn key_quit() -> String {
    "esc".to_string()
}
fn key_screenshot() -> String {
    "ctrl+s".to_string()
}
fn key_overlay_install() -> String {
    "i".to_string()
}
fn key_overlay_uninstall() -> String {
    "u".to_string()
}
fn key_overlay_diagnostics() -> String {
    "c".to_string()
}
fn key_language() -> String {
    "ctrl+l".to_string()
}
fn key_radio() -> String {
    "ctrl+r".to_string()
}
fn key_next_tab() -> String {
    "tab".to_string()
}
fn key_prev_tab() -> String {
    "shift+tab".to_string()
}
fn key_tab_1() -> String {
    "1".to_string()
}
fn key_tab_2() -> String {
    "2".to_string()
}
fn key_tab_3() -> String {
    "3".to_string()
}
fn key_tab_4() -> String {
    "4".to_string()
}
fn key_tab_5() -> String {
    "5".to_string()
}
fn key_tab_6() -> String {
    "6".to_string()
}
fn key_tab_7() -> String {
    "7".to_string()
}
fn key_tab_8() -> String {
    "8".to_string()
}
fn key_tab_9() -> String {
    "9".to_string()
}
/// The tenth tab, on the tenth digit. Nine tabs took 1 to 9 and there is
/// exactly one key left that reads as "the next one".
fn key_tab_10() -> String {
    "0".to_string()
}
fn key_lan_share() -> String {
    "s".to_string()
}
fn key_lan_watch() -> String {
    "w".to_string()
}
fn key_lan_pick() -> String {
    "enter".to_string()
}
fn key_lan_off() -> String {
    "o".to_string()
}
fn key_lan_announce() -> String {
    "a".to_string()
}
fn key_lan_type() -> String {
    "e".to_string()
}
fn key_analysis_save() -> String {
    "s".to_string()
}
fn key_analysis_load() -> String {
    "l".to_string()
}
fn key_analysis_compare() -> String {
    "c".to_string()
}
fn key_analysis_export() -> String {
    "e".to_string()
}
fn key_analysis_motec() -> String {
    "m".to_string()
}
fn key_analysis_filter() -> String {
    "f".to_string()
}
fn key_analysis_report() -> String {
    "r".to_string()
}
fn key_setup_browser() -> String {
    "b".to_string()
}
fn key_setup_download() -> String {
    "d".to_string()
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            help: key_help(),
            quit: key_quit(),
            screenshot: key_screenshot(),
            overlay_install: key_overlay_install(),
            overlay_uninstall: key_overlay_uninstall(),
            overlay_diagnostics: key_overlay_diagnostics(),
            language: key_language(),
            radio: key_radio(),
            next_tab: key_next_tab(),
            prev_tab: key_prev_tab(),
            tab_dashboard: key_tab_1(),
            tab_telemetry: key_tab_2(),
            tab_engineer: key_tab_3(),
            tab_setup: key_tab_4(),
            tab_analysis: key_tab_5(),
            tab_strategy: key_tab_6(),
            tab_ffb: key_tab_7(),
            tab_settings: key_tab_8(),
            tab_guide: key_tab_9(),
            tab_lan: key_tab_10(),
            analysis_save: key_analysis_save(),
            analysis_load: key_analysis_load(),
            analysis_compare: key_analysis_compare(),
            analysis_export: key_analysis_export(),
            analysis_motec: key_analysis_motec(),
            analysis_filter: key_analysis_filter(),
            analysis_report: key_analysis_report(),
            lan_share: key_lan_share(),
            lan_watch: key_lan_watch(),
            lan_pick: key_lan_pick(),
            lan_off: key_lan_off(),
            lan_announce: key_lan_announce(),
            lan_type: key_lan_type(),
            setup_browser: key_setup_browser(),
            setup_download: key_setup_download(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Theme {
    pub background: ColorTuple,
    pub text: ColorTuple,
    pub highlight: ColorTuple,
    pub accent: ColorTuple,
    pub border: ColorTuple,
    pub warning: ColorTuple,
    pub critical: ColorTuple,
    /// A reading that is where it should be.
    ///
    /// **Late to the struct, and it should not have been.** Every front end
    /// needed a green and every front end invented its own, which is the one
    /// thing this type exists to prevent. `#[serde(default)]` so a config file
    /// written before this field still reads.
    #[serde(default = "default_good")]
    pub good: ColorTuple,
}

fn default_good() -> ColorTuple {
    ColorTuple {
        r: 63,
        g: 208,
        b: 127,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorTuple {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: ColorTuple {
                r: 10,
                g: 10,
                b: 15,
            },
            text: ColorTuple {
                r: 220,
                g: 220,
                b: 230,
            },
            highlight: ColorTuple {
                r: 0,
                g: 180,
                b: 255,
            },
            accent: ColorTuple {
                r: 255,
                g: 165,
                b: 0,
            },
            border: ColorTuple {
                r: 60,
                g: 70,
                b: 90,
            },
            warning: ColorTuple {
                r: 255,
                g: 220,
                b: 50,
            },
            critical: ColorTuple {
                r: 255,
                g: 50,
                b: 50,
            },
            good: default_good(),
        }
    }
}

/// A colour, written the short way.
///
/// The palettes below are forty-eight colours; spelled out as struct literals
/// they are four hundred lines of `r:`, `g:` and `b:` with the actual choice
/// buried in them.
const fn c(r: u8, g: u8, b: u8) -> ColorTuple {
    ColorTuple { r, g, b }
}

/// A palette, with the name a person picks it by.
///
/// **Here rather than in a front end.** There are three programs over this
/// core, and a driver who sets the window to a light palette and then opens the
/// terminal to the dark one is looking at two products. A named set means all
/// three offer the same names and the same colours, and a fourth front end gets
/// them for nothing.
pub struct NamedTheme {
    /// What it is called in a menu.
    pub name: &'static str,
    /// One line on who it is for.
    pub about: &'static str,
    pub theme: Theme,
}

impl Theme {
    /// Every palette that ships, the default first.
    pub fn all() -> Vec<NamedTheme> {
        vec![
            NamedTheme {
                name: "Terminal",
                about: "The default. Cyan leads, orange is rare, on near-black.",
                theme: Theme::default(),
            },
            NamedTheme {
                name: "Amber",
                about: "One colour, the way a monochrome monitor had one colour.",
                theme: Theme {
                    background: c(14, 10, 6),
                    text: c(226, 186, 120),
                    highlight: c(255, 176, 46),
                    accent: c(255, 236, 168),
                    border: c(92, 66, 30),
                    warning: c(255, 214, 92),
                    critical: c(255, 92, 60),
                    good: c(168, 214, 96),
                },
            },
            NamedTheme {
                name: "Ice",
                about: "Cooler and quieter, for a long stint on a bright desk.",
                theme: Theme {
                    background: c(9, 14, 22),
                    text: c(214, 226, 240),
                    highlight: c(122, 196, 255),
                    accent: c(140, 224, 214),
                    border: c(48, 68, 92),
                    warning: c(240, 208, 122),
                    critical: c(240, 108, 118),
                    good: c(112, 214, 168),
                },
            },
            NamedTheme {
                name: "Paper",
                about: "Light. For a daytime desk, a stream overlay or a projector.",
                theme: Theme {
                    background: c(244, 244, 240),
                    text: c(28, 30, 36),
                    highlight: c(0, 92, 168),
                    accent: c(190, 92, 0),
                    border: c(186, 188, 196),
                    warning: c(158, 116, 0),
                    critical: c(186, 32, 40),
                    good: c(22, 122, 78),
                },
            },
            NamedTheme {
                name: "Contrast",
                about: "Black, white and the loudest verdicts, for a small screen.",
                theme: Theme {
                    background: c(0, 0, 0),
                    text: c(255, 255, 255),
                    highlight: c(0, 214, 255),
                    accent: c(255, 190, 0),
                    border: c(120, 120, 130),
                    warning: c(255, 232, 0),
                    critical: c(255, 40, 40),
                    good: c(0, 235, 130),
                },
            },
            // Last, because the list is offered in order and the order is what
            // somebody remembers. The first palette's hues on a blue that is
            // nearly black, and quieter: for a window full of numbers.
            NamedTheme {
                name: "Ink",
                about: "Blue-black, one blue and one orange. What a new window opens in.",
                theme: Theme {
                    background: c(7, 11, 18),
                    text: c(219, 231, 240),
                    highlight: c(43, 181, 245),
                    accent: c(255, 159, 26),
                    border: c(58, 84, 110),
                    warning: c(238, 196, 84),
                    critical: c(240, 86, 74),
                    good: c(76, 195, 138),
                },
            },
        ]
    }

    /// The palette with that name, or the default.
    ///
    /// **Never `None`.** A config naming a palette a later release removed has
    /// to open in *something*, and a program that refuses to start because it
    /// does not recognise a colour scheme is a program with its priorities the
    /// wrong way round.
    pub fn named(name: &str) -> Theme {
        Self::all()
            .into_iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
            .map(|entry| entry.theme)
            .unwrap_or_default()
    }

    /// What is wrong with this palette, if anything.
    ///
    /// **The rule the shipped palettes are held to, as a function, so that a
    /// palette somebody mixes themselves is held to the same one.** What goes
    /// wrong with colours is not a compile error and not a crash: it is a
    /// border the same shade as the background, text that cannot be read on
    /// what it sits on, or a warning and an all-clear that look alike. Every
    /// one of those is silent, and the last is the dangerous one — this
    /// program says a tyre is fine or overheating in colour, and two verdicts
    /// that look the same is worse than no colour at all.
    ///
    /// Empty means nothing is wrong. The complaints name the part, so whoever
    /// is mixing can see which of the eight to move.
    pub fn unreadable(&self) -> Vec<String> {
        let apart = |a: &ColorTuple, b: &ColorTuple| {
            (a.r as i32 - b.r as i32).abs()
                + (a.g as i32 - b.g as i32).abs()
                + (a.b as i32 - b.b as i32).abs()
        };
        let mut wrong = Vec::new();

        if apart(&self.text, &self.background) <= 200 {
            wrong.push("the text is too close to its background to read".to_string());
        }
        for (what, colour) in [
            ("highlight", &self.highlight),
            ("accent", &self.accent),
            ("warning", &self.warning),
            ("critical", &self.critical),
            ("good", &self.good),
            ("border", &self.border),
        ] {
            if apart(colour, &self.background) <= 60 {
                wrong.push(format!("{what} disappears into the background"));
            }
        }
        if apart(&self.critical, &self.good) <= 120 {
            wrong.push("a warning and an all-clear look the same".to_string());
        }
        wrong
    }

    /// Whether text on this background is dark on light.
    ///
    /// A front end that draws its own shading needs to know which way round the
    /// palette is: the same 12 % white wash that lifts a panel off black sinks
    /// out of sight on paper.
    pub fn is_light(&self) -> bool {
        let ColorTuple { r, g, b } = self.background;
        // Rec. 601 luma, which is close enough for "is this light" and needs no
        // floating point to justify.
        (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000 > 128
    }
}

/// What every setting is until somebody moves it, made once.
///
/// "Did the driver move this" is asked of every wheel of every reading, and
/// a whole configuration, with its strings and paths, was built for each
/// answer.
pub(crate) fn usual() -> &'static AppConfig {
    static USUAL: std::sync::OnceLock<AppConfig> = std::sync::OnceLock::new();
    USUAL.get_or_init(AppConfig::default)
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: CONFIG_VERSION,
            language: Language::English,
            update_rate: 16,
            history_size: 300,
            auto_save: true,

            last_run_version: "0.0.0".to_string(),

            pressure_unit: PressureUnit::Psi,
            temp_unit: TempUnit::Celsius,

            shift_point_offset: 200,
            fuel_safety_margin: 1.0,
            target_tyre_pressure: 27.5,
            target_hot_pressure_front: 27.5,
            target_hot_pressure_rear: 27.0,
            show_ghost_delta: true,

            review_banner_hidden: false,
            keep_journal: true,

            alerts: AlertsConfig::default(),
            keys: KeyBindings::default(),
            data_path: PathBuf::from("./data"),
            ac_install_path: PathBuf::new(),
            ac_documents_path: PathBuf::new(),
            // Empty rather than the default game's id: it means "whatever
            // this build calls the default", which survives the default
            // changing and is what an old configuration already says.
            game: String::new(),
            overlay: OverlayConfig::default(),
            lan: LanConfig::default(),
            radio: RadioConfig::default(),
        }
    }
}

impl Default for AlertsConfig {
    fn default() -> Self {
        Self {
            tyre_pressure_min: 26.0,
            tyre_pressure_max: 28.5,
            tyre_temp_min: 70.0,
            tyre_temp_max: 105.0,
            brake_temp_max: 800.0,
            fuel_warning_laps: 3.0,
            wear_warning: 96.0,
            wear_critical: 85.0,
            ffb_advice: default_ffb_advice(),
        }
    }
}

/// Formatter for pressure and temperature units configured in AppConfig.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitFormatter {
    pub pressure_unit: PressureUnit,
    pub temp_unit: TempUnit,
}

impl UnitFormatter {
    pub fn new(pressure_unit: PressureUnit, temp_unit: TempUnit) -> Self {
        Self {
            pressure_unit,
            temp_unit,
        }
    }

    /// Convert pressure from native AC unit (PSI) to configured unit value.
    pub fn pressure_val(&self, psi: f32) -> f32 {
        match self.pressure_unit {
            PressureUnit::Psi => psi,
            PressureUnit::Bar => psi * 0.0689476,
            PressureUnit::Kpa => psi * 6.89476,
        }
    }

    pub fn pressure_symbol(&self) -> &'static str {
        match self.pressure_unit {
            PressureUnit::Psi => "psi",
            PressureUnit::Bar => "bar",
            PressureUnit::Kpa => "kPa",
        }
    }

    pub fn format_pressure(&self, psi: f32) -> String {
        match self.pressure_unit {
            PressureUnit::Psi => format!("{:.1} psi", psi),
            PressureUnit::Bar => format!("{:.2} bar", self.pressure_val(psi)),
            PressureUnit::Kpa => format!("{:.1} kPa", self.pressure_val(psi)),
        }
    }

    /// Convert user input threshold in configured pressure unit back to native PSI.
    pub fn pressure_to_psi(&self, val: f32) -> f32 {
        match self.pressure_unit {
            PressureUnit::Psi => val,
            PressureUnit::Bar => val / 0.0689476,
            PressureUnit::Kpa => val / 6.89476,
        }
    }

    /// Convert temperature from native AC unit (Celsius) to configured unit value.
    pub fn temp_val(&self, temp_c: f32) -> f32 {
        match self.temp_unit {
            TempUnit::Celsius => temp_c,
            TempUnit::Fahrenheit => temp_c * 1.8 + 32.0,
        }
    }

    pub fn temp_symbol(&self) -> &'static str {
        match self.temp_unit {
            TempUnit::Celsius => "°C",
            TempUnit::Fahrenheit => "°F",
        }
    }

    pub fn format_temp(&self, temp_c: f32) -> String {
        match self.temp_unit {
            TempUnit::Celsius => format!("{:.0}°C", temp_c),
            TempUnit::Fahrenheit => format!("{:.0}°F", self.temp_val(temp_c)),
        }
    }

    pub fn format_temp_prec(&self, temp_c: f32, precision: usize) -> String {
        match self.temp_unit {
            TempUnit::Celsius => format!("{:.1$}°C", temp_c, precision),
            TempUnit::Fahrenheit => format!("{:.1$}°F", self.temp_val(temp_c), precision),
        }
    }

    /// Convert a temperature *difference*.
    ///
    /// A delta is not a temperature: only the scale factor applies, never the
    /// +32 offset. A 10 °C spread is an 18 °F spread, not a 50 °F one. Passing
    /// a difference through [`Self::temp_val`] would be wrong by 32 degrees
    /// every time.
    pub fn temp_delta_val(&self, delta_c: f32) -> f32 {
        match self.temp_unit {
            TempUnit::Celsius => delta_c,
            TempUnit::Fahrenheit => delta_c * 1.8,
        }
    }

    /// Format a temperature difference in the configured unit.
    pub fn format_temp_delta(&self, delta_c: f32) -> String {
        format!("{:.0}{}", self.temp_delta_val(delta_c), self.temp_symbol())
    }

    /// Convert user input threshold in configured temp unit back to native Celsius.
    pub fn temp_to_celsius(&self, val: f32) -> f32 {
        match self.temp_unit {
            TempUnit::Celsius => val,
            TempUnit::Fahrenheit => (val - 32.0) / 1.8,
        }
    }
}

impl AppConfig {
    pub fn resolve_data_path(&self) -> PathBuf {
        if self.data_path.as_os_str().is_empty() || self.data_path == *"./data" {
            app_dir()
        } else {
            self.data_path.clone()
        }
    }

    pub fn formatter(&self) -> UnitFormatter {
        UnitFormatter::new(self.pressure_unit, self.temp_unit)
    }

    /// Clamp a float into a plausible range, substituting `fallback` when it
    /// is not a number at all.
    ///
    /// `clamp` on its own returns NaN unchanged and panics if the bounds are
    /// themselves NaN, so a `null`-turned-NaN in the JSON would survive it.
    fn sane_value(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
        if value.is_finite() {
            value.clamp(min, max)
        } else {
            fallback
        }
    }

    /// Whether two configs would behave identically.
    ///
    /// `AppConfig` cannot derive `PartialEq` usefully — it is mostly floats,
    /// and the question here is not bit equality but whether a rewrite would
    /// change anything. Serialising both and comparing the text answers that
    /// without listing thirty fields by hand, and without caring how the file
    /// on disk happened to be formatted.
    fn matches(&self, other: &Self) -> bool {
        match (serde_json::to_string(self), serde_json::to_string(other)) {
            (Ok(a), Ok(b)) => a == b,
            // If either will not serialise, do not claim they match: the
            // safe direction is to rewrite.
            _ => false,
        }
    }

    /// The configured AC install path, or `None` when it is unset.
    pub fn ac_install_override(&self) -> Option<&std::path::Path> {
        (!self.ac_install_path.as_os_str().is_empty()).then_some(self.ac_install_path.as_path())
    }

    /// The configured AC Documents path, or `None` when it is unset.
    pub fn ac_documents_override(&self) -> Option<&std::path::Path> {
        (!self.ac_documents_path.as_os_str().is_empty()).then_some(self.ac_documents_path.as_path())
    }

    /// The settings where there are none to read. Only the language is not a
    /// default: `default()` stays English, so that an old file without the
    /// field keeps the language it has always been shown in.
    fn first(language: Language) -> Self {
        Self {
            language,
            ..Self::default()
        }
    }

    /// Load config from disk with migration and backup support.
    pub fn load() -> Result<Self, anyhow::Error> {
        let config_path = app_config_path();
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).ok();
        }

        if !config_path.exists() {
            let config = Self::first(Language::of_the_system());
            config.save()?;
            return Ok(config);
        }

        let content = fs::read_to_string(&config_path)?;

        // Try parsing with serde(default) — handles missing fields gracefully
        let mut config: AppConfig = match serde_json::from_str(&content) {
            Ok(c) => c,
            Err(e) => {
                // Config is corrupted — save backup and create default
                error!("Config parse error: {}. Creating backup.", e);
                let backup_path = config_path.with_extension("json.bak");
                if let Err(backup_err) = fs::copy(&config_path, &backup_path) {
                    warn!("Failed to create config backup: {}", backup_err);
                } else {
                    info!("Corrupted config backed up to {:?}", backup_path);
                }
                let first = Self::first(Language::of_the_system());
                first.save()?;
                return Ok(first);
            }
        };

        // Run migrations
        config.migrate();
        // Then clamp. `validate` existed but had no caller outside its own
        // unit test, so nothing on the load path ever checked the file's
        // numbers — including `update_rate`, which the loops sleep and poll
        // on.
        config.validate();

        // Write back only when this load actually changed something.
        //
        // The old test compared the file text against a re-serialisation and
        // rewrote on any difference — including whitespace, key order, and the
        // `unwrap_or_default()` empty string a serialisation failure produces,
        // which never equals the file. So the user's settings were rewritten
        // on essentially every launch, each one a fresh opportunity for a
        // half-written file.
        //
        // Comparing the parsed value against a re-parse of the file ignores
        // formatting and asks the only question that matters: would loading
        // this file again produce something different from what we hold?
        let needs_write = config.config_version != CONFIG_VERSION
            || serde_json::from_str::<AppConfig>(&content)
                .is_ok_and(|on_disk| !config.matches(&on_disk));

        if needs_write {
            config.config_version = CONFIG_VERSION;
            config.save()?;
        }

        Ok(config)
    }

    /// Apply any necessary migrations from older config versions.
    fn migrate(&mut self) {
        if self.config_version < 2 {
            // v1 → v2: ensure alerts have reasonable defaults if they were 0
            if self.alerts.tyre_pressure_min <= 0.0 {
                self.alerts.tyre_pressure_min = 26.0;
            }
            if self.alerts.tyre_pressure_max <= 0.0 {
                self.alerts.tyre_pressure_max = 28.5;
            }
            info!(
                "Config migrated from v{} to v{}",
                self.config_version, CONFIG_VERSION
            );
        }
        self.config_version = CONFIG_VERSION;
    }

    /// Validate config values, clamping any out-of-range values.
    ///
    /// The settings UI clamps as it edits, but the file on disk is plain JSON
    /// that anyone can hand-edit, and a partial write can leave any field at
    /// zero. `update_rate` is the dangerous one: the render loop passes it
    /// straight to `event::poll` and the tick thread to `thread::sleep`, so a
    /// zero there spins two cores at 100%.
    pub fn validate(&mut self) {
        self.update_rate = self.update_rate.clamp(5, 1000);
        self.history_size = self.history_size.clamp(50, 10000);
        self.fuel_safety_margin = self.fuel_safety_margin.clamp(0.0, 10.0);
        self.alerts.fuel_warning_laps = self.alerts.fuel_warning_laps.clamp(0.5, 20.0);
        self.alerts.wear_warning = self.alerts.wear_warning.clamp(50.0, 100.0);
        self.alerts.brake_temp_max = self.alerts.brake_temp_max.clamp(200.0, 1200.0);

        // Pressure and temperature targets feed the engineer's recommendation
        // maths directly. A zero target makes every suggestion a nonsense
        // delta away from it; NaN propagates through the whole advice chain.
        self.shift_point_offset = self.shift_point_offset.clamp(0, 3000);
        self.target_tyre_pressure = Self::sane_value(self.target_tyre_pressure, 15.0, 45.0, 27.5);
        self.target_hot_pressure_front =
            Self::sane_value(self.target_hot_pressure_front, 15.0, 45.0, 27.5);
        self.target_hot_pressure_rear =
            Self::sane_value(self.target_hot_pressure_rear, 15.0, 45.0, 27.0);
        self.alerts.tyre_pressure_min =
            Self::sane_value(self.alerts.tyre_pressure_min, 15.0, 45.0, 26.0);
        self.alerts.tyre_pressure_max =
            Self::sane_value(self.alerts.tyre_pressure_max, 15.0, 45.0, 28.5);
        self.alerts.tyre_temp_min = Self::sane_value(self.alerts.tyre_temp_min, 0.0, 200.0, 70.0);
        self.alerts.tyre_temp_max = Self::sane_value(self.alerts.tyre_temp_max, 0.0, 200.0, 105.0);

        // An inverted band would make both the "too low" and "too high"
        // alerts fire on every reading at once.
        if self.alerts.tyre_pressure_min > self.alerts.tyre_pressure_max {
            std::mem::swap(
                &mut self.alerts.tyre_pressure_min,
                &mut self.alerts.tyre_pressure_max,
            );
        }
        if self.alerts.tyre_temp_min > self.alerts.tyre_temp_max {
            std::mem::swap(
                &mut self.alerts.tyre_temp_min,
                &mut self.alerts.tyre_temp_max,
            );
        }
    }

    /// Save config atomically: write to .tmp then rename.
    pub fn save(&self) -> Result<(), anyhow::Error> {
        let config_path = app_config_path();
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).ok();
        }
        let content = serde_json::to_string_pretty(self)?;
        crate::atomic_file::write_atomic(&config_path, content.as_bytes())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_test_never_sees_the_drivers_own_folder() {
        assert!(app_dir().starts_with(std::env::temp_dir()));
        assert_eq!(Language::of_the_system(), Language::English);
        let is = |path: &str| built_as_a_test(std::path::Path::new(path));
        assert!(is("/b/debug/deps/ac_tui-04b1cf57515178a7"));
        assert!(!is("/b/release/rg_pro_engineer"));
        assert!(!is("/home/somebody/deps/rg_pro_engineer"));
        assert!(!is("/b/debug/ac_tui-04b1cf57515178a7"));
    }

    #[test]
    fn config_loads_old_version_json() {
        let tmp = std::env::temp_dir().join("test_config_old");
        let _ = fs::create_dir_all(&tmp);
        let path = tmp.join("config.json");

        // Old v1 config without config_version, missing some fields
        let old_json = r#"{
            "language": "English",
            "update_rate": 16,
            "history_size": 300,
            "auto_save": true,
            "last_run_version": "0.1.0",
            "pressure_unit": "Psi",
            "temp_unit": "Celsius",
            "shift_point_offset": 200,
            "fuel_safety_margin": 1.0,
            "target_tyre_pressure": 27.5,
            "enable_logging": false,
            "alerts": {
                "tyre_pressure_min": 26.0,
                "tyre_pressure_max": 28.5,
                "tyre_temp_min": 70.0,
                "tyre_temp_max": 105.0,
                "brake_temp_max": 800.0,
                "fuel_warning_laps": 3.0,
                "wear_warning": 96.0
            },
            "data_path": "./data"
        }"#;

        let mut file = File::create(&path).expect("create");
        file.write_all(old_json.as_bytes()).expect("write");
        drop(file);

        let config: AppConfig = serde_json::from_str(old_json).expect("parse");
        assert_eq!(config.config_version, 1); // default for old config
        assert_eq!(config.language, Language::English);

        let _ = fs::remove_dir_all(&tmp);
    }

    /// The first start speaks the language of the system.
    #[test]
    fn the_first_start_speaks_the_language_of_the_system() {
        let of = |set: &[(&str, &str)]| {
            Language::of_locale(|name| {
                let found = set.iter().find(|(key, _)| *key == name);
                found.map(|(_, value)| value.to_string())
            })
        };
        for value in ["ru_RU.UTF-8", "ru", "ru_UA", "ru-RU", "RU_ru@latin"] {
            assert_eq!(of(&[("LANG", value)]), Language::Russian, "{value}");
        }
        for value in [
            "en_US.UTF-8",
            "de_DE",
            "C",
            "POSIX",
            "run_XX",
            "\u{440}\u{443}",
            "",
        ] {
            assert_eq!(of(&[("LANG", value)]), Language::English, "{value}");
        }
        assert_eq!(of(&[]), Language::English);

        // The strongest one that says anything, and an empty one says nothing.
        let all = [("LC_ALL", "en_US"), ("LANG", "ru_RU")];
        assert_eq!(of(&all), Language::English);
        let messages = [("LC_ALL", ""), ("LC_MESSAGES", "ru_RU"), ("LANG", "en_US")];
        assert_eq!(of(&messages), Language::Russian);

        // Russian of Russia and of Moldova; English of the USA; Ukrainian.
        for (id, language) in [
            (0x0419, Language::Russian),
            (0x0819, Language::Russian),
            (0x0409, Language::English),
            (0x0422, Language::English),
        ] {
            assert_eq!(Language::of_windows(id), language, "{id:#x}");
        }
    }

    /// Only the language is the system's, and only where nothing was saved: a
    /// file without the field is somebody's, and stays as it was.
    #[test]
    fn a_saved_choice_wins_over_the_system() {
        let first = AppConfig::first(Language::Russian);
        assert_eq!(first.language, Language::Russian);
        let english = AppConfig {
            language: Language::English,
            ..first
        };
        assert!(english.matches(&AppConfig::default()));

        for language in [Language::English, Language::Russian] {
            let saved = serde_json::to_string(&AppConfig::first(language)).expect("written");
            let read: AppConfig = serde_json::from_str(&saved).expect("read");
            assert_eq!(read.language, language);
        }
        let old: AppConfig = serde_json::from_str("{}").expect("an old file");
        assert_eq!(old.language, Language::English);
    }

    /// Settings from before there was a journal keep one: it is on until it is
    /// switched off, and off survives being saved.
    #[test]
    fn an_older_config_keeps_the_journal_on() {
        let mut saved = serde_json::to_value(AppConfig::default()).expect("written");
        saved
            .as_object_mut()
            .and_then(|fields| fields.remove("keep_journal"))
            .expect("it is saved");
        let mut config: AppConfig = serde_json::from_value(saved).expect("read");
        assert!(config.keep_journal);
        config.keep_journal = false;
        let text = serde_json::to_string(&config).expect("written");
        let config: AppConfig = serde_json::from_str(&text).expect("read");
        assert!(!config.keep_journal);
    }

    #[test]
    fn config_handles_unknown_fields() {
        let json_with_extra = r#"{
            "config_version": 2,
            "language": "English",
            "update_rate": 16,
            "history_size": 300,
            "auto_save": true,
            "last_run_version": "0.2.0",
            "pressure_unit": "Psi",
            "temp_unit": "Celsius",
            "shift_point_offset": 200,
            "fuel_safety_margin": 1.0,
            "target_tyre_pressure": 27.5,
            "enable_logging": false,
            "review_banner_hidden": false,
            "UNKNOWN_FUTURE_FIELD": 42,
            "another_future_field": "hello",
            "alerts": {
                "tyre_pressure_min": 26.0,
                "tyre_pressure_max": 28.5,
                "tyre_temp_min": 70.0,
                "tyre_temp_max": 105.0,
                "brake_temp_max": 800.0,
                "fuel_warning_laps": 3.0,
                "wear_warning": 96.0
            },
            "data_path": "./data"
        }"#;

        // serde by default ignores unknown fields — this should succeed
        let result: Result<AppConfig, _> = serde_json::from_str(json_with_extra);
        assert!(
            result.is_ok(),
            "Should handle unknown fields: {:?}",
            result.err()
        );
    }

    #[test]
    fn config_handles_missing_fields() {
        // Minimal config — everything should default
        let minimal = r#"{"language": "Russian"}"#;
        let config: AppConfig = serde_json::from_str(minimal).expect("parse minimal");
        assert_eq!(config.language, Language::Russian);
        assert_eq!(config.update_rate, 16);
        assert_eq!(config.history_size, 300);
        assert!(config.auto_save);
    }

    #[test]
    fn config_corrupted_json_returns_error() {
        let bad_json = r#"{ this is not json }"#;
        let result: Result<AppConfig, _> = serde_json::from_str(bad_json);
        assert!(result.is_err());
    }

    /// The old test compared the file text against a re-serialisation, so any
    /// difference in whitespace or key order rewrote the user's settings at
    /// every launch.
    #[test]
    fn a_reformatted_config_is_not_rewritten() {
        let config = AppConfig::default();
        let pretty = serde_json::to_string_pretty(&config).expect("serialise");

        // Same values, different formatting: compact instead of pretty.
        let compact = serde_json::to_string(&config).expect("serialise");
        assert_ne!(pretty, compact, "the two encodings do differ textually");

        let from_pretty: AppConfig = serde_json::from_str(&pretty).expect("parse");
        let from_compact: AppConfig = serde_json::from_str(&compact).expect("parse");
        assert!(
            from_pretty.matches(&from_compact),
            "but they describe the same config, so no rewrite is needed"
        );
    }

    #[test]
    fn a_config_with_different_values_does_not_match() {
        let config = AppConfig::default();
        let changed = AppConfig {
            update_rate: 33,
            ..AppConfig::default()
        };
        assert!(!config.matches(&changed));
    }

    /// The case that *must* still write: a file whose values `validate`
    /// changed. Leaving that unwritten means clamping the same bad value on
    /// every launch and never telling the user their setting was rejected.
    #[test]
    fn a_config_that_validation_changed_is_rewritten() {
        let on_disk: AppConfig = serde_json::from_str(r#"{"update_rate": 0}"#).expect("parse");
        let mut validated = on_disk.clone();
        validated.validate();

        assert_eq!(validated.update_rate, 5, "clamped up from zero");
        assert!(
            !validated.matches(&on_disk),
            "so it differs from the file and gets written back"
        );
    }

    /// ...and the case that must not: a file already within range parses,
    /// validates to itself, and needs no write.
    #[test]
    fn a_valid_config_needs_no_write() {
        let on_disk: AppConfig = serde_json::from_str(r#"{"update_rate": 20}"#).expect("parse");
        let mut validated = on_disk.clone();
        validated.validate();

        assert!(validated.matches(&on_disk));
    }

    #[test]
    fn config_validate_clamps_values() {
        let mut config = AppConfig {
            update_rate: 0,
            history_size: 999999,
            fuel_safety_margin: -5.0,
            ..Default::default()
        };
        config.alerts.fuel_warning_laps = 100.0;

        config.validate();

        assert_eq!(config.update_rate, 5);
        assert_eq!(config.history_size, 10000);
        assert_eq!(config.fuel_safety_margin, 0.0);
        assert_eq!(config.alerts.fuel_warning_laps, 20.0);
    }

    /// A temperature difference converts by scale only. Passing it through
    /// `temp_val` would add 32 and report a 10 degree spread as 50.
    #[test]
    fn a_temperature_delta_converts_without_the_offset() {
        let fahrenheit = UnitFormatter::new(PressureUnit::Psi, TempUnit::Fahrenheit);
        assert_eq!(fahrenheit.temp_delta_val(10.0), 18.0);
        assert_eq!(fahrenheit.format_temp_delta(10.0), "18°F");
        // For contrast, the same number read as an absolute temperature.
        assert_eq!(fahrenheit.temp_val(10.0), 50.0);

        let celsius = UnitFormatter::new(PressureUnit::Psi, TempUnit::Celsius);
        assert_eq!(celsius.temp_delta_val(10.0), 10.0);
        assert_eq!(celsius.format_temp_delta(10.0), "10°C");
    }

    #[test]
    fn config_validate_clamps_pressure_and_temperature_targets() {
        let mut config = AppConfig {
            shift_point_offset: 50_000,
            target_tyre_pressure: 0.0,
            target_hot_pressure_front: 900.0,
            ..Default::default()
        };
        // Below the floor, and below the min it is paired with — so the
        // un-inverting swap below picks it up as well.
        config.alerts.tyre_temp_max = -40.0;

        config.validate();

        assert_eq!(config.shift_point_offset, 3000);
        assert_eq!(config.target_tyre_pressure, 15.0);
        assert_eq!(config.target_hot_pressure_front, 45.0);
        assert_eq!(
            config.alerts.tyre_temp_min, 0.0,
            "-40 clamps to the 0 floor, then swaps into the min slot"
        );
        assert_eq!(config.alerts.tyre_temp_max, 70.0);
    }

    /// A `null` in the JSON, or a float that came back from a partial write,
    /// arrives as NaN. `clamp` passes NaN straight through, so it needs its
    /// own branch.
    #[test]
    fn config_validate_replaces_nan_targets_with_defaults() {
        let mut config = AppConfig {
            target_tyre_pressure: f32::NAN,
            ..Default::default()
        };
        config.validate();
        assert_eq!(config.target_tyre_pressure, 27.5);
    }

    /// Both alert bands would otherwise fire at once on every reading.
    #[test]
    fn config_validate_uninverts_alert_bands() {
        let mut config = AppConfig::default();
        config.alerts.tyre_pressure_min = 30.0;
        config.alerts.tyre_pressure_max = 20.0;
        config.alerts.tyre_temp_min = 120.0;
        config.alerts.tyre_temp_max = 60.0;

        config.validate();

        assert!(config.alerts.tyre_pressure_min < config.alerts.tyre_pressure_max);
        assert!(config.alerts.tyre_temp_min < config.alerts.tyre_temp_max);
    }

    use std::fs::File;

    #[test]
    fn config_migration_v1_to_v2() {
        let mut config = AppConfig {
            config_version: 1,
            ..Default::default()
        };
        config.alerts.tyre_pressure_min = 0.0;

        config.migrate();

        assert_eq!(config.config_version, CONFIG_VERSION);
        assert!(config.alerts.tyre_pressure_min > 0.0);
    }

    #[test]
    fn unit_formatter_pressure_conversions() {
        let fmt_psi = UnitFormatter::new(PressureUnit::Psi, TempUnit::Celsius);
        assert_eq!(fmt_psi.pressure_val(27.5), 27.5);
        assert_eq!(fmt_psi.pressure_symbol(), "psi");
        assert_eq!(fmt_psi.format_pressure(27.5), "27.5 psi");
        assert_eq!(fmt_psi.pressure_to_psi(27.5), 27.5);

        let fmt_bar = UnitFormatter::new(PressureUnit::Bar, TempUnit::Celsius);
        let bar_val = fmt_bar.pressure_val(27.5);
        assert!(
            (bar_val - 1.896).abs() < 0.01,
            "Expected ~1.896 bar, got {}",
            bar_val
        );
        assert_eq!(fmt_bar.pressure_symbol(), "bar");
        assert_eq!(fmt_bar.format_pressure(27.5), "1.90 bar");
        assert!((fmt_bar.pressure_to_psi(bar_val) - 27.5).abs() < 0.001);

        let fmt_kpa = UnitFormatter::new(PressureUnit::Kpa, TempUnit::Celsius);
        let kpa_val = fmt_kpa.pressure_val(27.5);
        assert!(
            (kpa_val - 189.6).abs() < 0.1,
            "Expected ~189.6 kPa, got {}",
            kpa_val
        );
        assert_eq!(fmt_kpa.pressure_symbol(), "kPa");
        assert_eq!(fmt_kpa.format_pressure(27.5), "189.6 kPa");
        assert!((fmt_kpa.pressure_to_psi(kpa_val) - 27.5).abs() < 0.001);
    }

    #[test]
    fn unit_formatter_temp_conversions() {
        let fmt_c = UnitFormatter::new(PressureUnit::Psi, TempUnit::Celsius);
        assert_eq!(fmt_c.temp_val(100.0), 100.0);
        assert_eq!(fmt_c.temp_symbol(), "°C");
        assert_eq!(fmt_c.format_temp(100.0), "100°C");
        assert_eq!(fmt_c.temp_to_celsius(100.0), 100.0);

        let fmt_f = UnitFormatter::new(PressureUnit::Psi, TempUnit::Fahrenheit);
        assert_eq!(fmt_f.temp_val(100.0), 212.0);
        assert_eq!(fmt_f.temp_symbol(), "°F");
        assert_eq!(fmt_f.format_temp(100.0), "212°F");
        assert_eq!(fmt_f.format_temp_prec(100.0, 1), "212.0°F");
        assert_eq!(fmt_f.temp_to_celsius(212.0), 100.0);
    }

    #[test]
    fn config_unit_settings_roundtrip() {
        let config = AppConfig {
            pressure_unit: PressureUnit::Bar,
            temp_unit: TempUnit::Fahrenheit,
            ..Default::default()
        };

        let json = serde_json::to_string(&config).expect("serialize");
        let restored: AppConfig = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(restored.pressure_unit, PressureUnit::Bar);
        assert_eq!(restored.temp_unit, TempUnit::Fahrenheit);

        let fmt = restored.formatter();
        assert_eq!(fmt.format_pressure(27.5), "1.90 bar");
        assert_eq!(fmt.format_temp(100.0), "212°F");
    }
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    /// Every palette is complete, distinct and readable.
    ///
    /// **A palette is a promise that a screen can be read**, and the way one
    /// goes wrong is not a compile error: it is a border the same colour as the
    /// background, or text the same colour as what it sits on. Nothing else in
    /// this workspace would catch either.
    #[test]
    fn every_palette_can_be_read() {
        let all = Theme::all();
        assert!(all.len() >= 5, "the set is worth offering");
        assert_eq!(all[0].name, "Terminal", "the default comes first");
        assert_eq!(all[0].theme, Theme::default());

        for entry in &all {
            assert!(!entry.about.is_empty(), "{} says nothing", entry.name);
            // The rule itself lives on `Theme` so that a palette somebody
            // mixes is held to the same one this holds the shipped set to.
            assert!(
                entry.theme.unreadable().is_empty(),
                "{}: {:?}",
                entry.name,
                entry.theme.unreadable()
            );
        }
    }

    /// **The rule has to be able to refuse**, or holding the shipped palettes
    /// to it proves nothing and a driver mixing their own is told everything
    /// is fine whatever they pick.
    #[test]
    fn a_palette_that_cannot_be_read_says_so() {
        let invisible = Theme {
            text: c(20, 20, 20),
            ..Theme::default()
        };
        assert!(
            invisible
                .unreadable()
                .iter()
                .any(|why| why.contains("too close to its background")),
            "{:?}",
            invisible.unreadable()
        );

        // The dangerous one: this program says fine or overheating in colour.
        let alike = Theme {
            good: Theme::default().critical,
            ..Theme::default()
        };
        assert!(
            alike
                .unreadable()
                .iter()
                .any(|why| why.contains("all-clear look the same")),
            "{:?}",
            alike.unreadable()
        );

        let lost = Theme {
            border: Theme::default().background,
            ..Theme::default()
        };
        assert!(
            lost.unreadable()
                .iter()
                .any(|why| why.contains("border disappears")),
            "{:?}",
            lost.unreadable()
        );
    }

    /// A name nobody recognises opens in the default rather than not opening.
    #[test]
    fn an_unknown_palette_falls_back_rather_than_failing() {
        assert_eq!(Theme::named("Amber"), Theme::all()[1].theme);
        assert_eq!(
            Theme::named("amber"),
            Theme::all()[1].theme,
            "case is not it"
        );
        assert_eq!(
            Theme::named("whatever a later release removed"),
            Theme::default()
        );
    }

    /// Which way round the palette is, so a front end can shade correctly.
    #[test]
    fn light_and_dark_are_told_apart() {
        assert!(!Theme::default().is_light());
        assert!(Theme::named("Paper").is_light());
        assert!(!Theme::named("Contrast").is_light());
    }

    /// A config written before `good` existed still reads.
    #[test]
    fn an_older_config_still_loads() {
        let older = r#"{
            "background": {"r":10,"g":10,"b":15},
            "text": {"r":220,"g":220,"b":230},
            "highlight": {"r":0,"g":180,"b":255},
            "accent": {"r":255,"g":165,"b":0},
            "border": {"r":60,"g":70,"b":90},
            "warning": {"r":255,"g":220,"b":50},
            "critical": {"r":255,"g":50,"b":50}
        }"#;
        let theme: Theme =
            serde_json::from_str(older).expect("a config with no `good` still reads");
        assert_eq!(theme, Theme::default());
    }

    /// The spotter is on for a driver whose file was written before there was
    /// one, and stays off for one who turned it off.
    #[test]
    fn a_config_from_before_the_spotter_has_it_on() {
        let older: RadioConfig =
            serde_json::from_str(r#"{"voice_on": false}"#).expect("an older file reads");
        assert!(older.spotter);
        assert!(!older.voice_on);
        let off = RadioConfig {
            spotter: false,
            ..RadioConfig::default()
        };
        let text = serde_json::to_string(&off).expect("it writes");
        assert_eq!(
            serde_json::from_str::<RadioConfig>(&text).expect("it reads"),
            off
        );
    }
}
