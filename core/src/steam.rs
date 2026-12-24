//! Finding Steam, its libraries, and a game's Proton prefix.
//!
//! None of this knows which game is being looked for. That is the point: a
//! library folder is a library folder, a Proton prefix is named after an
//! appid, and `libraryfolders.vdf` has the same three lines in it whichever
//! game is installed. This used to live inside `games/assetto_corsa/paths.rs`,
//! where it was two hundred lines a second game could not reach — and the
//! second game's own copy would have been the same two hundred lines with a
//! different appid in the middle.
//!
//! What a *particular* game is called on disk, what Steam numbers it and where
//! it keeps its documents are facts about that game and stay in its folder.
//! This module takes them as arguments.

use std::path::{Path, PathBuf};
/// Only the Windows registry lookup logs, and it is the only caller.
#[cfg(target_os = "windows")]
use tracing::debug;

/// Drop repeats while keeping the order, which is the order of likelihood.
///
/// `Vec::dedup` only removes *neighbouring* repeats, and these lists are built
/// from several sources that overlap without being adjacent — the registry and
/// `%ProgramFiles%` name the same directory on an ordinary machine.
/// Who is signed in to Steam on this machine.
///
/// **Read, not asked for.** A launcher that wants somebody's name in a session
/// can put a text box on screen and have them type what Steam already knows,
/// or it can look. Steam writes the signed-in accounts to
/// `config/loginusers.vdf` and has done for years.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// The 64-bit id, as text. It is seventeen digits and does not fit
    /// comfortably in anything a configuration file wants to hold.
    pub id64: String,
    /// The login name.
    pub account: String,
    /// What other people see, which is the one to put in front of a driver —
    /// and may be in any script at all.
    pub persona: String,
}

/// The account Steam would sign in as, or `None`.
///
/// Where several are remembered, the one marked most recent wins, then the one
/// set to sign in automatically, then whichever came first. Guessing wrong
/// here puts somebody else's name on a lap, so the order is the same one
/// Steam's own client uses.
pub fn signed_in() -> Option<Account> {
    let at = roots()
        .into_iter()
        .map(|root| root.join("config").join("loginusers.vdf"))
        .find(|at| at.is_file())?;
    let text = std::fs::read_to_string(at).ok()?;
    accounts_in(&text).into_iter().next()
}

/// Whether the Steam client has signed in since `since`, read from its own
/// connection log. `None` when there is no log to read.
///
/// **A running Steam is not a ready one.** The client's process is up a
/// second after it is started and signs in ten or twenty seconds later; a
/// game started in between finds no Steam to talk to, asks Steam to start it
/// again (`steam://run/…`) and closes at once — a session that never began,
/// on the press that started Steam for it. `logs/connection_log.txt` says
/// each change of the connection's state as it happens, `[Logged On, …]`
/// among them. A log not written since `since` is a Steam that has not
/// signed in yet.
pub fn signed_in_since(since: std::time::SystemTime) -> Option<bool> {
    let at = roots()
        .into_iter()
        .map(|root| root.join("logs").join("connection_log.txt"))
        .find(|at| at.is_file())?;
    let written = std::fs::metadata(&at).and_then(|m| m.modified()).ok()?;
    if written < since {
        return Some(false);
    }
    // The end of the log is enough, and the whole of it is megabytes.
    let mut file = std::fs::File::open(&at).ok()?;
    let length = file.metadata().ok()?.len();
    let mut tail = Vec::new();
    {
        use std::io::{Read, Seek, SeekFrom};
        file.seek(SeekFrom::Start(length.saturating_sub(64 * 1024)))
            .ok()?;
        file.read_to_end(&mut tail).ok()?;
    }
    Some(connection_state(&String::from_utf8_lossy(&tail)) == Some("Logged On"))
}

