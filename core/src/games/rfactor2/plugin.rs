//! Whether rFactor 2 will publish anything: the shared-memory plugin, and the
//! three settings that decide whether it runs.
//!
//! rFactor 2 publishes nothing by itself, so a driver who starts it with this
//! program open sees "waiting for the simulator" for ever unless something
//! says why. Four things have to be true, and each was found false on the
//! owner's machine at some point on 6 December:
//!
//! 1. `Bin64/Plugins/rFactor2SharedMemoryMapPlugin64.dll` is there — the
//!    game ships no telemetry plugin of its own.
//! 2. It is switched on in `UserData/player/CustomPluginVariables.JSON`:
//!    rFactor 2 loads a third-party plugin only when told to.
//! 3. Its `EnableDirectMemoryAccess` is 0. At 1 the plugin looks for byte
//!    patterns in the game that the current build no longer has, and the game
//!    dies at startup with a C++ exception.
//! 4. Under Proton, the stock `TrackIR_rF2_Plugin.dll` is switched off. There
//!    is no TrackIR driver under Wine and it takes the game down the same way.
//!
//! [`problems`] says which are false; [`settle`] puts the last three right in
//! the JSON, touching nothing else in it and nothing in the game's own files.
//!
//! [`install_here`] does the first as well, on the driver's click: **the
//! plugin is someone else's program** — TheIronWolf's, GPL-3.0 — and is not
//! shipped inside this one. It is downloaded from its author's own link, and
//! only if that fails from a copy on this project's site; either way the
//! archive has to hash to the one release this reader was pinned against
//! before a byte of it is written into the game.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub const PLUGIN_DLL: &str = "rFactor2SharedMemoryMapPlugin64.dll";
pub const TRACKIR_DLL: &str = "TrackIR_rF2_Plugin.dll";

/// The plugin's home: its author's repository, with its source and readme.
pub const HOME: &str = "https://github.com/TheIronWolfModding/rF2SharedMemoryMapPlugin";

/// Who wrote it and under what licence, for a screen that offers to install it.
pub const AUTHOR: &str = "TheIronWolf";
pub const LICENCE: &str = "GPL-3.0";

/// The release this reader's layout was pinned against, on 6 December.
pub const VERSION: &str = "3.7.15.1";

/// Where the archive is fetched from, in order.
///
/// **The author's own link first.** The repository's README points at a
/// MediaFire page rather than a GitHub release, and the file behind that page
/// is a short-lived address the page hands out — so the page is read for it.
/// If MediaFire changes its page or refuses, this project's copy of the same
/// archive is the fallback; it is the same bytes, and the checksum says so.
pub const SOURCES: [&str; 2] = [
    "https://www.mediafire.com/file/s6ojcr9zrs6q9ls/rf2_sm_tools_3.7.15.1.zip/file",
    "https://proengineer.app/download/rf2/rf2_sm_tools_3.7.15.1.zip",
];

/// SHA-256 of `rf2_sm_tools_3.7.15.1.zip` as its author publishes it.
pub const ARCHIVE_SHA256: &str = "0d176f2c9b7f5bab8684aebc611aa7c43b244cf2d11b49b26d2bdf164b9d8918";

/// Inside the archive.
const ARCHIVE_DLL: &str = "rf2_sm_tools_3.7.15.1/rf2smmp/rFactor2SharedMemoryMapPlugin64.dll";
const ARCHIVE_README: &str = "rf2_sm_tools_3.7.15.1/readme.txt";
/// Beside the DLL, so whoever opens the folder can see whose it is.
const README_NAME: &str = "rFactor2SharedMemoryMapPlugin64.readme.txt";

/// rFactor 2's own spelling, leading space and all.
const ENABLED: &str = " Enabled";
const DIRECT_MEMORY_ACCESS: &str = "EnableDirectMemoryAccess";

/// One reason rFactor 2 will not publish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The plugin is not in `Bin64/Plugins`.
    NotInstalled,
    /// It is there and rFactor 2 has not been told to load it.
    Disabled,
    /// It would scan the game's memory, and the game would crash.
    DirectMemoryAccess,
    /// The stock TrackIR plugin would load under Proton, and crash the game.
    TrackIr,
}

