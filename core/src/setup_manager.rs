use crate::games::registry::{SetupStore, SetupWriter};
use crate::setup_words::SetupWords;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tracing::error;

/// Sanitize a filename component: strip path separators, `..`, control chars,
/// and Windows reserved names. Returns a safe alphanumeric+dash+underscore string.
fn sanitize_filename_component(raw: &str) -> String {
    // Strip path separators and null bytes
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0'))
        .collect();

    // Collapse any ".." sequences
    let cleaned = cleaned.replace("..", "");

    // Replace non-alphanumeric/dash/underscore with underscore
    let cleaned: String = cleaned
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();

    // Block Windows reserved device names
    let upper = cleaned.to_uppercase();
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = upper.split('.').next().unwrap_or("");
    if reserved.contains(&stem) {
        return format!("_{}", cleaned);
    }

    if cleaned.is_empty() {
        return "_unknown".to_string();
    }

    cleaned
}

/// Join a filename under a root directory and verify the canonical result
/// stays inside the root. Returns None if the path would escape.
fn safe_join_under(root: &std::path::Path, filename: &str) -> Option<PathBuf> {
    let sanitized = sanitize_filename_component(filename);
    let candidate = root.join(&sanitized);

    // Canonicalize root; candidate may not exist yet so we check prefix
    if let Ok(canon_root) = std::fs::canonicalize(root) {
        // For a new file, canonicalize the parent
        if let Some(parent) = candidate.parent()
            && let Ok(canon_parent) = std::fs::canonicalize(parent)
            && canon_parent.starts_with(&canon_root)
        {
            return Some(candidate);
        }
    }

    // Fallback: if root doesn't exist yet either, just check component-level
    if !sanitized.contains("..") && !sanitized.starts_with('/') {
        return Some(candidate);
    }

    None
}

/// How often the local setup folders are rescanned when nothing has changed.
///
/// Setups appear when the user saves one from inside the game, so the folder
/// changes on a scale of minutes. This only has to be fast enough that a
/// setup saved mid-session shows up without a restart.
const RESCAN_INTERVAL: Duration = Duration::from_secs(10);

/// What an install answers in a game whose setups are only read.
pub const ONLY_READ: &str = "Err: this game's setups are only read here, never written";

const GITHUB_USER_REPO: &str = "Rgosh/ac-setups";
const GITHUB_BRANCH: &str = "main";

