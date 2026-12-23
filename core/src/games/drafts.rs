//! Readers written before their game was here to read.
//!
//! The rule in `docs/plan-more-sims.md` stands: a layout is pinned to a
//! recording, and a game is playable when one says its reader is right. These
//! were written ahead of that, from each game's published format, so that the
//! first drive in one is a check and not a beginning. Until then
//! [`registry`](super::registry) calls them planned and nothing offers them.
//!
//! `ACPE_DRAFT_GAMES=1` in the environment makes them playable for that run —
//! which is how the first drive is made, and `core/examples/game_probe.rs` is
//! what prints it.
//!
//! **A draft leaves this file for a `Support::Playable` entry** once
//! `tests_suite` holds its recording.

use super::registry::{Backend, Connect, SetupStore};
use super::{
    Source, assetto_corsa_evo, automobilista2, beamng, dirt_rally, forza_horizon, iracing,
    le_mans_ultimate,
};

pub const SWITCH: &str = "ACPE_DRAFT_GAMES";

/// Whether this run asked for them. Read once: the answer decides which games
/// a list holds, and a list that changes length under a screen is a panic.
pub fn enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var(SWITCH).is_ok_and(|value| value == "1"))
}

const fn draft(
    capabilities: super::Capabilities,
    processes: &'static [&'static str],
    app_id: u32,
    telemetry_is_reachable: fn() -> bool,
    connect: Connect,
) -> Backend {
    Backend {
        capabilities,
        processes,
        app_id,
        telemetry_is_reachable,
        connect,
        scan_cars: |_| Vec::new(),
        setups: None,
    }
}

/// A game that sends to a port cannot be asked whether it will without taking
/// the port, and needs nothing started for it. Its process is the evidence.
fn sends_by_itself() -> bool {
    true
}

static DRAFTS: [(super::GameId, Backend); 8] = [
    (
        assetto_corsa_evo::GAME_ID,
        draft(
            assetto_corsa_evo::CAPABILITIES,
            assetto_corsa_evo::PROCESS_NAMES,
            assetto_corsa_evo::APP_ID,
            assetto_corsa_evo::telemetry_is_reachable,
            || {
                Ok(Box::new(assetto_corsa_evo::AssettoCorsaEvo::connect()?)
                    as Box<dyn Source + Send>)
            },
        ),
    ),
    (
        le_mans_ultimate::GAME_ID,
        Backend {
            // rFactor 2's files, listed and never written.
            setups: Some(SetupStore {
                scan: le_mans_ultimate::scan_setups,
                root: le_mans_ultimate::setups_root,
                write: None,
            }),
            ..draft(
                le_mans_ultimate::CAPABILITIES,
                le_mans_ultimate::PROCESS_NAMES,
                le_mans_ultimate::APP_ID,
                le_mans_ultimate::telemetry_is_reachable,
                || {
                    Ok(Box::new(le_mans_ultimate::LeMansUltimate::connect()?)
                        as Box<dyn Source + Send>)
                },
            )
        },
    ),
    (
        iracing::GAME_ID,
        draft(
            iracing::CAPABILITIES,
            iracing::PROCESS_NAMES,
            iracing::APP_ID,
            iracing::telemetry_is_reachable,
            || Ok(Box::new(iracing::IRacing::connect()?) as Box<dyn Source + Send>),
        ),
    ),
    (
        automobilista2::GAME_ID,
        draft(
            automobilista2::CAPABILITIES,
            automobilista2::PROCESS_NAMES,
            automobilista2::APP_ID,
            automobilista2::telemetry_is_reachable,
            || Ok(Box::new(automobilista2::Automobilista2::connect()?) as Box<dyn Source + Send>),
        ),
    ),
    (
        beamng::GAME_ID,
        draft(
            beamng::CAPABILITIES,
            beamng::PROCESS_NAMES,
            beamng::APP_ID,
            sends_by_itself,
            || Ok(Box::new(beamng::BeamNg::connect()?) as Box<dyn Source + Send>),
        ),
    ),
    (
        forza_horizon::HORIZON_5,
        draft(
            forza_horizon::CAPABILITIES,
            forza_horizon::PROCESS_NAMES_5,
            forza_horizon::APP_ID_5,
            sends_by_itself,
            || {
                Ok(Box::new(forza_horizon::ForzaHorizon::connect(
                    forza_horizon::HORIZON_5,
                )?) as Box<dyn Source + Send>)
            },
        ),
    ),
    (
        forza_horizon::HORIZON_4,
        draft(
            forza_horizon::CAPABILITIES,
            forza_horizon::PROCESS_NAMES_4,
            forza_horizon::APP_ID_4,
            sends_by_itself,
            || {
                Ok(Box::new(forza_horizon::ForzaHorizon::connect(
                    forza_horizon::HORIZON_4,
                )?) as Box<dyn Source + Send>)
            },
        ),
    ),
    (
        dirt_rally::GAME_ID,
        draft(
            dirt_rally::CAPABILITIES,
            dirt_rally::PROCESS_NAMES,
            dirt_rally::APP_ID,
            sends_by_itself,
            || Ok(Box::new(dirt_rally::DirtRally::connect()?) as Box<dyn Source + Send>),
        ),
    ),
];