impl Problem {
    /// One line for a screen that is waiting for the game.
    pub fn describe(self) -> &'static str {
        match self {
            Self::NotInstalled => {
                "rFactor 2 has no telemetry plugin — TheIronWolf's rF2 Shared Memory Map \
                 Plugin, github.com/TheIronWolfModding/rF2SharedMemoryMapPlugin"
            }
            Self::Disabled => "rFactor 2's telemetry plugin is installed and switched off",
            Self::DirectMemoryAccess => {
                "rFactor 2's telemetry plugin has direct memory access on, which crashes the game"
            }
            Self::TrackIr => {
                "rFactor 2's TrackIR plugin is on, and under Proton it crashes the game at startup"
            }
        }
    }

    /// Whether [`settle`] can put it right.
    pub fn settles(self) -> bool {
        self != Self::NotInstalled
    }
}

/// [`problems`] for the copy of rFactor 2 Steam has installed; empty where
/// there is none, since a game that is not here has no plugin to be wrong.
///
/// **Asked from screens that draw every frame**, so the answer is held for a
/// second: finding the install reads Steam's library list, and the JSON is a
/// file read. [`settle_here`] drops it, so a remedy shows at once.
pub fn problems_here() -> Vec<Problem> {
    use std::time::{Duration, Instant};
    let mut held = HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((when, problems)) = held.as_ref()
        && when.elapsed() < Duration::from_secs(1)
    {
        return problems.clone();
    }
    let problems = crate::steam::install_dir(super::track::INSTALL_DIR)
        .map(|install| problems(&install))
        .unwrap_or_default();
    *held = Some((Instant::now(), problems.clone()));
    problems
}

type Held = Option<(std::time::Instant, Vec<Problem>)>;
static HELD: std::sync::Mutex<Held> = std::sync::Mutex::new(None);

/// [`settle`] for the copy Steam has installed.
pub fn settle_here() -> std::io::Result<()> {
    let install = crate::steam::install_dir(super::track::INSTALL_DIR)
        .ok_or_else(|| std::io::Error::other("rFactor 2 is not installed through Steam here"))?;
    *HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    settle(&install)
}

/// Fetch the plugin's archive and check it is the one release this reads.
///
/// Blocking — a few hundred kilobytes, from up to two places — so it belongs
/// on a thread of its own; [`crate::net::off_runtime`] keeps it off any async
/// runtime the caller happens to be inside.
pub fn download() -> Result<Vec<u8>, String> {
    crate::net::off_runtime(|| {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (Pro Engineer; rFactor 2 plugin)")
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        let get = |url: &str| -> Result<Vec<u8>, String> {
            let response = client.get(url).send().map_err(|e| e.to_string())?;
            if !response.status().is_success() {
                return Err(format!("{url} answered {}", response.status()));
            }
            response
                .bytes()
                .map(|b| b.to_vec())
                .map_err(|e| e.to_string())
        };
        let mut why = Vec::new();
        for source in SOURCES {
            let fetched = if source.contains("mediafire.com/file/") {
                get(source).and_then(|page| {
                    let page = String::from_utf8_lossy(&page);
                    let file = direct_link(&page).ok_or("the page names no file")?;
                    get(&file)
                })
            } else {
                get(source)
            };
            match fetched {
                Ok(bytes) if sha256_hex(&bytes) == ARCHIVE_SHA256 => return Ok(bytes),
                Ok(_) => why.push(format!(
                    "{source}: not the {VERSION} release (checksum differs)"
                )),
                Err(e) => why.push(format!("{source}: {e}")),
            }
        }
        Err(why.join("; "))
    })
}

