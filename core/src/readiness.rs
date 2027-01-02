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

use crate::games::registry::Game;
use crate::games::registry::{self, Support};
use crate::games::{
    GameId, assetto_corsa, assetto_corsa_competizione, assetto_corsa_evo, automobilista2, beamng,
    iracing, le_mans_ultimate, raceroom, rfactor2,
};
use crate::i18n::{tr_fmt, translate};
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
    looks_for(id)?()
}

/// How a game's folder is looked for; `None` where nobody has said.
fn looks_for(id: &str) -> Option<fn() -> Option<PathBuf>> {
    use crate::steam::install_dir;
    Some(match id {
        assetto_corsa::GAME_ID => || assetto_corsa::paths::ac_install_root(None),
        assetto_corsa_competizione::GAME_ID => {
            || assetto_corsa_competizione::paths::acc_install_root(None)
        }
        rfactor2::GAME_ID => || install_dir(rfactor2::track::INSTALL_DIR),
        automobilista2::GAME_ID => || install_dir("Automobilista 2"),
        assetto_corsa_evo::GAME_ID => || install_dir("Assetto Corsa EVO"),
        raceroom::GAME_ID => || install_dir(raceroom::names::INSTALL_DIR),
        beamng::GAME_ID => || install_dir("BeamNG.drive"),
        le_mans_ultimate::GAME_ID => || install_dir(le_mans_ultimate::INSTALL_DIR),
        iracing::GAME_ID => iracing::install_root,
        _ => return None,
    })
}

/// A game of ours that is running while the chosen one is not.
///
/// **By its process and nothing more**, unlike [`registry::detect_running`]:
/// on Linux a game nobody has chosen has no bridge in its prefix yet, so its
/// pages are missing exactly when this is asked. It is for saying, and for a
/// button; nothing switches by it.
pub fn another_running(chosen: &str, now: &crate::process::Running) -> Option<&'static Game> {
    let up = |game: &&Game| {
        game.backend()
            .is_some_and(|backend| backend.processes.iter().any(|name| now.has(name)))
    };
    let chosen = registry::chosen(chosen);
    if up(&chosen) {
        return None;
    }
    registry::playable().find(up)
}

/// Whether this game, which is running, has been told to keep its numbers to
/// itself.
///
/// Automobilista 2 publishes only once *Options, System, Use Shared Memory* is
/// "Project CARS 2", and until then there is no page, or one nobody fills. It
/// is the same for the moment the game takes to start, so this is a hint and
/// not a verdict.
pub fn keeps_to_itself(id: &str) -> bool {
    id == automobilista2::GAME_ID && !publishes(automobilista2::layout::PAGE.0)
}

