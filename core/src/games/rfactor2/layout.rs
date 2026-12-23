//! Where everything is in rFactor 2's shared memory, and how big it is.
//!
//! The pages are written by TheIronWolf's rF2 Shared Memory Map Plugin
//! (3.7.15.1), not by the game: rFactor 2 publishes nothing by itself. The
//! plugin copies the game's own `InternalsPlugin.hpp` structs into nine named
//! mappings, `$rFactor2SMMP_<Name>$`, each led by an eight-byte version block.
//!
//! **Every offset below was printed by the compiler, not counted by hand.**
//! The plugin's `rF2State.h` was compiled with MinGW for x86-64 Windows — the
//! ABI the plugin itself is built for — and `offsetof` asked for each field;
//! then each was checked against what a live session on 7 December wrote
//! (Corvette C6 at Monza, `tests_suite/fixtures/rfactor2/`). Packing is 4
//! throughout, which is why doubles sit at offsets that are not multiples of
//! eight and why nothing here can be a `#[repr(C)]` struct without
//! re-declaring the packing of every member.
//!
//! Offsets are **from the start of the struct**; the mapping adds
//! [`VERSION_BLOCK`] in front of it.

/// `mVersionUpdateBegin` and `mVersionUpdateEnd`, two `u32`s ahead of every
/// struct. The plugin increments the first, writes, then increments the
/// second; a read between the two sees them differ.
pub const VERSION_BLOCK: usize = 8;

/// The mappings, with their version blocks — the sizes the plugin's own log
/// prints, and the sizes a bridge has to create them at. A section eight
/// bytes short is opened by nobody: the plugin gives up after its first log
/// line and says nothing more.
pub mod pages {
    pub const TELEMETRY: (&str, usize) = ("$rFactor2SMMP_Telemetry$", 241_680);
    pub const SCORING: (&str, usize) = ("$rFactor2SMMP_Scoring$", 75_312);
    pub const RULES: (&str, usize) = ("$rFactor2SMMP_Rules$", 45_272);
    pub const MULTI_RULES: (&str, usize) = ("$rFactor2SMMP_MultiRules$", 39_792);
    pub const FORCE_FEEDBACK: (&str, usize) = ("$rFactor2SMMP_ForceFeedback$", 16);
    pub const GRAPHICS: (&str, usize) = ("$rFactor2SMMP_Graphics$", 272);
    pub const PIT_INFO: (&str, usize) = ("$rFactor2SMMP_PitInfo$", 340);
    pub const WEATHER: (&str, usize) = ("$rFactor2SMMP_Weather$", 632);
    pub const EXTENDED: (&str, usize) = ("$rFactor2SMMP_Extended$", 10_152);

    /// All nine. The plugin opens every one of them at startup and stops at
    /// the first it cannot, so a bridge serving only the two this reader uses
    /// would publish nothing at all.
    pub const ALL: [(&str, usize); 9] = [
        TELEMETRY,
        SCORING,
        RULES,
        MULTI_RULES,
        FORCE_FEEDBACK,
        GRAPHICS,
        PIT_INFO,
        WEATHER,
        EXTENDED,
    ];
}

/// The most cars either page holds.
pub const MAX_VEHICLES: usize = 128;

/// `rF2Telemetry`: a header, then one [`vehicle`] per car.
pub mod telemetry {
    pub const NUM_VEHICLES: usize = 4;
    pub const VEHICLES: usize = 8;
}

/// `rF2VehicleTelemetry`, 1888 bytes — the car this reader is about.
pub mod vehicle {
    pub const SIZE: usize = 1888;

    pub const ID: usize = 0;
    pub const ELAPSED_TIME: usize = 12;
    pub const LAP_START_ET: usize = 24;
    pub const VEHICLE_NAME: usize = 32;
    pub const POS: usize = 160;
    pub const LOCAL_VEL: usize = 184;
    pub const LOCAL_ACCEL: usize = 208;
    /// Three rows of three doubles that turn the car's axes into the world's:
    /// world x is row 0 against the local vector, and so on. So its *columns*
    /// are the car's own axes seen from the world — left, up, backwards.
    pub const ORIENTATION: usize = 232;
    pub const GEAR: usize = 352;
    pub const ENGINE_RPM: usize = 356;
    pub const FILTERED_THROTTLE: usize = 420;
    pub const FILTERED_BRAKE: usize = 428;
    pub const FILTERED_STEERING: usize = 436;
    pub const FILTERED_CLUTCH: usize = 444;
    pub const FRONT_RIDE_HEIGHT: usize = 484;
    pub const REAR_RIDE_HEIGHT: usize = 492;
    pub const FUEL: usize = 524;
    pub const ENGINE_MAX_RPM: usize = 532;
    pub const SPEED_LIMITER: usize = 604;
    pub const FUEL_CAPACITY: usize = 608;
    pub const FRONT_TIRE_COMPOUND_NAME: usize = 620;
    pub const REAR_BRAKE_BIAS: usize = 664;
    pub const WHEELS: usize = 848;
}