/// The file a MediaFire page hands out, out of the page.
fn direct_link(page: &str) -> Option<String> {
    let start = page.find("https://download")?;
    let rest = &page[start..];
    let end = rest.find(['"', '\'', ' ', '<'])?;
    let link = &rest[..end];
    (link.contains(".mediafire.com/") && link.ends_with(".zip")).then(|| link.to_string())
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Put the plugin from a checked archive into the game, and switch it on.
///
/// Writes the DLL and its author's readme into `Bin64/Plugins`, then
/// [`settle`]s the settings. Refuses an archive that is not the pinned one —
/// the check is here as well as in [`download`], so an archive from anywhere
/// else cannot reach the game folder.
pub fn install_from(archive: &[u8], install: &Path) -> Result<(), String> {
    if sha256_hex(archive) != ARCHIVE_SHA256 {
        return Err(format!("this is not the plugin's {VERSION} release"));
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).map_err(|e| e.to_string())?;
    let mut read = |name: &str| -> Result<Vec<u8>, String> {
        let mut entry = zip.by_name(name).map_err(|e| format!("{name}: {e}"))?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    };
    let dll = read(ARCHIVE_DLL)?;
    let readme = read(ARCHIVE_README).unwrap_or_default();
    let folder = plugins(install);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::fs::write(folder.join(PLUGIN_DLL), dll).map_err(|e| {
        format!(
            "{}: {e} — is the game running?",
            folder.join(PLUGIN_DLL).display()
        )
    })?;
    if !readme.is_empty() {
        let _ = std::fs::write(folder.join(README_NAME), readme);
    }
    settle(install).map_err(|e| e.to_string())
}

/// [`download`] and [`install_from`] for the copy Steam has installed.
pub fn install_here() -> Result<(), String> {
    let install = crate::steam::install_dir(super::track::INSTALL_DIR)
        .ok_or("rFactor 2 is not installed through Steam here")?;
    let archive = download()?;
    *HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    install_from(&archive, &install)
}

fn plugins(install: &Path) -> PathBuf {
    install.join("Bin64").join("Plugins")
}

fn variables_path(install: &Path) -> PathBuf {
    install
        .join("UserData")
        .join("player")
        .join("CustomPluginVariables.JSON")
}

fn variables(install: &Path) -> Map<String, Value> {
    std::fs::read_to_string(variables_path(install))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

/// A setting as rFactor 2 writes it: a number, sometimes a string of one.
fn number(entry: Option<&Value>, key: &str) -> Option<i64> {
    let value = entry?.get(key)?;
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
}

/// What stands between this rFactor 2 and its telemetry. Empty when nothing
/// does — which does not mean the game is running, only that it would
/// publish if it were.
pub fn problems(install: &Path) -> Vec<Problem> {
    problems_in(
        plugins(install).join(PLUGIN_DLL).is_file(),
        plugins(install).join(TRACKIR_DLL).is_file(),
        &variables(install),
        cfg!(unix),
    )
}

fn problems_in(
    installed: bool,
    trackir_installed: bool,
    vars: &Map<String, Value>,
    under_proton: bool,
) -> Vec<Problem> {
    let mut found = Vec::new();
    if !installed {
        found.push(Problem::NotInstalled);
    } else {
        let ours = vars.get(PLUGIN_DLL);
        if number(ours, ENABLED) != Some(1) {
            found.push(Problem::Disabled);
        }
        if number(ours, DIRECT_MEMORY_ACCESS).unwrap_or(0) != 0 {
            found.push(Problem::DirectMemoryAccess);
        }
    }
    // A stock plugin with no entry is loaded: that is how the game crashed
    // the first time, before the file had a line for it.
    if under_proton && trackir_installed && number(vars.get(TRACKIR_DLL), ENABLED) != Some(0) {
        found.push(Problem::TrackIr);
    }
    found
}

/// Put right everything [`Problem::settles`] says can be: the plugin on,
/// direct memory access off, and under Proton the TrackIR plugin off.
///
/// Only those keys change. Every other plugin's entry and every other
/// setting of this one is written back as it was read, and the file is
/// created if the game has not made it yet.
pub fn settle(install: &Path) -> std::io::Result<()> {
    let mut vars = variables(install);
    settle_in(&mut vars, cfg!(unix));
    let text = serde_json::to_string_pretty(&Value::Object(vars))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let path = variables_path(install);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)
}

fn settle_in(vars: &mut Map<String, Value>, under_proton: bool) {
    let ours = vars
        .entry(PLUGIN_DLL)
        .or_insert_with(|| Value::Object(Map::new()));
    if let Some(ours) = ours.as_object_mut() {
        ours.insert(ENABLED.to_string(), Value::from(1));
        ours.insert(DIRECT_MEMORY_ACCESS.to_string(), Value::from(0));
    }
    if under_proton {
        let trackir = vars
            .entry(TRACKIR_DLL)
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(trackir) = trackir.as_object_mut() {
            trackir.insert(ENABLED.to_string(), Value::from(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Map<String, Value> {
        serde_json::from_str::<Value>(text)
            .ok()
            .and_then(|value| value.as_object().cloned())
            .unwrap_or_default()
    }

    /// The file as it stood on the owner's machine once the game ran.
    const WORKING: &str = r#"{"rFactor2SharedMemoryMapPlugin64.dll":{" Enabled":1,"DebugOutputLevel":7,"EnableDirectMemoryAccess":0,"UnsubscribedBuffersMask":0},
     "TrackIR_rF2_Plugin.dll":{" Enabled":0}}"#;

    /// The address MediaFire hands out, out of a page shaped like its own.
    #[test]
    fn the_file_is_found_on_the_authors_page() {
        let page = r#"<a class="input popsok" aria-label="Download file" href="https://download2297.mediafire.com/abc/s6ojcr9zrs6q9ls/rf2_sm_tools_3.7.15.1.zip" id="downloadButton">"#;
        assert_eq!(
            direct_link(page).as_deref(),
            Some(
                "https://download2297.mediafire.com/abc/s6ojcr9zrs6q9ls/rf2_sm_tools_3.7.15.1.zip"
            )
        );
        assert_eq!(direct_link("<html>no file here</html>"), None);
    }

    /// Nothing reaches the game folder from an archive that is not the
    /// pinned release — the check is in the installer, not only the download.
    #[test]
    fn an_archive_that_is_not_the_release_is_refused() {
        let dir = std::env::temp_dir().join("pe-rf2-plugin-refused");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(install_from(b"PK\x05\x06 not the plugin", &dir).is_err());
        assert!(!plugins(&dir).join(PLUGIN_DLL).exists());
    }

    #[test]
    fn the_working_setup_has_nothing_to_say() {
        assert!(problems_in(true, true, &parsed(WORKING), true).is_empty());
    }

    #[test]
    fn each_of_the_four_is_named() {
        assert_eq!(
            problems_in(false, false, &Map::new(), true),
            [Problem::NotInstalled]
        );
        // Installed, and the game has never been told about it.
        assert_eq!(
            problems_in(true, true, &Map::new(), true),
            [Problem::Disabled, Problem::TrackIr]
        );
        let crashing = parsed(
            r#"{"rFactor2SharedMemoryMapPlugin64.dll":{" Enabled":1,"EnableDirectMemoryAccess":1}}"#,
        );
        assert_eq!(
            problems_in(true, false, &crashing, true),
            [Problem::DirectMemoryAccess]
        );
        // TrackIR is only a problem where there is no driver for it.
        assert!(problems_in(true, true, &parsed(WORKING), false).is_empty());
        assert_eq!(
            problems_in(true, true, &Map::new(), false),
            [Problem::Disabled]
        );
    }

    #[test]
    fn settling_changes_those_keys_and_keeps_the_rest() {
        let mut vars = parsed(
            r#"{"rFactor2SharedMemoryMapPlugin64.dll":{" Enabled":0,"DebugOutputLevel":7,"EnableDirectMemoryAccess":1},
                "StockCarRules.dll":{" Enabled":1,"DoubleFileType":2}}"#,
        );
        settle_in(&mut vars, true);
        assert!(problems_in(true, true, &vars, true).is_empty());
        let ours = &vars[PLUGIN_DLL];
        assert_eq!(ours["DebugOutputLevel"], 7);
        assert_eq!(vars["StockCarRules.dll"]["DoubleFileType"], 2);
        assert_eq!(vars["StockCarRules.dll"][ENABLED], 1);
    }
}