/// Whether a page is there and its first field, the version, is written.
fn publishes(page: &str) -> bool {
    use crate::games::page::{Page, u32_at};
    let Ok(mut page) = Page::<4>::connect(page) else {
        return false;
    };
    page.live().is_some_and(|bytes| u32_at(bytes, 0) > 0)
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
fn bridge_check(ru: bool) -> Check {
    use crate::overlay::bridge;
    let found = bridge::installed_executable();
    let version = found.as_deref().and_then(bridge::version_in_executable);
    match (found, version) {
        (Some(_), Some(v)) if v == bridge::BRIDGE_VERSION => Check {
            what: "Linux bridge",
            state: State::Ready,
            detail: tr_fmt(
                "wineshm {0}, which carries the telemetry out of Proton",
                ru,
                &[&v],
            ),
        },
        (Some(_), v) => Check {
            what: "Linux bridge",
            state: State::Fixable,
            detail: match v.as_deref() {
                Some(v) => tr_fmt(
                    "wineshm {0} is here and this build needs {1}: it would be fetched",
                    ru,
                    &[v, bridge::BRIDGE_VERSION],
                ),
                None => tr_fmt(
                    "wineshm here is of no known version and this build needs {0}: it would be fetched",
                    ru,
                    &[bridge::BRIDGE_VERSION],
                ),
            },
        },
        (None, _) => Check {
            what: "Linux bridge",
            state: State::Fixable,
            detail: translate(
                "not found: it carries the telemetry out of Proton, and would be fetched",
                ru,
            )
            .to_string(),
        },
    }
}

fn ac_panel_check(ru: bool) -> Check {
    let said = |text| translate(text, ru).to_string();
    let report = crate::overlay::install::describe(None);
    if !report.csp_present {
        return Check {
            what: "In-game panel",
            state: State::Optional,
            detail: said(
                "needs Custom Shaders Patch, which Content Manager installs; not needed to drive",
            ),
        };
    }
    match report.current {
        true => Check {
            what: "In-game panel",
            state: State::Ready,
            detail: said("installed and current"),
        },
        false => Check {
            what: "In-game panel",
            state: State::Fixable,
            detail: said("missing or older than this build: it would be installed"),
        },
    }
}

fn rf2_plugin_checks(ru: bool) -> Vec<Check> {
    use rfactor2::plugin::{self, Problem};
    let problems = plugin::problems_here();
    if problems.is_empty() {
        return vec![Check {
            what: "Telemetry plugin",
            state: State::Ready,
            detail: tr_fmt(
                "rF2 Shared Memory Map Plugin by {0} ({1}), installed and switched on",
                ru,
                &[plugin::AUTHOR, plugin::LICENCE],
            ),
        }];
    }
    problems
        .into_iter()
        .map(|problem| Check {
            what: "Telemetry plugin",
            state: State::Fixable,
            detail: match problem {
                Problem::NotInstalled => tr_fmt(
                    "not installed: a free program by {0} ({1}), it would be downloaded from its author's link, {2}",
                    ru,
                    &[plugin::AUTHOR, plugin::LICENCE, plugin::HOME],
                ),
                other => tr_fmt(
                    "{0}: it would be put right",
                    ru,
                    &[translate(other.describe(), ru)],
                ),
            },
        })
        .collect()
}

/// Our own file in the game's folder of protocols; see
/// [`beamng::protocol`].
fn beamng_file_check(ru: bool) -> Check {
    use beamng::protocol::{self, Problem};
    let (state, detail) = match protocol::problem_here() {
        None => (State::Ready, "installed and current"),
        Some(problem @ Problem::NeverStarted) => (State::Missing, problem.describe()),
        Some(_) => (
            State::Fixable,
            "one file of ours would be put into the game's folder, and nothing else changed",
        ),
    };
    Check {
        what: "Telemetry file",
        state,
        detail: translate(detail, ru).to_string(),
    }
}

/// Ask every question, for every game. `ru` is the language of the answers.
pub fn survey(ru: bool) -> Readiness {
    #[cfg(unix)]
    let machine = vec![bridge_check(ru)];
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
                        detail: translate("not found in any Steam library", ru).to_string(),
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
                assetto_corsa::GAME_ID => checks.push(ac_panel_check(ru)),
                rfactor2::GAME_ID => checks.extend(rf2_plugin_checks(ru)),
                beamng::GAME_ID => checks.push(beamng_file_check(ru)),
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
pub fn fix_all(ru: bool) -> Vec<Done> {
    let now = survey(ru);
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
            what: translate("Linux bridge", ru).to_string(),
            outcome,
        });
    }

    for game in now.games.iter().filter(|g| g.fixable()) {
        match game.id {
            assetto_corsa::GAME_ID => {
                use crate::overlay::install::{InstallOutcome, install};
                let outcome = match install(None) {
                    Ok(InstallOutcome::Installed { updated }) => {
                        Ok(tr_fmt("{0} files written", ru, &[&updated.to_string()]))
                    }
                    Ok(InstallOutcome::AlreadyCurrent) => {
                        Ok(translate("installed and current", ru).to_string())
                    }
                    Ok(InstallOutcome::NoGameFound) => {
                        Err(translate("not found in any Steam library", ru).to_string())
                    }
                    Err(e) => Err(e.to_string()),
                };
                done.push(Done {
                    what: format!("{}: {}", game.name, translate("In-game panel", ru)),
                    outcome,
                });
            }
            rfactor2::GAME_ID => {
                use rfactor2::plugin::{self, Problem};
                let missing = plugin::problems_here().contains(&Problem::NotInstalled);
                let outcome = if missing {
                    plugin::install_here().map(|()| {
                        tr_fmt(
                            "version {0} installed from its author's link and switched on: restart rFactor 2 if it is running",
                            ru,
                            &[plugin::VERSION],
                        )
                    })
                } else {
                    plugin::settle_here()
                        .map(|()| {
                            translate("switched on: restart rFactor 2 if it is running", ru)
                                .to_string()
                        })
                        .map_err(|e| e.to_string())
                };
                done.push(Done {
                    what: format!("{}: {}", game.name, translate("Telemetry plugin", ru)),
                    outcome,
                });
            }
            beamng::GAME_ID => {
                let outcome = beamng::protocol::install_here()
                    .map(|()| {
                        translate("written: restart BeamNG.drive if it is running", ru).to_string()
                    })
                    .map_err(|why| translate(&why, ru).to_string());
                done.push(Done {
                    what: format!("{}: {}", game.name, translate("Telemetry file", ru)),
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

    /// **A game that can be driven can be found.** Le Mans Ultimate and iRacing
    /// were added to the registry and not to [`looks_for`], so the first page
    /// called both "Not installed" on every machine that had them.
    #[test]
    fn every_playable_game_is_looked_for() {
        for game in registry::playable() {
            assert!(looks_for(game.id).is_some(), "nobody looks for {}", game.id);
        }
    }

    /// Every game the registry knows is in the answer, planned ones too, so a
    /// game added tomorrow is listed tomorrow without anybody touching this.
    #[test]
    fn every_game_in_the_registry_is_asked_about() {
        let readiness = survey(false);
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
    fn a_game_that_runs_is_named_when_the_chosen_one_does_not() {
        use crate::process::Running;
        let of = |id: &str| registry::by_id(id).and_then(Game::backend).expect("ours");
        let ams2 = of(automobilista2::GAME_ID).processes[0];
        let ac = of(assetto_corsa::GAME_ID).processes[0];

        let found = another_running(assetto_corsa::GAME_ID, &Running::of(&[ams2]));
        assert_eq!(found.map(|game| game.id), Some(automobilista2::GAME_ID));
        // The one that was chosen is the one that is read.
        for running in [&[][..], &[ac], &[ac, ams2]] {
            let found = another_running(assetto_corsa::GAME_ID, &Running::of(running));
            assert!(found.is_none(), "{running:?}");
        }
    }

    #[test]
    fn only_a_game_with_such_a_switch_keeps_to_itself() {
        assert!(!publishes("no such page of anybody's"));
        for game in registry::GAMES {
            if game.id != automobilista2::GAME_ID {
                assert!(!keeps_to_itself(game.id), "{}", game.id);
            }
        }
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

    /// What the first screen says, it says in the driver's language.
    #[test]
    fn the_answers_are_said_in_both_languages() {
        let (english, russian) = (survey(false), survey(true));
        let all = |of: &Readiness| -> Vec<Check> {
            let games = of.games.iter().flat_map(|game| game.checks.clone());
            of.machine.iter().cloned().chain(games).collect()
        };
        for (one, other) in all(&english).iter().zip(all(&russian)) {
            assert_eq!(one.state, other.state);
            // A path is a path in every language.
            if !one.detail.starts_with(['/', 'C']) {
                assert_ne!(one.detail, other.detail);
            }
            assert_ne!(translate(one.what, true), one.what);
        }
    }
}
