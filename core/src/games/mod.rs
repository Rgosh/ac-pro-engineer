//! One folder per game, and the trait they all sit behind.
//!
//! Everything that knows how a *particular* simulator publishes telemetry lives
//! under here: the shape of its shared memory or its UDP packets, where its
//! files are installed, how its setups are stored. Nothing above this module
//! should have to know which game is running.
//!
//! Today there is exactly one, and that is deliberate — see
//! `docs/ARCHITECTURE.md`. An abstraction with one implementation is a guess;
//! the second game will find the wrong assumptions in this trait, and it is far
//! cheaper to fix them while there is one consumer than five. So [`Source`] is
//! kept to what Assetto Corsa actually needs and no wider.
//!
//! What it does buy today, which is the point of doing it now:
//!
//! * the reading of the game moved **into the core**. It used to live in
//!   `tui/src/lib.rs`, so the terminal owned the connection to the simulator
//!   and anything else that wanted telemetry had to go through a user
//!   interface to get it.
//! * a second game is a new folder beside `assetto_corsa/` rather than a set of
//!   `if` statements through the middle of the engineer.

pub mod around;
pub mod assetto_corsa;
pub mod assetto_corsa_competizione;
pub mod assetto_corsa_evo;
pub mod automobilista2;
pub mod beamng;
pub mod car_class;
pub mod catalogue;
pub mod datagram;
pub mod dirt_rally;
pub mod drafts;
pub mod forza_horizon;
pub mod iracing;
pub mod le_mans_ultimate;
pub mod page;
pub mod raceroom;
pub mod reading;
pub mod registry;
pub mod rfactor2;

pub use around::{Around, Beside, Facing, OtherCar};
pub use car_class::{CarClass, ClassWindow};
pub use catalogue::CarSpecs;
pub use reading::{Car, Fixed, Reading, Session, SessionKind, Status};
pub use registry::{Backend, Game, Support};

/// Which simulator a source speaks for.
///
/// A string rather than an enum with one variant: this is what goes into a
/// broadcast message and out to whatever is listening, and a receiver should be
/// able to recognise a game this build has never heard of rather than fail to
/// parse the message.
pub type GameId = &'static str;