/// The draft for this game, whether or not this run asked for them.
pub fn of(id: &str) -> Option<&'static Backend> {
    DRAFTS
        .iter()
        .find(|(game, _)| *game == id)
        .map(|(_, backend)| backend)
}

/// The mappings a bridge has to hold for a draft's game, at the sizes the
/// game's header gives them; empty for any other game.
pub fn pages_of(app_id: u32) -> Vec<(&'static str, usize)> {
    use assetto_corsa_evo::layout as evo;
    match app_id {
        assetto_corsa_evo::APP_ID => vec![evo::PHYSICS, evo::GRAPHICS, evo::STATIC],
        le_mans_ultimate::APP_ID => vec![le_mans_ultimate::layout::PAGE],
        iracing::APP_ID => vec![iracing::PAGE],
        automobilista2::APP_ID => vec![automobilista2::layout::PAGE],
        _ => Vec::new(),
    }
}

/// Whether this draft's game sends its telemetry to a port, so that there is
/// no mapping to hold and no bridge to start.
pub fn by_network(app_id: u32) -> bool {
    matches!(
        app_id,
        beamng::APP_ID | forza_horizon::APP_ID_5 | forza_horizon::APP_ID_4 | dirt_rally::APP_ID
    )
}

/// What the readers' own tests share.
#[cfg(test)]
pub mod testing {
    use super::Source;
    use crate::games::Reading;

