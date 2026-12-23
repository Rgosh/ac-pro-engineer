//! Whether this machine is ready to drive each game, and putting right what
//! can be put right.
//!
//! **One answer for every game the registry knows, planned ones included.**
//! A driver opening the program wants to know, before anything else, "will it
//! work with my game" — and the answer used to be spread over a launcher card,
//! a settings tab and a line on the waiting screen, each for one game. This
//! asks every game the same questions and says the answers in one list, so a
//! game added to the registry tomorrow appears here tomorrow.
//!
//! **What it fixes, it fixes on a click, and says what it did.** Nothing here
//! runs on its own: [`fix_all`] is what a button calls. Each fix is one the
//! program already had — fetching the Linux bridge, installing the in-game
//! panel, installing and switching on rFactor 2's plugin — gathered behind one
//! button rather than three screens.
//!
//! Slow to ask: it walks Steam's libraries, reads the panel's files and scans
//! the bridge binary for its version. A screen asks it from a thread of its
//! own and draws the last answer.

use crate::games::registry::{self, Support};
use crate::games::{GameId, assetto_corsa, assetto_corsa_competizione, rfactor2};
use std::path::PathBuf;

/// The state of one thing a game needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// In place.
    Ready,
    /// Missing or wrong, and [`fix_all`] can put it right.
    Fixable,
    /// Missing, and only the driver can put it right — the game itself, or a
    /// mod this program does not install.
    Missing,
    /// Not in place and not needed to drive: the in-game panel, say.
    Optional,
}

/// One thing a game needs, and how it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub what: &'static str,
    pub state: State,
    pub detail: String,
}

/// Everything about one game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameReadiness {
    pub id: GameId,
    pub name: &'static str,
    /// For a game nobody has written yet: why not, in one sentence.
    pub planned: Option<&'static str>,
    pub checks: Vec<Check>,
}

impl GameReadiness {
    /// Installed, and nothing it needs is missing or wrong.
    pub fn ready(&self) -> bool {
        self.planned.is_none()
            && self
                .checks
                .iter()
                .all(|check| matches!(check.state, State::Ready | State::Optional))
    }

    /// Something [`fix_all`] would put right.
    pub fn fixable(&self) -> bool {
        self.checks
            .iter()
            .any(|check| check.state == State::Fixable)
    }

    /// The game itself is on this machine.
    pub fn installed(&self) -> bool {
        self.planned.is_none() && self.checks.first().is_some_and(|c| c.state == State::Ready)
    }
}

/// The machine, and every game.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Readiness {
    /// What every game shares — on Linux, the bridge.
    pub machine: Vec<Check>,
    pub games: Vec<GameReadiness>,
}

impl Readiness {
    pub fn fixable(&self) -> bool {
        self.machine.iter().any(|c| c.state == State::Fixable)
            || self.games.iter().any(GameReadiness::fixable)
    }
}

/// Where a game is installed, by its id. `None` for a game that is not on
/// this machine, and for one nobody has written a reader for.
pub fn install_of(id: &str) -> Option<PathBuf> {
    match id {
        assetto_corsa::GAME_ID => assetto_corsa::paths::ac_install_root(None),
        assetto_corsa_competizione::GAME_ID => {
            assetto_corsa_competizione::paths::acc_install_root(None)
        }
        rfactor2::GAME_ID => crate::steam::install_dir(rfactor2::track::INSTALL_DIR),
        _ => None,
    }
}

/// Where a fetched bridge goes: over the one the program would start, or
/// beside the program, which is the first place it looks.
#[cfg(unix)]
fn bridge_destination() -> PathBuf {
    crate::overlay::bridge::installed_executable().unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
            .join(crate::overlay::bridge::BRIDGE_EXE)
    })
}

#[cfg(unix)]
fn bridge_check() -> Check {
    use crate::overlay::bridge;
    let found = bridge::installed_executable();
    let version = found.as_deref().and_then(bridge::version_in_executable);
    match (found, version) {
        (Some(_), Some(v)) if v == bridge::BRIDGE_VERSION => Check {
            what: "Linux bridge",
            state: State::Ready,
            detail: format!("wineshm {v}, which carries every game's telemetry out of Proton"),
        },
        (Some(_), v) => Check {
            what: "Linux bridge",
            state: State::Fixable,
            detail: format!(
                "wineshm {} is here and this build needs {} — it would be fetched",
                v.as_deref().unwrap_or("of unknown version"),
                bridge::BRIDGE_VERSION
            ),
        },
        (None, _) => Check {
            what: "Linux bridge",
            state: State::Fixable,
            detail: "not found — it carries the telemetry out of Proton, and would be fetched"
                .to_string(),
        },
    }
}

