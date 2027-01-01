//! Which games this build knows about, and which of them it can read.
//!
//! One table. A game is an entry in it, and adding one is a folder beside
//! `assetto_corsa/` plus a line here — not a search through the terminal for
//! every place that says the name of a simulator. Before this existed there
//! were ten such places.
//!
//! **A planned entry is not a stub.** It carries a name, a sentence about what
//! the game would still need, and nothing else: no guessed process name, no
//! guessed Steam appid, no guessed capabilities. Everything this project has
//! got wrong about a simulator's layout, it got wrong by writing down a number
//! somebody said rather than a number a capture proved — so a planned game
//! says what has to be *found out*, and the fields stay empty until it is.
//!
//! That is also why [`Support::Planned`] carries no [`Backend`]: a game that
//! cannot be read has no capabilities to report, and
//! `Capabilities::default()` sitting in a table would be indistinguishable
//! from a game that measures nothing.

use super::{Capabilities, CarSpecs, GameId, Source};
use crate::setup_manager::CarSetup;
use std::path::Path;

/// Read a game's installed cars, given a configured install path.
pub type ScanCars = fn(Option<&Path>) -> Vec<CarSpecs>;

/// Read the setups a game keeps for one car and track, given a configured
/// documents path.
pub type ScanSetups = fn(&str, &str, &Path) -> Vec<CarSetup>;

/// Reading one game's setup files, and writing them where that is possible.
///
/// `None` on a [`Backend`] is the honest state for a game whose setups this
/// program cannot read — iRacing keeps them in a format of its own.
///
/// **Reading is not writing.** A build that can find a game's setups but not
/// write one back must not offer a download button that does nothing, so
/// [`write`](Self::write) is a half of its own, and
/// [`Capabilities::setups`](super::Capabilities::setups) — what an install
/// button goes by — is set only where both are there.
pub struct SetupStore {
    pub scan: ScanSetups,
    /// The folder the game keeps setups in, honouring a configured override.
    pub root: fn(Option<&Path>) -> Option<std::path::PathBuf>,
    /// `None` where the files are only read: rFactor 2's.
    pub write: Option<SetupWriter>,
}

/// Putting a setup into a game's folder.
pub struct SetupWriter {
    /// What a downloaded setup is called on disk. Both halves arrive
    /// sanitised: this decides the shape, not the safety.
    pub file_name: fn(&str, &str) -> String,
    /// A setup in the game's own format, ready to write.
    pub serialise: fn(&CarSetup) -> String,
}

/// Open a connection to a running game.
pub type Connect = fn() -> Result<Box<dyn Source + Send>, Box<dyn std::error::Error>>;

/// Everything needed to actually read a game.
///
/// Function pointers rather than a trait per concern: there is one
/// implementation of each of these today, and a trait with one implementation
/// is a guess about what the second one will need. A table of the functions
/// that already exist is not.
pub struct Backend {
    /// What the game measures. Travels onto every
    /// [`Reading`](super::Reading) and gates the advice that rests on it.
    pub capabilities: Capabilities,
    /// Process names that mean this game is up.
    pub processes: &'static [&'static str],
    /// Steam's number for this game.
    ///
    /// On Linux it names the Proton prefix, which is the only thing that
    /// decides where `wineshm.exe` has to run: a bridge started in the
    /// wrong prefix creates mappings the game never writes into, and every
    /// symptom of that looks like the game not publishing. It used to be a
    /// constant in the launcher, which meant one game.
    pub app_id: u32,
    /// Whether its telemetry can be reached on this machine right now — a
    /// second question from "is the process there", and one only the game can
    /// answer. Under Proton, Assetto Corsa needs its bridge before anything
    /// arrives.
    pub telemetry_is_reachable: fn() -> bool,
    pub connect: Connect,
    pub scan_cars: ScanCars,
    /// `None` where the game keeps no setups this program can read.
    pub setups: Option<SetupStore>,
}