    pub fn put(packet: &mut [u8], at: usize, value: f32) {
        packet[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    pub fn send(port: u16, packet: &[u8]) {
        std::net::UdpSocket::bind("127.0.0.1:0")
            .and_then(|game| game.send_to(packet, ("127.0.0.1", port)))
            .expect("sent on this machine");
    }

    /// Loopback delivery is not instant on a busy machine, so this waits —
    /// for a reading that answers `enough`, and a second at the longest.
    pub fn poll_until(game: &mut impl Source, enough: impl Fn(&Reading) -> bool) -> Reading {
        for _ in 0..200 {
            if let Some(reading) = game.poll().filter(&enough) {
                return reading;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        unreachable!("no such reading arrived");
    }

    /// A mapping under a name of this test's own, gone when the test is.
    ///
    /// **Never under a game's**: `/dev/shm` is shared with whatever else is
    /// running, and a page there is a game to every reader that looks.
    #[cfg(not(target_os = "windows"))]
    pub struct TempPage {
        name: String,
    }

    #[cfg(not(target_os = "windows"))]
    impl TempPage {
        pub fn new(label: &str, bytes: &[u8]) -> Self {
            let page = Self {
                name: format!("acpe-test-{}-{label}", std::process::id()),
            };
            std::fs::write(page.path(), bytes).expect("a page of this test's own");
            page
        }

        pub fn name(&self) -> &str {
            &self.name
        }

        fn path(&self) -> std::path::PathBuf {
            std::path::Path::new(crate::games::page::SHM_MEM_DIR).join(&self.name)
        }

        /// In place, as a game writes: whoever has it mapped sees it.
        pub fn write(&self, at: usize, bytes: &[u8]) {
            use std::os::unix::fs::FileExt;
            std::fs::OpenOptions::new()
                .write(true)
                .open(self.path())
                .and_then(|file| file.write_all_at(bytes, at as u64))
                .expect("written in place");
        }
    }

    #[cfg(not(target_os = "windows"))]
    impl Drop for TempPage {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.path());
        }
    }

    /// Whether anything is mapped under a game's own name, asked without the
    /// reader.
    #[cfg(not(target_os = "windows"))]
    pub fn on_this_machine(name: &str) -> bool {
        std::path::Path::new("/dev/shm").join(name).exists()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::registry::{GAMES, Support};

    /// Every draft is of a game the registry calls planned, and has the pages
    /// its bridge needs.
    #[test]
    fn a_draft_is_of_a_planned_game() {
        for (id, backend) in &DRAFTS {
            let game = GAMES.iter().find(|game| game.id == *id);
            assert!(
                game.is_some_and(|game| matches!(game.support, Support::Planned { .. })),
                "{id} is planned"
            );
            assert_eq!(
                pages_of(backend.app_id).is_empty(),
                by_network(backend.app_id),
                "{id} publishes pages or packets, and not both"
            );
            assert!(!backend.capabilities.in_game_panel, "{id} has no CSP");
        }
    }

    #[test]
    fn a_draft_is_found_by_its_own_name() {
        for (id, app_id) in [
            ("assetto_corsa_evo", 3_058_630),
            ("le_mans_ultimate", 2_399_420),
            ("iracing", 266_410),
            ("automobilista_2", 1_066_890),
            ("beamng_drive", 284_160),
            ("forza_horizon_5", 1_551_360),
            ("forza_horizon_4", 1_293_830),
            ("dirt_rally", 310_560),
        ] {
            assert_eq!(of(id).map(|draft| draft.app_id), Some(app_id), "{id}");
        }
        assert!(of("assetto_corsa").is_none(), "playable, and no draft");
    }

    /// By the names and sizes the games open: a section of another size is one
    /// they do not.
    #[test]
    fn a_bridge_is_told_the_pages_the_game_opens() {
        assert_eq!(
            pages_of(3_058_630),
            [
                ("acevo_pmf_physics", 800),
                ("acevo_pmf_graphics", 4900),
                ("acevo_pmf_static", 208)
            ]
        );
        assert_eq!(pages_of(2_399_420), [("LMU_Data", 324_820)]);
        assert_eq!(pages_of(266_410), [("IRSDKMemMapFileName", 1_191_936)]);
        assert_eq!(pages_of(1_066_890), [("$pcars2$", 20_700)]);
        assert_eq!(pages_of(244_210), [], "not a draft's to say");
    }

    /// Nothing has to be started for these and none can be asked, so none may
    /// be reported as unreachable.
    #[test]
    fn a_game_that_sends_is_always_reachable() {
        let senders: Vec<_> = DRAFTS
            .iter()
            .filter(|(_, draft)| by_network(draft.app_id))
            .collect();
        assert_eq!(senders.len(), 4);
        for (id, draft) in senders {
            assert!((draft.telemetry_is_reachable)(), "{id}");
        }
    }

    /// The answer is kept for the whole run, so each value is asked of a run
    /// of its own: this test, started again.
    #[test]
    fn only_a_one_switches_the_drafts_on() {
        const EXPECTED: &str = "ACPE_TEST_DRAFTS_EXPECTED";
        if let Ok(expected) = std::env::var(EXPECTED) {
            assert_eq!(enabled().to_string(), expected);
            return;
        }
        for (value, expected) in [(Some("1"), "true"), (Some("0"), "false"), (None, "false")] {
            let mut run =
                std::process::Command::new(std::env::current_exe().expect("this test binary"));
            run.args([
                "--exact",
                "games::drafts::tests::only_a_one_switches_the_drafts_on",
            ])
            .env(EXPECTED, expected)
            .env_remove(SWITCH);
            if let Some(value) = value {
                run.env(SWITCH, value);
            }
            let output = run.output().expect("it runs");
            let said = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success(), "{SWITCH}={value:?}: {said}");
            assert!(said.contains("1 passed"), "the test was found: {said}");
        }
    }
}
