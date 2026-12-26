//! Offsets into Automobilista 2's `SharedMemory`, version 14.
//!
//! Printed by the compiler from the header the game ships in
//! `Support/SharedMemory` (24 December 2026): all 59 and the page's size. Nothing in it is wider than four
//! bytes, so there is no packing to get wrong.

pub const PAGE: (&str, usize) = ("$pcars2$", 20_700);

/// The oldest version compared, and the first with the tread and ride height,
/// then with the aids' settings.
pub const OLDEST: u32 = 9;
pub const WITH_TREAD: u32 = 10;
pub const WITH_AIDS: u32 = 11;

pub const VERSION: usize = 0;
pub const GAME_STATE: usize = 8;
pub const SESSION_STATE: usize = 12;
pub const VIEWED: usize = 20;
/// How many of [`PARTICIPANTS`] are in use.
pub const NUM_PARTICIPANTS: usize = 24;
pub const PARTICIPANTS: usize = 28;
pub const MAX_PARTICIPANTS: usize = 64;

/// `ParticipantInfo`.
pub mod participant {
    pub const SIZE: usize = 100;
    /// A byte: whether anybody is in this place.
    pub const IS_ACTIVE: usize = 0;
    pub const NAME: usize = 1;
    pub const WORLD_POSITION: usize = 68;
    pub const LAP_DISTANCE: usize = 80;
    pub const RACE_POSITION: usize = 84;
    pub const LAPS_COMPLETED: usize = 88;
    pub const SECTOR: usize = 96;
}

pub const CAR_NAME: usize = 6_444;
pub const CAR_CLASS: usize = 6_508;
pub const LAPS_IN_EVENT: usize = 6_572;
pub const TRACK: usize = 6_576;
pub const TRACK_VARIATION: usize = 6_640;
pub const TRACK_LENGTH: usize = 6_704;
pub const NUM_SECTORS: usize = 6_708;
pub const LAP_INVALIDATED: usize = 6_712;
pub const BEST_LAP: usize = 6_716;
pub const LAST_LAP: usize = 6_720;
pub const CURRENT_TIME: usize = 6_724;
/// Seconds. The header says milliseconds: an hour and ten minutes read 4180.
pub const TIME_REMAINING: usize = 6_740;
/// Three floats, one per sector.
pub const CURRENT_SECTORS: usize = 6_752;
pub const PIT_MODE: usize = 6_808;
pub const CAR_FLAGS: usize = 6_816;
/// A fraction of [`FUEL_CAPACITY`].
pub const FUEL_LEVEL: usize = 6_840;
pub const FUEL_CAPACITY: usize = 6_844;
pub const SPEED: usize = 6_848;
pub const RPM: usize = 6_852;
pub const MAX_RPM: usize = 6_856;
pub const BRAKE: usize = 6_860;
pub const THROTTLE: usize = 6_864;
pub const CLUTCH: usize = 6_868;
pub const STEERING: usize = 6_872;
pub const GEAR: usize = 6_876;
pub const ABS_ACTIVE: usize = 6_888;
/// Three angles; the second is the heading, and the car faces **away** from
/// it: see [`facing_of`](super::reading).
pub const ORIENTATION: usize = 6_908;
pub const LOCAL_VELOCITY: usize = 6_920;
pub const LOCAL_ACCELERATION: usize = 6_956;
pub const TERRAIN: usize = 7_008;
pub const TYRE_WEAR: usize = 7_136;
pub const BRAKE_TEMP: usize = 7_184;
/// Kelvin.
pub const TYRE_CARCASS_TEMP: usize = 7_232;
pub const AIR_TEMP: usize = 7_292;
pub const TRACK_TEMP: usize = 7_296;
pub const SEQUENCE: usize = 7_320;
pub const SUSPENSION_TRAVEL: usize = 7_340;
/// Kilopascals. The header says PSI: it read 161.0 beside the game's own
/// 1.61 bar.
pub const TYRE_PRESSURE: usize = 7_372;
/// One of each for every one of [`PARTICIPANTS`], in their order.
pub mod everybody {
    pub const BEST_LAP: usize = 8_944;
    pub const LAST_LAP: usize = 9_200;
    pub const PIT_MODE: usize = 9_776;
    /// Metres a second.
    pub const SPEED: usize = 10_800;
    /// Sixty-four bytes each.
    pub const CLASS: usize = 15_152;
}
/// The rear's share, which the header does not say. A stock car published 0.39
/// at Interlagos while its front brakes took two thirds of the heat of every
/// stop.
pub const BRAKE_BIAS: usize = 19_380;
pub const TYRE_COMPOUND: usize = 19_388;

// Version 10.
/// Celsius, four wheels each, left then centre then right.
pub const TREAD_LEFT: usize = 20_584;
pub const TREAD_CENTRE: usize = 20_600;
pub const TREAD_RIGHT: usize = 20_616;
/// Centimetres.
pub const RIDE_HEIGHT: usize = 20_636;

// Version 11. −1 where the car has none.
pub const ABS_SETTING: usize = 20_660;
pub const TC_SETTING: usize = 20_664;