/// How far this build has got with a game.
pub enum Support {
    /// Read today.
    Playable(Backend),
    /// Known and wanted. `needs` is the honest answer to "why not yet", in one
    /// sentence, and it is what the site lists.
    Planned { needs: &'static str },
}

pub struct Game {
    pub id: GameId,
    /// As the game calls itself, for a screen.
    pub name: &'static str,
    /// The same, for somewhere there is no room.
    ///
    /// The launcher's menu column is 36 cells wide with a border and a
    /// prefix on every row, so "Assetto Corsa Competizione" is cut in half —
    /// and a selector whose two options both read `< Assetto Cor` is not a
    /// selector. Written down beside the name rather than truncated at the
    /// call site, because the game is the only thing that knows which half of
    /// its name identifies it.
    pub short_name: &'static str,
    pub support: Support,
}

impl Game {
    pub fn backend(&self) -> Option<&Backend> {
        match &self.support {
            Support::Playable(backend) => Some(backend),
            // A reader nobody has checked against the game, and only where
            // this run asked for one. See `drafts`.
            Support::Planned { .. } => {
                super::drafts::of(self.id).filter(|_| super::drafts::enabled())
            }
        }
    }

    pub fn is_playable(&self) -> bool {
        self.backend().is_some()
    }
}

/// Every game this build knows about, playable or not.
///
/// The order is the order a list is drawn in: what works first, then what is
/// wanted, roughly by how close it is.
pub static GAMES: &[Game] = &[
    Game {
        id: super::assetto_corsa::GAME_ID,
        name: "Assetto Corsa",
        short_name: "Assetto Corsa",
        support: Support::Playable(Backend {
            capabilities: super::assetto_corsa::CAPABILITIES,
            processes: super::assetto_corsa::PROCESS_NAMES,
            app_id: super::assetto_corsa::paths::AC_APP_ID_NUMBER,
            telemetry_is_reachable: super::assetto_corsa::telemetry_is_reachable,
            connect: || {
                Ok(Box::new(super::assetto_corsa::AssettoCorsa::connect()?)
                    as Box<dyn Source + Send>)
            },
            scan_cars: |configured| {
                super::assetto_corsa::paths::ac_install_root(configured)
                    .map(|root| super::assetto_corsa::content::scan_cars(&root))
                    .unwrap_or_default()
            },
            setups: Some(SetupStore {
                scan: super::assetto_corsa::setups::scan_folders,
                root: super::assetto_corsa::setups::setups_root,
                write: Some(SetupWriter {
                    file_name: super::assetto_corsa::setups::file_name,
                    serialise: super::assetto_corsa::setups::generate_ini_content,
                }),
            }),
        }),
    },
    Game {
        id: super::assetto_corsa_competizione::GAME_ID,
        name: "Assetto Corsa Competizione",
        short_name: "Competizione",
        support: Support::Playable(Backend {
            capabilities: super::assetto_corsa_competizione::CAPABILITIES,
            processes: super::assetto_corsa_competizione::PROCESS_NAMES,
            app_id: super::assetto_corsa_competizione::paths::ACC_APP_ID_NUMBER,
            telemetry_is_reachable: super::assetto_corsa_competizione::telemetry_is_reachable,
            connect: || {
                Ok(
                    Box::new(super::assetto_corsa_competizione::Competizione::connect()?)
                        as Box<dyn Source + Send>,
                )
            },
            // Competizione keeps its cars inside packed Unreal assets, so
            // there is nothing on disk to read specifications from. An empty
            // list is the honest answer; see its `paths::scan_cars`.
            scan_cars: super::assetto_corsa_competizione::paths::scan_cars,
            // Its setups are JSON in a tree of its own, which nothing here
            // reads yet. `None` and `capabilities.setups: false` together are
            // a supported state, not a broken screen — the Setup tab says the
            // game keeps none this program can read.
            setups: None,
        }),
    },
    Game {
        id: super::rfactor2::GAME_ID,
        name: "rFactor 2",
        short_name: "rFactor 2",
        support: Support::Playable(Backend {
            capabilities: super::rfactor2::CAPABILITIES,
            processes: super::rfactor2::PROCESS_NAMES,
            app_id: super::rfactor2::APP_ID,
            telemetry_is_reachable: super::rfactor2::telemetry_is_reachable,
            connect: || {
                Ok(Box::new(super::rfactor2::RFactor2::connect()?) as Box<dyn Source + Send>)
            },
            // Cars are packed in `.mas` archives; nothing reads them yet.
            scan_cars: |_| Vec::new(),
            setups: Some(SetupStore {
                scan: super::rfactor2::setups::scan_folders,
                root: super::rfactor2::setups::setups_root,
                write: None,
            }),
        }),
    },
    Game {
        id: super::automobilista2::GAME_ID,
        name: "Automobilista 2",
        short_name: "AMS2",
        support: Support::Playable(Backend {
            capabilities: super::automobilista2::CAPABILITIES,
            processes: super::automobilista2::PROCESS_NAMES,
            app_id: super::automobilista2::APP_ID,
            telemetry_is_reachable: super::automobilista2::telemetry_is_reachable,
            connect: || {
                Ok(Box::new(super::automobilista2::Automobilista2::connect()?)
                    as Box<dyn Source + Send>)
            },
            // Cars and setups are packed; nothing reads them yet.
            scan_cars: |_| Vec::new(),
            setups: None,
        }),
    },
    Game {
        id: super::assetto_corsa_evo::GAME_ID,
        name: "Assetto Corsa EVO",
        short_name: "AC EVO",
        support: Support::Playable(Backend {
            capabilities: super::assetto_corsa_evo::CAPABILITIES,
            processes: super::assetto_corsa_evo::PROCESS_NAMES,
            app_id: super::assetto_corsa_evo::APP_ID,
            telemetry_is_reachable: super::assetto_corsa_evo::telemetry_is_reachable,
            connect: || {
                Ok(
                    Box::new(super::assetto_corsa_evo::AssettoCorsaEvo::connect()?)
                        as Box<dyn Source + Send>,
                )
            },
            // Cars are packed, and nothing reads its setups yet.
            scan_cars: |_| Vec::new(),
            setups: None,
        }),
    },
    Game {
        id: super::raceroom::GAME_ID,
        name: "RaceRoom Racing Experience",
        short_name: "RaceRoom",
        support: Support::Playable(Backend {
            capabilities: super::raceroom::CAPABILITIES,
            processes: super::raceroom::PROCESS_NAMES,
            app_id: super::raceroom::APP_ID,
            telemetry_is_reachable: super::raceroom::telemetry_is_reachable,
            connect: || {
                Ok(Box::new(super::raceroom::RaceRoom::connect()?) as Box<dyn Source + Send>)
            },
            // Cars are packed, and nothing reads its setups yet.
            scan_cars: |_| Vec::new(),
            setups: None,
        }),
    },
    Game {
        id: super::iracing::GAME_ID,
        name: "iRacing",
        short_name: "iRacing",
        // **Read from the SDK's layout and from its recordings, and not yet
        // driven with.** Its anti-cheat has no module for Linux, so the first
        // laps are its drivers'. It measures the tyres only at a stop, and its
        // capabilities say so: advice about them stays silent on the move.
        support: Support::Playable(Backend {
            capabilities: super::iracing::CAPABILITIES,
            processes: super::iracing::PROCESS_NAMES,
            app_id: super::iracing::APP_ID,
            telemetry_is_reachable: super::iracing::telemetry_is_reachable,
            connect: || Ok(Box::new(super::iracing::IRacing::connect()?) as Box<dyn Source + Send>),
            scan_cars: |_| Vec::new(),
            // In a format of its own that nothing reads.
            setups: None,
        }),
    },
    Game {
        id: super::le_mans_ultimate::GAME_ID,
        name: "Le Mans Ultimate",
        short_name: "Le Mans",
        support: Support::Playable(Backend {
            capabilities: super::le_mans_ultimate::CAPABILITIES,
            processes: super::le_mans_ultimate::PROCESS_NAMES,
            app_id: super::le_mans_ultimate::APP_ID,
            telemetry_is_reachable: super::le_mans_ultimate::telemetry_is_reachable,
            connect: || {
                Ok(
                    Box::new(super::le_mans_ultimate::LeMansUltimate::connect()?)
                        as Box<dyn Source + Send>,
                )
            },
            scan_cars: |_| Vec::new(),
            // rFactor 2's files, listed and never written.
            setups: Some(SetupStore {
                scan: super::le_mans_ultimate::scan_setups,
                root: super::le_mans_ultimate::setups_root,
                write: None,
            }),
        }),
    },
    Game {
        id: super::beamng::GAME_ID,
        name: "BeamNG.drive",
        short_name: "BeamNG",
        support: Support::Playable(Backend {
            capabilities: super::beamng::CAPABILITIES,
            processes: super::beamng::PROCESS_NAMES,
            app_id: super::beamng::APP_ID,
            // It sends to a port, which cannot be asked whether anything will
            // come without taking it. Its process is the evidence.
            telemetry_is_reachable: || true,
            connect: || Ok(Box::new(super::beamng::BeamNg::connect()?) as Box<dyn Source + Send>),
            scan_cars: |_| Vec::new(),
            setups: None,
        }),
    },
    Game {
        id: super::forza_horizon::HORIZON_5,
        name: "Forza Horizon 5",
        short_name: "Horizon 5",
        support: Support::Planned {
            needs: "A reader is drafted for its Data Out packet and has not met the game. No tyre \
                    pressure or wear is in it, and the car is only a number.",
        },
    },
    Game {
        id: super::forza_horizon::HORIZON_4,
        name: "Forza Horizon 4",
        short_name: "Horizon 4",
        support: Support::Planned {
            needs: "The same Data Out packet and the same draft as Forza Horizon 5, and it has not \
                    met this game either.",
        },
    },
    Game {
        id: super::dirt_rally::GAME_ID,
        name: "DiRT Rally",
        short_name: "DiRT Rally",
        support: Support::Planned {
            needs: "A reader is drafted from the packet DiRT Rally 2.0 sends and has to be checked \
                    against the first game's. It is switched on in a settings file.",
        },
    },
];

/// The game this build reads unless told otherwise.
///
/// The first playable entry, which is the order the table is written in: what
/// has been supported longest, first.
pub fn default_game() -> &'static Game {
    playable()
        .next()
        .expect("this build has at least one playable game")
}

