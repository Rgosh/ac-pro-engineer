//! Where LMU's one page keeps the structs it shares with rFactor 2.
//!
//! Computed from the header's declarations at its packing of 4. The structs
//! themselves are `rfactor2::layout`'s: 1888 bytes of telemetry, 584 of
//! scoring, 548 of session, 260 a wheel, in both games.

/// The mapping and its size: the events, the paths, the scoring and the
/// telemetry, one after another.
pub const PAGE: (&str, usize) = ("LMU_Data", 324_820);

pub const MAX_VEHICLES: usize = 104;

pub const SCORING_INFO: usize = 1_632;
pub const SCORING_VEHICLES: usize = SCORING_INFO + 560;

pub const TELEMETRY: usize = 128_464;
/// How many of [`TELEMETRY_VEHICLES`] are in use, a byte: the header's
/// `activeVehicles`, ahead of the player's index.
pub const ACTIVE_VEHICLES: usize = TELEMETRY;
/// The player's place in [`TELEMETRY_VEHICLES`], a byte.
pub const PLAYER_INDEX: usize = TELEMETRY + 1;
pub const PLAYER_HAS_VEHICLE: usize = TELEMETRY + 2;
pub const TELEMETRY_VEHICLES: usize = TELEMETRY + 4;

/// What LMU keeps in the part of the car's struct rFactor 2 leaves unused.
pub mod vehicle {
    /// A double, seconds.
    pub const DELTA_BEST: usize = 696;
    pub const LAP_INVALIDATED: usize = 745;
    pub const ABS_ACTIVE: usize = 746;
    pub const TC_ACTIVE: usize = 747;
    pub const LIMITER_ACTIVE: usize = 748;
    pub const TC: usize = 750;
    pub const TC_CUT: usize = 754;
    pub const ABS: usize = 756;
    pub const MOTOR_MAP: usize = 758;
}
