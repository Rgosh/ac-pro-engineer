//! One car out of LMU's page, through rFactor 2's conversion.

use super::layout::{self, vehicle as lmu};
use crate::games::Reading;
use crate::games::page::{f32_at, f64_at, i32_at, text_at, u8_at};
use crate::games::rfactor2::layout::{info, scoring_vehicle as sv, vehicle as vt};
use crate::games::rfactor2::others;
use crate::games::rfactor2::reading::{self as rf2, Snapshot};

/// A slot copied until two looks at it agree.
///
/// The page has no write counter, and the lock the game offers instead is a
/// Windows object nothing outside the prefix can take.
fn slot<const N: usize>(page: &[u8], at: usize) -> Option<[u8; N]> {
    let place = page.get(at..at + N)?;
    let mut copy: [u8; N] = place.try_into().ok()?;
    for _ in 0..4 {
        if copy == place {
            break;
        }
        copy.copy_from_slice(place);
    }
    Some(copy)
}

/// The player's car, or `None` where the game says there is none.
pub fn snapshot_of(page: &[u8]) -> Option<Snapshot> {
    if u8_at(page, layout::PLAYER_HAS_VEHICLE) == 0 {
        return None;
    }
    let index = u8_at(page, layout::PLAYER_INDEX) as usize;
    if index >= layout::MAX_VEHICLES {
        return None;
    }
    let telemetry: [u8; vt::SIZE] = slot(page, layout::TELEMETRY_VEHICLES + index * vt::SIZE)?;
    let info: [u8; info::SIZE] = slot(page, layout::SCORING_INFO)?;
    // Matched by the car's id: the two lists keep their own orders.
    let id = i32_at(&telemetry, vt::ID);
    let cars = i32_at(&info, info::NUM_VEHICLES).clamp(0, layout::MAX_VEHICLES as i32) as usize;
    let scoring = (0..cars).find_map(|n| {
        let at = layout::SCORING_VEHICLES + n * sv::SIZE;
        let theirs = i32_at(page, at + sv::ID) == id && u8_at(page, at + sv::IS_PLAYER) != 0;
        theirs.then(|| slot(page, at)).flatten()
    })?;
    Some(Snapshot {
        info,
        scoring,
        telemetry,
        // The page has a torque, and whether it is −1..1 or newton metres is
        // not written down. Read as the wrong one it is clipping for ever.
        force_feedback: 0.0,
    })
}

