#![allow(unsafe_code)]

#[cfg(target_os = "windows")]
use std::mem::size_of;
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
#[cfg(target_os = "windows")]
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

/// The programs running at one moment, by what they were started as.
///
/// One walk of the process table that any number of names can be asked of:
/// "which of these games is up" was a walk a name.
pub struct Running(Vec<String>);

impl Running {
    #[cfg(target_os = "windows")]
    pub fn now() -> Self {
        let mut found = Vec::new();
        unsafe {
            let snapshot: HANDLE = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                Ok(handle) if handle != INVALID_HANDLE_VALUE => handle,
                _ => return Self(found),
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
            while more {
                let name = entry.szExeFile.split(|unit| *unit == 0).next();
                found.push(String::from_utf16_lossy(name.unwrap_or_default()));
                more = Process32NextW(snapshot, &mut entry).is_ok();
            }
            let _closed = CloseHandle(snapshot);
        }
        Self(found)
    }

    #[cfg(not(target_os = "windows"))]
    pub fn now() -> Self {
        let entries = std::fs::read_dir("/proc").into_iter().flatten().flatten();
        let started_as = |entry: std::fs::DirEntry| {
            let line = std::fs::read(entry.path().join("cmdline")).ok()?;
            let first = line.split(|byte| *byte == 0).next()?;
            (!first.is_empty()).then(|| String::from_utf8_lossy(first).into_owned())
        };
        Self(entries.filter_map(started_as).collect())
    }

    /// Whether a program of this name is among them.
    pub fn has(&self, name: &str) -> bool {
        #[cfg(target_os = "windows")]
        return self.0.iter().any(|one| one.eq_ignore_ascii_case(name));
        #[cfg(not(target_os = "windows"))]
        {
            let name = name.to_lowercase();
            self.0.iter().any(|one| matches_process_name(one, &name))
        }
    }

    /// A made-up machine, for a test.
    pub fn of(names: &[&str]) -> Self {
        Self(names.iter().map(|name| name.to_string()).collect())
    }
}

pub fn is_process_running(target_name: &str) -> bool {
    Running::now().has(target_name)
}

/// Whether a `/proc` cmdline entry names the process we are looking for.
///
/// Two things make this fiddlier than a substring test.
///
/// The game runs under Proton, so its command line is a *Windows* path with
/// backslashes — `C:\\Program Files\\...\\acs.exe`. Matching only on `/`
/// misses it entirely, which is what broke game detection once already.
///
/// And a Linux build of a Windows-named binary drops the extension: the
/// simulator ships as `simulator.exe` under Wine but `cargo build` produces
/// plain `simulator`, so the launcher waited forever on the platform the
/// bridge exists for.
///
/// The name must still occupy a whole final path component, or `my_acs.exe`
/// would count as a hit.
#[cfg(not(target_os = "windows"))]
fn matches_process_name(cmdline_first: &str, target_lower: &str) -> bool {
    let candidate = cmdline_first.to_lowercase();
    let without_exe = target_lower.strip_suffix(".exe").unwrap_or(target_lower);

    [target_lower, without_exe].iter().any(|name| {
        if candidate == **name {
            return true;
        }
        // A whole trailing component, under either platform's separator.
        let ends = |line: &str| {
            line.strip_suffix(*name)
                .is_some_and(|prefix| prefix.ends_with('/') || prefix.ends_with('\\'))
        };
        // BeamNG.drive's own build for Linux writes its whole command line
        // over the first word of it, options and all.
        ends(&candidate)
            || candidate
                .match_indices(" -")
                .any(|(at, _)| ends(&candidate[..at]))
    })
}

#[cfg(target_os = "windows")]
#[allow(dead_code)]
pub fn get_process_id(process_name: &str) -> Option<u32> {
    unsafe {
        let snapshot: HANDLE = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            Ok(h) => h,
            Err(_) => return None,
        };

        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }

        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&x| x == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);

                if name.eq_ignore_ascii_case(process_name) {
                    let _res = CloseHandle(snapshot);
                    return Some(entry.th32ProcessID);
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _res = CloseHandle(snapshot);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_non_existent_process_returns_false() {
        let running = is_process_running("non_existent_process_xyz_9999");
        assert!(!running);
    }

    #[test]
    fn several_names_are_asked_of_one_look() {
        // This program itself, as the system lists it.
        let me = std::env::current_exe().expect("a path");
        let me = me.file_name().expect("a name").to_string_lossy();
        assert!(Running::now().has(&me), "{me} is running this");

        #[cfg(not(target_os = "windows"))]
        let game = "Z:\\games\\Automobilista 2\\AMS2AVX.exe";
        #[cfg(target_os = "windows")]
        let game = "AMS2AVX.exe";
        let made_up = Running::of(&["/usr/bin/zsh", game]);
        assert!(made_up.has("ams2avx.exe") && !made_up.has("acs.exe"));
        assert!(!Running::of(&[]).has("acs.exe"));
    }
}

