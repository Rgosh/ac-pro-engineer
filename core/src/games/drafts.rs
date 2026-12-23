//! Readers written before their game was here to read.
//!
//! The rule in `docs/plan-more-sims.md` stands: a layout is pinned to a
//! recording, and a game is playable when one says its reader is right. These
//! four were written ahead of that, from each game's published header, so that
//! the first drive in one is a check and not a beginning. Until then
//! [`registry`](super::registry) calls them planned and nothing offers them.
//!
//! `ACPE_DRAFT_GAMES=1` in the environment makes them playable for that run —
//! which is how the first drive is made, and `core/examples/game_probe.rs` is
//! what prints it.
//!
//! **A draft leaves this file for a `Support::Playable` entry** once
//! `tests_suite` holds its recording.

use super::registry::{Backend, Connect};
use super::{Source, assetto_corsa_evo, automobilista2, iracing, le_mans_ultimate};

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

static DRAFTS: [(super::GameId, Backend); 4] = [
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
        draft(
            le_mans_ultimate::CAPABILITIES,
            le_mans_ultimate::PROCESS_NAMES,
            le_mans_ultimate::APP_ID,
            le_mans_ultimate::telemetry_is_reachable,
            || Ok(Box::new(le_mans_ultimate::LeMansUltimate::connect()?) as Box<dyn Source + Send>),
        ),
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
            assert!(!pages_of(backend.app_id).is_empty(), "{id} has its pages");
            assert!(!backend.capabilities.in_game_panel, "{id} has no CSP");
        }
    }
}
