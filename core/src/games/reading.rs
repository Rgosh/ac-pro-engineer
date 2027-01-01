//! One tick of a car on a track, in the shape the rest of the program works in.
//!
//! This is the boundary the folder-per-game layout was drawn for. Before it,
//! [`Source`](super::Source) said *whether* a game was running and the telemetry
//! came out beside it, through `physics()`, `graphics()` and `stat()` returning
//! Assetto Corsa's own three shared-memory pages. The engineer, the analyser and
//! five screens read AC's memory layout directly, which made the folder real as
//! a folder and nothing more: a second game meant either a second engineer or a
//! set of `if`s through the middle of the first one.
//!
//! So the game hands over a [`Reading`] and nothing above here knows what a
//! `SPageFilePhysics` is. Three rules the conversion has to keep, because each
//! is a bug this project has already shipped or nearly shipped:
//!
//! * **Units live in the name.** `air_temp_c`, `tyre_pressure_psi`,
//!   `session_time_left_ms`. A game that publishes bar converts on the way in.
//! * **Conventions are stated, not inherited.** [`Car::gear`] is −1 for reverse
//!   because that is what a human means, not because a simulator numbered it
//!   that way; AC's 0-is-reverse is translated at the boundary, once.
//! * **"Not measured" is not zero.** A field a game does not publish is left at
//!   its default *and declared absent* in [`Capabilities`](super::Capabilities).
//!   Nothing here can express the difference on its own — that is what the
//!   capability flags are for, and why they have to be consulted.

use super::Capabilities;
use super::around::Around;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display, Formatter};

/// Index of the front-left wheel in every `[f32; 4]` below.
pub const FL: usize = 0;
/// Index of the front-right wheel.
pub const FR: usize = 1;
/// Index of the rear-left wheel.
pub const RL: usize = 2;
/// Index of the rear-right wheel.
pub const RR: usize = 3;

/// Index of the world X axis, which grows to the east, in
/// [`Session::car_position_m`].
pub const COORD_X: usize = 0;
/// Index of the world Y axis — altitude — in [`Session::car_position_m`].
///
/// A track map wants the ground plane, so it plots [`COORD_X`] against
/// [`COORD_Z`] and leaves this one alone. Reading altitude as a ground
/// coordinate is precisely what an early misread of ACC's layout did.
pub const COORD_Y: usize = 1;
/// Index of the world Z axis, which grows to the **south**, in
/// [`Session::car_position_m`].
pub const COORD_Z: usize = 2;

/// A short name carried by value.
///
/// The obvious type here is `String`, and it is the wrong one: a reading is
/// pushed into a buffer thousands of entries long, once per tick, so a word
/// like "semislick" would be a heap allocation per frame per lap. Long names
/// are truncated rather than refused — this is a label on a screen, and a
/// compound whose name does not fit is still better than none.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name {
    bytes: [u8; Self::CAPACITY],
    len: u8,
}

impl Name {
    /// Bytes, not characters. Enough for every tyre compound AC ships.
    pub const CAPACITY: usize = 32;

    pub fn new(text: &str) -> Self {
        // Truncated on a character boundary: cutting a multi-byte character in
        // half would make `as_str` unable to return the prefix at all.
        let mut end = text.len().min(Self::CAPACITY);
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }

        let mut bytes = [0u8; Self::CAPACITY];
        bytes[..end].copy_from_slice(&text.as_bytes()[..end]);
        Self {
            bytes,
            len: end as u8,
        }
    }

    pub fn as_str(&self) -> &str {
        // Only ever filled from a `&str` cut on a boundary, so this cannot fail.
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// **On the wire it is the word, not the buffer.** A `Name` is thirty-two
/// bytes and a length, and a derived `Serialize` would put a thirty-three
/// element array of numbers in the JSON — unreadable to the fifty lines of
/// Python this format exists to be readable by, and four times the size. It
/// travels as `"semislick"` and arrives through the same constructor a game's
/// reader uses, so a name too long for the buffer is truncated on the way in
/// exactly as it would have been on the machine that read it.
impl Serialize for Name {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Ok(Self::new(&text))
    }
}

impl Default for Name {
    fn default() -> Self {
        Self {
            bytes: [0u8; Self::CAPACITY],
            len: 0,
        }
    }
}