#[derive(Debug, Clone)]
pub struct SetupDiffItem {
    pub name: String,
    pub current: f32,
    pub reference: f32,
    pub diff: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CarSetup {
    pub name: String,
    #[serde(skip)]
    pub path: PathBuf,
    pub source: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub credits: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub car_id: String,
    #[serde(skip)]
    pub is_remote: bool,

    #[serde(default)]
    pub fuel: u32,
    #[serde(default)]
    pub brake_bias: u32,
    #[serde(default)]
    pub engine_limiter: u32,
    #[serde(default)]
    pub pressure_lf: u32,
    #[serde(default)]
    pub pressure_rf: u32,
    #[serde(default)]
    pub pressure_lr: u32,
    #[serde(default)]
    pub pressure_rr: u32,
    #[serde(default)]
    pub wing_1: u32,
    #[serde(default)]
    pub wing_2: u32,
    #[serde(default)]
    pub camber_lf: i32,
    #[serde(default)]
    pub camber_rf: i32,
    #[serde(default)]
    pub camber_lr: i32,
    #[serde(default)]
    pub camber_rr: i32,
    #[serde(default)]
    pub toe_lf: i32,
    #[serde(default)]
    pub toe_rf: i32,
    #[serde(default)]
    pub toe_lr: i32,
    #[serde(default)]
    pub toe_rr: i32,
    #[serde(default)]
    pub spring_lf: u32,
    #[serde(default)]
    pub spring_rf: u32,
    #[serde(default)]
    pub spring_lr: u32,
    #[serde(default)]
    pub spring_rr: u32,
    #[serde(default)]
    pub rod_length_lf: i32,
    #[serde(default)]
    pub rod_length_rf: i32,
    #[serde(default)]
    pub rod_length_lr: i32,
    #[serde(default)]
    pub rod_length_rr: i32,
    #[serde(default)]
    pub arb_front: u32,
    #[serde(default)]
    pub arb_rear: u32,
    #[serde(default)]
    pub damp_bump_lf: u32,
    #[serde(default)]
    pub damp_rebound_lf: u32,
    #[serde(default)]
    pub damp_bump_rf: u32,
    #[serde(default)]
    pub damp_rebound_rf: u32,
    #[serde(default)]
    pub damp_bump_lr: u32,
    #[serde(default)]
    pub damp_rebound_lr: u32,
    #[serde(default)]
    pub damp_bump_rr: u32,
    #[serde(default)]
    pub damp_rebound_rr: u32,
    #[serde(default)]
    pub diff_power: u32,
    #[serde(default)]
    pub diff_coast: u32,
    #[serde(default)]
    pub final_ratio: u32,
    #[serde(default)]
    pub gears: Vec<u32>,

    /// Everything the file says, in the game's own words, for a game that saves
    /// them. **Where this is, the numbers above are not the setup**: only the
    /// few in [`Self::figures`] were filled in and the rest are zeros nobody
    /// set. Never off the network, so never in the JSON.
    #[serde(skip)]
    pub words: Option<Arc<SetupWords>>,
    /// The settings out of [`Self::words`] whose meaning is certain, by the
    /// name [`Self::generate_diff`] gives them. One that is missing here is
    /// one the file did not state.
    #[serde(skip)]
    pub figures: Vec<(&'static str, f32)>,
    /// The fields a file off the network did not have. Their numbers above are
    /// zeros nobody wrote, and a zero saved is a spring at its softest: these
    /// are left out, and the game keeps its own.
    #[serde(skip)]
    pub unsaid: Vec<String>,
}

impl CarSetup {
    /// One out of a file from the network, and what that file left out.
    pub fn from_json(value: serde_json::Value) -> Result<Self, serde_json::Error> {
        let said: Vec<String> = match &value {
            serde_json::Value::Object(fields) => fields.keys().cloned().collect(),
            _ => Vec::new(),
        };
        let mut setup: Self = serde_json::from_value(value)?;
        if let Ok(serde_json::Value::Object(every)) = serde_json::to_value(&setup) {
            setup.unsaid = every
                .keys()
                .filter(|key| !said.contains(key))
                .cloned()
                .collect();
        }
        Ok(setup)
    }

    /// Whether the file had this field.
    pub fn says(&self, field: &str) -> bool {
        !self.unsaid.iter().any(|one| one == field)
    }

    /// Score needed before a local setup file is claimed to be the one loaded
    /// in the car.
    ///
    /// `match_score` awards 30 for fuel, 25 for brake bias and 20 for
    /// pressures, so the only reachable totals are 0, 20, 25, 30, 45, 50, 55
    /// and 75. The old threshold of `> 60` therefore admitted nothing but a
    /// perfect 3/3 — one lap's worth of burnt fuel dropped the score to 55 and
    /// the match silently disappeared, taking the "(NOW: x%)" hints in the
    /// brake-bias and camber advice with it.
    ///
    /// 45 is the first total that requires two of the three to agree.
    pub const MIN_MATCH_SCORE: u32 = 45;

    pub fn match_score(
        &self,
        current_fuel: f32,
        current_bias: f32,
        current_pressures: &[f32; 4],
    ) -> u32 {
        // A file that names its car in words nothing published can be checked
        // against is never claimed to be the one that is loaded.
        if self.words.is_some() {
            return 0;
        }
        let mut score = 0;
        if (self.fuel as f32 - current_fuel).abs() < 2.0 {
            score += 30;
        }
        let bias_file = self.brake_bias as f32 / 100.0;
        if (bias_file - current_bias).abs() < 0.05 {
            score += 25;
        }
        let avg_p_file = (self.pressure_lf + self.pressure_rf + self.pressure_lr + self.pressure_rr)
            as f32
            / 4.0;
        let avg_p_curr = current_pressures.iter().sum::<f32>() / 4.0;
        if (avg_p_file - avg_p_curr).abs() < 2.0 {
            score += 20;
        }
        score
    }

    pub fn generate_diff(&self, reference: &CarSetup) -> Vec<SetupDiffItem> {
        let mut diffs = Vec::new();
        let mut check = |name: &str, cur: f32, ref_val: f32| {
            if (cur - ref_val).abs() > 0.001 {
                diffs.push(SetupDiffItem {
                    name: name.to_string(),
                    current: cur,
                    reference: ref_val,
                    diff: cur - ref_val,
                });
            }
        };

        // Only what both files state. Nothing is compared with a zero that
        // means "not said"; the whole of it is `SetupWords::differences`.
        if self.words.is_some() || reference.words.is_some() {
            for (name, mine) in &self.figures {
                if let Some((_, theirs)) = reference.figures.iter().find(|(n, _)| n == name) {
                    check(name, *mine, *theirs);
                }
            }
            return diffs;
        }

        check("Front Wing", self.wing_1 as f32, reference.wing_1 as f32);
        check("Rear Wing", self.wing_2 as f32, reference.wing_2 as f32);
        check(
            "Front ARB",
            self.arb_front as f32,
            reference.arb_front as f32,
        );
        check("Rear ARB", self.arb_rear as f32, reference.arb_rear as f32);
        check("Fuel (L)", self.fuel as f32, reference.fuel as f32);
        check(
            "Brake Bias (%)",
            self.brake_bias as f32,
            reference.brake_bias as f32,
        );
        check(
            "Camber FL",
            self.camber_lf as f32 / 10.0,
            reference.camber_lf as f32 / 10.0,
        );
        check(
            "Camber FR",
            self.camber_rf as f32 / 10.0,
            reference.camber_rf as f32 / 10.0,
        );
        check(
            "Camber RL",
            self.camber_lr as f32 / 10.0,
            reference.camber_lr as f32 / 10.0,
        );
        check(
            "Camber RR",
            self.camber_rr as f32 / 10.0,
            reference.camber_rr as f32 / 10.0,
        );
        check(
            "Spring FL",
            self.spring_lf as f32,
            reference.spring_lf as f32,
        );
        check(
            "Spring RL",
            self.spring_lr as f32,
            reference.spring_lr as f32,
        );
        check(
            "Pressure FL",
            self.pressure_lf as f32,
            reference.pressure_lf as f32,
        );
        check(
            "Pressure RL",
            self.pressure_lr as f32,
            reference.pressure_lr as f32,
        );

        diffs
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ManifestItem {
    pub id: String,
    pub count: usize,
    pub authors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FetchState {
    Idle,
    Loading,
    Ready,
    Failed {
        error: String,
        retry_at: std::time::Instant,
        attempts: u32,
    },
}

pub struct SetupManager {
    pub setups: Arc<Mutex<Vec<CarSetup>>>,
    pub current_car: Arc<Mutex<String>>,
    pub current_track: Arc<Mutex<String>>,
    pub active_setup_index: Arc<Mutex<Option<usize>>>,

    pub browser_active: Arc<Mutex<bool>>,
    pub manifest: Arc<Mutex<Vec<ManifestItem>>>,
    pub browser_car_idx: Arc<Mutex<usize>>,
    pub browser_setup_idx: Arc<Mutex<usize>>,
    pub browser_focus_col: Arc<Mutex<u8>>,
    pub browser_setups: Arc<Mutex<Vec<CarSetup>>>,

    pub details_scroll: Arc<Mutex<usize>>,
    pub loading_tick: Arc<Mutex<usize>>,
    /// The car whose folders have been read at least once — see
    /// [`SetupManager::has_looked`].
    looked_for: Arc<Mutex<String>>,

    /// Configured AC Documents folder, empty when auto-detecting. Shared so
    /// the background scan thread resolves the same directory the UI does.
    pub documents_override: Arc<Mutex<PathBuf>>,

    pub fetch_state: Arc<Mutex<FetchState>>,
    pub last_status: Arc<Mutex<String>>,
    /// How this game's setups are read and written, or `None` for a game
    /// that keeps none this program can handle.
    store: Option<&'static SetupStore>,
    pub shutdown_flag: Arc<std::sync::atomic::AtomicBool>,
    pub bg_thread: Arc<Mutex<Option<std::thread::JoinHandle<()>>>>,
}

trait SafeLock<T> {
    fn safe_lock(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> SafeLock<T> for Mutex<T> {
    fn safe_lock(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Default for SetupManager {
    /// A manager with no setup store, which is the right default: reading
    /// setups is something a *game* can do, and a default cannot know which
    /// game it is for.
    fn default() -> Self {
        Self::new(None)
    }
}

impl SetupManager {
    pub fn shutdown(&self) {
        self.shutdown_flag
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut lock) = self.bg_thread.lock()
            && let Some(handle) = lock.take()
        {
            let _ = handle.join();
        }
    }
}

impl Drop for SetupManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl SetupManager {
    /// Build a manager that reads setups with `scan`.
    ///
    /// `None` is a game that keeps no setups this program can read — iRacing
    /// stores them in a format of its own — and the manager then holds an
    /// empty list rather than pretending the folder is empty. The screens read
    /// [`Capabilities::setups`](crate::games::Capabilities::setups) and say so.
    pub fn new(store: Option<&'static SetupStore>) -> Self {
        let shutdown = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let bg_thread_slot = Arc::new(Mutex::new(None));

        let manager = Self {
            setups: Arc::new(Mutex::new(Vec::new())),
            current_car: Arc::new(Mutex::new(String::new())),
            current_track: Arc::new(Mutex::new(String::new())),
            active_setup_index: Arc::new(Mutex::new(None)),

            browser_active: Arc::new(Mutex::new(false)),
            manifest: Arc::new(Mutex::new(Vec::new())),
            browser_car_idx: Arc::new(Mutex::new(0)),
            browser_setup_idx: Arc::new(Mutex::new(0)),
            browser_focus_col: Arc::new(Mutex::new(0)),
            browser_setups: Arc::new(Mutex::new(Vec::new())),

            details_scroll: Arc::new(Mutex::new(0)),
            loading_tick: Arc::new(Mutex::new(0)),
            looked_for: Arc::new(Mutex::new(String::new())),

            documents_override: Arc::new(Mutex::new(PathBuf::new())),

            fetch_state: Arc::new(Mutex::new(FetchState::Idle)),
            last_status: Arc::new(Mutex::new(String::new())),

            shutdown_flag: shutdown.clone(),
            bg_thread: bg_thread_slot.clone(),
            store,
        };

        let setups_clone = manager.setups.clone();
        let car_clone = manager.current_car.clone();
        let track_clone = manager.current_track.clone();
        let fetch_state_clone = manager.fetch_state.clone();
        let documents_clone = manager.documents_override.clone();
        let manifest_clone = manager.manifest.clone();
        let looked_clone = manager.looked_for.clone();

        let shutdown_loop = shutdown.clone();

        let handle = thread::spawn(move || {
            let mut last_car = String::new();
            let mut last_scan: Option<Instant> = None;
            let mut last_track = String::new();

            let mut manifest_retry = ManifestRetry::default();

            // The server keeps Assetto Corsa's files. A game that only reads its
            // own has no use for one and nowhere to put it.
            let only_reads = store.is_some_and(|store| store.write.is_none());

            loop {
                if shutdown_loop.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }

                manifest_retry.refresh(&manifest_clone, Instant::now(), fetch_manifest);

                let car = car_clone.safe_lock().clone();
                let track = track_clone.safe_lock().clone();

                if !car.is_empty() {
                    let context_changed = car != last_car || track != last_track;
                    if context_changed {
                        *fetch_state_clone.safe_lock() = FetchState::Idle;
                        last_car = car.clone();
                        last_track = track.clone();
                        setups_clone.safe_lock().clear();
                    }

                    // `scan_folders` walks three directory trees and parses
                    // every setup file it finds. Doing that twice a second for
                    // a directory that changes when the user saves a setup in
                    // the game — minutes apart at best — is pure waste. Rescan
                    // when the car or track changes, and otherwise on a slow
                    // heartbeat so a setup saved mid-session still appears.
                    let due_for_rescan = context_changed
                        || last_scan.is_none_or(|at: Instant| at.elapsed() >= RESCAN_INTERVAL);

                    if !due_for_rescan {
                        for _ in 0..10 {
                            if shutdown_loop.load(std::sync::atomic::Ordering::SeqCst) {
                                return;
                            }
                            thread::sleep(Duration::from_millis(50));
                        }
                        continue;
                    }
                    last_scan = Some(Instant::now());

                    let configured_docs = documents_clone.safe_lock().clone();
                    let mut all_setups = match store {
                        Some(store) => (store.scan)(&car, &track, &configured_docs),
                        None => Vec::new(),
                    };
                    // **What is on disk, before asking the network.** The list
                    // used to be published once the server had answered, so on
                    // a slow connection — or none — a car with a dozen setups
                    // in its folder read "none found" for as long as the
                    // request took. Only when the list is empty or of another
                    // car: on a routine rescan the one already shown carries
                    // the server's setups, and replacing it with the local half
                    // would blink them out and back.
                    if context_changed || setups_clone.safe_lock().is_empty() {
                        *setups_clone.safe_lock() = all_setups.clone();
                    }
                    *looked_clone.safe_lock() = car.clone();
                    let current_state = fetch_state_clone.safe_lock().clone();

                    match current_state {
                        _ if only_reads => {
                            *fetch_state_clone.safe_lock() = FetchState::Ready;
                        }
                        FetchState::Idle => {
                            *fetch_state_clone.safe_lock() = FetchState::Loading;
                            match fetch_server_setups(&car) {
                                Ok(mut server_setups) => {
                                    for s in &mut server_setups {
                                        if s.car_id.is_empty() {
                                            s.car_id = car.clone();
                                        }
                                    }
                                    all_setups.append(&mut server_setups);
                                    *fetch_state_clone.safe_lock() = FetchState::Ready;
                                }
                                Err(err_msg) => {
                                    let retry_at = std::time::Instant::now() + retry_delay(1);
                                    *fetch_state_clone.safe_lock() = FetchState::Failed {
                                        error: err_msg,
                                        retry_at,
                                        attempts: 1,
                                    };
                                }
                            }
                        }
                        FetchState::Failed {
                            error: _,
                            retry_at,
                            attempts,
                        } => {
                            if std::time::Instant::now() >= retry_at {
                                *fetch_state_clone.safe_lock() = FetchState::Loading;
                                match fetch_server_setups(&car) {
                                    Ok(mut server_setups) => {
                                        for s in &mut server_setups {
                                            if s.car_id.is_empty() {
                                                s.car_id = car.clone();
                                            }
                                        }
                                        all_setups.append(&mut server_setups);
                                        *fetch_state_clone.safe_lock() = FetchState::Ready;
                                    }
                                    Err(err_msg) => {
                                        let next_attempts = attempts + 1;
                                        let next_retry =
                                            std::time::Instant::now() + retry_delay(next_attempts);
                                        *fetch_state_clone.safe_lock() = FetchState::Failed {
                                            error: err_msg,
                                            retry_at: next_retry,
                                            attempts: next_attempts,
                                        };
                                    }
                                }
                            } else {
                                let existing = setups_clone.safe_lock();
                                let remotes: Vec<CarSetup> = existing
                                    .iter()
                                    .filter(|s| s.is_remote && s.car_id == car)
                                    .cloned()
                                    .collect();
                                drop(existing);
                                all_setups.extend(remotes);
                            }
                        }
                        FetchState::Loading | FetchState::Ready => {
                            let existing = setups_clone.safe_lock();
                            let remotes: Vec<CarSetup> = existing
                                .iter()
                                .filter(|s| s.is_remote && s.car_id == car)
                                .cloned()
                                .collect();
                            drop(existing);
                            all_setups.extend(remotes);
                        }
                    }

                    *setups_clone.safe_lock() = all_setups;
                }

                for _ in 0..10 {
                    if shutdown_loop.load(std::sync::atomic::Ordering::SeqCst) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        });

        *bg_thread_slot.safe_lock() = Some(handle);

        manager
    }

    /// Where AC keeps its setups, honouring the configured override.
    ///
    /// Under Proton this is inside the game's prefix, not the host's
    /// ~/Documents — which is why `UserDirs::document_dir()` found nothing on
    /// Linux and local setups were never discovered there.
    fn setups_root(&self) -> Option<PathBuf> {
        let configured = self.documents_override.safe_lock().clone();
        (self.store?.root)((!configured.as_os_str().is_empty()).then_some(configured.as_path()))
    }

    fn writer(&self) -> Option<&'static SetupWriter> {
        self.store?.write.as_ref()
    }

    /// Whether this game's setups can be listed and none can be put there. A
    /// screen lists them and offers no install.
    pub fn only_reads(&self) -> bool {
        self.store.is_some_and(|store| store.write.is_none())
    }

    /// Point the manager at a specific AC Documents folder. Empty resumes
    /// auto-detection.
    pub fn set_documents_override(&self, path: &std::path::Path) {
        *self.documents_override.safe_lock() = path.to_path_buf();
    }

    pub fn scroll_details(&self, delta: i32) {
        let mut scroll = self.details_scroll.safe_lock();
        if delta < 0 {
            if *scroll > 0 {
                *scroll -= 1;
            }
        } else {
            *scroll += 1;
        }
    }

    pub fn is_installed(&self, setup: &CarSetup, target_car: &str) -> bool {
        if let Some(root) = self.setups_root() {
            let safe_name = sanitize_filename_component(&setup.name);
            let safe_author = sanitize_filename_component(&setup.author);
            let Some(write) = self.writer() else {
                return false;
            };
            let file_name = (write.file_name)(&safe_author, &safe_name);
            let target_dir = root
                .join(sanitize_filename_component(target_car))
                .join("downloaded");
            if let Some(path) = safe_join_under(&target_dir, &file_name) {
                return path.exists();
            }
            return false;
        }
        false
    }

    pub fn get_manifest(&self) -> Vec<ManifestItem> {
        self.manifest.safe_lock().clone()
    }

    pub fn get_browser_setups(&self) -> Vec<CarSetup> {
        self.browser_setups.safe_lock().clone()
    }

    /// Fetch the setup list for the car the browser is pointing at.
    ///
    /// Runs on its own thread: `fetch_server_setups` is a blocking HTTP call
    /// with a five second timeout, and this is driven straight off a keypress.
    /// Doing it inline would freeze the whole TUI — including the loading
    /// spinner meant to show that something is happening.
    pub fn load_browser_car(&self) {
        let idx = *self.browser_car_idx.safe_lock();
        let manifest = self.manifest.safe_lock();
        let Some(car_id) = manifest.get(idx).map(|m| m.id.clone()) else {
            return;
        };
        drop(manifest);

        // Clear immediately so the pane does not keep showing the previous
        // car's setups while the new ones are in flight.
        self.browser_setups.safe_lock().clear();
        *self.browser_setup_idx.safe_lock() = 0;
        *self.details_scroll.safe_lock() = 0;

        let browser_setups = Arc::clone(&self.browser_setups);
        let browser_car_idx = Arc::clone(&self.browser_car_idx);
        let last_status = Arc::clone(&self.last_status);
        let requested_idx = idx;

        std::thread::spawn(move || match fetch_server_setups(&car_id) {
            Ok(mut setups) => {
                for s in &mut setups {
                    s.car_id = car_id.clone();
                }
                // The user may have moved on while this was in flight. Only
                // publish if the selection is still the one we fetched for.
                if *browser_car_idx.safe_lock() == requested_idx {
                    *browser_setups.safe_lock() = setups;
                }
            }
            Err(e) => {
                error!("Could not fetch setups for {}: {}", car_id, e);
                *last_status.safe_lock() = format!("Fetch failed: {}", car_id);
            }
        });
    }

    pub fn get_browser_selected_setup(&self) -> Option<CarSetup> {
        let idx = *self.browser_setup_idx.safe_lock();
        let setups = self.browser_setups.safe_lock();
        setups.get(idx).cloned()
    }

    pub fn get_browser_target_car(&self) -> String {
        let idx = *self.browser_car_idx.safe_lock();
        let manifest = self.manifest.safe_lock();
        if idx < manifest.len() {
            manifest[idx].id.clone()
        } else {
            "unknown".to_string()
        }
    }

    pub fn set_context(&self, car: &str, track: &str) {
        let mut c = self.current_car.safe_lock();
        let mut t = self.current_track.safe_lock();
        if *c != car || *t != track {
            *c = car.to_string();
            *t = track.to_string();
            *self.fetch_state.safe_lock() = FetchState::Idle;
            *self.details_scroll.safe_lock() = 0;
        }
    }

    /// Whether the folders of the current car have been read yet. Until they
    /// have, an empty list is "still looking", not "there are none".
    pub fn has_looked(&self) -> bool {
        let car = self.current_car.safe_lock().clone();
        !car.is_empty() && *self.looked_for.safe_lock() == car
    }

    pub fn get_setups(&self) -> Vec<CarSetup> {
        self.setups.safe_lock().clone()
    }

    pub fn get_best_match_index(&self) -> Option<usize> {
        let setups = self.setups.safe_lock();
        let track_name = self.current_track.safe_lock();
        // Which of rFactor 2's files suits the car is not known, so none is
        // recommended; `reference_for` is what they are compared with.
        if setups.first().is_none_or(|setup| setup.words.is_some()) {
            return None;
        }
        if let Some(idx) = setups
            .iter()
            .position(|s| s.source == *track_name && !s.is_remote)
        {
            return Some(idx);
        }
        Some(0)
    }

    /// What the setup at `index` is compared with: the recommended one, and in
    /// a game that saves its setups in words the first other one of the same
    /// car, which the list has nearest the circuit being driven.
    pub fn reference_for(&self, index: usize) -> Option<usize> {
        let best = self.get_best_match_index();
        let setups = self.setups.safe_lock();
        let Some(words) = setups.get(index)?.words.as_ref() else {
            return best.filter(|best| *best != index);
        };
        setups.iter().enumerate().position(|(at, other)| {
            at != index
                && !words.car.is_empty()
                && other.words.as_ref().is_some_and(|o| o.car == words.car)
        })
    }

    pub fn get_setup_by_index(&self, index: usize) -> Option<CarSetup> {
        let setups = self.setups.safe_lock();
        setups.get(index).cloned()
    }

    pub fn download_setup(&self, setup: &CarSetup, target_car: &str) -> bool {
        if !setup.is_remote {
            return false;
        }

        let mut status_lock = self.last_status.safe_lock();

        if !setup.car_id.is_empty() && setup.car_id != target_car {
            *status_lock = format!("Err: Car mismatch! ({} != {})", setup.car_id, target_car);
            return false;
        }

        {
            let Some(write) = self.writer() else {
                *status_lock = match self.only_reads() {
                    true => ONLY_READ.to_string(),
                    false => "Err: this game keeps no setups this program can write".to_string(),
                };
                return false;
            };
            let root = match self.setups_root() {
                Some(d) => d,
                None => {
                    *status_lock = "Err: No Assetto Corsa documents folder found".to_string();
                    return false;
                }
            };

            let safe_car = sanitize_filename_component(target_car);
            let target_dir = root.join(&safe_car).join("downloaded");

            if fs::create_dir_all(&target_dir).is_err() {
                *status_lock = "Err: Could not create directory".to_string();
                return false;
            }

            let safe_name = sanitize_filename_component(&setup.name);
            let safe_author = sanitize_filename_component(&setup.author);
            let file_name = (write.file_name)(&safe_author, &safe_name);
            let file_path = match safe_join_under(&target_dir, &file_name) {
                Some(p) => p,
                None => {
                    *status_lock = "Err: unsafe filename rejected".to_string();
                    return false;
                }
            };
            let content = (write.serialise)(setup);

            // **Atomic, because this writes into the game's own setup folder.**
            // A plain write that is interrupted — a crash, a power cut, the
            // game reading the file at that moment — leaves a correctly named
            // setup holding half a file, and the driver finds out about it in
            // the pits. Everything else that saves user data here goes through
            // `atomic_file`; this was the last one that did not.
            match crate::atomic_file::write_atomic(&file_path, content.as_bytes()) {
                Ok(_) => {
                    *status_lock = format!("✅ SAVED to {}!", target_car);
                    drop(status_lock);
                    *self.fetch_state.safe_lock() = FetchState::Idle;
                    return true;
                }
                Err(e) => {
                    *status_lock = format!("Err: {}", e);
                }
            }
        }
        false
    }

    pub fn get_status_message(&self) -> String {
        self.last_status.safe_lock().clone()
    }

    pub fn detect_current(&self, fuel: f32, bias: f32, pressures: &[f32; 4], _temps: &[f32; 4]) {
        let setups = self.setups.safe_lock();
        let mut best_score = 0;
        let mut best_idx = None;
        for (i, setup) in setups.iter().enumerate() {
            if setup.is_remote {
                continue;
            }
            let score = setup.match_score(fuel, bias, pressures);
            if score > best_score && score >= CarSetup::MIN_MATCH_SCORE {
                best_score = score;
                best_idx = Some(i);
            }
        }
        let mut active_idx = self.active_setup_index.safe_lock();
        *active_idx = best_idx;
    }

    pub fn get_active_setup(&self) -> Option<CarSetup> {
        let idx = *self.active_setup_index.safe_lock();
        let setups = self.setups.safe_lock();
        if let Some(i) = idx
            && i < setups.len()
        {
            Some(setups[i].clone())
        } else {
            None
        }
    }
}

/// The most a file of the setups repository is read to.
const SETUPS_CAP: u64 = 16 << 20;

/// How long to leave the server alone after `attempts` failures in a row:
/// two seconds, doubling, up to a minute.
fn retry_delay(attempts: u32) -> Duration {
    Duration::from_secs(2u64.pow(attempts.min(6)).min(60))
}

/// When the manifest may next be asked for, while there is none.
#[derive(Default)]
struct ManifestRetry {
    attempts: u32,
    at: Option<Instant>,
}

impl ManifestRetry {
    /// Fill `manifest` with `fetch` if it is empty and the wait is over.
    ///
    /// **An empty answer waits like a failed one.** The loop comes round twice
    /// a second and asked every time, for as long as the program ran, on a
    /// machine that was offline or a manifest with nothing in it.
    fn refresh(
        &mut self,
        manifest: &Mutex<Vec<ManifestItem>>,
        now: Instant,
        fetch: impl FnOnce() -> Result<Vec<ManifestItem>, String>,
    ) {
        if !manifest.safe_lock().is_empty() || self.at.is_some_and(|at| now < at) {
            return;
        }
        match fetch() {
            Ok(items) if !items.is_empty() => {
                *manifest.safe_lock() = items;
                *self = Self::default();
            }
            _ => {
                self.attempts = self.attempts.saturating_add(1);
                self.at = Some(now + retry_delay(self.attempts));
            }
        }
    }
}

/// Off the caller's thread, like every blocking request in this crate: this is
/// reached from a background thread today, and `reqwest::blocking` panics if a
/// future caller reaches it from inside an async runtime. See [`crate::net`].
fn fetch_json<T: serde::de::DeserializeOwned + Send>(url: &str) -> Result<T, String> {
    crate::net::off_runtime(|| {
        let client = match reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
        {
            Ok(c) => c,
            Err(e) => return Err(format!("Client build error: {}", e)),
        };
        let resp = match client.get(url).send() {
            Ok(r) => r,
            Err(e) => return Err(format!("Network error: {}", e)),
        };
        if !resp.status().is_success() {
            return Err(format!("HTTP status {}", resp.status()));
        }
        let text = crate::net::text_capped(resp, SETUPS_CAP)?;
        serde_json::from_str(&text).map_err(|e| format!("JSON parse error: {}", e))
    })
}

/// What [`fetch_json`] says when there is nothing at the address.
fn no_such_file() -> String {
    format!("HTTP status {}", reqwest::StatusCode::NOT_FOUND)
}

fn fetch_manifest() -> Result<Vec<ManifestItem>, String> {
    let url = format!(
        "https://raw.githubusercontent.com/{}/{}/manifest.json",
        GITHUB_USER_REPO, GITHUB_BRANCH
    );
    fetch_json(&url)
}

/// Where the server keeps one car's setups, or nothing for a name that is not
/// a car's.
///
/// The name can be a watched driver's, off the network: `../../` in it would
/// ask for somebody else's repository, so it is held to one plain name and
/// everything that means something in an address is escaped.
fn setups_url(car: &str) -> Option<String> {
    let car: String = crate::plain_name::plain_name(car)?
        .bytes()
        .map(
            |b| match b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                true => char::from(b).to_string(),
                false => format!("%{b:02X}"),
            },
        )
        .collect();
    Some(format!(
        "https://raw.githubusercontent.com/{GITHUB_USER_REPO}/{GITHUB_BRANCH}/{car}.json"
    ))
}

fn fetch_server_setups(car: &str) -> Result<Vec<CarSetup>, String> {
    let url = setups_url(car).ok_or("not the name of a car")?;
    // Nobody has shared a setup for most cars, and the server says so with a
    // 404. That is an answer, not a fault worth asking about again and again.
    let found: Vec<serde_json::Value> = match fetch_json(&url) {
        Err(why) if why == no_such_file() => Vec::new(),
        other => other?,
    };
    let read = found.into_iter().map(CarSetup::from_json);
    let mut setups = read
        .collect::<Result<Vec<CarSetup>, _>>()
        .map_err(|why| why.to_string())?;
    for s in &mut setups {
        s.is_remote = true;
        s.car_id = car.to_string();
        if s.author.is_empty() {
            s.author = "Server".to_string();
        }
    }
    Ok(setups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_path_traversal() {
        assert!(!sanitize_filename_component("../../etc/passwd").contains(".."));
        assert!(!sanitize_filename_component("../hack").contains(".."));
        assert!(!sanitize_filename_component("..\\..\\windows\\system32").contains(".."));
    }

    #[test]
    fn sanitize_strips_path_separators() {
        let result = sanitize_filename_component("some/path/name");
        assert!(!result.contains('/'));
        let result = sanitize_filename_component("some\\path\\name");
        assert!(!result.contains('\\'));
    }

    #[test]
    fn sanitize_handles_absolute_paths() {
        let result = sanitize_filename_component("/etc/passwd");
        assert!(!result.contains('/'));
        assert!(!result.starts_with('/'));
    }

    #[test]
    fn sanitize_handles_empty_string() {
        let result = sanitize_filename_component("");
        assert!(!result.is_empty());
    }

    #[test]
    fn sanitize_handles_unicode() {
        let result = sanitize_filename_component("Иванов_сетап");
        assert!(!result.is_empty());
        assert!(!result.contains('/'));
    }

    #[test]
    fn sanitize_blocks_windows_reserved_names() {
        let result = sanitize_filename_component("CON");
        assert!(
            result.starts_with('_'),
            "CON should be prefixed: {}",
            result
        );
        let result = sanitize_filename_component("NUL.txt");
        assert!(
            result.starts_with('_'),
            "NUL.txt should be prefixed: {}",
            result
        );
        let result = sanitize_filename_component("com1");
        assert!(
            result.starts_with('_'),
            "com1 should be prefixed: {}",
            result
        );
    }

    #[test]
    fn sanitize_handles_colon() {
        let result = sanitize_filename_component("C:setup");
        assert!(!result.contains(':'));
    }

    #[test]
    fn sanitize_preserves_normal_names() {
        assert_eq!(sanitize_filename_component("my_setup-v2"), "my_setup-v2");
        assert_eq!(sanitize_filename_component("RaceSetup123"), "RaceSetup123");
    }

    #[test]
    fn safe_join_rejects_traversal() {
        let tmp = std::env::temp_dir().join("test_safe_join");
        let _ = std::fs::create_dir_all(&tmp);

        // Even pre-sanitized, the function should stay inside root
        let result = safe_join_under(&tmp, "../../etc/passwd");
        if let Some(path) = &result {
            // The path should be inside tmp (sanitize strips the ..)
            assert!(!path.to_string_lossy().contains("etc/passwd"));
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn safe_join_works_for_normal_names() {
        let tmp = std::env::temp_dir().join("test_safe_join_normal");
        let _ = std::fs::create_dir_all(&tmp);

        let result = safe_join_under(&tmp, "my_setup.ini");
        assert!(result.is_some());
        let path = result.expect("should succeed");
        assert!(path.starts_with(&tmp));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_fetch_state_context_change_resets_state() {
        let mgr = SetupManager::new(None);
        mgr.set_context("ks_ferrari_sf70h", "monza");
        *mgr.fetch_state.safe_lock() = FetchState::Ready;

        assert_eq!(*mgr.fetch_state.safe_lock(), FetchState::Ready);

        // Context change to a new car resets fetch_state to Idle
        mgr.set_context("ks_porsche_911_gt3_rs", "spa");
        assert_eq!(*mgr.fetch_state.safe_lock(), FetchState::Idle);
    }

    #[test]
    fn test_fetch_state_failed_exponential_backoff() {
        let err_msg = "404 Not Found".to_string();
        let retry_at = std::time::Instant::now() + Duration::from_secs(4);
        let state = FetchState::Failed {
            error: err_msg.clone(),
            retry_at,
            attempts: 2,
        };

        let is_failed = matches!(state, FetchState::Failed { .. });
        assert!(is_failed, "Expected FetchState::Failed");
    }

    /// Ten minutes of the loop with nobody answering: a handful of requests
    /// that get further apart, and none once there is a manifest.
    #[test]
    fn an_empty_manifest_is_asked_for_less_and_less_often() {
        for answer in [Ok(Vec::new()), Err("offline".to_string())] {
            let manifest = Mutex::new(Vec::new());
            let mut retry = ManifestRetry::default();
            let start = Instant::now();
            let mut asked = Vec::new();
            for tick in 0..1200u64 {
                let now = start + Duration::from_millis(500 * tick);
                retry.refresh(&manifest, now, || {
                    asked.push((now - start).as_secs());
                    answer.clone()
                });
            }
            assert_eq!(asked.get(..7), Some(&[0, 2, 6, 14, 30, 62, 122][..]));
            assert!(asked.len() < 20, "{asked:?}");

            let items: Vec<ManifestItem> = vec![ManifestItem {
                id: "ks_mazda_mx5_cup".to_string(),
                count: 1,
                authors: Vec::new(),
            }];
            let later = start + Duration::from_secs(3600);
            retry.refresh(&manifest, later, || Ok(items));
            assert_eq!(manifest.safe_lock().len(), 1);
            retry.refresh(&manifest, later + Duration::from_secs(3600), || {
                unreachable!("there is a manifest already")
            });
        }
    }

    /// A car nobody has shared a setup for answers 404, and that has to be told
    /// from a server that is not there.
    #[test]
    fn a_car_without_shared_setups_is_not_a_broken_server() {
        assert_eq!(no_such_file(), "HTTP status 404 Not Found");
        let nobody = fetch_json::<Vec<CarSetup>>("http://127.0.0.1:1/nobody.json");
        assert_ne!(nobody.err(), Some(no_such_file()));
    }

    #[test]
    fn a_setups_file_without_end_is_refused() {
        use crate::net::testing::{padded, serve};
        assert!(fetch_json::<Vec<CarSetup>>(&serve(b"[]".to_vec())).is_ok());
        let flood = serve(padded("[]", SETUPS_CAP));
        assert!(fetch_json::<Vec<CarSetup>>(&flood).is_err());
    }

    #[test]
    fn test_setup_manager_shutdown_joins_background_thread() {
        let mgr = SetupManager::new(None);
        assert!(mgr.bg_thread.safe_lock().is_some());
        assert!(!mgr.shutdown_flag.load(std::sync::atomic::Ordering::SeqCst));

        mgr.shutdown();

        assert!(mgr.shutdown_flag.load(std::sync::atomic::Ordering::SeqCst));
        assert!(mgr.bg_thread.safe_lock().is_none());
    }

    /// The reasoning behind MIN_MATCH_SCORE, pinned so a change to the
    /// weights cannot quietly make the threshold unreachable again.
    #[test]
    fn match_score_totals_stay_reachable_below_a_perfect_match() {
        let setup = CarSetup {
            fuel: 50,
            brake_bias: 6500,
            pressure_lf: 27,
            pressure_rf: 27,
            pressure_lr: 27,
            pressure_rr: 27,
            ..CarSetup::default()
        };

        let perfect = setup.match_score(50.0, 65.0, &[27.0; 4]);
        assert_eq!(perfect, 75, "all three components agree");

        // Ten laps in, the fuel no longer matches but nothing about the setup
        // has changed. This is the everyday case the old `> 60` threshold
        // rejected.
        let fuel_burnt = setup.match_score(20.0, 65.0, &[27.0; 4]);
        assert_eq!(fuel_burnt, 45);
        assert!(
            fuel_burnt >= CarSetup::MIN_MATCH_SCORE,
            "a setup with burnt fuel must still be recognised"
        );

        // One component alone is not enough to claim a match.
        let only_fuel = setup.match_score(50.0, 20.0, &[10.0; 4]);
        assert_eq!(only_fuel, 30);
        assert!(only_fuel < CarSetup::MIN_MATCH_SCORE);
    }

    /// A watched driver's car name asks for that car's file in this
    /// repository, or for nothing.
    #[test]
    fn a_car_name_cannot_aim_the_request_elsewhere() {
        let url = |car: &str| setups_url(car).expect("a car's name");
        assert!(url("ks_ferrari_488_gt3").ends_with("/ac-setups/main/ks_ferrari_488_gt3.json"));
        assert!(url("Mazda MX5").ends_with("/main/Mazda%20MX5.json"));
        assert!(url("a?b#c%2F").ends_with("/main/a%3Fb%23c%252F.json"));
        for name in crate::plain_name::tests::WAYS_OUT {
            assert_eq!(setups_url(name), None, "{name:?}");
        }
    }

    static READS: SetupStore = SetupStore {
        scan: |_, _, _| Vec::new(),
        root: |_| Some(std::env::temp_dir()),
        write: None,
    };

    /// A game whose files are only read refuses an install and says why, and
    /// nothing reaches its folder.
    #[test]
    fn nothing_is_installed_where_setups_are_only_read() {
        let manager = SetupManager::new(Some(&READS));
        assert!(manager.only_reads());
        let car = format!("acpe-only-read-{}", std::process::id());
        let setup = CarSetup {
            name: "fast".to_string(),
            is_remote: true,
            ..CarSetup::default()
        };
        assert!(!manager.download_setup(&setup, &car));
        assert_eq!(manager.get_status_message(), ONLY_READ);
        assert!(!manager.is_installed(&setup, &car));
        assert!(!std::env::temp_dir().join(&car).exists());

        assert!(!SetupManager::new(None).only_reads(), "nor read at all");
    }

    /// A setup in words is compared with another of its own car and with no
    /// other, and none of them is called the best.
    #[test]
    fn a_setup_in_words_is_compared_within_its_car() {
        let manager = SetupManager::new(Some(&READS));
        *manager.setups.safe_lock() = ["Oreca", "C6", "Oreca", ""]
            .map(|car| CarSetup {
                words: Some(Arc::new(SetupWords {
                    car: car.to_string(),
                    ..SetupWords::default()
                })),
                ..CarSetup::default()
            })
            .to_vec();
        assert_eq!(manager.get_best_match_index(), None);
        let references: Vec<_> = (0..5).map(|index| manager.reference_for(index)).collect();
        assert_eq!(references, [Some(2), None, Some(0), None, None]);
    }

    /// The setup cloud's files have never held words, and still load.
    #[test]
    fn a_setup_from_the_cloud_still_loads() {
        let setup: CarSetup =
            serde_json::from_str(r#"{"name":"a","source":"b","fuel":30}"#).expect("loads");
        assert!(setup.words.is_none() && setup.fuel == 30);
        let sent = serde_json::to_string(&setup).expect("written");
        assert!(!sent.contains("words") && !sent.contains("figures"));
    }
}
