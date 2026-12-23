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
//! And a fifth, which this program caused: the same file has to be laid out
//! the way the game lays it out. With bare LF line endings, as release 0.6.0
//! wrote it, rFactor 2 throws `JSONBadFormat` and dies at startup. See
//! [`as_the_game_writes_it`].
//!
//! [`problems`] says which are false; [`settle`] puts all but the first right
//! in the JSON, touching nothing else in it and nothing in the game's own files.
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
    /// The settings file has bare LF line endings, which the game's own
    /// parser refuses — and it does not survive refusing it.
    LineEndings,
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
            Self::LineEndings => {
                "rFactor 2's plugin settings file has line endings the game cannot read, \
                 which crashes it at startup"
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
        first_release(get, ARCHIVE_SHA256)
    })
}

/// The first of [`SOURCES`] that `get` answers with an archive hashing to
/// `wanted`, or what was wrong with each.
fn first_release(
    get: impl Fn(&str) -> Result<Vec<u8>, String>,
    wanted: &str,
) -> Result<Vec<u8>, String> {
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
            Ok(bytes) if sha256_hex(&bytes) == wanted => return Ok(bytes),
            Ok(_) => why.push(format!(
                "{source}: not the {VERSION} release (checksum differs)"
            )),
            Err(e) => why.push(format!("{source}: {e}")),
        }
    }
    Err(why.join("; "))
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
    install_release(archive, ARCHIVE_SHA256, install)
}

fn install_release(archive: &[u8], wanted: &str, install: &Path) -> Result<(), String> {
    if sha256_hex(archive) != wanted {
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

/// The game's plugin settings, or none where it has not made the file yet.
///
/// **A file that is there and cannot be read is an error, not an empty one.**
/// It holds every other plugin's settings too, and [`settle`] writes back
/// what this returns: taken as empty, a half-written file would come out
/// holding our entries and nobody else's. A UTF-8 byte-order mark in front is
/// what a Windows editor leaves, and is not a reason to refuse.
fn variables(install: &Path) -> std::io::Result<Map<String, Value>> {
    let path = variables_path(install);
    let unreadable = |why: String| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("{}: {why} — left as it was", path.display()),
        )
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(e),
    };
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    match serde_json::from_slice(json) {
        Ok(Value::Object(vars)) => Ok(vars),
        Ok(_) => Err(unreadable("not a list of plugins".to_string())),
        Err(e) => Err(unreadable(e.to_string())),
    }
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
    let mut found = problems_in(
        plugins(install).join(PLUGIN_DLL).is_file(),
        plugins(install).join(TRACKIR_DLL).is_file(),
        // A file that cannot be read says nothing is switched on, which is
        // how it is reported; `settle` is what refuses to write over it.
        &variables(install).unwrap_or_default(),
        cfg!(unix),
    );
    // Whether or not our plugin is there: the game reads the file either way.
    if std::fs::read(variables_path(install)).is_ok_and(|bytes| has_bare_line_feeds(&bytes)) {
        found.push(Problem::LineEndings);
    }
    found
}