impl Display for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Debug for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self.as_str(), f)
    }
}

impl From<&str> for Name {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

/// Whether the game is actually driving a car right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Status {
    /// In the menus, or nothing published yet.
    #[default]
    Off,
    Replay,
    Live,
    Paused,
}

impl Status {
    /// Anything other than sitting in the menus.
    ///
    /// The check this replaces was `gfx.status != 0`, which is the same
    /// question asked in the shape of whichever simulator answered it.
    pub fn is_on_track(self) -> bool {
        self != Status::Off
    }
}

/// What kind of session is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SessionKind {
    #[default]
    Unknown,
    Booking,
    Practice,
    Qualifying,
    Race,
    Hotlap,
    TimeAttack,
    Drift,
    Drag,
    /// A stint driven to a clock, which Competizione has and Assetto Corsa
    /// does not.
    HotStint,
    /// Competizione's one-car qualifying shootout.
    Superpole,
}

impl SessionKind {
    /// The name to print. English; the interface translates it.
    pub fn label(self) -> &'static str {
        match self {
            SessionKind::Unknown => "Unknown",
            SessionKind::Booking => "Booking",
            SessionKind::Practice => "Practice",
            SessionKind::Qualifying => "Qualifying",
            SessionKind::Race => "Race",
            SessionKind::Hotlap => "Hotlap",
            SessionKind::TimeAttack => "Time Attack",
            SessionKind::Drift => "Drift",
            SessionKind::Drag => "Drag",
            SessionKind::HotStint => "Hot Stint",
            SessionKind::Superpole => "Superpole",
        }
    }

    /// Practice, qualifying, booking — a session with no finish to fuel for.
    ///
    /// The fuel calculator invents a five-lap run for these, because a
    /// practice session has no lap count and its clock says nothing about how
    /// long the driver intends to stay out. Competizione's superpole is a
    /// qualifying format and belongs with them; its hot stint runs to a clock
    /// and does not.
    pub fn has_no_finish(self) -> bool {
        matches!(
            self,
            SessionKind::Unknown
                | SessionKind::Booking
                | SessionKind::Practice
                | SessionKind::Qualifying
                | SessionKind::Superpole
        )
    }
}