/// The connection's state as the last line that names one says it:
/// `[2026-11-07 21:55:43] [Logged On, 4, 7] [U:1:…] …` is `Logged On`.
pub fn connection_state(log: &str) -> Option<&str> {
    log.lines().rev().find_map(|line| {
        let rest = line.split_once("] [")?.1;
        let state = rest.split_once(',')?.0;
        matches!(
            state,
            "Logged On" | "Logged Off" | "Logging On" | "Logging Off" | "Connecting"
        )
        .then_some(state)
    })
}

/// Every account in a `loginusers.vdf`, best first.
///
/// Apart from [`signed_in`] so the rule can be tested against the file's own
/// shape without a Steam installation.
pub fn accounts_in(vdf: &str) -> Vec<Account> {
    let mut found: Vec<(u8, Account)> = Vec::new();
    let mut id: Option<String> = None;
    let mut account = String::new();
    let mut persona = String::new();
    let mut rank = 2u8;

    for line in vdf.lines() {
        let line = line.trim();
        let quoted: Vec<&str> = line
            .split('"')
            .filter(|part| !part.trim().is_empty())
            .collect();

        // A block opens with a key on its own line: `"76561199…"`.
        if quoted.len() == 1
            && line.starts_with('"')
            && quoted[0].chars().all(|c| c.is_ascii_digit())
        {
            id = Some(quoted[0].to_string());
            account.clear();
            persona.clear();
            rank = 2;
            continue;
        }
        if quoted.len() == 2 {
            match quoted[0] {
                "AccountName" => account = quoted[1].to_string(),
                "PersonaName" => persona = quoted[1].to_string(),
                // Lower is better, because the list is sorted by it.
                "MostRecent" if quoted[1] == "1" => rank = 0,
                "AutoLogin" if quoted[1] == "1" => rank = rank.min(1),
                _ => {}
            }
            continue;
        }
        // A block closes; keep what was in it.
        if line == "}"
            && let Some(id64) = id.take()
        {
            found.push((
                rank,
                Account {
                    id64,
                    account: account.clone(),
                    persona: persona.clone(),
                },
            ));
        }
    }

    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, one)| one).collect()
}

pub fn dedup_keeping_order(paths: &mut Vec<PathBuf>) {
    let mut seen = std::collections::HashSet::new();
    paths.retain(|path| seen.insert(path.clone()));
}

/// Steam installation roots to probe, most likely first.
pub fn roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    #[cfg(not(target_os = "windows"))]
    if let Some(home) = directories_next::UserDirs::new().map(|d| d.home_dir().to_path_buf()) {
        roots.push(home.join(".steam").join("steam"));
        roots.push(home.join(".steam").join("root"));
        roots.push(home.join(".local").join("share").join("Steam"));
        // Flatpak keeps its own home. Both spellings are real: the sandbox's
        // HOME is `~/.var/app/<id>`, so Steam's own `~/.local/share/Steam`
        // lands under it — and `XDG_DATA_HOME` is pointed at `data/`, which is
        // where other versions put it. A machine has one or the other.
        for inside in [
            home.join(".var")
                .join("app")
                .join("com.valvesoftware.Steam")
                .join(".local")
                .join("share")
                .join("Steam"),
            home.join(".var")
                .join("app")
                .join("com.valvesoftware.Steam")
                .join("data")
                .join("Steam"),
        ] {
            roots.push(inside);
        }
        // Snap.
        roots.push(
            home.join("snap")
                .join("steam")
                .join("common")
                .join(".local")
                .join("share")
                .join("Steam"),
        );
    }

    #[cfg(target_os = "windows")]
    {
        // Steam's own record of where it is, which is the only source that is
        // right for every installation rather than for the common one.
        roots.extend(roots_from_registry());

        // Then the default locations, from the environment rather than from a
        // literal `C:` — Windows is not always on C, and this used to be the
        // first thing tried and hardcoded.
        for variable in ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"] {
            if let Ok(dir) = std::env::var(variable) {
                roots.push(PathBuf::from(dir).join("Steam"));
            }
        }

        // And finally every drive there is, in the places people put Steam by
        // hand. This replaces a hardcoded `D:`, `E:`, `F:` guess that missed a
        // machine whose second drive is anything else, and it is what makes
        // "Steam is not in Program Files" stop being an unfindable install.
        for drive in drive_roots() {
            roots.push(drive.join("Steam"));
            roots.push(drive.join("SteamLibrary"));
            roots.push(drive.join("Games").join("Steam"));
            roots.push(drive.join("Program Files").join("Steam"));
            roots.push(drive.join("Program Files (x86)").join("Steam"));
        }
    }

    roots.retain(|p| p.exists());
    dedup_keeping_order(&mut roots);
    roots
}