/// A cached answer to "is this process running", refreshed at most once a
/// second.
///
/// The uncached call reads `/proc/*/cmdline` for every process on Linux, and
/// walks the whole toolhelp snapshot on Windows. The launcher asked for two
/// process names twice per frame at a 16 ms update rate — around 124 full
/// process-table scans a second while the user simply sat in the menu, doing
/// nothing.
///
/// A game does not start or stop within a second of mattering, so a one
/// second answer is as good as a fresh one here.
pub struct ProcessWatcher {
    names: Vec<String>,
    /// A second question the game gets to ask, beyond "is the process there".
    ///
    /// On Linux the game runs under Proton and its telemetry only arrives once
    /// `wineshm.exe` is up, so a running `acs.exe` with no mapping is a game
    /// this application cannot read — and the launcher says so rather than
    /// waiting silently. Which mapping that is is a fact about a game, so the
    /// game supplies the test and this module only remembers the answer.
    corroboration: Option<fn() -> bool>,
    last_checked: Option<std::time::Instant>,
    last_answer: bool,
}

/// How long a cached answer stays good.
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(1);

impl ProcessWatcher {
    /// Watch for any of `names` being present.
    pub fn new(names: &[&str]) -> Self {
        Self {
            names: names.iter().map(|n| n.to_string()).collect(),
            corroboration: None,
            last_checked: None,
            last_answer: false,
        }
    }

    /// Also require the game's own evidence that it can be read.
    pub fn corroborated_by(mut self, evidence: fn() -> bool) -> Self {
        self.corroboration = Some(evidence);
        self
    }

    /// Whether any watched process is running, rescanning if the cached
    /// answer has expired.
    pub fn is_running(&mut self) -> bool {
        let expired = self.last_checked.is_none_or(|at| at.elapsed() >= CACHE_TTL);

        if expired {
            self.last_answer = self.names.iter().any(|name| is_process_running(name))
                && self.corroboration.is_none_or(|evidence| evidence());
            self.last_checked = Some(std::time::Instant::now());
        }

        self.last_answer
    }

    /// The last answer without rescanning, for callers that only want to
    /// display what is already known.
    pub fn cached(&self) -> bool {
        self.last_answer
    }
}

#[cfg(test)]
mod watcher_tests {
    use super::*;

    #[test]
    fn a_watcher_with_no_names_never_reports_running() {
        let mut watcher = ProcessWatcher::new(&[]);
        assert!(!watcher.is_running());
    }

    /// The first call has to scan; there is nothing cached to return.
    #[test]
    fn the_first_call_scans() {
        let mut watcher = ProcessWatcher::new(&["definitely_not_a_real_process_xyz"]);
        assert!(!watcher.cached(), "nothing known before the first call");
        watcher.is_running();
        assert!(
            watcher.last_checked.is_some(),
            "the first call must have scanned"
        );
    }

    /// A second call inside the TTL must not scan again — that is the whole
    /// point of the type.
    #[test]
    fn a_second_call_within_the_ttl_reuses_the_answer() {
        let mut watcher = ProcessWatcher::new(&["definitely_not_a_real_process_xyz"]);
        watcher.is_running();
        let first_checked = watcher.last_checked.expect("scanned once");

        watcher.is_running();
        assert_eq!(
            watcher.last_checked.expect("still scanned once"),
            first_checked,
            "the cached answer should have been reused"
        );
    }

    /// The case that broke game detection: Proton hands us a Windows path,
    /// and matching only on `/` never sees it.
    ///
    /// `matches_process_name` parses /proc cmdlines, which only the non-Windows
    /// implementation has.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_wine_style_windows_path_is_matched() {
        assert!(matches_process_name(
            r"c:\program files (x86)\steam\steamapps\common\assettocorsa\acs.exe",
            "acs.exe"
        ));
        assert!(matches_process_name(r"z:\home\user\ac\acs.exe", "acs.exe"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_unix_path_is_matched() {
        assert!(matches_process_name("/usr/bin/acs.exe", "acs.exe"));
        assert!(matches_process_name("acs.exe", "acs.exe"));
    }

    /// BeamNG.drive 0.41 for Linux, started with options: found nowhere, and
    /// the window beside it said the game was not running.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_name_with_its_options_in_one_word_is_matched() {
        let line = "/games/BeamNG.drive/BinLinux/BeamNG.drive.x64 -userpath -nosteam /home/a";
        assert!(matches_process_name(line, "beamng.drive.x64.exe"));
        assert!(!matches_process_name(
            "/usr/bin/less -N /games/acs.exe.txt",
            "acs.exe"
        ));
        assert!(!matches_process_name(
            "/games/my_acs.exe -window",
            "acs.exe"
        ));
    }

    /// A Linux build drops the .exe the callers ask for.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn the_extensionless_linux_build_is_matched() {
        assert!(matches_process_name(
            "/home/user/projects/target/release/simulator",
            "simulator.exe"
        ));
        assert!(matches_process_name("simulator", "simulator.exe"));
    }

    /// ...but the name has to be a whole component, or an unrelated binary
    /// that merely ends with the same letters counts as the game running.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_partial_component_is_not_matched() {
        assert!(!matches_process_name("/usr/bin/my_acs.exe", "acs.exe"));
        assert!(!matches_process_name("/opt/notsimulator", "simulator.exe"));
        assert!(!matches_process_name("/usr/bin/steam", "acs.exe"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn matching_ignores_case() {
        assert!(matches_process_name(r"C:\Games\AC\ACS.EXE", "acs.exe"));
    }
}