/// What the car is doing this instant.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Car {
    pub speed_kmh: f32,
    pub rpm: i32,
    /// −1 reverse, 0 neutral, 1 first, and up.
    ///
    /// AC numbers reverse 0 and neutral 1; that is translated on the way in, so
    /// nothing above here has to subtract one and every place that forgot to is
    /// a place that printed the wrong gear.
    pub gear: i32,
    /// 0..1.
    pub throttle: f32,
    /// 0..1.
    pub brake: f32,
    /// 0..1.
    pub clutch: f32,
    /// Radians, signed; negative is left on AC's convention.
    pub steer_angle: f32,
    pub fuel_litres: f32,
    /// What is left of the energy a hybrid prototype may use before its next
    /// stop, 0..1. `None` for a car with no such rule. It usually runs out
    /// before the tank does, and it ends a stint in the same way.
    #[serde(default)]
    pub energy: Option<f32>,

    /// `[lateral, vertical, longitudinal]`, in g. **Positive is to the left**,
    /// upwards and forwards: a right-hander reads negative in every game, and
    /// was measured so in Assetto Corsa EVO, Automobilista 2 and iRacing.
    pub acc_g: [f32; 3],

    pub wheel_slip: [f32; 4],
    /// How fast each tyre's surface turns against how fast the car goes: 1 is
    /// rolling, 0 is a locked wheel, above 1 is one spinning under power.
    ///
    /// `None` where the reader has no wheel speeds. **`wheel_slip` cannot stand
    /// in for it everywhere:** Assetto Corsa's is the slip against the most the
    /// tyre can hold, which passes 0.2 on every ordinary stop, on all four.
    #[serde(default)]
    pub wheel_turning: Option<[f32; 4]>,
    pub wheel_load: [f32; 4],
    pub tyre_pressure_psi: [f32; 4],
    /// Percent of tread left: **100 is a new tyre and it counts down.**
    ///
    /// A game that publishes wear the other way round inverts it here rather
    /// than teaching the engineer a second convention — four tyres reported as
    /// worn out when they were new is a verdict this project has shipped.
    pub tyre_wear: [f32; 4],
    pub tyre_core_temp_c: [f32; 4],
    /// Surface temperature across the tread. A game that publishes only the
    /// middle leaves the other two at zero and says so through
    /// [`Capabilities::tyre_edge_temps`](super::Capabilities::tyre_edge_temps);
    /// the camber advice is built entirely on inner minus outer and must not
    /// run on a guess.
    pub tyre_temp_inner_c: [f32; 4],
    pub tyre_temp_middle_c: [f32; 4],
    pub tyre_temp_outer_c: [f32; 4],
    pub brake_temp_c: [f32; 4],
    /// Brake pad thickness left, in millimetres, per wheel.
    ///
    /// Gated on
    /// [`Capabilities::brake_wear`](super::Capabilities::brake_wear): a game
    /// that does not publish it leaves zero here, and zero millimetres of pad
    /// is not "unknown", it is "you are braking on the backing plate".
    pub brake_pad_mm: [f32; 4],
    /// Brake disc thickness left, in millimetres, per wheel. Same gate.
    pub brake_disc_mm: [f32; 4],
    /// Camber, on one scale for all four wheels: below nought the top of the
    /// tyre leans in towards the car. A game that mirrors the two sides is put
    /// right by its reader, with [`leaning_in`].
    pub camber_rad: [f32; 4],
    pub suspension_travel: [f32; 4],
    /// Front and rear, in metres.
    pub ride_height_m: [f32; 2],

    pub brake_bias: f32,
    pub air_temp_c: f32,
    pub road_temp_c: f32,

    /// Traction control and ABS: the level the car is set to, and how hard the
    /// system is working this instant.
    pub tc: f32,
    pub tc_level: i32,
    pub tc_in_action: f32,
    pub abs: f32,
    pub abs_level: i32,
    pub abs_in_action: f32,

    /// How much of the bodywork has been hit, in five zones.
    ///
    /// **Front, rear, left, right and centre**, and the number is the game's
    /// own damage figure rather than a percentage of anything — zero is
    /// undamaged and it climbs. Both simulators publish it in the same five
    /// slots, and until now neither carried it past the reader: a screen that
    /// tells a driver everything about the tyres and nothing about the car
    /// they have just put into a wall is missing the thing they noticed.
    ///
    /// Gated on [`Capabilities::damage`](super::Capabilities::damage), because
    /// a game with damage switched off publishes five zeros and five zeros is
    /// "no damage", not "not measured" — and those are the same four bytes.
    pub damage: [f32; 5],
    /// How many wheels are off the track, where the game counts them.
    pub tyres_off_track: i32,
    /// The car's velocity in its own axes, metres a second: sideways, up and
    /// forwards. **The angle between the last and the first is a drift
    /// angle** — the one number drifting is judged on, and the reason this is
    /// carried past the reader at all. Both games publish it; a reading from
    /// before it was carried has zeros, which read as a car standing still.
    #[serde(default)]
    pub local_velocity_ms: [f32; 3],

    /// The game's own delta to its reference lap, in seconds.
    pub reference_delta_s: f32,
    /// Force feedback output, 0..1. Above 1 the wheel is clipping.
    pub force_feedback: f32,
    pub pit_limiter: bool,
}

impl Car {
    /// Whether the game says how hot the tyres are inside. RaceRoom gives the
    /// tread alone, and a screen with a column for the core has to leave it
    /// out rather than draw four tyres at nought degrees.
    pub fn gives_core(&self) -> bool {
        self.tyre_core_temp_c.iter().any(|&core| core != 0.0)
    }

