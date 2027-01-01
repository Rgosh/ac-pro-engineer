//! Every game's world, turned into the program's.
//!
//! `Session::car_position_m` says what a reader has to hand over: x to the
//! east, y up, z to the south. A map is drawn straight from it, so a reader
//! that copies a world of the other hand draws every circuit in a mirror and
//! nothing else in the program is wrong enough to notice.

use ac_core::games::{Facing, registry};

/// The way the car points and its left, in every game that says.
///
/// Off a recording where there is one. Automobilista 2 gives a heading, so any
/// heading will do; Le Mans Ultimate's page is rFactor 2's car in another
/// place on a larger page, so rFactor 2's recorded car is put there.
fn facings() -> Vec<(&'static str, Option<Facing>)> {
    use ac_core::games::{
        assetto_corsa_competizione as acc, automobilista2 as ams2, le_mans_ultimate as lmu,
        rfactor2 as rf2,
    };

    let car = crate::rfactor2_tests::flying_telemetry();
    let mut lmu_page = vec![0u8; lmu::layout::PAGE.1];
    lmu_page[lmu::layout::TELEMETRY_VEHICLES..][..car.len()].copy_from_slice(&car);
    lmu_page[lmu::layout::PLAYER_HAS_VEHICLE] = 1;
    lmu_page[lmu::layout::ACTIVE_VEHICLES] = 1;
    lmu_page[lmu::layout::SCORING_INFO + rf2::layout::info::NUM_VEHICLES] = 1;
    let entry = lmu::layout::SCORING_VEHICLES;
    lmu_page[entry..entry + 4].copy_from_slice(&car[..4]);
    lmu_page[entry + rf2::layout::scoring_vehicle::IS_PLAYER] = 1;

    let mut ams2_page = vec![0u8; ams2::layout::PAGE.1];
    ams2_page[ams2::layout::VERSION] = 14;
    ams2_page[ams2::layout::ORIENTATION + 4..][..4].copy_from_slice(&(-2.36f32).to_le_bytes());

    vec![
        (
            acc::GAME_ID,
            crate::assetto_corsa_competizione_tests::recorded()
                .around
                .and_then(|around| around.facing),
        ),
        (rf2::GAME_ID, rf2::others::facing_of(&car)),
        (
            lmu::GAME_ID,
            lmu::reading::reading_of(&lmu_page)
                .and_then(|reading| reading.around)
                .and_then(|around| around.facing),
        ),
        (
            ac_core::games::assetto_corsa_evo::GAME_ID,
            crate::assetto_corsa_evo_tests::right()
                .around
                .and_then(|around| around.facing),
        ),
        (
            ac_core::games::raceroom::GAME_ID,
            crate::raceroom_tests::right()
                .around
                .and_then(|around| around.facing),
        ),
        (
            ams2::GAME_ID,
            ams2::reading::reading_of(&ams2_page)
                .and_then(|reading| reading.around)
                .and_then(|around| around.facing),
        ),
    ]
}

#[test]
fn left_is_where_a_map_has_it_in_every_game() {
    let facings = facings();
    for (game, facing) in &facings {
        assert!(facing.is_some(), "{game} says which way the car points");
        let Some(facing) = facing else { continue };
        let [fx, _, fz] = facing.forward;
        let [lx, _, lz] = facing.left;
        assert!(
            (lx - fz).abs() < 0.05 && (lz + fx).abs() < 0.05,
            "{game}: ahead is {:?} and left is {:?}, which is a circuit in a mirror",
            facing.forward,
            facing.left
        );
    }
    // A game that places the other cars says which side they are on, and has
    // to be on the list above.
    for game in registry::playable() {
        // iRacing has no place for anybody, and says itself who is alongside
        // and on which side: there is no world of its to turn.
        if game.id == ac_core::games::iracing::GAME_ID {
            continue;
        }
        let places_others = game
            .backend()
            .is_some_and(|backend| backend.capabilities.other_cars);
        assert!(
            !places_others || facings.iter().any(|(id, _)| *id == game.id),
            "{} is not checked",
            game.id
        );
    }
}