/// `rF2Wheel`, 260 bytes, four of them at [`vehicle::WHEELS`] in the order
/// front left, front right, rear left, rear right — the same as [`FL`]..[`RR`].
///
/// [`FL`]: crate::games::reading::FL
/// [`RR`]: crate::games::reading::RR
pub mod wheel {
    pub const SIZE: usize = 260;

    pub const SUSPENSION_DEFLECTION: usize = 0;
    /// Kelvin, whatever the header's comment says — 778 under braking is a
    /// hot brake in Kelvin and an impossible one in Celsius for a road car.
    pub const BRAKE_TEMP: usize = 24;
    pub const LATERAL_PATCH_VEL: usize = 48;
    pub const LONGITUDINAL_PATCH_VEL: usize = 56;
    pub const LATERAL_GROUND_VEL: usize = 64;
    pub const LONGITUDINAL_GROUND_VEL: usize = 72;
    pub const CAMBER: usize = 80;
    pub const TIRE_LOAD: usize = 104;
    /// kPa.
    pub const PRESSURE: usize = 120;
    /// Three doubles, Kelvin, **left, centre, right as seen from the
    /// driver's seat** — not inner, middle, outer. Which end is inner depends
    /// on the side of the car; see `reading::tread_of`.
    pub const TEMPERATURE: usize = 128;
    /// 1.0 is a new tyre, and it falls.
    pub const WEAR: usize = 152;
    /// 0 dry, 1 wet, 2 grass, 3 dirt, 4 gravel, 5 kerb, 6 special.
    pub const SURFACE_TYPE: usize = 176;
    /// Kelvin.
    pub const TIRE_CARCASS_TEMPERATURE: usize = 204;
}

/// `rF2Scoring`: a header, the session, then one [`scoring_vehicle`] per car.
pub mod scoring {
    pub const INFO: usize = 4;
    pub const VEHICLES: usize = 552;
}

/// `rF2ScoringInfo`, 548 bytes.
pub mod info {
    pub const SIZE: usize = 548;

    pub const TRACK_NAME: usize = 0;
    /// 0 test day, 1–4 practice, 5–8 qualifying, 9 warm-up, 10–13 race.
    pub const SESSION: usize = 64;
    pub const CURRENT_ET: usize = 68;
    pub const END_ET: usize = 76;
    pub const MAX_LAPS: usize = 84;
    pub const LAP_DIST: usize = 88;
    pub const NUM_VEHICLES: usize = 104;
    /// 9 is paused.
    pub const GAME_PHASE: usize = 108;
    /// Zero at the monitor, in the garage menus; one in the car.
    pub const IN_REALTIME: usize = 115;
    pub const AMBIENT_TEMP: usize = 228;
    pub const TRACK_TEMP: usize = 236;
    /// Three doubles, metres a second.
    pub const WIND: usize = 244;
}

/// `rF2VehicleScoring`, 584 bytes.
pub mod scoring_vehicle {
    pub const SIZE: usize = 584;

    pub const ID: usize = 0;
    pub const DRIVER_NAME: usize = 4;
    pub const VEHICLE_NAME: usize = 36;
    pub const TOTAL_LAPS: usize = 100;
    /// **0 is the third sector**, 1 the first, 2 the second.
    pub const SECTOR: usize = 102;
    pub const LAP_DIST: usize = 104;
    pub const BEST_LAP_TIME: usize = 144;
    pub const LAST_LAP_TIME: usize = 168;
    pub const CUR_SECTOR1: usize = 176;
    pub const CUR_SECTOR2: usize = 184;
    pub const LAST_SECTOR2: usize = 160;
    pub const IS_PLAYER: usize = 196;
    /// 0 the local player, 1 the AI, 2 a remote driver, 3 a replay.
    pub const CONTROL: usize = 197;
    pub const IN_PITS: usize = 198;
    pub const PLACE: usize = 199;
    /// 32 characters: `GT3`, `GTE`, `LMP2`, or whatever the mod calls it.
    pub const VEHICLE_CLASS: usize = 200;
    /// 0 the lap does not count, 1 it counts but not its time, 2 both.
    pub const COUNT_LAP_FLAG: usize = 506;
}