pub fn reading_of(page: &[u8]) -> Option<Reading> {
    let snapshot = snapshot_of(page)?;
    let t = &snapshot.telemetry;
    let mut reading = rf2::reading_of(&snapshot);

    let edge_temps = reading.capabilities.tyre_edge_temps;
    reading.capabilities = super::CAPABILITIES;
    reading.capabilities.tyre_edge_temps = edge_temps;

    let flag = |at: usize| u8_at(t, at) != 0;
    let acting = |at: usize| if flag(at) { 1.0 } else { 0.0 };
    reading.car.tc_level = u8_at(t, lmu::TC) as i32;
    reading.car.tc_in_action = acting(lmu::TC_ACTIVE);
    reading.car.abs_level = u8_at(t, lmu::ABS) as i32;
    // A Hypercar has none, and the game sets this on it whenever it brakes.
    if u8_at(t, lmu::ABS_SETTINGS) > 0 {
        reading.car.abs_in_action = acting(lmu::ABS_ACTIVE);
    }
    // The scoring's name is the entry's, "Cadillac Racing #2:EC": four cars of
    // one make, with a record book each.
    let model = text_at(t, lmu::MODEL, 30);
    if !model.is_empty() {
        reading.fixed.car_model = model;
    }
    let energy = f32_at(t, lmu::ENERGY_LEFT);
    reading.car.energy = (energy > 0.0 && energy <= 1.0).then_some(energy);
    // LMU's own byte is the engine being held back by anything: it is set at
    // the rev limit too, on the track, for a tenth of a second at 9 000 rpm.
    reading.car.pit_limiter |= reading.session.in_pit_lane && flag(lmu::LIMITER_ACTIVE);
    reading.car.reference_delta_s = f64_at(t, lmu::DELTA_BEST) as f32;
    reading.session.tc_cut = u8_at(t, lmu::TC_CUT) as i32;
    reading.session.engine_map = u8_at(t, lmu::MOTOR_MAP) as i32;
    reading.session.lap_is_valid &= !flag(lmu::LAP_INVALIDATED);
    // Read once and not until two looks agree: the lists are a quarter of a
    // megabyte, and a rival half a tick out is still where he is.
    let list = |at: usize| page.get(at..).unwrap_or_default();
    reading.around = Some(others::around_of(
        (
            list(layout::SCORING_VEHICLES),
            i32_at(&snapshot.info, info::NUM_VEHICLES),
        ),
        (
            list(layout::TELEMETRY_VEHICLES),
            u8_at(page, layout::ACTIVE_VEHICLES) as i32,
        ),
        t,
        others::Round::of(&snapshot.info),
    ));
    Some(reading)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::games::Status;

    /// The player second on one list and first on the other.
    pub fn a_page() -> Vec<u8> {
        let mut page = vec![0u8; layout::PAGE.1];
        // The telemetry's own three bytes: how many cars, which is the
        // player's, and whether there is one.
        page[128_464..128_467].copy_from_slice(&[2, 1, 1]);
        let car = layout::TELEMETRY_VEHICLES + vt::SIZE;
        page[car..car + 4].copy_from_slice(&42i32.to_le_bytes());
        page[car + vt::GEAR..][..4].copy_from_slice(&3i32.to_le_bytes());
        page[car + vt::FUEL..][..8].copy_from_slice(&61.5f64.to_le_bytes());
        page[car + lmu::TC] = 5;
        page[car + lmu::ABS_ACTIVE] = 1;
        page[car + lmu::ABS_SETTINGS] = 9;
        page[car + lmu::DELTA_BEST..][..8].copy_from_slice(&(-0.25f64).to_le_bytes());
        let info = layout::SCORING_INFO;
        page[info + info::NUM_VEHICLES..][..4].copy_from_slice(&2i32.to_le_bytes());
        page[info + info::IN_REALTIME] = 1;
        let scoring = layout::SCORING_VEHICLES;
        page[scoring..scoring + 4].copy_from_slice(&42i32.to_le_bytes());
        page[scoring + sv::IS_PLAYER] = 1;
        page[scoring + sv::COUNT_LAP_FLAG] = 2;
        page[scoring + sv::VEHICLE_CLASS..][..5].copy_from_slice(b"Hyper");
        page
    }

    #[test]
    fn the_player_is_read_with_what_lmu_adds() {
        let reading = reading_of(&a_page()).expect("a car");
        assert_eq!(reading.session.status, Status::Live);
        assert_eq!(reading.car.gear, 3);
        assert_eq!(reading.car.fuel_litres, 61.5);
        assert_eq!(reading.car.tc_level, 5);
        assert_eq!(reading.car.abs_in_action, 1.0);
        assert_eq!(reading.car.reference_delta_s, -0.25);
        assert_eq!(reading.fixed.car_class, "Hyper");
        assert!(reading.session.lap_is_valid);
        assert!(reading.capabilities.aids && reading.capabilities.lap_delta);
    }

    #[test]
    fn the_others_are_on_the_reading_and_the_driver_is_not() {
        let mut page = a_page();
        page[layout::ACTIVE_VEHICLES] = 2;
        page[layout::TELEMETRY_VEHICLES..][..4].copy_from_slice(&5i32.to_le_bytes());
        page[layout::TELEMETRY_VEHICLES + vt::POS..][..8].copy_from_slice(&7.5f64.to_le_bytes());
        let rival = layout::SCORING_VEHICLES + sv::SIZE;
        page[rival..rival + 4].copy_from_slice(&5i32.to_le_bytes());
        page[rival + sv::VEHICLE_CLASS..][..4].copy_from_slice(b"LMP3");
        let around = reading_of(&page).and_then(|r| r.around).expect("a list");
        assert_eq!(around.cars.len(), 1);
        assert_eq!(around.cars[0].class.as_str(), "LMP3");
        assert_eq!(around.cars[0].position_m, Some([7.5, 0.0, 0.0]));
    }

    #[test]
    fn a_lap_the_game_invalidated_is_not_valid() {
        let mut page = a_page();
        page[layout::TELEMETRY_VEHICLES + vt::SIZE + lmu::LAP_INVALIDATED] = 1;
        assert!(!reading_of(&page).expect("a car").session.lap_is_valid);
    }

    /// The bytes rFactor 2 leaves unused, each where LMU's header puts it.
    #[test]
    fn what_lmu_adds_is_each_its_own() {
        let mut page = a_page();
        // The page's second car.
        let car = 128_468 + 1888;
        for (at, value) in [(747, 1), (748, 1), (750, 2), (754, 3), (756, 4), (758, 5)] {
            page[car + at] = value;
        }
        page[layout::SCORING_VEHICLES + sv::IN_PITS] = 1;
        let r = reading_of(&page).expect("a car");
        assert_eq!((r.car.tc_level, r.car.abs_level), (2, 4));
        assert_eq!((r.session.tc_cut, r.session.engine_map), (3, 5));
        assert_eq!((r.car.tc_in_action, r.car.abs_in_action), (1.0, 1.0));
        assert!(r.car.pit_limiter);

        page[car + 746] = 0;
        page[car + 747] = 0;
        let r = reading_of(&page).expect("a car");
        assert_eq!((r.car.tc_in_action, r.car.abs_in_action), (0.0, 0.0));
    }

    /// As the Cadillac of the recording has it: no ABS, and its light on.
    #[test]
    fn a_car_with_no_abs_has_none_working_and_says_its_energy() {
        let mut page = a_page();
        let car = 128_468 + 1888;
        assert_eq!(reading_of(&page).expect("a car").car.energy, None);
        page[car + 757] = 0;
        page[car + 776..][..4].copy_from_slice(&0.964f32.to_le_bytes());
        page[car + 796..][..19].copy_from_slice(b"Cadillac V-Series.R");
        let r = reading_of(&page).expect("a car");
        assert_eq!((r.car.abs_in_action, r.car.energy), (0.0, Some(0.964)));
        assert_eq!(r.fixed.car_model, "Cadillac V-Series.R");
    }

    /// rFactor 2's byte is the limiter; LMU's is that or the rev limit, and is
    /// believed in the pit lane only.
    #[test]
    fn the_rev_limit_is_not_the_pit_limiter() {
        let limiter = |theirs: u8, lmus: u8, in_pits: u8| {
            let mut page = a_page();
            let car = layout::TELEMETRY_VEHICLES + vt::SIZE;
            page[car + vt::SPEED_LIMITER] = theirs;
            page[car + lmu::LIMITER_ACTIVE] = lmus;
            page[layout::SCORING_VEHICLES + sv::IN_PITS] = in_pits;
            reading_of(&page).expect("a car").car.pit_limiter
        };
        assert!(limiter(1, 0, 0) && limiter(1, 1, 0) && limiter(0, 1, 1));
        assert!(!limiter(0, 0, 1) && !limiter(0, 1, 0));
    }

    /// The scoring's own word stands: LMU's flag only ever takes a lap away.
    #[test]
    fn a_lap_the_scoring_does_not_count_is_not_valid() {
        let mut page = a_page();
        page[layout::SCORING_VEHICLES + sv::COUNT_LAP_FLAG] = 0;
        assert!(!reading_of(&page).expect("a car").session.lap_is_valid);
    }

    /// Under the AI the tread reads zero, and rFactor 2's conversion knows.
    #[test]
    fn the_treads_of_a_car_the_ai_drives_are_not_measured() {
        let mut page = a_page();
        let claims = |page: &[u8]| reading_of(page).expect("a car").capabilities;
        assert!(claims(&page).tyre_edge_temps);
        page[layout::SCORING_VEHICLES + sv::CONTROL] = 1;
        assert!(!claims(&page).tyre_edge_temps);
        assert!(claims(&page).aids, "and the rest still is");
    }

    /// Somebody else's entry first, and an entry with the player's number that
    /// is not the player's — a slot left behind by a driver who has gone.
    #[test]
    fn the_scoring_is_matched_by_number_and_by_player() {
        let mut page = a_page();
        let scoring = 1_632 + 560;
        let entry = page[scoring..scoring + sv::SIZE].to_vec();
        page[scoring + sv::PLACE] = 7;
        page[scoring + sv::SIZE..][..sv::SIZE].copy_from_slice(&entry);
        page[scoring + sv::SIZE + sv::PLACE] = 9;
        let place = |page: &[u8]| reading_of(page).map(|r| r.session.position);

        assert_eq!(place(&page), Some(7));
        page[scoring + sv::IS_PLAYER] = 0;
        assert_eq!(place(&page), Some(9), "its number, and not the player");
        page[scoring + sv::IS_PLAYER] = 1;
        page[scoring + sv::ID] = 1;
        assert_eq!(place(&page), Some(9), "a player, and not this car");
        page[layout::SCORING_INFO + info::NUM_VEHICLES] = 1;
        assert_eq!(place(&page), None, "past the end of the list");
    }

    #[test]
    fn the_last_car_is_a_car_and_the_one_after_is_not() {
        let mut page = a_page();
        let car = layout::TELEMETRY_VEHICLES;
        page.copy_within(car + vt::SIZE..car + 2 * vt::SIZE, car + 103 * vt::SIZE);
        page[layout::PLAYER_INDEX] = 103;
        assert_eq!(reading_of(&page).expect("a car").car.gear, 3);
        // Room after the page, so that it is the index that is refused.
        page.resize(layout::PAGE.1 + vt::SIZE, 0);
        page.copy_within(car + vt::SIZE..car + 2 * vt::SIZE, car + 104 * vt::SIZE);
        page[layout::PLAYER_INDEX] = 104;
        assert!(reading_of(&page).is_none());
    }

    #[test]
    fn no_car_and_a_short_page_are_no_reading() {
        let mut page = a_page();
        assert!(reading_of(&page[..4096]).is_none());
        page[layout::PLAYER_HAS_VEHICLE] = 0;
        assert!(reading_of(&page).is_none());
    }

    /// The page ends where its last car does, so the pieces add up.
    #[test]
    fn the_cars_fill_the_page_exactly() {
        // The struct is a multiple of eight, for the pointers inside it.
        const PADDING: usize = 4;
        assert_eq!(
            layout::TELEMETRY_VEHICLES + layout::MAX_VEHICLES * vt::SIZE,
            layout::PAGE.1 - PADDING
        );
    }
}