/// Whether any line ends in LF alone. A string in JSON cannot hold a raw line
/// feed, so every one of them is the layout's.
fn has_bare_line_feeds(bytes: &[u8]) -> bool {
    bytes
        .split_inclusive(|&b| b == b'\n')
        .any(|line| line.ends_with(b"\n") && !line.ends_with(b"\r\n"))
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
/// direct memory access off, under Proton the TrackIR plugin off, and the
/// file laid out so that the game can read it.
///
/// Only those keys change. Every other plugin's entry and every other
/// setting of this one is written back as it was read, and the file is
/// created if the game has not made it yet. One that is there and does not
/// parse is left alone and is an error — see [`variables`].
pub fn settle(install: &Path) -> std::io::Result<()> {
    let mut vars = variables(install)?;
    settle_in(&mut vars, cfg!(unix));
    let text = as_the_game_writes_it(&Value::Object(vars))?;
    crate::atomic_file::write_atomic(&variables_path(install), &text)
}

/// The settings laid out byte for byte the way rFactor 2 lays them out: two
/// spaces a level, `"key":value` with no space, CRLF after every line and
/// after the last brace.
///
/// **Not a matter of taste.** On the real game the same settings with LF line
/// endings end in `ISIUtility::JSONBadFormat` at startup, with or without the
/// space and the last line end; laid out like this they are read and honoured.
fn as_the_game_writes_it(settings: &Value) -> std::io::Result<Vec<u8>> {
    use serde::Serialize;
    let mut text = Vec::new();
    let mut writer = serde_json::Serializer::with_formatter(&mut text, GameStyle::default());
    settings.serialize(&mut writer)?;
    text.extend_from_slice(b"\r\n");
    Ok(text)
}

/// serde_json's layout hooks. They are called between values and never inside
/// one, so nothing in a string can be taken for layout.
#[derive(Default)]
struct GameStyle {
    depth: usize,
    /// Whether the object or list being closed had anything in it.
    filled: bool,
}

impl GameStyle {
    fn open<W: ?Sized + std::io::Write>(
        &mut self,
        out: &mut W,
        brace: &[u8],
    ) -> std::io::Result<()> {
        self.depth += 1;
        self.filled = false;
        out.write_all(brace)
    }

    fn close<W: ?Sized + std::io::Write>(
        &mut self,
        out: &mut W,
        brace: &[u8],
    ) -> std::io::Result<()> {
        self.depth -= 1;
        if self.filled {
            self.new_line(out)?;
        }
        out.write_all(brace)
    }

    fn item<W: ?Sized + std::io::Write>(
        &mut self,
        out: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        if !first {
            out.write_all(b",")?;
        }
        self.new_line(out)
    }

    fn new_line<W: ?Sized + std::io::Write>(&self, out: &mut W) -> std::io::Result<()> {
        out.write_all(b"\r\n")?;
        for _ in 0..self.depth {
            out.write_all(b"  ")?;
        }
        Ok(())
    }
}

impl serde_json::ser::Formatter for GameStyle {
    fn begin_object<W: ?Sized + std::io::Write>(&mut self, out: &mut W) -> std::io::Result<()> {
        self.open(out, b"{")
    }

    fn end_object<W: ?Sized + std::io::Write>(&mut self, out: &mut W) -> std::io::Result<()> {
        self.close(out, b"}")
    }

    fn begin_object_key<W: ?Sized + std::io::Write>(
        &mut self,
        out: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.item(out, first)
    }

    fn end_object_value<W: ?Sized + std::io::Write>(&mut self, _: &mut W) -> std::io::Result<()> {
        self.filled = true;
        Ok(())
    }

    fn begin_array<W: ?Sized + std::io::Write>(&mut self, out: &mut W) -> std::io::Result<()> {
        self.open(out, b"[")
    }

    fn end_array<W: ?Sized + std::io::Write>(&mut self, out: &mut W) -> std::io::Result<()> {
        self.close(out, b"]")
    }

    fn begin_array_value<W: ?Sized + std::io::Write>(
        &mut self,
        out: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.item(out, first)
    }

    fn end_array_value<W: ?Sized + std::io::Write>(&mut self, _: &mut W) -> std::io::Result<()> {
        self.filled = true;
        Ok(())
    }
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

    /// A game folder of this test's own, gone when it ends.
    struct Install(PathBuf);

    impl Install {
        fn named(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("pe-rf2-plugin-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).expect("a scratch folder");
            Self(folder)
        }

        fn json(&self) -> PathBuf {
            self.0.join("UserData/player/CustomPluginVariables.JSON")
        }

        fn with_json(self, bytes: &[u8]) -> Self {
            std::fs::create_dir_all(self.0.join("UserData/player")).expect("a player folder");
            std::fs::write(self.json(), bytes).expect("the settings");
            self
        }

        fn with_plugin(self, dll: &str) -> Self {
            std::fs::create_dir_all(self.0.join("Bin64/Plugins")).expect("a plugin folder");
            std::fs::write(self.0.join("Bin64/Plugins").join(dll), b"MZ").expect("a plugin");
            self
        }
    }

    impl Drop for Install {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The shape of the release, with nobody's program in it.
    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .expect("an entry");
            zip.write_all(bytes).expect("its bytes");
        }
        zip.finish().expect("an archive").into_inner()
    }

    #[test]
    fn the_checksum_is_sha_256_in_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn each_problem_says_what_it_is_and_only_the_missing_plugin_needs_a_download() {
        for (problem, says, settles) in [
            (Problem::NotInstalled, "no telemetry plugin", false),
            (Problem::Disabled, "switched off", true),
            (Problem::DirectMemoryAccess, "direct memory access", true),
            (Problem::TrackIr, "TrackIR", true),
            (Problem::LineEndings, "line endings", true),
        ] {
            assert!(problem.describe().contains(says), "{}", problem.describe());
            assert_eq!(problem.settles(), settles, "{problem:?}");
        }
    }

    #[test]
    fn a_link_is_taken_only_to_a_zip_on_mediafire() {
        for page in [
            r#"<a href="https://download.example.com/rf2.zip">"#,
            r#"<a href="https://download1.mediafire.com/a/installer.exe">"#,
        ] {
            assert_eq!(direct_link(page), None, "{page}");
        }
    }

    #[test]
    fn a_setting_is_a_number_or_a_string_of_one() {
        let entry = serde_json::json!({"n": 3, "text": " 4 ", "word": "on"});
        assert_eq!(number(Some(&entry), "n"), Some(3));
        assert_eq!(number(Some(&entry), "text"), Some(4));
        assert_eq!(number(Some(&entry), "word"), None);
        assert_eq!(number(Some(&entry), "missing"), None);
        assert_eq!(number(None, "n"), None);
    }

    /// The author's page, then the file it names; no second place is asked
    /// once one has answered.
    #[test]
    fn the_authors_own_copy_is_the_first_choice() {
        let file = "https://download1.mediafire.com/x/rf2.zip";
        let asked = std::cell::RefCell::new(Vec::new());
        let got = first_release(
            |url| {
                asked.borrow_mut().push(url.to_string());
                Ok(if url == file {
                    b"the release".to_vec()
                } else {
                    format!(r#"<a href="{file}">"#).into_bytes()
                })
            },
            &sha256_hex(b"the release"),
        );
        assert_eq!(got.as_deref(), Ok(b"the release".as_slice()));
        assert_eq!(*asked.borrow(), [SOURCES[0], file]);
    }

    #[test]
    fn the_projects_copy_is_the_fallback_and_has_to_be_the_same_bytes() {
        let get = |url: &str| {
            if url == SOURCES[1] {
                Ok(b"the release".to_vec())
            } else {
                Err("refused".to_string())
            }
        };
        assert_eq!(
            first_release(get, &sha256_hex(b"the release")).as_deref(),
            Ok(b"the release".as_slice())
        );
        let why = first_release(get, &sha256_hex(b"another")).expect_err("not that release");
        assert!(why.contains("refused"), "{why}");
        assert!(why.contains("checksum differs"), "{why}");
    }

    #[test]
    fn a_checked_archive_is_unpacked_and_switched_on() {
        let install = Install::named("installs");
        let archive = archive(&[
            (ARCHIVE_DLL, b"MZ the plugin"),
            (ARCHIVE_README, b"Read me"),
        ]);
        install_release(&archive, &sha256_hex(&archive), &install.0).expect("installs");
        let folder = install.0.join("Bin64/Plugins");
        let read = |name: &str| std::fs::read(folder.join(name)).expect("written");
        assert_eq!(read(PLUGIN_DLL), b"MZ the plugin");
        assert_eq!(
            read("rFactor2SharedMemoryMapPlugin64.readme.txt"),
            b"Read me"
        );
        assert!(problems(&install.0).is_empty());
    }

    /// An archive that opens and has a plugin in it is still refused when it
    /// is not the one that was checked.
    #[test]
    fn a_good_archive_with_the_wrong_checksum_writes_nothing() {
        let install = Install::named("wrong-sum");
        let archive = archive(&[(ARCHIVE_DLL, b"MZ something else")]);
        let why = install_from(&archive, &install.0).expect_err("not the release");
        assert!(why.contains(VERSION), "{why}");
        assert!(!install.0.join("Bin64").exists());
    }

    #[test]
    fn a_missing_readme_is_not_written_empty() {
        let install = Install::named("no-readme");
        let archive = archive(&[(ARCHIVE_DLL, b"MZ")]);
        install_release(&archive, &sha256_hex(&archive), &install.0).expect("installs");
        assert!(!install.0.join("Bin64/Plugins").join(README_NAME).exists());
    }

    #[test]
    fn the_problems_are_read_off_the_games_own_folders() {
        let install = Install::named("problems");
        assert_eq!(problems(&install.0), [Problem::NotInstalled]);
        let install = install.with_plugin(PLUGIN_DLL).with_json(
            br#"{"rFactor2SharedMemoryMapPlugin64.dll":{" Enabled":1,"EnableDirectMemoryAccess":1}}"#,
        );
        assert_eq!(problems(&install.0), [Problem::DirectMemoryAccess]);
        let install = install
            .with_plugin(TRACKIR_DLL)
            .with_json(WORKING.replace('\n', "\r\n").as_bytes());
        assert!(problems(&install.0).is_empty());
    }

    #[test]
    fn settling_makes_the_file_the_game_has_not_made_yet() {
        let install = Install::named("new-file").with_plugin(PLUGIN_DLL);
        assert_eq!(problems(&install.0), [Problem::Disabled]);
        settle(&install.0).expect("settles");
        assert!(install.json().is_file());
        assert!(problems(&install.0).is_empty());
    }

    /// What a Windows editor leaves in front of the file is not a reason to
    /// lose what is behind it.
    #[test]
    fn a_byte_order_mark_does_not_hide_the_settings() {
        let install = Install::named("bom")
            .with_plugin(PLUGIN_DLL)
            .with_json("\u{feff}{\"StockCarRules.dll\":{\" Enabled\":1}}".as_bytes());
        settle(&install.0).expect("settles");
        let vars = variables(&install.0).expect("reads");
        assert_eq!(vars["StockCarRules.dll"][ENABLED], 1);
        assert!(problems(&install.0).is_empty());
    }

    /// **The other plugins' settings are in there too.** Taken as empty, a
    /// file caught half-written was replaced by one with only our entries.
    #[test]
    fn a_file_that_does_not_parse_is_left_as_it_was() {
        for broken in [
            br#"{"StockCarRules.dll":{" Enabled":1,"#.as_slice(),
            b"[]",
            b"",
            b"\xff\xfe{\0}\0",
        ] {
            let install = Install::named("broken")
                .with_plugin(PLUGIN_DLL)
                .with_json(broken);
            let why = settle(&install.0).expect_err("not ours to replace");
            assert!(why.to_string().contains("CustomPluginVariables"), "{why}");
            assert_eq!(std::fs::read(install.json()).expect("there"), broken);
            assert_eq!(problems(&install.0), [Problem::Disabled]);
        }
        // Nor is one that is there and cannot be read taken for missing.
        let install = Install::named("unreadable");
        std::fs::create_dir_all(install.json()).expect("a folder in its place");
        assert!(settle(&install.0).is_err());
        assert!(variables(&install.0).is_err());
    }

    /// The file as the game itself lays it out, and the one it started with:
    /// anything else here is a crash at startup.
    #[cfg(unix)]
    #[test]
    fn the_settings_are_written_byte_for_byte_as_the_game_writes_them() {
        let install = Install::named("style").with_plugin(PLUGIN_DLL);
        settle(&install.0).expect("settles");
        assert_eq!(
            String::from_utf8(std::fs::read(install.json()).expect("written")).expect("text"),
            concat!(
                "{\r\n",
                "  \"TrackIR_rF2_Plugin.dll\":{\r\n",
                "    \" Enabled\":0\r\n",
                "  },\r\n",
                "  \"rFactor2SharedMemoryMapPlugin64.dll\":{\r\n",
                "    \" Enabled\":1,\r\n",
                "    \"EnableDirectMemoryAccess\":0\r\n",
                "  }\r\n",
                "}\r\n",
            )
        );
    }

    /// What looks like layout inside a string is the string's.
    #[test]
    fn the_layout_leaves_values_alone() {
        let settings = serde_json::json!({
            "a": "x\": {,\n y",
            "b": {},
            "c": [1, [], {"d": 0.5}],
            "e": [2],
        });
        let text = as_the_game_writes_it(&settings).expect("writes");
        assert_eq!(
            String::from_utf8(text).expect("text"),
            concat!(
                "{\r\n",
                "  \"a\":\"x\\\": {,\\n y\",\r\n",
                "  \"b\":{},\r\n",
                "  \"c\":[\r\n",
                "    1,\r\n",
                "    [],\r\n",
                "    {\r\n",
                "      \"d\":0.5\r\n",
                "    }\r\n",
                "  ],\r\n",
                "  \"e\":[\r\n",
                "    2\r\n",
                "  ]\r\n",
                "}\r\n",
            )
        );
    }

    /// **What release 0.6.0 left behind**: every setting right, and a game
    /// that dies reading them. It is named, and the same button repairs it.
    #[test]
    fn a_file_with_bare_line_feeds_is_named_and_repaired() {
        let mut vars = parsed(r#"{"StockCarRules.dll":{" Enabled":1,"DoubleFileType":2}}"#);
        settle_in(&mut vars, true);
        let left = serde_json::to_string_pretty(&Value::Object(vars.clone())).expect("text");
        let install = Install::named("line-feeds")
            .with_plugin(PLUGIN_DLL)
            .with_json(left.as_bytes());
        assert_eq!(problems(&install.0), [Problem::LineEndings]);
        settle(&install.0).expect("settles");
        assert!(problems(&install.0).is_empty());
        assert_eq!(variables(&install.0).expect("reads"), vars);
    }

    /// The game reads the file whether or not our plugin is there.
    #[test]
    fn one_bare_line_feed_is_enough_and_a_missing_plugin_does_not_hide_it() {
        let install = Install::named("one-line-feed").with_json(b"{\r\n}\n");
        assert_eq!(
            problems(&install.0),
            [Problem::NotInstalled, Problem::LineEndings]
        );
        let install = install.with_json(b"{\r\n}\r\n");
        assert_eq!(problems(&install.0), [Problem::NotInstalled]);
        let install = install.with_json(b"{}");
        assert_eq!(problems(&install.0), [Problem::NotInstalled]);
    }
}