/// Which playable game is up right now, if any.
///
/// Both halves have to agree: the process is there *and* the game's telemetry
/// can actually be reached. They are different questions and they come apart
/// in practice — under Proton, Assetto Corsa runs long before its bridge
/// mirrors anything, and rFactor 2 will not publish at all until the driver
/// installs a plugin. A launcher that treats "running" as "readable" tells
/// somebody to wait when it should be telling them what is missing.
///
/// **It does not decide which game is read** — `config.game` does, through
/// [`chosen`]. This answers the other question, and one worth asking: is the
/// game the driver said they were in actually running?
///
/// **Nothing in the application calls this.** The launcher's
/// "WAITING FOR SIMULATOR…" comes from a [`ProcessWatcher`] built for the
/// *chosen* game — which is the right answer to that question and this is not,
/// because this one searches every game and returns whichever is up. The two
/// were the same thing when there was one game. Kept because a probe or a
/// second front end has a real use for "is anything running", and said out
/// loud because a comment claiming a caller that does not exist is how the
/// wrong one gets picked next time.
///
/// [`ProcessWatcher`]: crate::process::ProcessWatcher
pub fn detect_running() -> Option<&'static Game> {
    playable().find(|game| {
        game.backend().is_some_and(|backend| {
            backend
                .processes
                .iter()
                .any(|name| crate::process::is_process_running(name))
                && (backend.telemetry_is_reachable)()
        })
    })
}