/// Where Steam says it is installed.
///
/// Steam writes its own location to the registry on install, and it is the one
/// answer that does not depend on guessing directory names: `SteamPath` under
/// the current user, `InstallPath` under the machine. The user value uses
/// forward slashes, which `PathBuf` handles on Windows.
#[cfg(target_os = "windows")]
fn roots_from_registry() -> Vec<PathBuf> {
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows::core::{HSTRING, PCWSTR};

    let sources = [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];

    let mut roots = Vec::new();
    for (hive, subkey, value) in sources {
        let subkey = HSTRING::from(subkey);
        let value = HSTRING::from(value);

        // Ask for the size first: registry strings have no useful upper bound,
        // and a fixed buffer here would silently truncate a long path into one
        // that does not exist.
        let mut bytes = 0u32;
        // SAFETY: both names are null-terminated HSTRINGs that outlive the
        // call, and a null data pointer with a length out-parameter is how
        // RegGetValueW is asked for the size it needs.
        let status = unsafe {
            RegGetValueW(
                hive,
                PCWSTR(subkey.as_ptr()),
                PCWSTR(value.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&mut bytes),
            )
        };
        if status.is_err() || bytes == 0 {
            continue;
        }

        let mut buffer = vec![0u16; bytes as usize / 2 + 1];
        let mut size = bytes;
        // SAFETY: `buffer` is at least `size` bytes and stays alive for the
        // call; the value was reported as REG_SZ, so it is UTF-16.
        let status = unsafe {
            RegGetValueW(
                hive,
                PCWSTR(subkey.as_ptr()),
                PCWSTR(value.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if status.is_err() {
            continue;
        }

        let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
        let path = String::from_utf16_lossy(&buffer[..end]);
        if !path.is_empty() {
            debug!("Steam registered at {path}");
            roots.push(PathBuf::from(path));
        }
    }
    roots
}

/// The drive letters that are actually mounted, as `X:\`.
///
/// From the bitmask rather than by probing A to Z: touching a letter that is a
/// disconnected network drive blocks until it times out, and doing that
/// twenty-six times on startup is a frozen splash screen.
#[cfg(target_os = "windows")]
pub fn drive_roots() -> Vec<PathBuf> {
    // SAFETY: no arguments, no pointers; returns a bitmask of drive letters.
    let mask = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
    (0..26)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| PathBuf::from(format!("{}:\\", (b'A' + bit as u8) as char)))
        .collect()
}

/// Every Steam library folder, including the ones on other drives.
///
/// Steam records extra libraries in `libraryfolders.vdf`. Reading it is what
/// makes a game installed outside the default library findable — the previous
/// implementation hardcoded four Windows drive letters, so a library on any
/// other drive, or any library at all on Linux, was invisible.
///
/// **None in a test.** A test whose own folder was missing fell through to
/// the real one, and left two made-up setups in the game of whoever ran it.
pub fn libraries() -> Vec<PathBuf> {
    if crate::under_test::running() {
        return Vec::new();
    }
    let mut libraries = Vec::new();

    for root in roots() {
        libraries.push(root.clone());
        libraries.extend(parse_library_folders(
            &root.join("steamapps").join("libraryfolders.vdf"),
        ));
    }

    // A library on a drive Steam's own metadata does not describe — a folder
    // copied to another disk, a library added while Steam was not running.
    // This used to be a literal `D:`, `E:`, `F:` list, which found nothing on a
    // machine whose second drive is any other letter.
    #[cfg(target_os = "windows")]
    for drive in drive_roots() {
        libraries.push(drive.join("SteamLibrary"));
        libraries.push(drive.join("Steam"));
        libraries.push(drive.join("Games").join("SteamLibrary"));
    }

    dedup_keeping_order(&mut libraries);
    libraries
}

/// Pull the library paths out of a `libraryfolders.vdf`.
///
/// VDF is a small nested key-value format. Rather than take a dependency on a
/// parser for one field, this picks out `"path"   "/some/where"` lines, which
/// is the only key needed and is stable across the format's revisions.
pub fn parse_library_folders(vdf: &Path) -> Vec<PathBuf> {
    let Ok(content) = std::fs::read_to_string(vdf) else {
        return Vec::new();
    };

    content
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix("\"path\"")?;
            let mut parts = rest.split('"').skip(1);
            let raw = parts.next()?;
            // VDF escapes backslashes, so Windows paths arrive doubled.
            Some(PathBuf::from(raw.replace("\\\\", "\\")))
        })
        .collect()
}