    /// The temperature of one tyre, to put on a screen.
    ///
    /// The mean of the three tread readings where a game measures the tread,
    /// and **the core temperature where it does not** — which is the whole
    /// difference between the two games this build reads. Competizione
    /// publishes only the core, so every screen that averaged the tread showed
    /// four tyres at 0 °C: a number that is not merely missing but wrong, and
    /// wrong in the direction of "your tyres are stone cold".
    ///
    /// The two are not the same quantity and the fallback does not pretend
    /// they are — it is a reading of the same tyre, taken a few millimetres
    /// further in. That is why this is for *drawing* only. Every rule that
    /// rests on tread temperature is gated on
    /// [`Capabilities::tyre_edge_temps`](super::Capabilities::tyre_edge_temps)
    /// and stays silent, because inner minus outer has no substitute at all.
    ///
    /// Zero for an index past the fourth wheel rather than a panic: this is
    /// called from draw code, and a wrong number on a screen beats taking the
    /// application down mid-session.
    pub fn avg_tyre_temp_c(&self, wheel: usize) -> f32 {
        if wheel >= 4 {
            return 0.0;
        }
        let tread = self.tyre_temp_inner_c[wheel]
            + self.tyre_temp_middle_c[wheel]
            + self.tyre_temp_outer_c[wheel];
        if tread == 0.0 {
            // Three readings of exactly zero is a game that does not publish
            // them: a tyre at absolute freezing on all three points across the
            // tread, to the last bit of a float, does not otherwise happen.
            self.tyre_core_temp_c[wheel]
        } else {
            tread / 3.0
        }
    }

    /// This wheel's share of the load on all four, 0..1.
    pub fn tyre_load_ratio(&self, wheel: usize) -> f32 {
        if wheel < 4 {
            let total = self.wheel_load.iter().sum::<f32>();
            if total > 1.0 {
                self.wheel_load[wheel] / total
            } else {
                0.0
            }
        } else {
            0.0
        }
    }
}

/// Where that car is in the session, and how the session stands.
///
/// Copied into a per-lap buffer once a tick, so everything here is by value —
/// see [`Name`] for why the tyre compound is not a `String`.
// `Default` by hand rather than derived: one field's default is not zero, and
// a derive cannot say so. See `lap_is_valid`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub status: Status,
    pub kind: SessionKind,

    pub completed_laps: i32,
    /// Total laps in a lap-limited race, 0 when the session is timed.
    pub total_laps: i32,
    pub position: i32,

    pub current_lap_ms: i32,
    pub last_lap_ms: i32,
    pub best_lap_ms: i32,
    pub session_time_left_ms: f32,

    pub current_sector: i32,
    /// The sector just finished, in milliseconds.
    pub last_sector_ms: i32,

    /// Where the car is around the lap, 0..1.
    pub track_position: f32,
    /// Metres covered since the session started.
    pub distance_travelled_m: f32,
    /// World position, `[x, y, z]` in metres: **x to the east, y up, z to the
    /// south**, whatever the game's own axes are.
    ///
    /// A map draws x across and z down, so only a world of this hand is drawn
    /// the way the circuit lies. For a car looking along `f`, left is
    /// `[f.z, _, -f.x]`. A reader of a game whose z grows to the north turns
    /// it, here and in everything else that is a place or a direction:
    /// [`OtherCar::position_m`](super::OtherCar::position_m), both vectors of
    /// [`Facing`](super::Facing) and what it reads of the circuit's files.
    /// rFactor 2's was copied as it came, and every one of its maps was the
    /// circuit in a mirror.
    pub car_position_m: [f32; 3],

    /// 0..1. Below 1 the track is green, dirty or wet.
    pub surface_grip: f32,
    pub wind_speed_kmh: f32,
    pub wind_direction_deg: f32,

    /// The game's own measured burn, litres per lap. Zero until it has a
    /// completed lap to measure, which is why the fuel advice is gated on it.
    pub fuel_per_lap: f32,
    pub compound: Name,

    pub in_pit_lane: bool,
    /// The car's dash settings, where the game publishes them.
    pub tc_cut: i32,
    pub engine_map: i32,

    /// Whether the lap being driven still counts.
    ///
    /// **True by default, and that is a statement about this program rather
    /// than about the lap**: Assetto Corsa never says, so nothing there
    /// contradicts a lap being valid. Gated on
    /// [`Capabilities::lap_validity`](super::Capabilities::lap_validity),
    /// which is what tells the difference between "the game says it counts"
    /// and "no game said otherwise".
    pub lap_is_valid: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            status: Status::default(),
            kind: SessionKind::default(),
            completed_laps: 0,
            total_laps: 0,
            position: 0,
            current_lap_ms: 0,
            last_lap_ms: 0,
            best_lap_ms: 0,
            session_time_left_ms: 0.0,
            current_sector: 0,
            last_sector_ms: 0,
            track_position: 0.0,
            distance_travelled_m: 0.0,
            car_position_m: [0.0; 3],
            surface_grip: 0.0,
            wind_speed_kmh: 0.0,
            wind_direction_deg: 0.0,
            fuel_per_lap: 0.0,
            compound: Name::default(),
            in_pit_lane: false,
            tc_cut: 0,
            engine_map: 0,
            // The one field whose default is not zero. A lap nobody has
            // called invalid is valid, which is how every lap this program
            // has ever recorded was treated.
            lap_is_valid: true,
        }
    }
}