/// The game this program is working with: the one that was chosen.
///
/// Never `None`, because the terminal has to name something on its launcher
/// while nothing is running at all, and an unknown or empty id — every
/// configuration written before there was a second game — means the default.
///
/// **This replaced "whichever game is running", deliberately.** Detection is
/// still here and still useful for telling somebody their game is up, but it
/// is the wrong thing to *decide* with: both games publish under the same
/// three page names and, on Linux, mirror into the same `/dev/shm` files, so
/// the answer can be confidently wrong. What follows from a wrong answer is
/// expensive and quiet — the bridge started in the other game's Proton prefix,
/// an engineer running Assetto Corsa's tyre thresholds against a GT3, a stint
/// judged with capabilities the running game does not have. A driver saying
/// which game they are in costs one keypress and cannot be wrong.
pub fn chosen(id: &str) -> &'static Game {
    by_id(id)
        .filter(|game| game.is_playable())
        .unwrap_or_else(default_game)
}

/// What the game knows about the circuit that is loaded.
///
/// **Additive and optional.** Assetto Corsa keeps a rendered outline, the
/// names its corners actually have, the DRS zones and the AI's line beside
/// every track on the driver's own disk; Competizione keeps none of it. A game
/// that has nothing to say returns an empty [`TrackData`], and everything
/// built on this has to keep working when it does — a map drawn from the
/// driver's own coordinates is what makes this program work on a circuit
/// nobody has surveyed, and a track file only ever makes it more exact.
///
/// It reaches for the disk, so it belongs off whatever thread is drawing, and
/// it is worth calling only when the track changes.
///
/// Where the game keeps nothing, the line this driver drove the last time:
/// see [`circuits`](crate::circuits).
pub fn track_data(id: &str, track: &str, config: &str) -> crate::track::TrackData {
    let mut kept = files_of(id, track, config);
    if kept.is_empty() {
        kept = crate::circuits::recall(id, track, config);
    }
    crate::corner_names::fill_in(track, &mut kept);
    kept
}