/// A game's folder under `steamapps/common`, in whichever library holds it.
///
/// `dir_name` is what Steam calls the folder — `assettocorsa`, `Assetto Corsa
/// Competizione` — which is a fact about the game and comes from the game's
/// own module.
pub fn install_dir(dir_name: &str) -> Option<PathBuf> {
    libraries()
        .into_iter()
        .map(|lib| lib.join("steamapps").join("common").join(dir_name))
        .find(|candidate| candidate.exists())
}

/// The `Documents` folder inside a game's Proton prefix, if there is one.
///
/// Under Proton the game is a Windows process and writes to what it believes
/// is `C:\Users\steamuser\Documents`. Resolving that to the host's `~/Documents`
/// finds nothing, which is why local setups were invisible on Linux for as
/// long as they were.
#[cfg(not(target_os = "windows"))]
pub fn proton_documents_dir(app_id: &str) -> Option<PathBuf> {
    // The prefix lives beside the library that holds the game, which is not
    // always the library Steam itself is installed in.
    libraries()
        .into_iter()
        .map(|library| {
            library
                .join("steamapps")
                .join("compatdata")
                .join(app_id)
                .join("pfx")
                .join("drive_c")
                .join("users")
                .join("steamuser")
                .join("Documents")
        })
        .find(|candidate| candidate.exists())
}

/// The Proton prefix Steam built for one game.
///
/// `<library>/steamapps/compatdata/<app id>/pfx`, in whichever library holds
/// the game. `None` before the game has been run once, because Steam makes
/// the prefix on first launch and not at install.
pub fn proton_prefix(app_id: &str) -> Option<PathBuf> {
    libraries()
        .into_iter()
        .map(|library| {
            library
                .join("steamapps")
                .join("compatdata")
                .join(app_id)
                .join("pfx")
        })
        .find(|candidate| candidate.is_dir())
}

/// The `wine` Steam itself runs this game with.
///
/// **So that nothing has to be installed to start the bridge.** Which Proton
/// a game uses is a per-game setting, and reading it out of Steam's config
/// would mean parsing another VDF and knowing the difference between a
/// per-game override, a default, and a tool that is itself a shim. Proton
/// writes the answer into the prefix it builds: the second line of
/// `config_info` is that Proton's own font directory, and the build is three
/// components above it.
///
/// Taken from the prefix rather than from a version number, so a driver on
/// Proton 7, Experimental or GE gets their own.
pub fn proton_wine(app_id: &str) -> Option<PathBuf> {
    let prefix = proton_prefix(app_id)?;
    let info = std::fs::read_to_string(prefix.parent()?.join("config_info")).ok()?;
    wine_from_config_info(&info)
}

/// The rule itself, over the file's text, so it can be tested without Steam.
fn wine_from_config_info(info: &str) -> Option<PathBuf> {
    // `.../files/share/fonts/` — the Proton build's own fonts. Everything
    // this needs is two levels above it.
    let fonts = Path::new(info.lines().nth(1)?.trim());
    let wine = fonts.parent()?.parent()?.join("bin").join("wine");
    wine.is_file().then_some(wine)
}