/// What a game can actually tell us.
///
/// The reason this exists at all is that "not measured" and "measured as zero"
/// are different answers and every wrong verdict this project has shipped came
/// from confusing them: four tyres reading zero wear were reported as four
/// destroyed tyres, and a lap with no published temperatures produced a camber
/// verdict about a car nobody had driven. A game that cannot report a thing
/// must be able to say so.
///
/// **Default is nothing measured**, and deliberately: a consumer that is never
/// told what the game reports withholds everything rather than inventing it.
/// That failure is loud — the advice goes silent, and the screenshots show it —
/// where the permissive default fails silently, one wrong verdict at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Capabilities {
    /// Inner and outer tyre surface temperatures, not just the middle. The
    /// camber advice is built entirely on the difference between them.
    pub tyre_edge_temps: bool,
    /// Per-sector timing.
    pub sectors: bool,
    /// The car's setup can be read from disk **and one can be written back** —
    /// what a front end offers an install button for. rFactor 2's are only
    /// read, so this is `false` there; its
    /// [`Backend::setups`](registry::Backend::setups) is what lists them.
    pub setups: bool,
    /// Tyre wear is published.
    pub tyre_wear: bool,
    /// How much grip the track has, as a fraction.
    ///
    /// Assetto Corsa publishes it and Competizione does not — ACC says how the
    /// track *is* instead, as one of a handful of named states, and turning
    /// that into a number would be inventing a measurement. Without this flag
    /// the missing value reads as a green track: the cold-pressure calculator
    /// clamps it to 0.80 and adds 0.3 psi to the target, on every lap, for a
    /// condition nobody measured.
    pub track_grip: bool,
    /// Brake pad and disc thickness are published.
    ///
    /// Competizione's answer to tyre wear, which it does not publish: over a
    /// GT3 stint the pads are the consumable that decides the race.
    pub brake_wear: bool,
    /// The game says whether the lap being driven still counts.
    ///
    /// Assetto Corsa never does, so every lap is treated as valid there —
    /// which is not a claim that it *is* valid, only that nothing said
    /// otherwise. ACC says.
    pub lap_validity: bool,
    /// Wind speed and direction are published.
    ///
    /// Assetto Corsa publishes both; Competizione publishes neither, and the
    /// Strategy tab drew the zero as `0.0 km/h` — a still day rather than an
    /// unmeasured one. The same rule the grip row on that screen already
    /// follows.
    pub wind: bool,
    /// Ride height is published.
    ///
    /// Assetto Corsa publishes it and Competizione does not — the field is
    /// there in ACC's layout and reads zero for a whole session. Without this
    /// flag the Engineer tab draws `0mm` at all four corners, which is not
    /// "the car is on the ground", it is "nobody measured", and the bottoming
    /// warning reads a height of zero as a car scraping the tarmac.
    pub ride_height: bool,
    /// The in-game panel can run in this game.
    ///
    /// It is a Custom Shaders Patch app, and CSP is an Assetto Corsa mod —
    /// Competizione is Unreal Engine and has nothing to load it. Without this
    /// flag the launcher offers to install a panel into a game that cannot
    /// run it, and then reports it as missing forever.
    pub in_game_panel: bool,
    /// Bodywork damage is published, and the session has it switched on.
    ///
    /// Both simulators publish five zones, and a session with damage disabled
    /// publishes five zeros — which is the same four bytes as an undamaged
    /// car. The flag is what tells "nothing has happened" apart from "nothing
    /// is being recorded".
    pub damage: bool,
    /// The driver aids are published: traction control and ABS — the level
    /// set and how hard each is working — and the engine map.
    ///
    /// Both Kunos games publish them; rFactor 2's plugin carries none of
    /// them, and a dashboard reading `TC level 0` there says the aid is off
    /// on a car where nobody asked. Defaulted on the wire, so a reading from
    /// a build before this flag existed is "not measured", not a failure to
    /// parse.
    #[serde(default)]
    pub aids: bool,
    /// The game measures a live delta to a reference lap of its own.
    ///
    /// Both Kunos games do; rFactor 2 does not, and its zero read as "dead
    /// level with your best" on every corner of every lap. Without it a front
    /// end measures the delta itself against the best lap it recorded, or
    /// shows none.
    #[serde(default)]
    pub lap_delta: bool,
    /// Nobody has checked the tyre and brake windows of
    /// [`CarClass`] against this game.
    ///
    /// They were taken from Assetto Corsa, Competizione and what is published
    /// about them; a GT3 on another simulator's tyre has another pressure to
    /// aim for. Where this is set the engineer names no target and raises no
    /// tyre or brake temperature — unless the driver typed numbers of their
    /// own, which outrank any table. It is cleared when a stint recorded in
    /// the game has been held against the table.
    ///
    /// The other way round from its neighbours, so that a reading from a
    /// build that did not send it is judged as it always was.
    #[serde(default)]
    pub windows_unproven: bool,
    /// The other cars are published — see [`around`]. How much is said about
    /// each differs by game, and is on each car.
    ///
    /// Assetto Corsa publishes the driver's car alone, so there the gaps and
    /// the spotter say so and nothing else.
    #[serde(default)]
    pub other_cars: bool,

    /// How much each tyre is slipping. Without it a lap with no lock-up counted
    /// is a lap nobody looked at.
    ///
    /// These three are `true` in a reading that does not say: the builds before
    /// them read only games that publish all of it.
    #[serde(default = "published")]
    pub wheel_slip: bool,

    /// [`wheel_slip`](Self::wheel_slip) has the front wheels' sideways slide in
    /// it and not only their locking and spinning. Without it no understeer is
    /// a front axle nobody could see: iRacing gives each wheel's speed, and
    /// the angle the front wheels stand at is worked out from no number of its.
    #[serde(default = "published")]
    pub front_slide: bool,

    /// [`wheel_slip`](Self::wheel_slip) is against the most the tyre can hold,
    /// 1 being all of it, as in the whole Assetto Corsa family. Elsewhere it
    /// is the slide against the speed, and a tyre is past its best at a third
    /// of this. See [`past_its_best`](Self::past_its_best).
    #[serde(default)]
    pub slip_of_grip: bool,

    /// Where the wheel is. Without it steering that never moves reads as
    /// perfectly smooth, and trail braking as never done.
    #[serde(default = "published")]
    pub steering: bool,

    /// The force sent to the wheel. Without it the screen that catches
    /// clipping would say "not clipping" for the whole session.
    #[serde(default = "published")]
    pub force_feedback: bool,

    /// How many wheels are off the track. Without it nought is a driver who
    /// has never left the road, in a game that does not say.
    #[serde(default = "published")]
    pub wheels_off: bool,

    /// The suspension's travel grows as the wheel drops, and not as the spring
    /// is pressed together: Automobilista 2 alone. Bump and rebound are told
    /// by which way it goes.
    #[serde(default)]
    pub travel_is_droop: bool,
}