/// What the game's own files say of a circuit.
fn files_of(id: &str, track: &str, config: &str) -> crate::track::TrackData {
    // rFactor 2 keeps the AI's path and the DRS zones inside its archives,
    // which its own extractor opens; see `rfactor2::track`.
    if by_id(id).map(|game| game.id) == Some(super::rfactor2::GAME_ID) {
        return crate::steam::install_dir(super::rfactor2::track::INSTALL_DIR)
            .map(|install| super::rfactor2::track::read(&install, track))
            .unwrap_or_default();
    }
    // Otherwise only Assetto Corsa keeps any of this, and the id is the
    // registry's own rather than a string written here.
    if by_id(id).map(|game| game.id) != Some(super::assetto_corsa::GAME_ID) {
        return crate::track::TrackData::default();
    }
    match crate::games::assetto_corsa::paths::ac_install_root(None) {
        Some(install) => crate::games::assetto_corsa::tracks::read(&install, track, config),
        None => crate::track::TrackData::default(),
    }
}

/// What the game knows about the car that is loaded.
///
/// The same shape and the same rules as [`track_data`]: only Assetto Corsa
/// answers, it reaches for the disk, and it is worth calling when the car
/// changes rather than every frame.
pub fn car_data(id: &str, car: &str) -> crate::track::CarData {
    if by_id(id).map(|game| game.id) != Some(super::assetto_corsa::GAME_ID) {
        return crate::track::CarData::default();
    }
    match crate::games::assetto_corsa::paths::ac_install_root(None) {
        Some(install) => crate::games::assetto_corsa::tracks::read_car(&install, car),
        None => crate::track::CarData::default(),
    }
}

/// What the game itself calls a car, where it is installed and says so. One
/// small file, unlike [`car_data`], which reads the model too.
pub fn car_name(id: &str, car: &str) -> Option<String> {
    let install = install_of(id)?;
    let name = crate::games::assetto_corsa::tracks::read_car_card(&install, car).name;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The same of a circuit, or of one layout of it.
pub fn circuit_name(id: &str, circuit: &str, layout: &str) -> Option<String> {
    crate::games::assetto_corsa::tracks::read_circuit_name(&install_of(id)?, circuit, layout)
}

/// Where the one game that keeps such names is.
fn install_of(id: &str) -> Option<std::path::PathBuf> {
    (by_id(id)?.id == super::assetto_corsa::GAME_ID)
        .then(|| crate::games::assetto_corsa::paths::ac_install_root(None))
        .flatten()
}

/// Every game this build can actually read, in the order they are offered.
pub fn selectable() -> Vec<&'static Game> {
    playable().collect()
}

/// The game after this one in the selectable list, wrapping round.
///
/// Wrapping rather than stopping at the end: this is two entries today and a
/// driver flicking through them should not have to know which direction they
/// are at the end of.
pub fn next_to(id: &str, forwards: bool) -> &'static Game {
    let games = selectable();
    let here = games
        .iter()
        .position(|game| game.id == chosen(id).id)
        .unwrap_or(0);
    let count = games.len();
    let there = if forwards {
        (here + 1) % count
    } else {
        (here + count - 1) % count
    };
    games[there]
}

pub fn playable() -> impl Iterator<Item = &'static Game> {
    GAMES.iter().filter(|game| game.is_playable())
}