/// What does not change while the session runs.
///
/// Read once on connecting and refreshed with every reading, because a game
/// that changes car or track without closing is a game that would otherwise
/// keep reporting the previous one.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fixed {
    pub car_model: String,
    pub track: String,
    pub track_config: String,
    pub driver_name: String,
    /// How many sectors this track publishes. Two-sector mod tracks exist, and
    /// assuming three put a split in the wrong place on every one of them.
    pub sector_count: i32,
    pub max_rpm: i32,
    pub max_fuel_litres: f32,
    /// Lap distance in metres, so a braking point can be reported in metres
    /// rather than as a fraction of a lap.
    pub track_length_m: f32,
    /// The car's class as the game itself names it — `GT3`, `GTE`, `LMP2` —
    /// where the game publishes one, and empty where it does not.
    ///
    /// rFactor 2 does, in its scoring page; the Kunos games do not, and their
    /// class comes from the car's own files. The front ends hand it to
    /// [`CarClass::identify`](super::CarClass::identify) as a tag, so the
    /// engineer judges a GT3 against a GT3's windows whichever game it is in.
    #[serde(default)]
    pub car_class: String,
}

/// Everything one tick of a simulator has to say.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub car: Car,
    pub session: Session,
    pub fixed: Fixed,
    /// What the game that produced this can actually measure.
    ///
    /// It travels *with* the numbers rather than being asked for separately,
    /// because the two are only ever right together: a field left at its
    /// default and a field measured as zero are the same four bytes, and the
    /// difference between them is the difference between "no reading" and
    /// "four destroyed tyres".
    pub capabilities: Capabilities,
    /// The other cars, where this copy read them from a game.
    ///
    /// **Not sent with a shared session**, so on a watcher's machine this is
    /// `None` while [`Capabilities::other_cars`] is still true — which is how
    /// a screen tells "not sent" from "not published". Skipping it leaves the
    /// datagram what it was: small, readable by an older copy, and with
    /// nobody's name in it but the driver's.
    #[serde(skip)]
    pub around: Option<Around>,
}

impl Reading {
    /// Whether a game actually wrote this, as opposed to a mapping that exists
    /// and has never been written to.
    ///
    /// **The two are the same bytes**, and telling them apart is not optional
    /// on Linux: `the bridge` creates the pages when it starts, so they are
    /// there — full of zeros — from before the game is launched until after it
    /// has quit. A front end that trusts `poll` returning `Some` shows a
    /// connected car doing 0 km/h in first gear on a track with no name, which
    /// is what a driver reported after opening the window with no game
    /// running at all.
    ///
    /// **The car's name and its rev limit, not the status.** Assetto Corsa
    /// reports `Status::Off` in the menus and in the garage — which is most of
    /// the time somebody has the program open and wants it to be working — but
    /// it publishes the static page as soon as a car is loaded. So this is
    /// "there is a car loaded", which is the question every screen is really
    /// asking, and `Status::is_on_track` stays what it is: whether that car is
    /// being driven this instant.
    pub fn car_is_loaded(&self) -> bool {
        !self.fixed.car_model.trim().is_empty() || self.fixed.max_rpm > 0
    }

    /// Whether the driver has the car: not the game's own driver, not a replay
    /// and not a menu.
    pub fn is_driven(&self) -> bool {
        matches!(self.session.status, Status::Live | Status::Paused)
    }