impl Capabilities {
    /// The slip a tyre has let go at, out of the `share` that stands for it
    /// where slip is the slide against the speed.
    ///
    /// On a clean lap of Imola a car going through a corner properly has a
    /// slip of 0.7 in Assetto Corsa. Held against 0.3 it was 33 slides of the
    /// rear and 24 of the front, on every lap of every car.
    pub fn past_its_best(&self, share: f32) -> f32 {
        match self.slip_of_grip {
            true => 1.0,
            false => share,
        }
    }

    /// How far an end of the car slides, front and rear.
    ///
    /// **By the wheel that carries it.** Where 1 is all a tyre can hold, the
    /// unloaded inside one goes past it in most corners. Taken for the whole
    /// axle it was six seconds of oversteer a lap of Imola and "More Rear
    /// Wing" from the first corner on, of a car that by load slides 11.0 s at
    /// the rear and 12.6 s at the front in four laps.
    pub fn ends_slip(&self, car: &Car) -> [f32; 2] {
        [[0, 1], [2, 3]].map(|end| {
            let [one, other] = end.map(|wheel| car.wheel_slip[wheel].abs());
            if !self.slip_of_grip {
                return one.max(other);
            }
            let [on_one, on_other] = end.map(|wheel| car.wheel_load[wheel].max(0.0));
            match on_one + on_other {
                carried if carried > 1.0 => (one * on_one + other * on_other) / carried,
                _ => (one + other) / 2.0,
            }
        })
    }

    /// Everything measured.
    ///
    /// For tests, and for a game that genuinely reports all of it. Assetto
    /// Corsa spells its own out by hand instead, beside the capture that
    /// proves each one — a game claiming this without having checked is the
    /// mistake the whole type exists to prevent.
    pub fn all() -> Self {
        Self {
            tyre_edge_temps: true,
            sectors: true,
            setups: true,
            tyre_wear: true,
            track_grip: true,
            brake_wear: true,
            lap_validity: true,
            wind: true,
            ride_height: true,
            in_game_panel: true,
            damage: true,
            aids: true,
            lap_delta: true,
            windows_unproven: false,
            other_cars: true,
            wheel_slip: true,
            front_slide: true,
            slip_of_grip: false,
            steering: true,
            force_feedback: true,
            wheels_off: true,
            travel_is_droop: false,
        }
    }
}

fn published() -> bool {
    true
}

/// A running simulator, as far as the rest of the program is concerned.
///
/// Deliberately thin. It says whether the game is there and hands over the most
/// recent reading; everything about *interpreting* that reading belongs above,
/// in the analyser and the engineer, which is what makes them reusable when a
/// second game arrives.
///
/// The reading comes out of [`poll`](Self::poll) and nowhere else. It used to
/// come out beside it, through accessors returning Assetto Corsa's own structs,
/// which meant the trait could be — and was — bypassed entirely: five screens,
/// the engineer and the analyser read AC's memory layout directly while this
/// file described a boundary that carried no data.
pub trait Source {
    /// Which game this is, for broadcast messages and logs.
    fn id(&self) -> GameId;

    /// What it can and cannot report.
    fn capabilities(&self) -> Capabilities;

    /// Take a fresh reading. `None` means nothing could be read this tick —
    /// the game is not running, or has not published yet — which is a normal
    /// state and not an error.
    fn poll(&mut self) -> Option<Reading>;

    /// Whether it waits on a port for the game to send, rather than looking at
    /// what the game keeps written.
    ///
    /// **One that does is kept through a `None`.** Opened afresh every tick, the
    /// port was closed again before anything could arrive: beside a running
    /// BeamNG.drive the window said for a minute that nothing came.
    fn listens(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::Capabilities;

    /// A reading from a build that had not heard of the flag is judged by the
    /// windows, as it was in that build.
    #[test]
    fn an_older_reading_has_its_windows() {
        let mut sent = serde_json::to_value(Capabilities::all()).expect("json");
        assert!(
            sent.as_object_mut()
                .expect("an object")
                .remove("windows_unproven")
                .is_some()
        );
        let read: Capabilities = serde_json::from_value(sent).expect("still read");
        assert!(!read.windows_unproven);
    }

    /// The same for the three that are true until a game says otherwise.
    #[test]
    fn an_older_reading_published_its_wheel() {
        let mut sent = serde_json::to_value(Capabilities::default()).expect("json");
        for flag in ["wheel_slip", "steering", "force_feedback"] {
            let fields = sent.as_object_mut().expect("an object");
            assert_eq!(fields.remove(flag), Some(false.into()), "{flag}");
        }
        let read: Capabilities = serde_json::from_value(sent).expect("still read");
        assert!(read.wheel_slip && read.steering && read.force_feedback);
        assert!(!read.sectors, "and nothing else is assumed");
    }
}