fn ac_panel_check() -> Check {
    let report = crate::overlay::install::describe(None);
    if !report.csp_present {
        return Check {
            what: "In-game panel",
            state: State::Optional,
            detail: "needs Custom Shaders Patch, which Content Manager or Pro Launcher installs; \
                     not needed to drive"
                .to_string(),
        };
    }
    match report.current {
        true => Check {
            what: "In-game panel",
            state: State::Ready,
            detail: "installed and current".to_string(),
        },
        false => Check {
            what: "In-game panel",
            state: State::Fixable,
            detail: "missing or older than this build — it would be installed".to_string(),
        },
    }
}

fn rf2_plugin_checks() -> Vec<Check> {
    use rfactor2::plugin::{self, Problem};
    let problems = plugin::problems_here();
    if problems.is_empty() {
        return vec![Check {
            what: "Telemetry plugin",
            state: State::Ready,
            detail: format!(
                "{}'s rF2 Shared Memory Map Plugin ({}), installed and switched on",
                plugin::AUTHOR,
                plugin::LICENCE
            ),
        }];
    }
    problems
        .into_iter()
        .map(|problem| Check {
            what: "Telemetry plugin",
            state: State::Fixable,
            detail: match problem {
                Problem::NotInstalled => format!(
                    "not installed — {}'s rF2 Shared Memory Map Plugin, someone else's free \
                     program ({}), would be downloaded from its author's link: {}",
                    plugin::AUTHOR,
                    plugin::LICENCE,
                    plugin::HOME
                ),
                other => format!("{} — it would be put right", other.describe()),
            },
        })
        .collect()
}

/// Ask every question, for every game.
pub fn survey() -> Readiness {
    #[cfg(unix)]
    let machine = vec![bridge_check()];
    #[cfg(not(unix))]
    let machine = Vec::new();

    let games = registry::GAMES
        .iter()
        .map(|game| {
            if let Support::Planned { needs } = &game.support {
                return GameReadiness {
                    id: game.id,
                    name: game.name,
                    planned: Some(needs),
                    checks: Vec::new(),
                };
            }
            let mut checks = Vec::new();
            match install_of(game.id) {
                Some(root) => checks.push(Check {
                    what: "Game",
                    state: State::Ready,
                    detail: root.display().to_string(),
                }),
                None => {
                    checks.push(Check {
                        what: "Game",
                        state: State::Missing,
                        detail: "not found in any Steam library".to_string(),
                    });
                    return GameReadiness {
                        id: game.id,
                        name: game.name,
                        planned: None,
                        checks,
                    };
                }
            }
            match game.id {
                assetto_corsa::GAME_ID => checks.push(ac_panel_check()),
                rfactor2::GAME_ID => checks.extend(rf2_plugin_checks()),
                _ => {}
            }
            GameReadiness {
                id: game.id,
                name: game.name,
                planned: None,
                checks,
            }
        })
        .collect();
    Readiness { machine, games }
}

/// One fix that was tried, and how it went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub what: String,
    pub outcome: Result<String, String>,
}

/// Fetch the bridge `remote` over `local` when that is an improvement, and
/// say what came of it.
///
/// **The best one published is not always better than the one here.** While no
/// release carries the bridge this build needs, the newest there is may be the
/// same file again or an older one, and writing it was reported as a fix.
#[cfg(unix)]
fn fetch_bridge(
    remote: &str,
    local: Option<&str>,
    wanted: &str,
    download: impl FnOnce() -> Result<PathBuf, String>,
) -> Result<String, String> {
    if !crate::overlay::bridge_update::should_fetch(remote, local, wanted) {
        let here = local.unwrap_or("of unknown version");
        if here == wanted {
            return Ok(format!("wineshm {here} is already here"));
        }
        return Err(format!(
            "wineshm {here} is here, the newest published is {remote}, and no {wanted} has \
             been published yet — left as it is"
        ));
    }
    let at = download()?;
    let note = match remote == wanted {
        true => String::new(),
        false => format!(" — not the {wanted} this build needs, which is not published yet"),
    };
    Ok(format!(
        "wineshm {remote} written to {}{note}",
        at.display()
    ))
}

