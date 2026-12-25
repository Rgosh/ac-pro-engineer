//! Offsets into RaceRoom's `r3e_shared`, version 3.6.
//!
//! Printed by the compiler from Sector3's own `r3e.h` (25 December 2026). The
//! struct is packed, and a minor version only adds to the end of it, or to the
//! end of a driver: the page says where the drivers begin and how long one is.

pub const PAGE: (&str, usize) = ("$R3E", 44_024);

/// Another major version is another layout.
pub const MAJOR: i32 = 3;

pub const VERSION_MAJOR: usize = 0;
/// Where [`NUM_CARS`] is, and the drivers after it.
pub const DRIVERS_OFFSET: usize = 8;
pub const DRIVER_SIZE: usize = 12;
pub const GAME_MODE: usize = 16;
pub const PAUSED: usize = 20;
pub const IN_MENUS: usize = 24;
pub const IN_REPLAY: usize = 28;
pub const IN_GARAGE: usize = 36;

/// The driver's own car, doubles: metres, radians, metres a second.
pub mod player {
    /// Counts on 400 times a second of the game's own time.
    pub const TICKS: usize = 44;
    /// The same in seconds.
    pub const SECONDS: usize = 48;
    pub const POSITION: usize = 56;
    pub const LOCAL_VELOCITY: usize = 104;
    /// Pitch, yaw and roll.
    pub const ORIENTATION: usize = 176;
    /// ±1 is all the wheel can do; past it the wheel clips.
    pub const FORCE_FEEDBACK: usize = 328;
    pub const SUSPENSION: usize = 392;
    pub const CAMBER: usize = 456;
    pub const RIDE_HEIGHT: usize = 488;
}

pub const TRACK: usize = 600;
pub const LAYOUT: usize = 664;
pub const LAYOUT_LENGTH: usize = 736;
/// Where each of the three sectors begins, as a part of the lap.
pub const SECTOR_STARTS: usize = 740;
pub const SESSION: usize = 780;
/// 1 the garage, 2 the grid walk, 3 the formation lap, 4 the lights, 5 green,
/// 6 the chequered flag.
pub const PHASE: usize = 796;
pub const TOTAL_LAPS: usize = 812;
pub const TIME_REMAINING: usize = 820;
pub const IN_PIT_LANE: usize = 848;
pub const PLACE: usize = 988;
pub const COMPLETED_LAPS: usize = 1_028;
pub const LAP_VALID: usize = 1_032;
/// 1 and 2, and nought for the third.
pub const TRACK_SECTOR: usize = 1_036;
pub const LAP_FRACTION: usize = 1_044;
pub const BEST_LAP: usize = 1_068;
pub const LAST_LAP: usize = 1_084;
/// Three floats each.
pub const LAST_SECTORS: usize = 1_088;
pub const CURRENT_LAP: usize = 1_100;
pub const CURRENT_SECTORS: usize = 1_104;
/// −1000 where there is none.
pub const DELTA_TO_BEST: usize = 1_132;
/// The driver's own [`driver`] entry, as far as [`driver::SLOT`].
pub const VEHICLE: usize = 1_196;
pub const PLAYER_NAME: usize = 1_324;
/// Metres a second.
pub const SPEED: usize = 1_392;
/// Radians a second, both.
pub const ENGINE: usize = 1_396;
pub const ENGINE_MAX: usize = 1_400;
pub const GEAR: usize = 1_408;
/// Metres a second squared: to the left, up, and **back**.
pub const LOCAL_ACCELERATION: usize = 1_440;
pub const FUEL: usize = 1_456;
pub const FUEL_CAPACITY: usize = 1_460;
pub const FUEL_PER_LAP: usize = 1_464;
pub const THROTTLE: usize = 1_500;
pub const BRAKE: usize = 1_508;
pub const CLUTCH: usize = 1_516;
pub const STEERING: usize = 1_524;
/// 5 while it works.
pub const ABS_AID: usize = 1_536;
pub const TC_AID: usize = 1_540;
pub const PIT_LIMITER: usize = 1_572;
/// The part of it at the **rear**.
pub const BRAKE_BIAS: usize = 1_596;
pub const ABS_SETTING: usize = 1_616;
pub const TYRE_WEAR: usize = 1_680;
/// Kilopascals.
pub const TYRE_PRESSURE: usize = 1_712;
/// Six floats a wheel: left, centre and right of the tread, then the
/// temperature it works best at, and where it is cold and hot.
pub const TYRE_TEMP: usize = 1_744;
pub const TYRE_TEMP_SIZE: usize = 24;
pub const COMPOUND: usize = 1_848;
/// Four floats a wheel, the temperature first.
pub const BRAKE_TEMP: usize = 1_856;
pub const BRAKE_TEMP_SIZE: usize = 16;
pub const TC_SETTING: usize = 1_936;
pub const ENGINE_MAP: usize = 1_940;
pub const MATERIAL: usize = 1_952;
/// Newtons.
pub const TYRE_LOAD: usize = 1_968;
pub const NUM_CARS: usize = 2_008;

/// `r3e_driver_data`, from the start of one.
pub mod driver {
    pub const MOST: usize = 128;
    pub const SIZE: usize = 328;
    pub const NAME: usize = 0;
    pub const NUMBER: usize = 64;
    pub const CLASS: usize = 68;
    pub const MODEL: usize = 72;
    pub const SLOT: usize = 92;
    pub const PLACE: usize = 132;
    pub const CLASS_PLACE: usize = 136;
    pub const LAP_FRACTION: usize = 144;
    pub const POSITION: usize = 148;
    pub const COMPLETED_LAPS: usize = 164;
    pub const LAST_SECTORS: usize = 188;
    pub const BEST_SECTORS: usize = 200;
    pub const IN_PIT_LANE: usize = 224;
    pub const SPEED: usize = 252;
}
