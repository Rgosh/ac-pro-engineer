//! Putting our file into the game's folder, at the driver's press.
//!
//! The game loads every file in `lua/vehicle/protocols/` of its **user**
//! folder by itself, so one file there is the whole of it: nothing is
//! downloaded, nothing the game came with is touched, and taking the file away
//! leaves no trace.
//!
//! The user folder is where the game keeps settings and mods. Its place was
//! seen on Linux with version 0.41; the one on Windows is from the game's
//! documentation. A folder the driver has moved is not looked for: the guide
//! says where to put the file by hand.

use std::io;
use std::path::{Path, PathBuf};

/// What is put there.
pub const FILE: &str = include_str!("../../../../assets/frontends/beamng/ac_pro_engineer.lua");
const PLACE: [&str; 4] = ["lua", "vehicle", "protocols", "ac_pro_engineer.lua"];
const FOLDER: [&str; 3] = ["BeamNG", "BeamNG.drive", "current"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The game makes its folder the first time it is started.
    NeverStarted,
    NotInstalled,
    /// There, and of another version of this program.
    Outdated,
}

impl Problem {
    /// Whether [`install_here`] would put it right.
    pub fn settles(self) -> bool {
        self != Self::NeverStarted
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::NeverStarted => {
                "BeamNG.drive has not made its folder yet: start the game once, then come back"
            }
            Self::NotInstalled => "our telemetry file is not in the game's folder yet",
            Self::Outdated => "our telemetry file is from another version of this program",
        }
    }
}

fn within(base: &Path, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(base.to_path_buf(), |at, part| at.join(part))
}

/// The user folders that exist. On Linux there can be two: the game's own
/// build has one and the Windows build under Proton another.
fn folders() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    let bases = [std::env::var_os("LOCALAPPDATA").map(PathBuf::from)];
    #[cfg(not(target_os = "windows"))]
    let bases = [
        std::env::var_os("XDG_DATA_HOME")
            .filter(|at| !at.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| within(home.as_ref(), &[".local", "share"]))
            }),
        crate::steam::proton_prefix(&super::APP_ID.to_string()).map(|prefix| {
            within(
                &prefix,
                &["drive_c", "users", "steamuser", "AppData", "Local"],
            )
        }),
    ];
    bases
        .into_iter()
        .flatten()
        .map(|base| within(&base, &FOLDER))
        .filter(|folder| folder.is_dir())
        .collect()
}

fn problem_in(folders: &[PathBuf]) -> Option<Problem> {
    if folders.is_empty() {
        return Some(Problem::NeverStarted);
    }
    let found: Vec<_> = folders
        .iter()
        .map(|folder| std::fs::read_to_string(within(folder, &PLACE)).ok())
        .collect();
    if found.iter().any(Option::is_none) {
        return Some(Problem::NotInstalled);
    }
    found
        .iter()
        .flatten()
        .any(|there| there != FILE)
        .then_some(Problem::Outdated)
}

fn install_in(folders: &[PathBuf]) -> io::Result<()> {
    for folder in folders {
        let at = within(folder, &PLACE);
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent)?;
        }
        crate::atomic_file::write_atomic(&at, FILE.as_bytes())?;
    }
    Ok(())
}

fn remove_from(folders: &[PathBuf]) -> io::Result<()> {
    for folder in folders {
        match std::fs::remove_file(within(folder, &PLACE)) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
            _ => {}
        }
    }
    Ok(())
}

pub fn problem_here() -> Option<Problem> {
    problem_in(&folders())
}

/// Write the file. **Only at a press**: it is the game's folder and not ours.
pub fn install_here() -> Result<(), String> {
    let folders = folders();
    if folders.is_empty() {
        return Err(Problem::NeverStarted.describe().to_string());
    }
    install_in(&folders).map_err(|why| why.to_string())
}

pub fn remove_here() -> io::Result<()> {
    remove_from(&folders())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_folder(name: &str) -> PathBuf {
        let at = std::env::temp_dir().join(format!("acpe-beamng-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).expect("a folder");
        at
    }

    #[test]
    fn a_game_never_started_has_nowhere_to_put_it() {
        assert_eq!(problem_in(&[]), Some(Problem::NeverStarted));
        assert!(!Problem::NeverStarted.settles());
    }

    #[test]
    fn it_is_put_there_brought_up_to_date_and_taken_away() {
        let folder = a_folder("one");
        let beside = within(&folder, &["lua", "vehicle", "protocols", "theirs.lua"]);
        std::fs::create_dir_all(beside.parent().expect("a parent")).expect("made");
        std::fs::write(&beside, "theirs").expect("written");
        let folders = [folder.clone()];

        assert_eq!(problem_in(&folders), Some(Problem::NotInstalled));
        install_in(&folders).expect("installed");
        assert_eq!(problem_in(&folders), None);
        std::fs::write(within(&folder, &PLACE), "older").expect("written");
        assert_eq!(problem_in(&folders), Some(Problem::Outdated));
        install_in(&folders).expect("installed");
        assert_eq!(problem_in(&folders), None);
        remove_from(&folders).expect("removed");
        remove_from(&folders).expect("nothing left to remove");
        assert_eq!(problem_in(&folders), Some(Problem::NotInstalled));
        assert_eq!(std::fs::read_to_string(&beside).expect("kept"), "theirs");
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Both builds of the game on one machine: neither may be forgotten.
    #[test]
    fn one_folder_of_two_without_it_is_not_installed() {
        let folders = [a_folder("native"), a_folder("proton")];
        install_in(&folders[..1]).expect("installed");
        assert_eq!(problem_in(&folders), Some(Problem::NotInstalled));
        for folder in folders {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}