    /// A reading from another machine, with every number and name held to what
    /// a game could have published.
    ///
    /// **Once, where it arrives.** Everything above here subtracts lap times
    /// and positions and divides by lengths, which is safe on what a game says
    /// and is not on what a datagram says: the difference of two numbers at
    /// the ends of their type overflows, and an infinity becomes a NaN one
    /// step later. A session a sender made up may read as nonsense; it may not
    /// take the watcher's program down.
    ///
    /// The names are cut to `longest_name` bytes for the same reason — they
    /// are kept on every lap.
    pub(crate) fn held_to_a_game(mut self, longest_name: usize) -> Self {
        /// Eleven days in milliseconds, and far past any count or rev limit.
        const MOST: i32 = 1_000_000_000;

        let (car, session, fixed) = (&mut self.car, &mut self.session, &mut self.fixed);
        for whole in [
            &mut car.rpm,
            &mut car.gear,
            &mut car.tc_level,
            &mut car.abs_level,
            &mut car.tyres_off_track,
            &mut session.completed_laps,
            &mut session.total_laps,
            &mut session.position,
            &mut session.current_lap_ms,
            &mut session.last_lap_ms,
            &mut session.best_lap_ms,
            &mut session.current_sector,
            &mut session.last_sector_ms,
            &mut session.tc_cut,
            &mut session.engine_map,
            &mut fixed.sector_count,
            &mut fixed.max_rpm,
        ] {
            *whole = (*whole).clamp(-MOST, MOST);
        }

        let single = [
            &mut car.speed_kmh,
            &mut car.throttle,
            &mut car.brake,
            &mut car.clutch,
            &mut car.steer_angle,
            &mut car.fuel_litres,
            &mut car.brake_bias,
            &mut car.air_temp_c,
            &mut car.road_temp_c,
            &mut car.tc,
            &mut car.tc_in_action,
            &mut car.abs,
            &mut car.abs_in_action,
            &mut car.reference_delta_s,
            &mut car.force_feedback,
            &mut session.session_time_left_ms,
            &mut session.track_position,
            &mut session.distance_travelled_m,
            &mut session.surface_grip,
            &mut session.wind_speed_kmh,
            &mut session.wind_direction_deg,
            &mut session.fuel_per_lap,
            &mut fixed.max_fuel_litres,
            &mut fixed.track_length_m,
        ];
        let several = [
            &mut car.acc_g[..],
            &mut car.wheel_slip,
            &mut car.wheel_load,
            &mut car.tyre_pressure_psi,
            &mut car.tyre_wear,
            &mut car.tyre_core_temp_c,
            &mut car.tyre_temp_inner_c,
            &mut car.tyre_temp_middle_c,
            &mut car.tyre_temp_outer_c,
            &mut car.brake_temp_c,
            &mut car.brake_pad_mm,
            &mut car.brake_disc_mm,
            &mut car.camber_rad,
            &mut car.suspension_travel,
            &mut car.ride_height_m,
            &mut car.damage,
            &mut car.local_velocity_ms,
            &mut session.car_position_m,
        ];
        for number in single.into_iter().chain(several.into_iter().flatten()) {
            *number = match number.is_finite() {
                true => number.clamp(-(MOST as f32), MOST as f32),
                false => 0.0,
            };
        }

        for name in [
            &mut fixed.car_model,
            &mut fixed.track,
            &mut fixed.track_config,
            &mut fixed.driver_name,
            &mut fixed.car_class,
        ] {
            crate::broadcast::shorten(name, longest_name);
        }
        self
    }
}

/// How fast each tyre turns against the road, from its slip ratio: -1 is a
/// locked wheel. Four noughts are a car standing still, or a game that does
/// not say.
pub(crate) fn turning_of(slip_ratio: [f32; 4]) -> Option<[f32; 4]> {
    slip_ratio
        .iter()
        .any(|slip| *slip != 0.0)
        .then(|| slip_ratio.map(|slip| 1.0 + slip))
}