/// Put right everything [`survey`] called fixable. Blocking — downloads —
/// so it belongs on a thread of its own.
pub fn fix_all() -> Vec<Done> {
    let now = survey();
    let mut done = Vec::new();

    #[cfg(unix)]
    if now.machine.iter().any(|c| c.state == State::Fixable) {
        use crate::overlay::bridge_update;
        let destination = bridge_destination();
        let wanted = crate::overlay::bridge::BRIDGE_VERSION;
        let outcome = bridge_update::best_for(wanted).and_then(|remote| {
            let local = crate::overlay::bridge::version_in_executable(&destination);
            fetch_bridge(&remote.version, local.as_deref(), wanted, || {
                bridge_update::download_to(&remote, &destination)
            })
        });
        done.push(Done {
            what: "Linux bridge".to_string(),
            outcome,
        });
    }

    for game in now.games.iter().filter(|g| g.fixable()) {
        match game.id {
            assetto_corsa::GAME_ID => {
                use crate::overlay::install::{InstallOutcome, install};
                let outcome = match install(None) {
                    Ok(InstallOutcome::Installed { updated }) => {
                        Ok(format!("{updated} files of the in-game panel written"))
                    }
                    Ok(InstallOutcome::AlreadyCurrent) => Ok("already current".to_string()),
                    Ok(InstallOutcome::NoGameFound) => Err("no Assetto Corsa found".to_string()),
                    Err(e) => Err(e.to_string()),
                };
                done.push(Done {
                    what: format!("{}: in-game panel", game.name),
                    outcome,
                });
            }
            rfactor2::GAME_ID => {
                use rfactor2::plugin::{self, Problem};
                let missing = plugin::problems_here().contains(&Problem::NotInstalled);
                let outcome = if missing {
                    plugin::install_here().map(|()| {
                        format!(
                            "{}'s plugin {} downloaded from its author's link, installed and \
                             switched on — restart rFactor 2 if it is running",
                            plugin::AUTHOR,
                            plugin::VERSION
                        )
                    })
                } else {
                    plugin::settle_here()
                        .map(|()| "switched on — restart rFactor 2 if it is running".to_string())
                        .map_err(|e| e.to_string())
                };
                done.push(Done {
                    what: format!("{}: telemetry plugin", game.name),
                    outcome,
                });
            }
            _ => {}
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every game the registry knows is in the answer, planned ones too, so a
    /// game added tomorrow is listed tomorrow without anybody touching this.
    #[test]
    fn every_game_in_the_registry_is_asked_about() {
        let readiness = survey();
        assert_eq!(readiness.games.len(), registry::GAMES.len());
        for (asked, known) in readiness.games.iter().zip(registry::GAMES) {
            assert_eq!(asked.id, known.id);
            assert_eq!(
                asked.planned.is_some(),
                !known.is_playable(),
                "{}",
                known.id
            );
        }
    }

    /// **Never the same bridge again, and never an older one**, and neither is
    /// called a success.
    #[cfg(unix)]
    #[test]
    fn a_bridge_is_fetched_only_when_it_is_better_than_the_one_here() {
        let mut fetched = 0;
        let mut ask = |remote, local| {
            fetch_bridge(remote, local, "0.7.0", || {
                fetched += 1;
                Ok(PathBuf::from("wineshm.exe"))
            })
        };
        assert!(ask("0.6.3", Some("0.6.3")).is_err(), "the same again");
        assert!(ask("0.6.2", Some("0.6.3")).is_err(), "a downgrade");
        assert!(ask("0.7.0", Some("0.7.0")).is_ok(), "already right");
        assert!(ask("0.7.0", Some("0.6.3")).is_ok());
        let older = ask("0.6.3", None).unwrap_or_default();
        assert!(older.contains("not the 0.7.0"), "{older}");
        assert_eq!(fetched, 2);
    }

    #[test]
    fn a_planned_game_is_never_ready_and_never_fixable() {
        let planned = GameReadiness {
            id: "x",
            name: "X",
            planned: Some("not yet"),
            checks: Vec::new(),
        };
        assert!(!planned.ready());
        assert!(!planned.fixable());
        assert!(!planned.installed());
    }

    #[test]
    fn an_optional_panel_does_not_stop_a_game_being_ready() {
        let game = GameReadiness {
            id: "ac",
            name: "AC",
            planned: None,
            checks: vec![
                Check {
                    what: "Game",
                    state: State::Ready,
                    detail: String::new(),
                },
                Check {
                    what: "In-game panel",
                    state: State::Optional,
                    detail: String::new(),
                },
            ],
        };
        assert!(game.ready());
        assert!(game.installed());
        assert!(!game.fixable());
    }
}
