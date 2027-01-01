//! Offsets into Assetto Corsa EVO's three pages, at the header's packing of 4.
//!
//! Computed from its declarations; the sub-structs came out at the sizes the
//! header itself asserts (256, 128 and 64), and the physics page at
//! Competizione's 800.

pub const PHYSICS: (&str, usize) = ("acevo_pmf_physics", 800);
pub const GRAPHICS: (&str, usize) = ("acevo_pmf_graphics", 4_900);
pub const STATIC: (&str, usize) = ("acevo_pmf_static", 208);

pub mod physics {
    pub const THROTTLE: usize = 4;
    pub const BRAKE: usize = 8;
    pub const FUEL: usize = 12;
    /// 0 reverse, 1 neutral.
    pub const GEAR: usize = 16;
    pub const RPM: usize = 20;
    pub const STEER: usize = 24;
    pub const SPEED_KMH: usize = 28;
    pub const ACC_G: usize = 44;
    pub const WHEEL_SLIP: usize = 56;
    pub const WHEEL_LOAD: usize = 72;
    pub const TYRE_PRESSURE: usize = 88;
    pub const TYRE_CORE_TEMP: usize = 152;
    pub const CAMBER: usize = 168;
    pub const SUSPENSION_TRAVEL: usize = 184;
    pub const TC: usize = 204;
    pub const TYRES_OUT: usize = 244;
    pub const PIT_LIMITER: usize = 248;
    pub const ABS: usize = 252;
    pub const RIDE_HEIGHT: usize = 268;
    pub const AIR_TEMP: usize = 288;
    pub const ROAD_TEMP: usize = 292;
    pub const BRAKE_TEMP: usize = 348;
    pub const CLUTCH: usize = 364;
    /// Metres in the world, three to a wheel.
    pub const CONTACT: usize = 420;
    pub const BRAKE_BIAS: usize = 564;
    pub const LOCAL_VELOCITY: usize = 568;
    pub const MAX_RPM: usize = 588;
    /// -1 is a locked wheel. Checked against the wheels' own speed on a
    /// recorded session: on an ordinary stop they agree within a hundredth.
    pub const SLIP_RATIO: usize = 640;
    pub const TC_IN_ACTION: usize = 672;
    pub const ABS_IN_ACTION: usize = 676;
    /// Metres of pad left, whatever the header says: 0.03 on a new one. The
    /// four after it are said to be the discs and are the same four numbers.
    pub const PAD: usize = 740;
}

pub mod graphics {
    /// 0 off, 1 replay, 2 live, 3 paused.
    pub const STATUS: usize = 4;
    /// Two `u64`s, matched against [`CAR_IDS`].
    pub const PLAYER_ID: usize = 24;
    pub const DELTA_MS: usize = 184;
    pub const CURRENT_LAP_MS: usize = 188;
    /// The first wheel's own part of the page.
    pub const TYRE: usize = 220;
    /// From one wheel's to the next.
    pub const TYRE_SIZE: usize = 256;
    /// The left edge of the tread, the middle and the right edge, seen from
    /// the driver's seat, on every wheel. **Not the inner edge first**, as the
    /// header has it: in a right-hander the first of the three warms on all
    /// four, and in a left-hander the last. The physics page has fields for
    /// the same and leaves them at nought.
    pub const TREAD: usize = TYRE + 24;
    pub const COMPOUND: usize = TYRE + 36;
    pub const POSITION_ON_LAP: usize = 1_244;
    pub const FUEL_PER_LAP: usize = 1_460;
    pub const TC_LEVEL: usize = 1_872;
    pub const TC_CUT: usize = 1_873;
    pub const ABS_LEVEL: usize = 1_874;
    pub const ENGINE_MAP: usize = 1_884;
    pub const COMPLETED_LAPS: usize = 2_384;
    /// The leader is 0.
    pub const PLACE: usize = 2_388;
    pub const CARS: usize = 2_392;
    pub const LAST_LAP_MS: usize = 2_396;
    pub const BEST_LAP_MS: usize = 2_400;
    /// What the session is doing, in words: `Waiting_For_Start`, `Session`,
    /// and `Start_...` for the grid and the lights of a race.
    pub const PHASE: usize = 2_476;
    pub const TIME_LEFT_MS: usize = 2_476 + 48;
    /// Nought outside a race.
    pub const TOTAL_LAPS: usize = 2_476 + 68;
    /// How many start lights are lit, and -1 from the first race on, for as
    /// long as the event is loaded: in the practice of an event begun again
    /// too.
    pub const START_LIGHTS: usize = 2_476 + 76;
    pub const DRIVER_NAME: usize = 3_020;
    pub const DRIVER_SURNAME: usize = 3_053;
    pub const CAR_MODEL: usize = 3_086;
    pub const IN_PIT_LANE: usize = 3_120;
    pub const VALID_LAP: usize = 3_121;
    pub const CAR_COORDINATES: usize = 3_124;
    pub const MAX_FUEL: usize = 3_928;
    pub const CAR_IDS: usize = 3_940;
    pub const MAX_CARS: usize = 60;
}

pub mod fixed {
    pub const SM_VERSION: usize = 0;
    pub const GAME_VERSION: usize = 15;
    pub const SESSION: usize = 32;
    /// "Practice", and still "Practice" in the qualifying and the race after
    /// it: this page is written once.
    pub const SESSION_NAME: usize = 36;
    pub const TRACK: usize = 136;
    pub const TRACK_CONFIG: usize = 169;
    pub const TRACK_LENGTH: usize = 204;
}