/// The host's own Documents folder, for a native install or a Wine-less one.
/// None in a test, for the reason [`libraries`] gives.
pub fn host_documents_dir() -> Option<PathBuf> {
    if crate::under_test::running() {
        return None;
    }
    directories_next::UserDirs::new()
        .and_then(|dirs| dirs.document_dir().map(Path::to_path_buf))
        .filter(|p| p.exists())
}

#[cfg(test)]
mod tests {

    /// The shape Steam actually writes, taken from a real file.
    const ONE_ACCOUNT: &str = r#""users"
{
	"76561198000000001"
	{
		"AccountName"		"a_driver"
		"PersonaName"		"ピーク Driver チーム"
		"RememberPassword"		"1"
		"AutoLogin"		"1"
	}
}
"#;

    #[test]
    fn the_signed_in_account_is_read_rather_than_asked_for() {
        let found = accounts_in(ONE_ACCOUNT);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].id64, "76561198000000001");
        assert_eq!(found[0].account, "a_driver");
        assert_eq!(
            found[0].persona, "ピーク Driver チーム",
            "a name can be in any script and must survive"
        );
    }

    /// **Guessing wrong puts somebody else's name on a lap.** Where several
    /// accounts are remembered, the order is the one Steam's own client uses:
    /// most recent, then auto-login, then whatever was there.
    #[test]
    fn the_most_recent_account_wins_over_the_automatic_one() {
        let two = r#""users"
{
	"111"
	{
		"AccountName"		"older"
		"PersonaName"		"Older"
		"AutoLogin"		"1"
	}
	"222"
	{
		"AccountName"		"newer"
		"PersonaName"		"Newer"
		"MostRecent"		"1"
	}
}
"#;
        let found = accounts_in(two);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].account, "newer", "most recent should lead");
        assert_eq!(found[1].account, "older");
    }

    #[test]
    fn auto_login_beats_an_account_with_no_marks_at_all() {
        let two = r#""users"
{
	"111"
	{
		"AccountName"		"plain"
		"PersonaName"		"Plain"
	}
	"222"
	{
		"AccountName"		"auto"
		"PersonaName"		"Auto"
		"AutoLogin"		"1"
	}
}
"#;
        assert_eq!(accounts_in(two)[0].account, "auto");
    }

    /// A file that is not one, or is empty, is nobody — not a panic and not a
    /// made-up name.
    #[test]
    fn nothing_readable_is_nobody() {
        assert!(accounts_in("").is_empty());
        assert!(accounts_in("not a vdf at all").is_empty());
        assert!(accounts_in("\"users\"\n{\n}\n").is_empty());
    }

    /// Proton writes which build made a prefix into the prefix.
    ///
    /// The second line is that Proton's font directory; the `wine` beside it
    /// is what Steam runs the game with, whatever the version or the fork.
    #[test]
    fn the_proton_a_prefix_was_built_with_is_read_from_it() {
        let dir = scratch_dir("proton-config-info");
        let files = dir.join("Proton - Experimental").join("files");
        std::fs::create_dir_all(files.join("bin")).expect("bin");
        std::fs::create_dir_all(files.join("share").join("fonts")).expect("fonts");
        std::fs::write(files.join("bin").join("wine"), b"#!/bin/true").expect("wine");

        let info = format!(
            "11.0-100\n{}/share/fonts/\n{}/lib/\n",
            files.display(),
            files.display()
        );
        assert_eq!(
            wine_from_config_info(&info).as_deref(),
            Some(files.join("bin").join("wine").as_path())
        );

        // A file that is not one, and a Proton that has been deleted since:
        // both are "ask protontricks instead" rather than a wrong path.
        assert_eq!(wine_from_config_info("11.0-100\n"), None);
        assert_eq!(
            wine_from_config_info("11.0-100\n/gone/files/share/fonts/\n"),
            None
        );
    }
    use super::*;
    use std::io::Write;

    /// A scratch directory of its own per test, so the suite stays parallel.
    /// The state is the last one the log names, whatever else follows it.
    #[test]
    fn the_connection_state_is_the_last_one_said() {
        let log = "[2026-11-07 21:55:31] [Logged Off, 0, 0] [U:1:0] CCMInterface::SetSteamID( [U:1:0] )\n\
                   [2026-11-07 21:55:42] [Connecting, 4, 0] [U:1:5] PingWebSocketCM() starting...\n\
                   [2026-11-07 21:55:43] [Logged On, 4, 7] [U:1:5] RecvMsgClientLogOnResponse() : processing complete\n\
                   [2026-11-07 21:55:44] GetCMListForConnect -- got 18 Netfilter CMs\n";
        assert_eq!(connection_state(log), Some("Logged On"));
        let log = "[2026-11-07 21:55:31] [Logged Off, 0, 0] [U:1:0] SetSteamID\n\
                   [2026-11-07 21:55:42] [Connecting, 4, 0] [U:1:5] PingWebSocketCM() starting...\n";
        assert_eq!(connection_state(log), Some("Connecting"));
        assert_eq!(connection_state("Connectivity test: OK!\n"), None);
    }

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create tmp");
        dir
    }

    fn write_vdf(name: &str, body: &str) -> PathBuf {
        let path = scratch_dir(name).join("libraryfolders.vdf");
        let mut file = std::fs::File::create(&path).expect("create vdf");
        file.write_all(body.as_bytes()).expect("write vdf");
        path
    }

    #[test]
    fn library_folders_are_read_from_the_vdf() {
        let path = write_vdf(
            "steam_vdf",
            r#"
"libraryfolders"
{
    "0"
    {
        "path"      "/home/user/.local/share/Steam"
        "label"     ""
    }
    "1"
    {
        "path"      "/mnt/games/SteamLibrary"
        "label"     ""
    }
}
"#,
        );

        assert_eq!(
            parse_library_folders(&path),
            vec![
                PathBuf::from("/home/user/.local/share/Steam"),
                PathBuf::from("/mnt/games/SteamLibrary"),
            ]
        );
    }

    /// VDF escapes backslashes, so a Windows library arrives doubled.
    #[test]
    fn windows_paths_are_unescaped() {
        let path = write_vdf("steam_vdf_win", r#"    "path"      "D:\\SteamLibrary""#);
        assert_eq!(
            parse_library_folders(&path),
            vec![PathBuf::from(r"D:\SteamLibrary")]
        );
    }

    /// The candidate lists are built from sources that overlap without being
    /// next to each other — the registry and `%ProgramFiles%` name the same
    /// directory on an ordinary machine, with a dozen drive guesses in
    /// between. `Vec::dedup` only removes neighbours, so it left both, and the
    /// second one meant probing the same missing folder twice.
    #[test]
    fn repeats_go_but_the_order_stays() {
        let mut paths = vec![
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"D:\SteamLibrary"),
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"E:\Steam"),
            PathBuf::from(r"D:\SteamLibrary"),
        ];
        dedup_keeping_order(&mut paths);

        assert_eq!(
            paths,
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary"),
                PathBuf::from(r"E:\Steam"),
            ],
            "the order is the order of likelihood and has to survive"
        );
    }

    /// Every mounted drive, and nothing that is not mounted. A machine always
    /// has at least one.
    #[cfg(target_os = "windows")]
    #[test]
    fn the_drive_letters_are_the_ones_that_exist() {
        let drives = drive_roots();
        assert!(!drives.is_empty(), "a Windows machine has a drive");
        for drive in &drives {
            assert!(
                drive.exists(),
                "{} came back from the bitmask but is not there",
                drive.display()
            );
        }
    }

    /// Steam not being installed is the normal case on a CI runner, not an
    /// error.
    #[test]
    fn a_missing_vdf_is_not_an_error() {
        assert!(parse_library_folders(Path::new("/nonexistent/libraryfolders.vdf")).is_empty());
    }
}