/// The entry with this id, if this build has one.
///
/// Takes any string rather than a [`GameId`]: the ids that arrive from outside
/// — a configuration file, a broadcast message — are borrowed and may name a
/// game this build has never heard of, which is a `None` and not a failure.
pub fn by_id(id: &str) -> Option<&'static Game> {
    GAMES.iter().find(|game| game.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The launcher draws the short name inside a 36-cell column, after a
    /// prefix, a label and the two arrows that say it can be changed. Anything
    /// much longer than this is cut off, and a cut-off name is a selector that
    /// cannot be read.
    #[test]
    fn a_short_name_fits_where_it_has_to_go() {
        for game in GAMES {
            assert!(
                !game.short_name.is_empty() && game.short_name.chars().count() <= 16,
                "{} calls itself {:?} in short, which does not fit the menu",
                game.name,
                game.short_name
            );
            assert!(
                game.name.contains(game.short_name) || game.short_name.len() < game.name.len(),
                "{}'s short name should be recognisably its own",
                game.name
            );
        }
    }

    #[test]
    fn every_game_has_its_own_id() {
        let mut ids: Vec<GameId> = GAMES.iter().map(|game| game.id).collect();
        ids.sort_unstable();
        let count = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), count, "two games share an id");
    }

    /// A planned game has no backend, and that is the whole safety property:
    /// there is no table of default capabilities for something nobody has
    /// captured, because a default reads exactly like a measurement.
    #[test]
    fn a_planned_game_carries_no_capabilities_to_be_believed() {
        for game in GAMES {
            match &game.support {
                Support::Planned { needs } => {
                    assert!(game.backend().is_none(), "{} is planned", game.name);
                    assert!(
                        needs.len() > 40,
                        "{} has to say what it still needs",
                        game.name
                    );
                }
                Support::Playable(backend) => {
                    assert!(
                        !backend.processes.is_empty(),
                        "{} must be recognisable when it runs",
                        game.name
                    );
                    // The flag the screens read and the functions that do the
                    // reading have to agree, or a tab says setups exist and
                    // finds nothing, or hides them while they are right there.
                    assert_eq!(
                        backend.capabilities.setups,
                        backend
                            .setups
                            .as_ref()
                            .is_some_and(|store| store.write.is_some()),
                        "{}: the setups capability and the setup store disagree",
                        game.name
                    );
                }
            }
        }
    }

    /// rFactor 2's setups and Le Mans Ultimate's are listed and never written,
    /// and only Assetto Corsa's can be both.
    #[test]
    fn only_a_game_that_can_write_a_setup_says_so() {
        let halves = |backend: &Backend| {
            (
                backend.setups.is_some(),
                backend
                    .setups
                    .as_ref()
                    .is_some_and(|store| store.write.is_some()),
                backend.capabilities.setups,
            )
        };
        let of = |id| by_id(id).and_then(Game::backend).map(halves);
        assert_eq!(of("assetto_corsa"), Some((true, true, true)));
        assert_eq!(of("rfactor2"), Some((true, false, false)));
        assert_eq!(of("le_mans_ultimate"), Some((true, false, false)));
    }

    /// Assetto Corsa is playable, and its facts come from its own folder
    /// rather than being repeated here.
    #[test]
    fn assetto_corsa_is_the_one_that_works() {
        let ac = by_id(super::super::assetto_corsa::GAME_ID).expect("AC is in the table");
        let backend = ac.backend().expect("AC is playable");
        assert_eq!(
            backend.capabilities,
            super::super::assetto_corsa::CAPABILITIES
        );
        assert_eq!(
            backend.processes,
            super::super::assetto_corsa::PROCESS_NAMES
        );
        assert!(backend.setups.is_some(), "AC keeps setups this build reads");
        assert!(
            backend.capabilities.setups,
            "and the capability flag agrees with the store"
        );
        assert_eq!(default_game().id, ac.id);
    }

    /// Whatever is in a configuration file, the game that comes back is one
    /// this build can actually read — including for the two ways a
    /// configuration can name a game that is not readable: an id from a
    /// build that supported more games, and a planned entry.
    #[test]
    fn the_chosen_game_is_always_a_playable_one() {
        for id in [
            "",
            "assetto_corsa",
            "assetto_corsa_competizione",
            "dirt_rally",
            "some_game_this_build_never_heard_of",
        ] {
            let game = chosen(id);
            assert!(game.is_playable(), "{id} chose {}", game.name);
        }
        assert_eq!(chosen("").id, default_game().id, "empty means the default");
        assert_eq!(
            chosen("dirt_rally").id,
            default_game().id,
            "and so does a game that is only planned"
        );
        assert_eq!(
            chosen("assetto_corsa_competizione").id,
            "assetto_corsa_competizione"
        );
    }

    /// Flicking through the list gets to every game and comes back, from
    /// either direction.
    #[test]
    fn the_selector_wraps_round_the_readable_games() {
        let games = selectable();
        assert_eq!(games.len(), playable().count());

        let mut id = default_game().id;
        for _ in 0..games.len() {
            id = next_to(id, true).id;
        }
        assert_eq!(id, default_game().id, "forwards, all the way round");

        for _ in 0..games.len() {
            id = next_to(id, false).id;
        }
        assert_eq!(id, default_game().id, "and backwards");

        if games.len() > 1 {
            assert_ne!(next_to(default_game().id, true).id, default_game().id);
        }
    }

    /// Detection is still asked, and it still only ever answers with a game
    /// this build can read — it just no longer decides which one is read.
    #[test]
    fn detection_only_ever_names_a_playable_game() {
        if let Some(game) = detect_running() {
            assert!(game.is_playable(), "{} is not readable", game.name);
        }
    }

    /// Competizione is the second game this build reads, and its facts come
    /// from its own folder rather than being repeated here.
    #[test]
    fn competizione_is_the_second_one_that_works() {
        let acc = by_id(super::super::assetto_corsa_competizione::GAME_ID)
            .expect("Competizione is in the table");
        let backend = acc.backend().expect("Competizione is playable");

        assert_eq!(
            backend.capabilities,
            super::super::assetto_corsa_competizione::CAPABILITIES
        );
        assert_eq!(
            backend.processes,
            super::super::assetto_corsa_competizione::PROCESS_NAMES
        );
        assert!(
            !backend.capabilities.tyre_wear && !backend.capabilities.tyre_edge_temps,
            "the game publishes neither, and the capture is what says so"
        );
        assert!(
            backend.setups.is_none() && !backend.capabilities.setups,
            "its setups are JSON in a tree nothing here reads yet"
        );

        // The default is unchanged by a second game arriving: the terminal has
        // to name something on its launcher while nothing is running, and that
        // is still the game this build has read longest.
        assert_eq!(default_game().id, super::super::assetto_corsa::GAME_ID);
    }

    /// The two games publish under the same three names and into the same
    /// `/dev/shm` files, so everything that tells them apart has to actually
    /// differ.
    ///
    /// One process name is deliberately on both lists: this project's own
    /// simulator, which stands in for whichever game it was started as. That
    /// is the case that shows why detection cannot be what *decides* — the
    /// same executable is either game — and it is why the decision is a
    /// setting.
    #[test]
    fn the_two_readable_games_are_told_apart_by_every_means_there_is() {
        let ac = by_id(super::super::assetto_corsa::GAME_ID)
            .and_then(Game::backend)
            .expect("AC is playable");
        let acc = by_id(super::super::assetto_corsa_competizione::GAME_ID)
            .and_then(Game::backend)
            .expect("Competizione is playable");

        assert_ne!(ac.app_id, acc.app_id, "different Proton prefixes");
        let shared: Vec<&&str> = ac
            .processes
            .iter()
            .filter(|process| acc.processes.contains(process))
            .collect();
        assert_eq!(
            shared,
            vec![&"simulator.exe"],
            "only the stand-in may name both games; a real executable naming \
             both would make detection ambiguous"
        );
        assert_ne!(
            ac.capabilities, acc.capabilities,
            "they do not measure the same things, and saying they do is how a \
             verdict gets made about a number nobody took"
        );
    }

    /// The list is the plan, so it has to hold the games that were actually
    /// agreed rather than whatever was easy.
    #[test]
    fn the_planned_list_is_the_one_that_was_agreed() {
        for id in ["forza_horizon_5", "dirt_rally"] {
            let game = by_id(id);
            assert!(game.is_some(), "{id} is in the table");
            assert!(
                game.is_some_and(|game| !game.is_playable()),
                "{id} is not built yet"
            );
        }
        // rFactor 2 left this list on 7 December, Automobilista 2, Assetto
        // Corsa EVO and RaceRoom on the 25th, BeamNG.drive on the 27th, Le Mans
        // Ultimate on 1 January: read, with a recording. iRacing left it the
        // same day on its SDK and its own recordings, undriven.
        for id in [
            "rfactor2",
            "automobilista_2",
            "assetto_corsa_evo",
            "raceroom",
            "beamng_drive",
            "le_mans_ultimate",
            "iracing",
        ] {
            assert!(by_id(id).is_some_and(Game::is_playable), "{id}");
        }
        assert_eq!(playable().count(), 9);
    }
}
