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
}