/// The camber of a game that has the two sides mirrored, on the program's own
/// scale.
///
/// Assetto Corsa and AC EVO publish the lean in the world's sense: an
/// abarth500 in the pits with the same setting on both front wheels reads
/// -0.023 rad on the left and +0.021 on the right. rFactor 2 and Le Mans
/// Ultimate need none of this: theirs is outwards on either side already.
pub fn leaning_in(mirrored: [f32; 4]) -> [f32; 4] {
    let [front_left, front_right, rear_left, rear_right] = mirrored;
    // From nought, so that a game with none has 0 on the right and not -0.
    [front_left, 0.0 - front_right, rear_left, 0.0 - rear_right]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A compound name longer than the buffer is cut, not lost, and cut where
    /// the bytes allow — a name ending mid-character would come back empty.
    ///
    /// The `é` is deliberately the thirty-second byte: it is two bytes long, so
    /// a cut at the capacity lands inside it and the truncation has to step
    /// back rather than write half a character.
    /// **An empty mapping is not a session.** The bridge creates the pages
    /// before the game is started and leaves them after it quits, so a reader
    /// polling them gets a `Reading` of zeros rather than nothing at all.
    #[test]
    fn a_mapping_nobody_has_written_to_is_not_a_loaded_car() {
        assert!(
            !Reading::default().car_is_loaded(),
            "all zeros is a mapping waiting for a game, not a car"
        );

        // In the garage and in the menus the car is loaded and the status is
        // Off — which is most of the time somebody has this open.
        let mut parked = Reading::default();
        parked.fixed.car_model = "ks_audi_rs3_lms".to_string();
        assert!(parked.car_is_loaded());
        assert!(!parked.session.status.is_on_track());

        // And a game that published no name but did publish the car's limits
        // is still a car: the two are read from the same page, and a front end
        // refusing on one of them would blank on a mod that names nothing.
        let mut nameless = Reading::default();
        nameless.fixed.max_rpm = 8500;
        assert!(nameless.car_is_loaded());
    }

    #[test]
    fn a_long_name_is_truncated_rather_than_refused() {
        let long = format!("{}é and more", "a".repeat(Name::CAPACITY - 1));
        let name = Name::new(&long);
        assert_eq!(name.as_str().len(), Name::CAPACITY - 1);
        assert!(long.starts_with(name.as_str()));
    }

    #[test]
    fn a_short_name_survives_intact() {
        assert_eq!(Name::new("semislick").as_str(), "semislick");
        assert!(Name::default().is_empty());
    }

    /// The mean is over the three tread temperatures, and a wheel that does not
    /// exist reads zero instead of taking the process down.
    #[test]
    fn the_tyre_average_covers_the_tread_and_stops_at_four_wheels() {
        let car = Car {
            tyre_temp_inner_c: [90.0; 4],
            tyre_temp_middle_c: [80.0; 4],
            tyre_temp_outer_c: [70.0; 4],
            // Present, and ignored while the tread is measured.
            tyre_core_temp_c: [42.0; 4],
            ..Default::default()
        };
        assert_eq!(car.avg_tyre_temp_c(FL), 80.0);
        assert_eq!(car.avg_tyre_temp_c(9), 0.0);
    }

    /// A game that publishes no tread temperature has a core temperature, and
    /// the screens show that rather than four tyres at 0 °C.
    ///
    /// This is the difference between Competizione and Assetto Corsa on every
    /// screen with a tyre on it, and the failure it replaces was not a gap: a
    /// zero reads as a stone-cold tyre, which is a confident wrong answer.
    #[test]
    fn a_game_with_no_tread_temperature_shows_the_core() {
        let car = Car {
            tyre_core_temp_c: [88.0, 87.0, 90.0, 89.0],
            ..Default::default()
        };
        assert_eq!(car.avg_tyre_temp_c(FL), 88.0);
        assert_eq!(car.avg_tyre_temp_c(RR), 89.0);

        // And a game that measures neither still reads zero, because there is
        // nothing to show.
        assert_eq!(Car::default().avg_tyre_temp_c(FL), 0.0);
    }

    /// Load share is a fraction of the total, and an unloaded car — every lap
    /// before the physics start, and every replay frame — is zero rather than
    /// a division by nothing.
    #[test]
    fn the_load_ratio_is_a_share_and_a_still_car_has_none() {
        let car = Car {
            wheel_load: [300.0, 300.0, 200.0, 200.0],
            ..Default::default()
        };
        assert!((car.tyre_load_ratio(FL) - 0.3).abs() < 1e-6);
        assert_eq!(Car::default().tyre_load_ratio(FL), 0.0);
    }
}
