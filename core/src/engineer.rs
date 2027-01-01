use crate::config::{AppConfig, Language};
use crate::games::{Capabilities, Car, CarClass, Session};
use crate::i18n::{Translate, tr_fmt};
use crate::session_info::SessionInfo;
use crate::setup_manager::CarSetup;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tracing::{debug, info};

#[derive(Debug, Serialize, Clone, Default)]
pub struct Recommendation {
    pub component: String,
    pub category: String,
    pub severity: Severity,
    pub message: String,
    pub action: String,
    pub parameters: Vec<Parameter>,
    /// The old hand-picked certainty, 0..1, still used for ordering.
    ///
    /// Superseded by [`Chain::evidence`] wherever a rule can count what it
    /// saw — see [`Recommendation::confidence_level`], which prefers the
    /// evidence and falls back to this.
    pub confidence: f32,
    /// Why this is happening, and how to know whether the fix worked.
    ///
    /// `Some` on every rule with a mechanism to state, which since v0.3.7 is
    /// all of them but the two fuel rules — see `analyze_strategy`, where the
    /// `None` is the finding rather than an omission.
    ///
    /// A chain whose [`Chain::evidence`] is *empty* is a third, deliberate
    /// state: the rule can explain itself but counts one whole-lap number
    /// rather than several corroborating observations, so
    /// [`Recommendation::confidence_level`] falls back to the hand-picked
    /// `confidence` beside it. One counter is one observation however large it
    /// gets.
    pub chain: Option<Chain>,
}

impl Recommendation {
    /// Whether this finding is about the wheel rather than the car.
    ///
    /// **Asked here rather than matched there.** A front end that wanted the
    /// force-feedback findings for its own force-feedback screen had to
    /// compare `category` against a literal — and `component` beside it is
    /// translated, so the obvious field to match is the one that breaks in
    /// Russian. The rule that writes the category is a dozen lines below this;
    /// the question belongs beside it.
    pub fn is_about_force_feedback(&self) -> bool {
        self.category == "Clipping"
    }
}

/// Evidence, mechanism, and a check for next time.
///
/// A flat finding says "front-right 96 °C". This says what produced it, what it
/// did, and — the field that matters most — **what to look at on the next run
/// to know whether the change worked**. That last one is what makes the advice
/// an engineer's rather than a paragraph: it commits the advice to being
/// checkable, and an unfalsifiable suggestion is not advice.
///
/// It also means the analysis stops being a list of independent checks. "FR
/// outer shoulder is hot" and "the car understeers in T4–T6" are two unrelated
/// findings until something states the link, and the value is entirely in the
/// link.
#[derive(Debug, Serialize, Clone, Default)]
pub struct Chain {
    /// The mechanism: "high lateral load through T4–T6".
    pub cause: String,
    /// The measurement it produced: "FR outer shoulder +11 °C".
    pub effect: String,
    /// What to look at next time: "FR I/M/O spread on the next lap".
    pub confirm: String,
    /// What was actually observed, and how much it agreed with itself.
    pub evidence: crate::confidence::Evidence,
}

impl Recommendation {
    /// How sure this advice is.
    ///
    /// Evidence wins where a rule counted what it saw; the hand-picked score is
    /// the fallback for the rules that did not, and is mapped onto the same
    /// scale rather than pretending to be evidence.
    pub fn confidence_level(&self) -> crate::confidence::Confidence {
        match self.chain.as_ref() {
            Some(chain) if !chain.evidence.is_empty() => chain.evidence.confidence(),
            _ => crate::confidence::Confidence::from_score(self.confidence),
        }
    }
}

/// `Deserialize` and `PartialEq` because a parameter is now written down and
/// read back: `followup` keeps what the driver was asked to change so the next
/// session can say whether it was.
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub current: f32,
    pub target: f32,
    pub unit: String,
}

/// The four corners, in the order every array in AC's physics page uses.
///
/// Was written out as a `match i { 0 => "FL", ... }` in six analysers, which
/// is six places to get the order wrong.
pub const CORNER_NAMES: [&str; 4] = ["FL", "FR", "RL", "RR"];

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, PartialOrd, Default)]
pub enum Severity {
    #[default]
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone)]
pub struct DrivingStyle {
    pub smoothness: f32,
    pub aggression: f32,
    pub consistency: f32,
    pub trail_braking: f32,
    pub throttle_control: f32,
    pub prev_gas: f32,
    pub prev_brake: f32,
    pub prev_steer: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WizardPhase {
    Entry,
    Apex,
    Exit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WizardProblem {
    Understeer,
    Oversteer,
    Instability,
}

/// How much more the tank has to hold than it did to have been filled, in
/// litres: above what a tank sloshes, below any stop.
const TOPPED_UP_L: f32 = 0.2;

/// How many recent laps the measured fuel average runs over. Short enough to
/// track a changing pace, long enough that one cautious lap does not skew it.
const FUEL_HISTORY_LAPS: usize = 3;

/// How far a tyre's percentage may rise before it is another tyre.
///
/// Half a percent: more than a float wobbles by, and less than a set loses in
/// the shortest stint anybody stops after.
const NEW_TYRE_RISE: f32 = 0.5;

/// Whether the car is at the start line as this lap begins, for a lap this
/// program did not see the start of.
///
/// Both halves: a grid slot is a few metres *behind* the line, and a car
/// passing the line at the end of a lap has a full lap on its clock. A game
/// that publishes neither leaves two zeros, which is the start of a lap.
fn at_the_line(session: &Session) -> bool {
    session.current_lap_ms < 2_000
        && (session.track_position < 0.05 || session.track_position > 0.95)
}

pub struct Engineer {
    config: AppConfig,
    /// Whether the driving is drifting — see [`crate::drift::Style`]. While
    /// it is, every rule that treats a slide as a fault keeps quiet.
    drift_style: crate::drift::Style,
    /// What the game feeding this engineer can actually measure.
    ///
    /// Starts at nothing measured, and every rule that rests on a measurement
    /// checks here before it says anything. A game is expected to announce
    /// itself through [`update_capabilities`](Engineer::update_capabilities)
    /// on the way in; until it does, the engineer withholds rather than reads
    /// a default as a reading.
    capabilities: Capabilities,
    /// What kind of car this is, and therefore what its numbers mean.
    ///
    /// Beside the capabilities because it answers the neighbouring question:
    /// those say *whether* a thing is measured, this says what a measurement
    /// of it is supposed to look like. A GT3 front brake at 520 °C is working;
    /// a road car's at 520 °C has boiled.
    ///
    /// `Unknown` — the default — means the driver's own thresholds are used
    /// unchanged, which is what a mod nobody has classified deserves.
    car_class: crate::games::CarClass,
    /// What the car itself says it lets a driver change. `None` until a car
    /// whose data could be read is loaded, and the class is asked then.
    car_adjustable: Option<crate::games::catalogue::Adjustables>,
    /// The hot pressure this car states for itself, front and rear, psi.
    ///
    /// Out of the car's own `tyres.ini`, handed in by whoever read the
    /// catalogue — the engineer does no I/O. `None` is the normal answer for
    /// Competizione, for a car whose data could not be read, and for every
    /// session before the catalogue has been walked.
    car_tyres: Option<(f32, f32)>,
    history_size: usize,
    pub stats: EngineerStats,
    pub driving_style: DrivingStyle,
    pub wizard_phase: WizardPhase,
    pub wizard_problem: WizardProblem,
    /// The moment this is, where it is not the wall's: see [`Engineer::at`].
    held_at: Option<Instant>,
    alert_timers: HashMap<String, (Instant, Instant)>,
    /// Whether the car is warming up after standing — see [`crate::rejoin`].
    rejoin: crate::rejoin::Rejoin,
    /// Where the car was round the lap at the last reading.
    last_position: f32,
    /// The line was passed and no lap was counted for it yet: the tank and the
    /// tread there, and the seconds since.
    uncounted_line: Option<(f32, Option<f32>, [f32; 4], f32)>,
}

/// How long a game may take to count a lap after the line. Past it, it is not
/// going to: the line at the end of a lap out of the pits, which iRacing
/// counts as nothing. Taken from the garage, the fuel of two laps was the fuel
/// of one, and a tank for eight laps was said to be good for four.
const COUNTED_BY_S: f32 = 3.0;

/// Cornering ticks the camber average looks back over: a minute of bends,
/// which is a lap or two. The surface of a tread swings by thirty degrees
/// inside one bend, and an average over the last second of them called the
/// peak the tyre's state: "38 °C hotter" of an edge that was seven hotter over
/// the lap, and eleven when the car stopped and it was measured.
const CAMBER_LOOKS_BACK: u32 = 3600;
/// Ticks a tread's own temperature is averaged over: half a minute.
const TREAD_LOOKS_BACK: f32 = 1800.0;

#[derive(Debug, Clone)]
pub struct EngineerStats {
    pub bottoming_frames: [u32; 4],
    pub lockup_frames_front: u32,
    pub lockup_frames_rear: u32,
    pub wheel_spin_frames: u32,
    pub traction_loss_frames: u32,
    pub oversteer_frames: u32,
    pub understeer_frames: u32,
    pub coasting_frames: u32,
    pub scrubbing_frames: u32,
    pub current_excess_steer: f32,
    pub total_frames: u32,
    pub ffb_clip_frames: u32,

    pub input_history: crate::RingBuffer<(f64, f64, f64, f64, f64)>,
    pub fuel_laps_remaining: f32,
    pub fuel_consumption_rate: f32,
    /// Fuel used on each of the last few completed laps, newest last.
    ///
    /// AC's own `fuel_x_lap` sits in the part of the graphics page that is
    /// not confirmed against a live capture (see the note in `games/assetto_corsa/structs.rs`),
    /// and it reads zero on lap one regardless. Everything on the strategy
    /// tab was gated on it being positive, so the tab showed "NO DATA" for
    /// the whole first lap and, if that offset is wrong, forever.
    pub recent_fuel_per_lap: Vec<f32>,
    /// Fuel level at the start of the current lap, to measure against.
    pub fuel_at_lap_start: f32,
    /// Whether `fuel_at_lap_start` was taken at the line.
    ///
    /// A program started halfway round Spa measured half a lap's fuel, called
    /// it a lap, and promised twice the laps the tank had in it.
    pub fuel_from_the_line: bool,
    /// The least the tank has held since the lap began, and whether it has
    /// gone up from there: a lap with fuel put in is not one to measure by,
    /// though it can still end with less than it began with.
    pub least_fuel: f32,
    pub topped_up: bool,
    /// The same two of a hybrid's energy, where the car has such a rule.
    pub recent_energy_per_lap: Vec<f32>,
    pub energy_at_lap_start: Option<f32>,
    /// Whether it is the energy that runs out first, and not the tank.
    pub energy_ends_first: bool,
    pub current_delta: f32,
    pub predicted_lap_time: f32,
    pub low_speed_rake: f32,
    pub high_speed_rake: f32,
    /// Inner-minus-outer surface temperature per corner, averaged over the
    /// frames where the tyre was actually loaded sideways.
    ///
    /// A tyre says nothing about camber on a straight. Upright, both edges run
    /// at the same temperature and the spread reads about zero — which the
    /// first version of `analyze_camber` read as "contact patch inefficient"
    /// and published on every straight, four corners at a time, filling the
    /// panel's eight advice lines with one wrong answer. Camber only shows in
    /// the spread while the tyre is loaded, so the sample is taken while the
    /// car is cornering and the verdict comes from the average.
    ///
    /// All four corners are sampled rather than the loaded pair: left-handers
    /// load the right tyres and right-handers the left, so over a lap of a
    /// circuit both sides get their turn. An oval would skew it.
    pub camber_spread: [f32; 4],
    /// How warm the two edges of each tread have been lately, in °C.
    pub tread_c: [f32; 4],
    /// Ticks of cornering behind `camber_spread`. Below `CAMBER_MIN_FRAMES`
    /// the average is one corner's worth of noise and nothing is published.
    pub camber_frames: [u32; 4],
    pub base_tyre_wear: [f32; 4],
    /// The least tread seen on this set, per corner. Tread does not grow back,
    /// so a corner reading above this is a new tyre.
    pub lowest_tyre_wear: [f32; 4],
    /// Whether `base_tyre_wear` was taken at the line, for the same reason as
    /// `fuel_from_the_line`.
    pub wear_from_the_line: bool,
    pub stint_laps: i32,
    pub last_lap_count: i32,
    pub tyre_laps_remaining: [f32; 4],
    /// What the tyres gained as they warmed, this time out.
    pub warming: Warming,
}

/// The pressure a set was sent out at and the one it came to.
///
/// How much a tyre gains is the car's and the day's own: the usual five psi
/// were seven for a GT-R at Spa, and what is worked out from five puts two too
/// many in. Where both ends of it were seen, it does not have to be guessed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Warming {
    cold_psi: Option<[f32; 4]>,
    last_psi: [f32; 4],
    /// The lap under way: the pressures added up, and how many times.
    adding: [f64; 4],
    ticks: u32,
    laps: u32,
    hot_psi: Option<[f32; 4]>,
}

impl Warming {
    /// Degrees over the warmer of the air and the road that are still cold.
    const COLD_WITHIN_C: f32 = 6.0;
    /// A lap to warm them, and one to measure.
    const ENOUGH_LAPS: u32 = 2;
    /// More than this between two readings of a car that stands is air let in
    /// or out, psi.
    const TOUCHED_PSI: f32 = 0.5;

    fn see(&mut self, car: &Car, session: &Session) {
        let psi = car.tyre_pressure_psi;
        let before = std::mem::replace(&mut self.last_psi, psi);
        if psi.iter().any(|one| *one <= 0.0) || car.tyre_core_temp_c.iter().any(|one| *one <= 0.0) {
            return;
        }
        let warmest = car.air_temp_c.max(car.road_temp_c);
        let cold = warmest > 0.0
            && (car.tyre_core_temp_c.iter()).all(|one| *one <= warmest + Self::COLD_WITHIN_C);
        if cold {
            *self = Self {
                cold_psi: Some(psi),
                last_psi: psi,
                ..Self::default()
            };
            return;
        }
        let touched = car.speed_kmh < 1.0
            && (0..4).any(|i| before[i] > 0.0 && (psi[i] - before[i]).abs() > Self::TOUCHED_PSI);
        if touched {
            *self = Self {
                last_psi: psi,
                ..Self::default()
            };
        }
        if self.cold_psi.is_some() && !session.in_pit_lane {
            for (sum, one) in self.adding.iter_mut().zip(psi) {
                *sum += f64::from(one);
            }
            self.ticks += 1;
        }
    }

    fn lap_over(&mut self) {
        if self.cold_psi.is_none() || self.ticks == 0 {
            return;
        }
        self.laps += 1;
        if self.laps >= Self::ENOUGH_LAPS {
            let mean = |sum: f64| (sum / f64::from(self.ticks)) as f32;
            self.hot_psi = Some(self.adding.map(mean));
        }
        self.adding = [0.0; 4];
        self.ticks = 0;
    }

    /// What each tyre gained, psi, once a warm lap was driven on a set that
    /// was seen cold.
    ///
    /// **Each its own, and not the axle's.** At Zandvoort the front left of a
    /// GT-R gained 9.6 and the front right 7.5: one figure for both leaves one
    /// of them wrong whatever it is.
    pub fn gained_each(&self) -> Option<[f32; 4]> {
        let (cold, hot) = (self.cold_psi?, self.hot_psi?);
        let gained: [f32; 4] = std::array::from_fn(|at| hot[at] - cold[at]);
        // Less than nothing is a leak or a mistake, and not a tyre warming.
        gained.iter().all(|one| *one > 0.0).then_some(gained)
    }

    /// The same of the front and the rear.
    pub fn gained(&self) -> Option<[f32; 2]> {
        let [a, b, c, d] = self.gained_each()?;
        Some([(a + b) / 2.0, (c + d) / 2.0])
    }
}

impl Default for EngineerStats {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineerStats {
    /// The share of this session's frames in which the wheel was saturating.
    ///
    /// **One answer, because a front end shows it and the engineer judges
    /// it.** Clipping is the one fault on the force-feedback screen that
    /// cannot be felt — a wheel at its ceiling feels *strong* — so what a
    /// driver sees is a number, and a number a screen worked out for itself
    /// would sooner or later disagree with the finding printed beside it.
    ///
    /// Zero before anything has arrived, rather than a division by nothing.
    pub fn ffb_clip_ratio(&self) -> f32 {
        if self.total_frames == 0 {
            return 0.0;
        }
        self.ffb_clip_frames as f32 / self.total_frames as f32
    }

    pub fn new() -> Self {
        Self {
            bottoming_frames: [0; 4],
            lockup_frames_front: 0,
            lockup_frames_rear: 0,
            wheel_spin_frames: 0,
            traction_loss_frames: 0,
            oversteer_frames: 0,
            understeer_frames: 0,
            coasting_frames: 0,
            scrubbing_frames: 0,
            current_excess_steer: 0.0,
            total_frames: 0,
            ffb_clip_frames: 0,
            input_history: crate::RingBuffer::new(300),
            fuel_laps_remaining: 0.0,
            fuel_consumption_rate: 0.0,
            recent_fuel_per_lap: Vec::new(),
            fuel_at_lap_start: 0.0,
            fuel_from_the_line: false,
            least_fuel: 0.0,
            topped_up: false,
            recent_energy_per_lap: Vec::new(),
            energy_at_lap_start: None,
            energy_ends_first: false,
            current_delta: 0.0,
            predicted_lap_time: 0.0,
            low_speed_rake: 0.0,
            high_speed_rake: 0.0,
            camber_spread: [0.0; 4],
            tread_c: [0.0; 4],
            camber_frames: [0; 4],
            base_tyre_wear: [100.0; 4],
            lowest_tyre_wear: [100.0; 4],
            wear_from_the_line: false,
            stint_laps: 0,
            last_lap_count: -1,
            // Negative means "not measured yet", and it has to be a value
            // laps remaining can never take — this was 99.0, which is also a
            // perfectly good answer, so a tyre with ninety-nine laps in it read
            // as no data.
            tyre_laps_remaining: [-1.0; 4],
            warming: Warming::default(),
        }
    }
}

impl Default for DrivingStyle {
    fn default() -> Self {
        Self::new()
    }
}

impl DrivingStyle {
    pub fn new() -> Self {
        Self {
            smoothness: 50.0,
            aggression: 50.0,
            consistency: 50.0,
            trail_braking: 0.0,
            throttle_control: 50.0,
            prev_gas: 0.0,
            prev_brake: 0.0,
            prev_steer: 0.0,
        }
    }
}

/// The tyre temperature window to judge a car against, and where it came from.
///
/// The class's window when the class is known **and** the driver has left the
/// setting at its default; the driver's own numbers the moment they change
/// one. A setting somebody has deliberately typed outranks a table, and one
/// they have never touched is not a preference — it is the application's old
/// one-size band, which was 70–105 °C for a Formula car and a Fiat 500 alike.
///
/// **Public because more than the advice depends on it.** A front end that
/// colours a tyre readout has to use the same band the advice is written
/// against, or the two disagree on one screen: the graphical front end painted
/// a front-left green at 102 °C — inside the raw 70–105 alert range — directly
/// beside the engineer's own line calling the same tyre overheating, because
/// a GT3's window closes at 100. One rule, one place.
///
/// **A band to draw with, and always an answer** — a class without numbers of
/// its own gets the driver's. Whether that answer may be *said* is
/// [`judged_tyre_window`].
pub fn tyre_window(alerts: &crate::config::AlertsConfig, class: CarClass) -> (f32, f32) {
    if class.is_known()
        && tyre_window_untouched(alerts)
        && let Some(window) = class.window()
    {
        window.tyre_c
    } else {
        (
            alerts.tyre_temp_min.min(alerts.tyre_temp_max),
            alerts.tyre_temp_min.max(alerts.tyre_temp_max),
        )
    }
}

fn tyre_window_untouched(alerts: &crate::config::AlertsConfig) -> bool {
    let defaults = crate::config::AlertsConfig::default();
    (alerts.tyre_temp_min - defaults.tyre_temp_min).abs() < 0.01
        && (alerts.tyre_temp_max - defaults.tyre_temp_max).abs() < 0.01
}

fn brake_ceiling_untouched(alerts: &crate::config::AlertsConfig) -> bool {
    let defaults = crate::config::AlertsConfig::default();
    (alerts.brake_temp_max - defaults.brake_temp_max).abs() < 0.01
}

fn pressure_band_untouched(alerts: &crate::config::AlertsConfig) -> bool {
    let defaults = crate::config::AlertsConfig::default();
    (alerts.tyre_pressure_min - defaults.tyre_pressure_min).abs() < 0.01
        && (alerts.tyre_pressure_max - defaults.tyre_pressure_max).abs() < 0.01
}

/// Whether anybody's numbers can be held against this car in this game.
///
/// Not in a game the table was never checked against, and not for a class the
/// table has no numbers for. A class nobody recognised is the third case and
/// an older rule: it is judged by the driver's own settings.
fn table_answers(class: CarClass, unproven: bool) -> bool {
    !unproven && class.window().is_some()
}

/// [`tyre_window`], where it is fit to be said out loud: `None` where the only
/// numbers there are would be another class's or another game's.
///
/// `unproven` is [`Capabilities::windows_unproven`]. A band the driver typed
/// is always fit.
pub fn judged_tyre_window(
    alerts: &crate::config::AlertsConfig,
    class: CarClass,
    unproven: bool,
) -> Option<(f32, f32)> {
    (!tyre_window_untouched(alerts) || table_answers(class, unproven))
        .then(|| tyre_window(alerts, class))
}

/// What is left of a tread when to think of a stop and when to make it, percent,
/// by the rule of [`judged_tyre_window`]: `None` where the only numbers there
/// are would be another game's.
///
/// Assetto Corsa's scale is the odd one: its grip is going at 94. On the scale
/// of a game nobody held it against, a tyre at 95 may be a new one. So a driver
/// who typed only where the tyre is finished is warned there, and not at 96.
pub fn judged_wear(alerts: &crate::config::AlertsConfig, unproven: bool) -> Option<(f32, f32)> {
    let defaults = crate::config::AlertsConfig::default();
    let typed = |now: f32, shipped: f32| (now - shipped).abs() >= 0.01;
    let done = alerts.wear_critical.min(alerts.wear_warning).max(0.0);
    let warned = (alerts.wear_warning, done);
    if !unproven || typed(alerts.wear_warning, defaults.wear_warning) {
        return Some(warned);
    }
    typed(alerts.wear_critical, defaults.wear_critical).then_some((done, done))
}

/// Which edge of a tyre is the hotter one and by how much, said by its name and
/// not by the sign of a difference. `spread` is the inner less the outer.
pub(crate) fn edge_hotter(
    whose: &str,
    spread: f32,
    fmt: &crate::config::UnitFormatter,
    ru: bool,
) -> String {
    let what = match spread < 0.0 {
        true => "{0}: the outer edge is {1} hotter",
        false => "{0}: the inner edge is {1} hotter",
    };
    tr_fmt(what, ru, &[whose, &fmt.format_temp_delta(spread.abs())])
}

/// A floor nearer to the road than this touches it: a formula car runs at ten
/// or fifteen millimetres and does not.
const FLOOR_ON_THE_ROAD_M: f32 = 0.005;

/// The least the two edges of a tyre have to differ by for the difference to
/// mean anything, in °C.
pub const EDGE_NOISE_C: f32 = 2.0;

/// From what temperature the edges of a tread say anything about camber.
///
/// A cold tyre is not leaning on its shoulders yet: at 50 °C on a tyre that
/// works from 70, the outer edge a degree hotter was read as a call for more
/// camber. The bottom of the window that is judged by, and of the driver's own
/// settings where there is none to judge by.
pub(crate) fn edges_speak_from(
    alerts: &crate::config::AlertsConfig,
    class: CarClass,
    unproven: bool,
) -> f32 {
    judged_tyre_window(alerts, class, unproven).map_or(alerts.tyre_temp_min, |(low, _)| low)
}

/// [`brake_ceiling`], by the rule of [`judged_tyre_window`].
pub fn judged_brake_ceiling(
    alerts: &crate::config::AlertsConfig,
    class: CarClass,
    unproven: bool,
    wheel: usize,
) -> Option<f32> {
    (!brake_ceiling_untouched(alerts) || table_answers(class, unproven))
        .then(|| brake_ceiling(alerts, class, wheel))
}

/// [`hot_pressure`], by the rule of [`judged_tyre_window`]. The car's own
/// figure is as fit as one the driver typed.
pub fn judged_hot_pressure(
    config: &AppConfig,
    class: CarClass,
    own: Option<(f32, f32)>,
    unproven: bool,
    wheel: usize,
) -> Option<f32> {
    let defaults = crate::config::usual();
    let (mine, its_default) = if wheel < 2 {
        (
            config.target_hot_pressure_front,
            defaults.target_hot_pressure_front,
        )
    } else {
        (
            config.target_hot_pressure_rear,
            defaults.target_hot_pressure_rear,
        )
    };
    let typed = (mine - its_default).abs() >= 0.01
        || (config.target_tyre_pressure - defaults.target_tyre_pressure).abs() >= 0.01;
    (typed || own.is_some() || table_answers(class, unproven))
        .then(|| hot_pressure(config, class, own, wheel))
}

/// [`pressure_window`], by the rule of [`judged_tyre_window`]: a band the
/// driver typed, or one centred on a target somebody can stand behind.
pub fn judged_pressure_window(
    config: &AppConfig,
    class: CarClass,
    own: Option<(f32, f32)>,
    unproven: bool,
    wheel: usize,
) -> Option<(f32, f32)> {
    (!pressure_band_untouched(&config.alerts)
        || judged_hot_pressure(config, class, own, unproven, wheel).is_some())
    .then(|| pressure_window(config, class, own, wheel))
}

/// The tyre temperature a game actually measures, for one wheel.
///
/// The mean of the tread where the game publishes the tread, and the core
/// where it does not. **Off the capabilities rather than off the numbers**:
/// `Car::avg_tyre_temp_c` falls back when the tread reads zero, which is the
/// right rule for drawing a screen and the wrong one for a verdict — a game
/// that says it measures no tread must not have its tread fields judged,
/// whatever happens to be in them.
pub fn judged_tyre_temp(car: &Car, can: &Capabilities, wheel: usize) -> f32 {
    if wheel >= 4 {
        return 0.0;
    }
    if can.tyre_edge_temps {
        (car.tyre_temp_inner_c[wheel]
            + car.tyre_temp_middle_c[wheel]
            + car.tyre_temp_outer_c[wheel])
            / 3.0
    } else {
        car.tyre_core_temp_c[wheel]
    }
}

/// The brake ceiling for one corner, front or rear.
///
/// Per axle, because that is how brakes work: the recording this project pins
/// Competizione to shows 520 °C at the front against 257 °C at the rear, and
/// one number for all four is either too low for the fronts or blind to the
/// rears. Same rule about the driver's own setting as [`tyre_window`], and
/// public for the same reason.
pub fn brake_ceiling(alerts: &crate::config::AlertsConfig, class: CarClass, wheel: usize) -> f32 {
    if class.is_known()
        && brake_ceiling_untouched(alerts)
        && let Some(window) = class.window()
    {
        if wheel < 2 {
            window.brake_front_max_c
        } else {
            window.brake_rear_max_c
        }
    } else {
        alerts.brake_temp_max
    }
}

/// The hot pressure this corner should be at, in psi.
///
/// **The third of the class-aware bands, and the one that was missing.** A
/// Formula car works at 21 psi and a touring car at 28; until this existed the
/// advice judged both against one figure — the 27.5 psi default, which is a
/// GT3's number — so a single-seater was told to deflate six and a half psi
/// below the pressure it is meant to run at. That is the "false information
/// about tyre pressure" in the review that prompted this, and the window
/// already knew better: its PRESSURES view had been reading
/// [`ClassWindow::hot_pressure_psi`] while the engineer beside it read the
/// configuration. One rule in two places is two answers, which is the whole
/// reason [`tyre_window`] is public.
///
/// The order of precedence is the same as the other two, with one extra step
/// because there are two settings rather than one:
///
/// 1. the per-axle target, if the driver has moved it — the terminal's
///    Settings screen is where that happens;
/// 2. the single target, if they have moved that one — the window's slider;
/// 3. **the car's own figure**, out of its `tyres.ini`, when the game shipped
///    one this could read;
/// 4. the class's own figure, when the class is recognised;
/// 5. the per-axle default, which is where a car nobody recognises lands.
///
/// A number somebody typed always outranks the table. A default is not a
/// preference. And a number the *car* states outranks any table at all — a
/// class is a group of cars that mostly agree, and `own` is this one saying
/// what it actually wants. It is what makes a mod nobody has classified come
/// out right, and it is why a single-seater on 21 psi stopped being told to
/// inflate: GT3, road and unrecognised all carry 27.5 in the class table, so
/// for most of Assetto Corsa's grid the table changed nothing.
///
/// [`ClassWindow::hot_pressure_psi`]: crate::games::ClassWindow::hot_pressure_psi
pub fn hot_pressure(
    config: &AppConfig,
    class: CarClass,
    own: Option<(f32, f32)>,
    wheel: usize,
) -> f32 {
    let defaults = crate::config::usual();
    let (mine, its_default) = if wheel < 2 {
        (
            config.target_hot_pressure_front,
            defaults.target_hot_pressure_front,
        )
    } else {
        (
            config.target_hot_pressure_rear,
            defaults.target_hot_pressure_rear,
        )
    };

    if (mine - its_default).abs() >= 0.01 {
        return mine;
    }
    if (config.target_tyre_pressure - defaults.target_tyre_pressure).abs() >= 0.01 {
        return config.target_tyre_pressure;
    }
    if let Some((front, rear)) = own {
        return if wheel < 2 { front } else { rear };
    }
    if class.is_known()
        && let Some(window) = class.window()
    {
        return window.hot_pressure_psi;
    }
    mine
}

/// The band outside which a corner's pressure is worth saying out loud.
///
/// Centred on [`hot_pressure`] and as wide as the driver's own alert band, so
/// that moving the class also moves the alert with it. Without this the band
/// stayed at the configuration's 26.0–28.5 — a Formula car correctly at 21 psi
/// tripped the under-pressure alert on every corner of every lap, and the one
/// reading that was right was the one being complained about.
///
/// The driver's own numbers win the moment they touch either end, exactly as
/// in [`tyre_window`].
pub fn pressure_window(
    config: &AppConfig,
    class: CarClass,
    own: Option<(f32, f32)>,
    wheel: usize,
) -> (f32, f32) {
    let alerts = &config.alerts;
    let low = alerts.tyre_pressure_min.min(alerts.tyre_pressure_max);
    let high = alerts.tyre_pressure_min.max(alerts.tyre_pressure_max);

    if !pressure_band_untouched(alerts) {
        return (low, high);
    }

    let defaults = crate::config::AlertsConfig::default();
    let half = (defaults.tyre_pressure_max - defaults.tyre_pressure_min) / 2.0;
    let target = hot_pressure(config, class, own, wheel);
    (target - half, target + half)
}

/// What each tyre should be at once it is working, in psi, front left first.
///
/// `grip` is the track's, where the game measures it: a green track needs a
/// little more pressure to reach the same working range. A game that publishes
/// none leaves zero, which would add the full 0.3 psi to every lap of every
/// session for a condition nobody measured.
///
/// **Per corner, because the target is.** A GT3 runs one figure at both ends
/// and a touring car does not. **No target, no advice**: `None` where neither
/// this car nor its driver says what it wants.
pub(crate) fn pressure_targets(
    config: &AppConfig,
    class: CarClass,
    own: Option<(f32, f32)>,
    unproven: bool,
    grip: Option<f32>,
) -> Option<[f32; 4]> {
    let green = grip.map_or(0.0, |grip| (1.0 - grip.clamp(0.80, 1.0)) * 1.5);
    let nobody_said =
        (0..4).any(|i| judged_hot_pressure(config, class, own, unproven, i).is_none());
    let alerts = &config.alerts;
    match nobody_said {
        // A band the driver typed is one to be outside of whatever the class.
        true if pressure_band_untouched(alerts) => None,
        true => Some([(alerts.tyre_pressure_min + alerts.tyre_pressure_max) / 2.0; 4]),
        false => Some(std::array::from_fn(|i| {
            hot_pressure(config, class, own, i) + green
        })),
    }
}

/// The finding for tyres on one side of what they should be at; `None` for no
/// tyres.
pub(crate) fn pressure_finding(
    config: &AppConfig,
    component: String,
    corners: &[usize],
    inflate: bool,
    psi: &[f32; 4],
    target: &[f32; 4],
) -> Option<Recommendation> {
    if corners.is_empty() {
        return None;
    }
    let ru = config.language == crate::config::Language::Russian;
    // Units, at last. The temperature analyser has gone through the
    // formatter since it was written; this one printed raw psi, so anyone
    // working in bar read their pressures in one unit on the Dashboard and
    // another in the advice about them.
    let formatter = config.formatter();

    let average = corners.iter().map(|i| psi[*i]).sum::<f32>() / corners.len() as f32;
    // The group's target, which is one number when the group is one
    // axle and the mean of two when a finding spans both.
    let optimal_pressure = corners.iter().map(|i| target[*i]).sum::<f32>() / corners.len() as f32;
    let difference = (average - optimal_pressure).abs();

    Some(Recommendation {
        component,
        category: "Pressure".tr(ru).to_string(),
        // A pressure a full unit off the target changes how the car
        // turns; half of one is a setup working as intended.
        severity: if difference > 2.5 {
            Severity::Warning
        } else {
            Severity::Info
        },
        message: {
            let average = formatter.format_pressure(average);
            let said = match ru {
                true => format!(
                    "{}: {} {average}",
                    Engineer::corner_phrase(corners, ru),
                    "pressure".tr(ru)
                ),
                false => format!("{} pressure: {average}", Engineer::before_noun(corners, ru)),
            };
            format!(
                "{said} ({} {})",
                "target".tr(ru),
                formatter.format_pressure(optimal_pressure)
            )
        },
        action: if inflate {
            "Inflate".tr(ru)
        } else {
            "Deflate".tr(ru)
        }
        .to_string(),
        parameters: corners
            .iter()
            .map(|i| Parameter {
                name: CORNER_NAMES[*i].to_string(),
                current: psi[*i],
                target: target[*i],
                unit: formatter.pressure_symbol().to_string(),
            })
            .collect(),
        confidence: 0.9,
        // Hot pressure is not something the driver sets. It is the cold
        // setting plus whatever the tyre has been made to absorb, so the
        // cause is on one side of that and the fix is on the other —
        // which is exactly what makes this worth stating rather than
        // printing a number against a target.
        chain: Some(Chain {
            cause: if inflate {
                "the tyre is not building enough heat to reach the window"
            } else {
                "the tyre is building more pressure than the cold setting allows for"
            }
            .tr(ru)
            .to_string(),
            effect: format!(
                "{} {} ({} {})",
                Engineer::corner_phrase(corners, ru),
                formatter.format_pressure(average),
                "target".tr(ru),
                formatter.format_pressure(optimal_pressure)
            ),
            confirm: tr_fmt(
                "the hot pressure on {0} after two laps at pace: {1} is the target",
                ru,
                &[
                    &Engineer::corner_phrase_mid(corners, ru),
                    &formatter.format_pressure(optimal_pressure),
                ],
            ),
            // One observation per corner in the group, each a live
            // reading rather than an average — so two corners agreeing
            // is Medium and all four are High, which is the right shape
            // for a measurement this direct.
            evidence: crate::confidence::Evidence::from_values(
                corners.iter().map(|i| psi[*i] - target[*i]),
            ),
        }),
    })
}

/// Pad thickness, in mm, at which a stop is worth planning.
pub(crate) const PAD_WARNING_MM: f32 = 12.0;
/// ...and at which it stops being a plan.
pub(crate) const PAD_CRITICAL_MM: f32 = 8.0;
/// Discs wear far more slowly and from a much narrower range.
pub(crate) const DISC_WARNING_MM: f32 = 29.0;
pub(crate) const DISC_CRITICAL_MM: f32 = 27.5;

/// A braked wheel turning at less than this part of the road's speed is locked:
/// a tyre at its best under the brakes turns at nine tenths of it or so.
pub(crate) const LOCKED_BELOW: f32 = 0.5;
/// ...and a driven one above this is spinning.
pub(crate) const SPINNING_ABOVE: f32 = 1.15;

/// Whether this wheel is locked under the brakes this instant.
///
/// By how fast the wheel turns where the game gives it. In Assetto Corsa the
/// slip number alone called all four locked on every stop, so the front never
/// stood out from the rear and the brake balance was never spoken of.
pub fn locking(car: &Car, wheel: usize) -> bool {
    car.speed_kmh > 30.0
        && car.brake > 0.1
        && match car.wheel_turning {
            Some(turning) => turning[wheel] < LOCKED_BELOW,
            None => car.wheel_slip[wheel].abs() > 0.2,
        }
}

/// Whether this wheel is spinning under power this instant.
pub fn spinning(car: &Car, wheel: usize) -> bool {
    car.speed_kmh < 120.0
        && car.throttle > 0.3
        && match car.wheel_turning {
            Some(turning) => turning[wheel] > SPINNING_ABOVE,
            None => car.wheel_slip[wheel] > 0.15,
        }
}

fn mean_of(laps: &[f32]) -> Option<f32> {
    (!laps.is_empty()).then(|| laps.iter().sum::<f32>() / laps.len() as f32)
}

impl Engineer {
    pub fn new(config: &AppConfig) -> Self {
        info!("Engineer module initialized.");
        Self {
            config: config.clone(),
            drift_style: crate::drift::Style::default(),
            capabilities: Capabilities::default(),
            car_class: crate::games::CarClass::default(),
            car_adjustable: None,
            car_tyres: None,
            history_size: 600,
            stats: EngineerStats::new(),
            driving_style: DrivingStyle::new(),
            wizard_phase: WizardPhase::Entry,
            wizard_problem: WizardProblem::Understeer,
            held_at: None,
            alert_timers: HashMap::new(),
            rejoin: crate::rejoin::Rejoin::default(),
            last_position: 0.0,
            uncounted_line: None,
        }
    }

    /// Whether the car is on a warm-up after standing for a while.
    ///
    /// For a front end that wants to mark the lap, and for the rules that
    /// should be careful about a car that has not warmed up yet.
    pub fn warming_up(&self) -> bool {
        self.rejoin.warming_up()
    }

    /// The mean tyre temperature by whatever this game measures, or zero
    /// when it measures none.
    fn mean_judged_tyre_temp(&self, car: &Car) -> f32 {
        let measured: Vec<f32> = (0..4)
            .map(|wheel| self.judged_tyre_temp(car, wheel))
            .filter(|temp| *temp > 0.0)
            .collect();
        if measured.len() < 4 {
            return 0.0;
        }
        measured.iter().sum::<f32>() / 4.0
    }

    /// **The first lap after a break is a warm-up, and it is said.**
    ///
    /// See [`crate::rejoin`]. One line, while the warm-up lasts: how long the
    /// car stood, what the tyres lost, and that nothing about the balance is
    /// worth reading off this lap.
    fn analyze_rejoin(
        &mut self,
        now: Instant,
        car: &Car,
        session: &Session,
        recs: &mut Vec<Recommendation>,
    ) {
        let tyre_c = self.mean_judged_tyre_temp(car);
        self.rejoin.observe(now, car, session, tyre_c);
        let Some(briefing) = self.rejoin.briefing() else {
            return;
        };
        let ru = self.is_ru();
        let fmt = self.config.formatter();
        let minutes = briefing.minutes().to_string();
        let cooled = fmt.format_temp_delta(briefing.cooled_c());
        recs.push(Recommendation {
            component: "Tyres".tr(ru).to_string(),
            category: "Rejoin".tr(ru).to_string(),
            // A warning only when the tyres are properly cold: the first
            // corner on them is where a car goes off.
            severity: if briefing.cooled_c() >= 20.0 {
                Severity::Warning
            } else {
                Severity::Info
            },
            message: tr_fmt(
                "Back after {0} min: tyres {1} colder than when you stopped",
                ru,
                &[&minutes, &cooled],
            ),
            action: "Warm-up lap — build temperature before judging the balance"
                .tr(ru)
                .to_string(),
            parameters: Vec::new(),
            confidence: 0.9,
            chain: Some(Chain {
                cause: "a car standing still gives its tyres' heat to the air and the track"
                    .tr(ru)
                    .to_string(),
                effect: format!(
                    "{} \u{2192} {}",
                    fmt.format_temp(briefing.was_c),
                    fmt.format_temp(briefing.now_c)
                ),
                confirm: tr_fmt(
                    "the tyres back within {0} of {1}, usually inside one lap",
                    ru,
                    &[
                        &fmt.format_temp_delta(5.0),
                        &fmt.format_temp(briefing.was_c),
                    ],
                ),
                evidence: Default::default(),
            }),
        });
    }

    pub fn update_config(&mut self, config: &AppConfig) {
        self.config = config.clone();
        self.stats.input_history.set_capacity(config.history_size);
    }

    /// Tell the engineer what the game it is reading can measure.
    ///
    /// Carried on every [`Reading`](crate::games::Reading), and passed on here
    /// once a tick beside the config. Nothing else needs to change when a
    /// second game arrives with a different answer.
    pub fn update_capabilities(&mut self, capabilities: Capabilities) {
        self.capabilities = capabilities;
    }

    /// Tell the engineer what it is looking at.
    ///
    /// From the car's id, which every game publishes — see
    /// [`CarClass::identify`](crate::games::CarClass::identify). Set on every
    /// tick like the capabilities, because a driver can change car without
    /// closing anything.
    pub fn update_car_class(&mut self, car_class: crate::games::CarClass) {
        self.car_class = car_class;
    }

    /// What kind of car the numbers are being read against.
    pub fn car_class(&self) -> crate::games::CarClass {
        self.car_class
    }

    /// What the car says it lets a driver change.
    ///
    /// Set beside [`Self::update_car_class`] and off the same catalogue entry,
    /// so the two cannot describe different cars.
    pub fn update_car_adjustables(
        &mut self,
        adjustable: Option<crate::games::catalogue::Adjustables>,
    ) {
        self.car_adjustable = adjustable;
    }

    /// Whether this car has a wing to be told about.
    ///
    /// **The car's own answer first, the class only when there is none.** A
    /// class is a guess and this is a fact: `setup.ini` has a `WING` section
    /// exactly when the setup screen has a wing on it. The guess is kept for
    /// Competizione, which ships no such file, and for a car whose data could
    /// not be read.
    fn wing_to_adjust(&self) -> bool {
        match self.car_adjustable {
            Some(adjustable) => adjustable.wing,
            None => self.car_class.has_adjustable_aero(),
        }
    }

    /// Whether springs or an anti-roll bar can be changed on this car.
    ///
    /// The mechanical half of a balance fix, and the reason it has to be
    /// asked: a car can have no wing *and* no bar, and the line that used to
    /// be the fallback named both.
    fn mechanical_balance(&self) -> bool {
        match self.car_adjustable {
            Some(adjustable) => adjustable.springs || adjustable.anti_roll_bar,
            // **Without the car's own answer, assume it has them.** A wing is
            // the thing road cars tend not to have; springs and a bar are the
            // thing nearly everything has, road cars included, and this is the
            // line a road car has been given since the wing rule was written.
            // Asking `has_adjustable_aero` here would have taken it away from
            // every road car to fix the few that are also without a bar.
            None => true,
        }
    }

    /// What the car says its own hot pressure is, front and rear.
    ///
    /// Set beside [`Self::update_car_class`] and from the same catalogue, so
    /// the two cannot describe different cars.
    pub fn update_car_tyres(&mut self, ideal: Option<(f32, f32)>) {
        self.car_tyres = ideal;
    }

    pub fn car_tyres(&self) -> Option<(f32, f32)> {
        self.car_tyres
    }

    /// The tyre temperature window this engineer is judging against.
    ///
    /// See [`tyre_window`], which is the rule; this is it applied to what the
    /// engineer currently knows about the car and the driver's settings.
    pub fn tyre_window(&self) -> (f32, f32) {
        tyre_window(&self.config.alerts, self.car_class)
    }

    /// The brake ceiling for one corner, front or rear.
    ///
    /// Per axle, because that is how brakes work: the recording this project
    /// pins Competizione to shows 520 °C at the front against 257 °C at the
    /// rear, and one number for all four is either too low for the fronts or
    /// blind to the rears. Same rule about the driver's own setting as above.
    ///
    /// `None` where there is no ceiling to judge by — see
    /// [`judged_brake_ceiling`].
    fn brake_ceiling(&self, wheel: usize) -> Option<f32> {
        judged_brake_ceiling(
            &self.config.alerts,
            self.car_class,
            self.capabilities.windows_unproven,
            wheel,
        )
    }

    /// What the engineer is currently willing to speak about.
    pub fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    /// Whether this is drifting rather than racing: a drift session, or
    /// driving that has been mostly sideways for the last twenty seconds.
    pub fn drifting(&self, session: &Session) -> bool {
        session.kind == crate::games::SessionKind::Drift || self.drift_style.drifting()
    }

    pub fn update(&mut self, car: &Car, session: &Session, _info: &SessionInfo) {
        let dt_s = (self.config.update_rate as f32 / 1000.0).clamp(0.001, 1.0);
        self.drift_style.observe(car, dt_s);
        self.update_stats(car, session);
        self.analyze_driving_style(car);

        if self.stats.total_frames > self.history_size as u32 {
            debug!("Engineer history buffer reached limit, resetting counters.");
            self.reset_counters();
        }
    }

    fn update_stats(&mut self, car: &Car, session: &Session) {
        let dt_sec = (self.config.update_rate as f32 / 1000.0).clamp(0.001, 1.0);
        let ticks_norm = (dt_sec * 60.0).round().max(1.0) as u32;

        self.stats.total_frames += ticks_norm;

        if crate::force::is_cut(car.force_feedback) {
            self.stats.ffb_clip_frames += ticks_norm;
        }

        if self.stats.total_frames.is_multiple_of(3) {
            let t = self.stats.total_frames as f64;
            self.stats.input_history.push((
                t,
                car.steer_angle as f64,
                car.throttle as f64,
                car.brake as f64,
                car.force_feedback as f64,
            ));
        }

        // **By the height of the floor, and not by the suspension's travel.**
        // A small travel was read as a car on its bump stops, and it is the
        // other way about: in AC EVO the travel grows with the load on the
        // wheel (0.6 to 0.8 correlated over a lap), so what was counted was
        // the wheel going light, and a car 13 cm off the road was told that it
        // was bottoming out. Automobilista 2 measures it from the other end.
        //
        // Nought on both axles is a frame nobody measured. The height is per
        // axle, so both of its corners are counted.
        let heights = car.ride_height_m;
        if self.capabilities.ride_height && heights != [0.0; 2] && car.speed_kmh > 50.0 {
            for (axle, height) in heights.into_iter().enumerate() {
                if height < FLOOR_ON_THE_ROAD_M {
                    self.stats.bottoming_frames[axle * 2] += ticks_norm;
                    self.stats.bottoming_frames[axle * 2 + 1] += ticks_norm;
                }
            }
        }

        // **Only where the game publishes a ride height.** Competizione does
        // not: the field is zero for the whole recording, so the rake is zero
        // at every speed and the aero rule was protected by nothing but a
        // `!= 0.0` guard on its own accumulators. One frame of noise past that
        // and a driver would be told to stiffen their rear springs because of
        // a measurement their game never made.
        //
        // The same gate the camber rule has had since it was written, on the
        // rule that needed it just as much and did not have it.
        let rake = match self.capabilities.ride_height {
            true => car.ride_height_m[1] - car.ride_height_m[0],
            false => 0.0,
        };
        let rake_mm = rake * 1000.0;
        if self.capabilities.ride_height && car.speed_kmh > 50.0 && car.speed_kmh < 90.0 {
            if self.stats.low_speed_rake == 0.0 {
                self.stats.low_speed_rake = rake_mm;
            }
            self.stats.low_speed_rake = self.stats.low_speed_rake * 0.98 + rake_mm * 0.02;
        } else if self.capabilities.ride_height && car.speed_kmh > 160.0 {
            if self.stats.high_speed_rake == 0.0 {
                self.stats.high_speed_rake = rake_mm;
            }
            self.stats.high_speed_rake = self.stats.high_speed_rake * 0.98 + rake_mm * 0.02;
        }

        // acc_g is [lateral, vertical, longitudinal]. Half a g sideways is a
        // corner being driven; a lane change on a straight does not reach it,
        // and a straight is where the inner and outer edges of a correctly
        // cambered tyre read the same temperature.
        if self.capabilities.tyre_edge_temps {
            for (i, tread) in self.stats.tread_c.iter_mut().enumerate() {
                let now = (car.tyre_temp_inner_c[i] + car.tyre_temp_outer_c[i]) / 2.0;
                *tread = match *tread == 0.0 {
                    true => now,
                    false => *tread + (now - *tread) * ticks_norm as f32 / TREAD_LOOKS_BACK,
                };
            }
        }
        if self.capabilities.tyre_edge_temps && car.speed_kmh > 50.0 && car.acc_g[0].abs() > 0.5 {
            let warm = edges_speak_from(
                &self.config.alerts,
                self.car_class,
                self.capabilities.windows_unproven,
            );
            for i in 0..4 {
                // The tyre, and not this instant of it: asked of the instant, a
                // tread that is cool but for its peaks was heard only at them.
                if self.stats.tread_c[i] < warm {
                    continue;
                }
                let (inner, outer) = (car.tyre_temp_inner_c[i], car.tyre_temp_outer_c[i]);
                let spread = inner - outer;
                let seen = self.stats.camber_frames[i].saturating_add(ticks_norm);
                let share = ticks_norm as f32 / seen.min(CAMBER_LOOKS_BACK) as f32;
                self.stats.camber_spread[i] += (spread - self.stats.camber_spread[i]) * share;
                self.stats.camber_frames[i] = seen;
            }
        } else if session.in_pit_lane && car.speed_kmh < 1.0 {
            // Where a set or the camber itself is changed.
            self.stats.camber_spread = [0.0; 4];
            self.stats.tread_c = [0.0; 4];
            self.stats.camber_frames = [0; 4];
        }

        // The same distinction for the tyres, which `analyze_tyre_wear` already
        // makes: no tread left on any corner is nothing reported this instant.
        let wear_is_published = car.tyre_wear.iter().any(|wear| *wear > 0.0);
        if self.capabilities.tyre_wear && wear_is_published {
            // **A stop does not end the stint by itself, a new set does.** The
            // base was only taken again at lap zero or at a standstill on the
            // line, so after a mid-race change the wear used came out negative
            // and the panel kept the old set's laps for the rest of the race.
            let changed =
                (0..4).any(|i| car.tyre_wear[i] > self.stats.lowest_tyre_wear[i] + NEW_TYRE_RISE);
            if changed {
                self.start_tyre_stint(car.tyre_wear);
                self.stats.warming = Warming::default();
                self.stats.tyre_laps_remaining = [-1.0; 4];
                self.stats.wear_from_the_line = false;
            }
            for i in 0..4 {
                self.stats.lowest_tyre_wear[i] =
                    self.stats.lowest_tyre_wear[i].min(car.tyre_wear[i]);
            }
        }

        self.stats.warming.see(car, session);

        let current_laps = session.completed_laps;
        self.watch_the_line(car, session, dt_sec);
        // The pump gives a little a tick, so it is held against the least
        // there was and not against the tick before.
        self.stats.topped_up |= car.fuel_litres > self.stats.least_fuel + TOPPED_UP_L;
        self.stats.least_fuel = self.stats.least_fuel.min(car.fuel_litres);
        if current_laps != self.stats.last_lap_count {
            // One more than the last count is a lap that ended here. Anything
            // else — the first reading, a restart, laps this did not see — is
            // a lap already under way.
            let first_reading = self.stats.last_lap_count == -1;
            let crossed_the_line = !first_reading && current_laps == self.stats.last_lap_count + 1;
            if crossed_the_line {
                self.stats.warming.lap_over();
            }
            if crossed_the_line && self.stats.fuel_from_the_line {
                self.record_fuel_for_completed_lap(car.fuel_litres);
                self.record_energy_for_completed_lap(car.energy);
            } else {
                self.stats.recent_fuel_per_lap.clear();
                self.stats.fuel_at_lap_start = car.fuel_litres;
                self.stats.recent_energy_per_lap.clear();
                self.stats.energy_at_lap_start = car.energy;
            }
            self.stats.least_fuel = car.fuel_litres;
            self.stats.topped_up = false;
            let from_the_line = crossed_the_line || at_the_line(session);
            self.stats.fuel_from_the_line = from_the_line;

            if first_reading
                || current_laps == 0
                || car.speed_kmh < 10.0
                || !self.stats.wear_from_the_line
            {
                self.start_tyre_stint(car.tyre_wear);
                self.stats.wear_from_the_line = from_the_line;
            } else if self.capabilities.tyre_wear
                && wear_is_published
                && let Some((_, replacement_threshold)) =
                    judged_wear(&self.config.alerts, self.capabilities.windows_unproven)
            {
                self.stats.stint_laps += 1;
                for i in 0..4 {
                    let wear_used = self.stats.base_tyre_wear[i] - car.tyre_wear[i];
                    if wear_used > 0.0 && self.stats.stint_laps > 0 {
                        let wear_per_lap = wear_used / self.stats.stint_laps as f32;
                        // Laps until the tyre is *done*, not until it is two
                        // percent past the warning. That derivation is the same
                        // one that used to call a tyre at 93.9 % life critical.
                        let remaining_wear = car.tyre_wear[i] - replacement_threshold;
                        if wear_per_lap > 0.001 {
                            let laps = (remaining_wear / wear_per_lap).max(0.0);
                            self.stats.tyre_laps_remaining[i] =
                                if laps > 500.0 { 500.0 } else { laps };
                        }
                    }
                }
            }
            self.stats.last_lap_count = current_laps;
        }

        if locking(car, 0) || locking(car, 1) {
            self.stats.lockup_frames_front += ticks_norm;
        }
        if locking(car, 2) || locking(car, 3) {
            self.stats.lockup_frames_rear += ticks_norm;
        }

        for i in 0..4 {
            if spinning(car, i) {
                self.stats.wheel_spin_frames += ticks_norm;
            }
        }

        if car.speed_kmh > 30.0 && car.throttle < 0.05 && car.brake < 0.05 {
            self.stats.coasting_frames += ticks_norm;
        }

        if car.speed_kmh > 40.0 {
            let [front_slip, rear_slip] = self.capabilities.ends_slip(car);
            let past = self.capabilities.past_its_best(0.15);

            if !self.front_unseen()
                && front_slip > past
                && front_slip > rear_slip + 0.05
                && car.steer_angle.abs() > 0.15
            {
                self.stats.understeer_frames += ticks_norm;
                self.stats.scrubbing_frames += ticks_norm;
                let excess = (car.steer_angle.abs() - 0.15) * 57.2958;
                if excess > self.stats.current_excess_steer {
                    self.stats.current_excess_steer = excess;
                }
            } else if rear_slip > past && rear_slip > front_slip + 0.05 {
                self.stats.oversteer_frames += ticks_norm;
            }
        } else if self.stats.scrubbing_frames > 0 && self.stats.scrubbing_frames < 45 {
            self.stats.scrubbing_frames = 0;
            self.stats.current_excess_steer = 0.0;
        }

        // Prefer AC's own figure when it is reporting one, and fall back to
        // what we measured ourselves otherwise. Either way the strategy tab
        // has something to work with from the second lap onward.
        let fuel_per_lap = if session.fuel_per_lap > 0.0 {
            Some(session.fuel_per_lap)
        } else {
            self.measured_fuel_per_lap()
        };
        match fuel_per_lap {
            Some(per_lap) if per_lap > 0.0 => {
                self.stats.fuel_consumption_rate = per_lap;
                self.stats.fuel_laps_remaining = car.fuel_litres / per_lap;
            }
            // Nothing to go on. Clear rather than leave the previous value
            // standing: it was never reset, so after a refuel or a session
            // change `analyze_strategy` could call BOX BOX BOX on a number
            // measured before the stop.
            _ => {
                self.stats.fuel_consumption_rate = 0.0;
                self.stats.fuel_laps_remaining = 0.0;
            }
        }

        // A hybrid stops when either is gone.
        let energy_laps = car.energy.zip(mean_of(&self.stats.recent_energy_per_lap));
        let energy_laps = energy_laps.map(|(left, per_lap)| left / per_lap);
        let fuel_laps = self.stats.fuel_laps_remaining;
        self.stats.energy_ends_first =
            energy_laps.is_some_and(|laps| fuel_laps <= 0.0 || laps < fuel_laps);
        if let Some(laps) = energy_laps.filter(|_| self.stats.energy_ends_first) {
            self.stats.fuel_laps_remaining = laps;
        }

        self.stats.current_delta = car.reference_delta_s;

        // Best plus the game's delta is a prediction only where the game
        // measures one; elsewhere it is the best lap again, every lap.
        if session.best_lap_ms > 0 && self.capabilities.lap_delta {
            self.stats.predicted_lap_time =
                (session.best_lap_ms as f32 / 1000.0) + car.reference_delta_s;
        } else if session.last_lap_ms > 0 {
            self.stats.predicted_lap_time = session.last_lap_ms as f32 / 1000.0;
        }
    }

    fn analyze_driving_style(&mut self, car: &Car) {
        let gas_diff = (car.throttle - self.driving_style.prev_gas).abs();
        let brake_diff = (car.brake - self.driving_style.prev_brake).abs();
        let steer_diff = (car.steer_angle - self.driving_style.prev_steer).abs();

        let throttle_smoothness = (100.0 - (gas_diff * 1000.0)).clamp(0.0, 100.0);
        let brake_smoothness = (100.0 - (brake_diff * 1000.0)).clamp(0.0, 100.0);
        let steer_smoothness = (100.0 - (steer_diff * 500.0)).clamp(0.0, 100.0);

        // A wheel nobody publishes never moves, which is not smooth steering.
        let smoothness = match self.capabilities.steering {
            true => (throttle_smoothness + brake_smoothness + steer_smoothness) / 3.0,
            false => (throttle_smoothness + brake_smoothness) / 2.0,
        };
        self.driving_style.smoothness = 0.95 * self.driving_style.smoothness + 0.05 * smoothness;

        self.driving_style.prev_gas = car.throttle;
        self.driving_style.prev_brake = car.brake;
        self.driving_style.prev_steer = car.steer_angle;

        // acc_g is [lateral, vertical, longitudinal]. This combined the
        // lateral and *vertical* axes, so it measured cornering plus the ~1 g
        // the car carries standing still, and never saw braking or
        // acceleration at all.
        let combined_g = (car.acc_g[0].powi(2) + car.acc_g[2].powi(2)).sqrt();
        self.driving_style.aggression =
            0.9 * self.driving_style.aggression + 0.1 * combined_g.min(2.5) / 2.5 * 100.0;

        if car.brake > 0.1 && car.steer_angle.abs() > 0.1 {
            self.driving_style.trail_braking =
                0.95 * self.driving_style.trail_braking + 0.05 * 100.0;
        } else {
            self.driving_style.trail_braking *= 0.98;
        }
    }

    /// The rear's slide is measured and the front's is not, so which end lets
    /// go first is not known.
    fn front_unseen(&self) -> bool {
        self.capabilities.wheel_slip && !self.capabilities.front_slide
    }

    /// Take the tank and the tread afresh at a line no lap is counted for.
    fn watch_the_line(&mut self, car: &Car, session: &Session, dt_s: f32) {
        let was = std::mem::replace(&mut self.last_position, session.track_position);
        if session.completed_laps != self.stats.last_lap_count {
            self.uncounted_line = None;
        } else if was > 0.9 && session.track_position < 0.1 {
            self.uncounted_line = Some((car.fuel_litres, car.energy, car.tyre_wear, 0.0));
        } else if let Some((fuel, energy, wear, since_s)) = self.uncounted_line {
            let since_s = since_s + dt_s;
            self.uncounted_line = Some((fuel, energy, wear, since_s));
            if since_s >= COUNTED_BY_S {
                self.uncounted_line = None;
                self.stats.fuel_at_lap_start = fuel;
                self.stats.least_fuel = car.fuel_litres;
                self.stats.topped_up = car.fuel_litres > fuel + TOPPED_UP_L;
                self.stats.energy_at_lap_start = energy;
                self.stats.fuel_from_the_line = true;
                self.start_tyre_stint(wear);
                self.stats.wear_from_the_line = true;
            }
        }
    }

    /// Measure tyre life from here: a set just fitted, or just met.
    fn start_tyre_stint(&mut self, wear: [f32; 4]) {
        self.stats.base_tyre_wear = wear;
        self.stats.lowest_tyre_wear = wear;
        self.stats.stint_laps = 0;
    }

    /// Average fuel burn over the laps measured so far, if there are any.
    fn measured_fuel_per_lap(&self) -> Option<f32> {
        mean_of(&self.stats.recent_fuel_per_lap)
    }

    /// As [`record_fuel_for_completed_lap`](Self::record_fuel_for_completed_lap),
    /// of the energy: a stop gives it back, and that lap is not counted.
    fn record_energy_for_completed_lap(&mut self, now: Option<f32>) {
        let before = std::mem::replace(&mut self.stats.energy_at_lap_start, now);
        let used = before.zip(now).map(|(before, now)| before - now);
        let laps = &mut self.stats.recent_energy_per_lap;
        match used {
            Some(used) if used > 0.0 && !self.stats.topped_up => laps.push(used),
            Some(_) => {}
            None => laps.clear(),
        }
        if laps.len() > FUEL_HISTORY_LAPS {
            laps.remove(0);
        }
    }

    /// Note how much fuel the lap that just ended consumed.
    ///
    /// A lap the tank was filled on is left out, and only that lap: burn
    /// measured across the pump is meaningless, and what the laps before it
    /// burned is as true as it was. The whole history used to go, so a driver
    /// leaving the pits — asking how far this fuel goes — was told to drive
    /// more laps. Nothing here can go stale: the laps left are worked out from
    /// the tank as it is, every tick.
    fn record_fuel_for_completed_lap(&mut self, fuel_now: f32) {
        let used = self.stats.fuel_at_lap_start - fuel_now;
        self.stats.fuel_at_lap_start = fuel_now;
        if self.stats.topped_up || used <= 0.0 || !used.is_finite() {
            return;
        }

        self.stats.recent_fuel_per_lap.push(used);
        if self.stats.recent_fuel_per_lap.len() > FUEL_HISTORY_LAPS {
            self.stats.recent_fuel_per_lap.remove(0);
        }
    }

    fn reset_counters(&mut self) {
        self.stats.bottoming_frames = [0; 4];
        self.stats.lockup_frames_front = 0;
        self.stats.lockup_frames_rear = 0;
        self.stats.wheel_spin_frames = 0;
        self.stats.traction_loss_frames = 0;
        self.stats.oversteer_frames = 0;
        self.stats.understeer_frames = 0;
        self.stats.coasting_frames = 0;
        self.stats.scrubbing_frames = 0;
        self.stats.current_excess_steer = 0.0;
        self.stats.total_frames = 0;
        self.stats.ffb_clip_frames = 0;
    }

    /// Forget everything measured about this stint. Called when the session
    /// changes underneath us.
    pub fn reset_fuel_tracking(&mut self) {
        self.stats.recent_fuel_per_lap.clear();
        self.stats.fuel_at_lap_start = 0.0;
        self.stats.recent_energy_per_lap.clear();
        self.stats.energy_at_lap_start = None;
        self.stats.energy_ends_first = false;
        // The next reading is the first of its session, whatever lap it is on:
        // kept, the old count made a session joined mid-lap look like a lap
        // that had just been finished.
        self.stats.fuel_from_the_line = false;
        self.stats.last_lap_count = -1;
        self.stats.fuel_laps_remaining = 0.0;
        self.stats.fuel_consumption_rate = 0.0;
    }

    /// The next readings are of this moment, for a stint that is replayed
    /// faster than it was driven: a rule that waits a second for a finding to
    /// hold would otherwise answer differently on every run of the same lap.
    pub fn at(&mut self, moment: Instant) {
        self.held_at = Some(moment);
    }

    fn now(&self) -> Instant {
        self.held_at.unwrap_or_else(Instant::now)
    }

    fn check_hysteresis(&mut self, key: &str, active: bool) -> bool {
        let now = self.now();
        if active {
            let first_seen = if let Some(&(first, _)) = self.alert_timers.get(key) {
                first
            } else {
                now
            };
            self.alert_timers.insert(key.to_string(), (first_seen, now));
            return now.duration_since(first_seen) >= Duration::from_secs_f32(1.0);
        }

        if let Some(&(first_seen, last_seen)) = self.alert_timers.get(key)
            && now.duration_since(last_seen) < Duration::from_secs_f32(2.0)
        {
            return now.duration_since(first_seen) >= Duration::from_secs_f32(1.0);
        }

        self.alert_timers.remove(key);
        false
    }

    pub fn analyze_live(
        &mut self,
        car: &Car,
        session: &Session,
        setup: Option<&CarSetup>,
    ) -> Vec<Recommendation> {
        let mut recommendations = Vec::new();

        self.analyze_rejoin(self.now(), car, session, &mut recommendations);

        // **Drifting is not a fault.** Every rule below that is about grip —
        // the balance counters, the tyres' temperature and wear, camber,
        // pressure, rake — reads a car held sideways on purpose as a car in
        // trouble, and told drifters to fix the thing they were doing. Those
        // keep quiet in a drift session and while the driving is mostly
        // sideways; the brakes, the wheel and the fuel still speak. Drifting
        // has its own measure in `crate::drift`.
        if self.drifting(session) {
            self.analyze_brakes(car, &mut recommendations);
            self.analyze_strategy(car, session, &mut recommendations);
            self.analyze_ffb_clipping(car, &mut recommendations);
            crate::advice_order::into_a_plan(&mut recommendations, self.is_ru());
            return recommendations;
        }

        self.analyze_tyre_pressure(car, session, &mut recommendations);
        // Both of these are built on measurements a game may simply not make,
        // and a missing measurement reads as zero — which is a confident
        // verdict about a car nobody drove. ACC publishes core tyre
        // temperature and no tread across it at all; the camber rule *is*
        // inner minus outer, and the temperature band is written against the
        // mean of the three. Neither has anything to fall back on that is the
        // same physical quantity, so neither runs.
        // The temperature band runs on whatever the game measures a tyre with:
        // the mean of the tread where there is one, the core where there is
        // not. It used to be gated with the camber rule, which cost
        // Competizione every word about tyre temperature — on a game that
        // publishes a perfectly good core reading, and a driver on cold tyres
        // was told nothing at all. The rule says which quantity it judged, so
        // a core reading is never mistaken for a surface one.
        //
        // The camber rule stays behind the gate. It *is* inner minus outer,
        // and there is nothing to fall back on.
        self.analyze_tyre_temperature(car, &mut recommendations);
        if self.capabilities.tyre_edge_temps {
            self.analyze_camber(car, &mut recommendations);
        }
        if self.capabilities.tyre_wear {
            self.analyze_tyre_wear(car, &mut recommendations);
        }
        // The other half of the same trade. Competizione publishes no tyre
        // wear and does publish what is left of the brakes; Assetto Corsa is
        // the other way round. Neither game gets the other's rule.
        if self.capabilities.brake_wear {
            self.analyze_brake_wear(car, &mut recommendations);
        }
        self.analyze_suspension(car, &mut recommendations);
        self.analyze_brakes(car, &mut recommendations);
        self.analyze_brake_bias(setup, &mut recommendations);
        // Rake is front ride height minus rear, and a game that publishes
        // neither has no rake — see where it is accumulated.
        if self.capabilities.ride_height {
            self.analyze_aero(car, &mut recommendations);
        }

        self.analyze_driving_errors(&mut recommendations);
        self.analyze_strategy(car, session, &mut recommendations);
        self.analyze_ffb_clipping(car, &mut recommendations);

        // **A plan, not a pile**: the order a race engineer changes things
        // in, and a finding that waits on another says so — see
        // `advice_order`.
        crate::advice_order::into_a_plan(&mut recommendations, self.is_ru());

        recommendations
    }

    fn analyze_suspension(&mut self, _car: &Car, recs: &mut Vec<Recommendation>) {
        let ru = self.is_ru();
        // Which corners, not merely whether. The loop used to break on the
        // first one over the threshold, which was enough to raise the alert and
        // not enough to say anything about it — and a car bottoming on one rear
        // corner is a different problem from one bottoming on both fronts.
        const BOTTOMING_FRAMES: u32 = 30;
        let grounded: Vec<usize> = (0..4)
            .filter(|i| self.stats.bottoming_frames[*i] > BOTTOMING_FRAMES)
            .collect();
        let bottoming_detected = !grounded.is_empty();
        if self.check_hysteresis("bottoming", bottoming_detected) && bottoming_detected {
            recs.push(Recommendation {
                component: "Suspension".tr(ru).to_string(),
                category: "Bottoming".tr(ru).to_string(),
                severity: Severity::Critical,
                message: "The car is bottoming out".tr(ru).to_string(),
                action: "Increase ride height or stiffness".tr(ru).to_string(),
                parameters: vec![],
                confidence: 0.95,
                chain: Some(Chain {
                    cause: "the floor reaches the road over kerbs and compressions"
                        .tr(ru)
                        .to_string(),
                    effect: match ru {
                        true => format!(
                            "{}: {}",
                            Self::corner_phrase(&grounded, ru),
                            Self::frames_phrase(
                                grounded
                                    .iter()
                                    .map(|i| self.stats.bottoming_frames[*i])
                                    .max()
                                    .unwrap_or(0),
                                self.stats.total_frames,
                                ru
                            )
                        ),
                        false => format!(
                            "{}: {}",
                            Self::corner_phrase(&grounded, ru),
                            Self::frames_phrase(
                                grounded
                                    .iter()
                                    .map(|i| self.stats.bottoming_frames[*i])
                                    .max()
                                    .unwrap_or(0),
                                self.stats.total_frames,
                                ru
                            )
                        ),
                    },
                    confirm: tr_fmt(
                        "the bottoming count on {0} over the same lap, once it is raised",
                        ru,
                        &[&Self::corner_phrase_mid(&grounded, ru)],
                    ),
                    // One observation per corner that grounded, measured past
                    // the threshold rather than from zero — a corner one frame
                    // over is not the same finding as one forty frames over.
                    evidence: crate::confidence::Evidence::from_values(
                        grounded
                            .iter()
                            .map(|i| (self.stats.bottoming_frames[*i] - BOTTOMING_FRAMES) as f32),
                    ),
                }),
            });
        }
    }

    fn analyze_aero(&mut self, car: &Car, recs: &mut Vec<Recommendation>) {
        let ru = self.is_ru();
        if self.stats.high_speed_rake != 0.0
            && self.stats.low_speed_rake != 0.0
            && car.speed_kmh > 150.0
        {
            let rake_loss = self.stats.low_speed_rake - self.stats.high_speed_rake;
            if self.check_hysteresis("aero_rake", rake_loss > 10.0) && rake_loss > 10.0 {
                recs.push(Recommendation {
                    component: "Aerodynamics".tr(ru).to_string(),
                    category: "Rake Loss".to_string(),
                    severity: Severity::Warning,
                    message: tr_fmt(
                        "The rear sinks too far at speed (−{0} mm)",
                        ru,
                        &[&format!("{rake_loss:.1}")],
                    ),
                    action: "Stiffen Rear Springs or add Packers".tr(ru).to_string(),
                    parameters: vec![],
                    confidence: 0.85,
                    chain: Some(Chain {
                        cause: "downforce is squatting the rear, and the rake goes with it"
                            .tr(ru)
                            .to_string(),
                        effect: tr_fmt(
                            "-{0} mm between low and high speed",
                            ru,
                            &[&format!("{rake_loss:.1}")],
                        ),
                        confirm: "the rake difference at the same speed on your next laps"
                            .tr(ru)
                            .to_string(),
                        // One measurement, taken at one speed. It is a finding,
                        // not four corroborating observations, and saying so is
                        // the point of leaving this empty.
                        evidence: crate::confidence::Evidence::new(),
                    }),
                });
            }
        }
    }

    pub fn get_wizard_advice(&self) -> Vec<String> {
        let is_ru = self.config.language == Language::Russian;
        let mut advice = Vec::new();
        // A car with no wing is given the mechanical lines and not a fourth
        // one about a part it does not have — the same rule the balance
        // findings above follow. Nothing is invented to replace it: two real
        // changes are worth more than three with one that cannot be made.
        let aero = self.wing_to_adjust();

        match (&self.wizard_phase, &self.wizard_problem) {
            (WizardPhase::Entry, WizardProblem::Understeer) => {
                advice.push("Decrease Front Rebound".tr(is_ru).to_string());
                advice.push("Increase Rear Ride Height".tr(is_ru).to_string());
                advice.push("Move Brake Bias Rearwards".tr(is_ru).to_string());
            }
            (WizardPhase::Entry, WizardProblem::Oversteer) => {
                advice.push("Increase Front Rebound".tr(is_ru).to_string());
                advice.push("Move Brake Bias Forwards".tr(is_ru).to_string());
                if aero {
                    advice.push("Increase Front Wing".tr(is_ru).to_string())
                };
            }
            (WizardPhase::Apex, WizardProblem::Understeer) => {
                advice.push("Softer Front Springs".tr(is_ru).to_string());
                advice.push("Softer Front Anti-Roll Bar".tr(is_ru).to_string());
                advice.push("More Front Camber".tr(is_ru).to_string());
            }
            (WizardPhase::Apex, WizardProblem::Oversteer) => {
                advice.push("Softer Rear Springs".tr(is_ru).to_string());
                advice.push("Softer Rear Anti-Roll Bar".tr(is_ru).to_string());
                advice.push("Increase Front Ride Height".tr(is_ru).to_string());
            }
            (WizardPhase::Exit, WizardProblem::Understeer) => {
                advice.push("Increase Front Bump".tr(is_ru).to_string());
                advice.push("Stiffer Rear Springs".tr(is_ru).to_string());
                advice.push("Increase Diff Power".tr(is_ru).to_string());
            }
            (WizardPhase::Exit, WizardProblem::Oversteer) => {
                advice.push("Softer Rear Springs".tr(is_ru).to_string());
                advice.push("Decrease Rear Bump".tr(is_ru).to_string());
                advice.push("Decrease Diff Power".tr(is_ru).to_string());
                advice.push("Increase TC".tr(is_ru).to_string());
            }
            (_, WizardProblem::Instability) => {
                if aero {
                    advice.push("Increase Downforce (Wings)".tr(is_ru).to_string())
                };
                advice.push("More Rear Toe-In".tr(is_ru).to_string());
                advice.push("Stiffer Suspension Overall".tr(is_ru).to_string());
            }
        }
        advice
    }

    /// Whether the driver reads this in Russian.
    pub(crate) fn is_ru(&self) -> bool {
        self.config.language == Language::Russian
    }

    pub fn compare_setups_advice(&self, target: &CarSetup, reference: &CarSetup) -> Vec<String> {
        let mut advice = Vec::new();
        let ru = self.is_ru();

        // In words there is no wing to subtract: it says how many differ, and
        // the table beside it which.
        if let (Some(mine), Some(theirs)) = (&target.words, &reference.words) {
            let count = mine.differences(theirs).len().to_string();
            return vec![tr_fmt("Settings that differ: {0}", ru, &[&count])];
        }

        let aero_diff =
            (target.wing_1 + target.wing_2) as i32 - (reference.wing_1 + reference.wing_2) as i32;
        if aero_diff != 0 {
            advice.push(tr_fmt("Aero: {0}", ru, &[&format!("{aero_diff:+}")]));
        }

        let camber_f_diff =
            (target.camber_lf + target.camber_rf) - (reference.camber_lf + reference.camber_rf);
        if camber_f_diff.abs() > 2 {
            advice.push(tr_fmt(
                "Front Camber: {0}",
                ru,
                &[&format!("{camber_f_diff:+}")],
            ));
        }

        let avg_p_target: f32 =
            (target.pressure_lf + target.pressure_rf + target.pressure_lr + target.pressure_rr)
                as f32
                / 4.0;
        let avg_p_ref: f32 = (reference.pressure_lf
            + reference.pressure_rf
            + reference.pressure_lr
            + reference.pressure_rr) as f32
            / 4.0;
        if (avg_p_target - avg_p_ref).abs() > 1.0 {
            advice.push(tr_fmt(
                "Tyre Press: {0} PSI",
                ru,
                &[&format!("{:+.1}", avg_p_target - avg_p_ref)],
            ));
        }

        if advice.is_empty() {
            advice.push("No major differences".tr(ru).to_string());
        }
        advice
    }

    fn analyze_ffb_clipping(&mut self, car: &Car, recs: &mut Vec<Recommendation>) {
        // Switched off by a driver who has no wheel to feel it with. The
        // game computes the signal either way, so there is nothing to detect
        // and this is the only honest answer — see `AlertsConfig::ffb_advice`.
        if !self.config.alerts.ffb_advice {
            return;
        }
        let ru = self.is_ru();
        let clip_ratio = self.stats.ffb_clip_ratio();

        let is_clipping = clip_ratio > crate::force::TOO_OFTEN && car.speed_kmh > 10.0;

        if self.check_hysteresis("ffb_clip", is_clipping) && is_clipping {
            recs.push(Recommendation {
                component: "Force Feedback".tr(ru).to_string(),
                category: "Clipping".to_string(),
                severity: Severity::Warning,
                message: tr_fmt(
                    "FFB Clipping: {0}% of time",
                    ru,
                    &[&format!("{:.1}", clip_ratio * 100.0)],
                ),
                action: "Lower FFB Gain".tr(ru).to_string(),
                // **No parameter, because a clip ratio is not a slider.**
                //
                // This offered `Clip Ratio 16.51 % → 0.00 %`, and a
                // `Parameter` is the setting to change and the number to
                // change it to. The setting is the wheel's gain, which lives
                // in the driver's own software and is not a number this can
                // know; the clip ratio is what happens *after* they move it,
                // which is exactly what the chain's `confirm` already says.
                //
                // The same fault as the wear rule's `FL life 89.59 % →
                // 100.00 %`: a measurement dressed as an instruction, and the
                // more prominent half of the finding.
                parameters: Vec::new(),
                confidence: 1.0,
                chain: Some(Chain {
                    cause: "the signal is hitting its ceiling, and everything above it never reaches the wheel".tr(ru)
                    .to_string(),
                    effect: Self::frames_phrase(
                        self.stats.ffb_clip_frames,
                        self.stats.total_frames,
                        ru,
                    ),
                    // The one rule whose check is not "next lap": clipping
                    // answers to a slider, and the answer arrives in the corner
                    // after it is moved.
                    confirm: "the clipping share after lowering the gain — near zero through corners".tr(ru)
                    .to_string(),
                    evidence: crate::confidence::Evidence::new(),
                }),
            });
        }
    }

    /// Name a set of corners the way an engineer would say it out loud.
    ///
    /// Four separate lines saying the same thing about four wheels is four of
    /// the overlay's slots spent on one fact, and the driver reads "FL COLD /
    /// FR COLD / RL COLD / RR COLD" as noise rather than as "the tyres are not
    /// up to temperature yet". Which is what it means.
    /// A frame count with something to measure it against.
    ///
    /// The driving rules all count frames over a lap, and a bare "412 frames"
    /// means nothing to anybody: it is 7 seconds on one circuit and 12 on
    /// another. The share of the lap is the part a driver can act on, so it is
    /// said when the denominator exists and quietly left out when it does not —
    /// a percentage of nothing is the sort of confident zero this project keeps
    /// having to remove.
    fn frames_phrase(frames: u32, total: u32, ru: bool) -> String {
        if total == 0 {
            return tr_fmt("{0} frames", ru, &[&frames.to_string()]);
        }
        let share = frames as f32 / total as f32 * 100.0;
        tr_fmt(
            "{0} frames of the lap ({1} %)",
            ru,
            &[&frames.to_string(), &format!("{share:.0}")],
        )
    }

    fn corner_phrase(corners: &[usize], ru: bool) -> String {
        match corners {
            [] => String::new(),
            [only] => CORNER_NAMES[*only].to_string(),
            [0, 1] => "Fronts".tr(ru).to_string(),
            [2, 3] => "Rears".tr(ru).to_string(),
            [0, 2] => "Left side".tr(ru).to_string(),
            [1, 3] => "Right side".tr(ru).to_string(),
            [0, 1, 2, 3] => "All four".tr(ru).to_string(),
            many => many
                .iter()
                .map(|index| CORNER_NAMES[*index])
                .collect::<Vec<_>>()
                .join("/"),
        }
    }

    /// The same wheels in front of the part of them a line is about.
    ///
    /// `Fronts` is a noun, the front tyres themselves: "Fronts overheating" is
    /// right and "Fronts brakes overheating" is not. Russian says both with
    /// one word, which agrees with a part in the plural.
    fn before_noun(corners: &[usize], ru: bool) -> String {
        match corners {
            [0, 1, 2, 3] => "All".tr(ru).to_string(),
            _ if ru => Self::corner_phrase(corners, ru),
            [0, 1] => "Front".to_string(),
            [2, 3] => "Rear".to_string(),
            [0, 2] => "Left".to_string(),
            [1, 3] => "Right".to_string(),
            _ => Self::corner_phrase(corners, ru),
        }
    }

    /// "Front brakes overheating", and one brake is one brake. Said live and
    /// again when the lap is over.
    pub(crate) fn brakes_overheating(corners: &[usize], ru: bool) -> String {
        let what = match corners.len() {
            1 => "brake overheating",
            _ => "brakes overheating",
        };
        format!("{} {}", Self::before_noun(corners, ru), what.tr(ru))
    }

    /// The same phrase, for the middle of a sentence rather than the start of
    /// one.
    ///
    /// `corner_phrase` is capitalised because every message begins with it.
    /// The chain's `confirm` does not — "the hot pressure on All four after two
    /// laps" is the sort of thing that reads as machine-generated, which is
    /// exactly what this advice is trying not to sound like.
    ///
    /// Lowercased only when the phrase is a word. `FL`, `RR` and `FL/RR` are
    /// names and stay as they are — a blanket `to_lowercase` would print "fl",
    /// which is worse than the capital it fixed.
    fn corner_phrase_mid(corners: &[usize], ru: bool) -> String {
        let phrase = Self::corner_phrase(corners, ru);
        if phrase.chars().any(|c| c.is_lowercase()) {
            let mut chars = phrase.chars();
            match chars.next() {
                Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
                None => phrase,
            }
        } else {
            phrase
        }
    }

    /// Under the window it works in. **Its pressure is low because of that**:
    /// "add a little air" was said forty seconds into a race, of four tyres
    /// that were gaining it by themselves.
    fn is_cold(&self, car: &Car, wheel: usize) -> bool {
        let temp = self.judged_tyre_temp(car, wheel);
        judged_tyre_window(
            &self.config.alerts,
            self.car_class,
            self.capabilities.windows_unproven,
        )
        .is_some_and(|(least, _)| temp > 0.0 && temp < least)
    }

    fn analyze_tyre_pressure(
        &mut self,
        car: &Car,
        session: &Session,
        recs: &mut Vec<Recommendation>,
    ) {
        // Four zeros is a game that publishes no pressure on track — iRacing
        // measures it at a stop — and not four flat tyres. The guard the
        // temperature rule has; one tyre at zero is a puncture and is said.
        if car.tyre_pressure_psi.iter().all(|&psi| psi <= 0.0) {
            return;
        }

        let ru = self.is_ru();

        let compound_name = session.compound.to_string().to_lowercase();

        let class_name = compound_band(&compound_name);

        let grip = self.capabilities.track_grip.then_some(session.surface_grip);
        let unproven = self.capabilities.windows_unproven;
        let Some(target) =
            pressure_targets(&self.config, self.car_class, self.car_tyres, unproven, grip)
        else {
            return;
        };

        let mut low: Vec<usize> = Vec::new();
        let mut high: Vec<usize> = Vec::new();

        for (i, want) in target.iter().enumerate() {
            let pressure = car.tyre_pressure_psi[i];
            let (pressure_min, pressure_max) =
                pressure_window(&self.config, self.car_class, self.car_tyres, i);
            let is_error = pressure < pressure_min || pressure > pressure_max;

            let key = format!("pres_{}", i);
            if !self.check_hysteresis(&key, is_error) || car.speed_kmh <= 10.0 || !is_error {
                continue;
            }

            if pressure >= *want {
                high.push(i);
            } else if !self.is_cold(car, i) {
                low.push(i);
            }
        }

        for (corners, inflate) in [(&low, true), (&high, false)] {
            recs.extend(pressure_finding(
                &self.config,
                tr_fmt("Tyres ({0})", ru, &[class_name]),
                corners,
                inflate,
                &car.tyre_pressure_psi,
                &target,
            ));
        }
    }

    fn analyze_tyre_wear(&mut self, car: &Car, recs: &mut Vec<Recommendation>) {
        let ru = self.is_ru();

        // AC counts wear down from 100, so all four corners reading zero is not
        // four destroyed tyres — it is a session that has not published wear
        // yet. Without this the panel opens with four CRITICAL lines telling a
        // driver who just left the pits that every tyre is gone, which is the
        // kind of thing that gets an engineer ignored for the rest of the race.
        if car.tyre_wear.iter().all(|wear| *wear <= 0.0) {
            return;
        }

        // The second is its own threshold, not `warning - 2`. That derivation
        // made a tyre at 93.9 % life a CRITICAL "worn out" with the default
        // settings, which is a tyre most of the way through its first stint.
        let Some((warning_threshold, critical_threshold)) =
            judged_wear(&self.config.alerts, self.capabilities.windows_unproven)
        else {
            return;
        };

        let mut worn: Vec<usize> = Vec::new();
        let mut critical: Vec<usize> = Vec::new();

        for (i, wear) in car.tyre_wear.iter().copied().enumerate() {
            let is_worn = wear < warning_threshold;
            // The hysteresis is still per corner: it is per-corner state, and
            // one wheel picking up a flat spot should not reset the timers on
            // the other three. Only the reporting is grouped.
            if !self.check_hysteresis(&format!("wear_{}", i), is_worn) || !is_worn {
                continue;
            }
            if wear < critical_threshold {
                critical.push(i);
            } else {
                worn.push(i);
            }
        }

        // Read off before the closure: it needs them for the chain, and the
        // closure must not hold a borrow of `self` while `recs` is being
        // written through.
        let stint_laps = self.stats.stint_laps;
        let laps_left = self.stats.tyre_laps_remaining;

        let mut push = |corners: &[usize], severity: Severity| {
            if corners.is_empty() {
                return;
            }
            let lowest = corners
                .iter()
                .map(|i| car.tyre_wear[*i])
                .fold(f32::MAX, f32::min);
            let where_ = Self::corner_phrase(corners, ru);
            let where_low = Self::corner_phrase_mid(corners, ru);
            let what = if severity == Severity::Critical {
                "worn out"
            } else {
                "high wear"
            }
            .tr(ru);

            recs.push(Recommendation {
                component: "Tyres".tr(ru).to_string(),
                category: "Wear".tr(ru).to_string(),
                severity,
                // The number is what is left, and said so: "high wear: 85%"
                // reads as 85 % worn.
                message: format!(
                    "{where_}: {what}, {}",
                    tr_fmt("{0}% left", ru, &[&format!("{lowest:.0}")])
                ),
                action: "Go easy on the tyres until the stop".tr(ru)
                .to_string(),
                // **No parameters, because tyre life is not a setting.**
                //
                // This emitted one per corner — `FL life 89.59 % → 100.00 %` —
                // and a `Parameter` is the setting to change and the number to
                // change it to. Nobody can turn a tyre back to a hundred
                // percent; they stop, which is what the action already says.
                // The screen drew four rows of instruction that could not be
                // followed, above an action that could.
                //
                // Which corner is worst is worth knowing and belongs below, in
                // the effect, where it is an observation rather than an order.
                parameters: Vec::new(),
                confidence: 0.9,
                // Wear is the one finding whose cause is simply time: this set
                // has done these laps. What makes it worth chaining is the
                // check — a percentage means nothing to a driver deciding
                // whether to stop, and laps left does.
                chain: Some(Chain {
                    // A stint of zero laps is a real state rather than a missing
                    // number — a set can be past the warning before the first
                    // lap is complete — and "0 laps on this set" as the reason
                    // reads as a broken sentence rather than as the truth it is.
                    cause: if stint_laps > 0 {
                        tr_fmt("{0} laps on this set", ru, &[&stint_laps.to_string()])
                    } else {
                        "no complete lap on this set yet".tr(ru).to_string()
                    },
                    // Every corner in the group, not only the worst of them:
                    // a set wearing evenly and a set with one corner going are
                    // different problems, and the four numbers are the only
                    // thing that tells them apart. They used to be four rows
                    // of parameters; they are one line of measurement now.
                    effect: {
                        let each = corners
                            .iter()
                            .map(|i| {
                                format!("{} {:.1} %", CORNER_NAMES[*i], car.tyre_wear[*i])
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!("{where_} {lowest:.1}% \u{2014} {each}")
                    },
                    confirm: {
                        // From the worst corner in the group, not the average:
                        // a set is finished when one corner is.
                        let soonest = corners
                            .iter()
                            .map(|i| laps_left[*i])
                            .fold(f32::MAX, f32::min);
                        if soonest.is_finite() && soonest > 0.0 {
                            tr_fmt(
                                "the life on {0} at the end of the next lap: ~{1} laps left at this rate",
                                ru,
                                &[&where_low, &format!("{soonest:.0}")],
                            )
                        } else {
                            tr_fmt(
                                "the life on {0} at the end of the next lap",
                                ru,
                                &[&where_low],
                            )
                        }
                    },
                    // How far past the warning each corner is, rather than the
                    // life itself: four corners at 88–91 % are all a long way
                    // from zero and would agree trivially on the raw number.
                    evidence: crate::confidence::Evidence::from_values(
                        corners
                            .iter()
                            .map(|i| warning_threshold - car.tyre_wear[*i]),
                    ),
                }),
            });
        };

        push(&critical, Severity::Critical);
        push(&worn, Severity::Warning);
    }

    /// The camber a wheel is running, in degrees: below nought the top of the
    /// tyre leans in, on either side of the car.
    ///
    /// Nothing is turned here. A game that mirrors the sides is put right by
    /// its reader; turning them here as well had the front pair of an rFactor 2
    /// car, which does not, average out at nought.
    /// Public because the probe prints it beside the tread it explains.
    pub fn camber_degrees(car: &Car, corner: usize) -> f32 {
        car.camber_rad[corner].to_degrees()
    }

    /// Cornering ticks needed before the camber average is worth publishing:
    /// half a minute of load, most of a lap's bends to both sides.
    const CAMBER_MIN_FRAMES: u32 = 1800;

    /// What the inner and outer edges of a tyre say about its camber.
    ///
    /// Judged on `stats.camber_spread`, which is only sampled while the car is
    /// cornering — see the field. The instantaneous spread this used to read
    /// is near zero on every straight, so it published four Info lines about
    /// nothing every time the car left a corner.
    fn analyze_camber(&self, car: &Car, recs: &mut Vec<Recommendation>) {
        let ru = self.is_ru();
        let fmt = self.config.formatter();
        let ideal_spread = 8.0;

        let mut too_little: Vec<usize> = Vec::new();
        let mut too_much: Vec<usize> = Vec::new();
        for (i, &spread) in self.stats.camber_spread.iter().enumerate().take(4) {
            if self.stats.camber_frames[i] < Self::CAMBER_MIN_FRAMES {
                continue;
            }
            // Nothing between the edges is not a verdict: a degree is noise.
            if spread <= -EDGE_NOISE_C {
                too_little.push(i);
            } else if spread > 15.0 {
                too_much.push(i);
            }
        }

        // Four corners of one problem are one problem — the same grouping the
        // wear and pressure advice does, and for the same reason: the panel
        // shows eight lines, and four of them saying "FL", "FR", "RL", "RR"
        // about one setting crowds out everything else the engineer noticed.
        let mut push = |corners: &[usize], more_camber: bool| {
            if corners.is_empty() {
                return;
            }
            let where_ = Self::corner_phrase(corners, ru);
            // The worst corner of the group is the one worth naming: the
            // furthest from the window for too little camber, the hottest
            // inner edge for too much.
            let spread = corners
                .iter()
                .map(|i| self.stats.camber_spread[*i])
                .fold(f32::NAN, if more_camber { f32::min } else { f32::max });
            // AC publishes the camber it is running, so the advice can say what
            // to change *from*. The setup file cannot: `CAMBER_LF VALUE=-9` is
            // a step index into a range that lives inside the car's `data.acd`,
            // and printing it read as "now: -9" beside a car showing -1.3°.
            let now = corners
                .iter()
                .map(|i| Self::camber_degrees(car, *i))
                .sum::<f32>()
                / corners.len() as f32;
            let now_clause = if now.abs() > 0.05 {
                format!(" ({}: {now:.1}°)", "now".tr(ru))
            } else {
                String::new()
            };

            recs.push(Recommendation {
                component: "Suspension".tr(ru).to_string(),
                category: "Camber".tr(ru).to_string(),
                severity: if more_camber {
                    Severity::Info
                } else {
                    Severity::Warning
                },
                // The message hardcoded "C" while the parameter beside it
                // was labelled with the configured symbol, so with
                // Fahrenheit selected the user saw a Celsius number
                // labelled °F. A spread is a difference, so it converts
                // by scale only -- `format_temp` would add 32.
                // **Say which edge is hot, not that a patch is "inefficient".**
                // A driver who reads "contact patch inefficient" beside a
                // negative number has to work out for himself that it means the
                // outer edge — and one who has just set three and a half
                // degrees of negative camber reasonably reads the advice as
                // contradicting his own car.
                message: edge_hotter(&where_, spread, &fmt, ru),
                action: if more_camber {
                    tr_fmt(
                        "More negative camber{0}. If there is no more, a softer anti-roll bar",
                        ru,
                        &[&now_clause],
                    )
                } else {
                    tr_fmt(
                        "Less negative camber{0}. If there is no less, a stiffer anti-roll bar",
                        ru,
                        &[&now_clause],
                    )
                },
                // The inner-outer spread is what is *measured*; the camber is
                // what is turned, and this does not know it in degrees. The
                // effect and the confirm below already carry the spread and
                // the window it should land in, which is the same information
                // without pretending to be a setting. See the wear rule.
                parameters: Vec::new(),
                confidence: if more_camber { 0.7 } else { 0.8 },
                // The one rule that can say why, what it did, and how to know
                // whether the change worked — and the one the plan names,
                // because a camber verdict from a single cornering frame is
                // how this project learned to distrust its own certainty.
                //
                // The evidence is one observation per wheel in the group, each
                // already the mean of at least `CAMBER_MIN_FRAMES` frames of
                // load. That is what `averaged_over` is for: two settled
                // wheels are a finding, two frames are not, and the frame gate
                // above stops being a bolted-on precondition and becomes part
                // of how sure the advice says it is.
                chain: Some(Chain {
                    // **Which shoulder is working, the right way round.** Too
                    // little negative camber means the tyre stands up in a
                    // corner and the *outer* shoulder takes the load — that is
                    // why the advice is more camber. This said the outer
                    // shoulder was not being loaded, which is the reason to do
                    // the opposite, beside an action that did this. The
                    // debrief's wording for the same two cases, which is the
                    // one that was right.
                    cause: if more_camber {
                        "the tyre is standing too upright, so the outer shoulder takes the load in a corner"
                    } else {
                        "the tyre is leaning far enough that the inner shoulder carries the corner alone"
                    }
                    .tr(ru)
                    .to_string(),
                    effect: edge_hotter(&where_, spread, &fmt, ru),
                    confirm: tr_fmt(
                        "the same edges on your next laps: the inner one should be about {0} hotter",
                        ru,
                        &[&fmt.format_temp_delta(ideal_spread)],
                    ),
                    evidence: crate::confidence::Evidence::from_values(
                        corners.iter().map(|i| self.stats.camber_spread[*i]),
                    )
                    .averaged_over(
                        corners
                            .iter()
                            .map(|i| self.stats.camber_frames[*i])
                            .min()
                            .unwrap_or_default(),
                    ),
                }),
            });
        };

        push(&too_much, false);
        push(&too_little, true);
    }

    /// See the free function of this name.
    fn judged_tyre_temp(&self, car: &Car, wheel: usize) -> f32 {
        judged_tyre_temp(car, &self.capabilities, wheel)
    }

    fn analyze_tyre_temperature(&mut self, car: &Car, recs: &mut Vec<Recommendation>) {
        // Nothing measured at all — a session that has not published yet, or a
        // game that reports no tyre temperature of any kind. Four zeros is not
        // four frozen tyres, and it is the same guard the wear rule needs.
        if (0..4).all(|i| self.judged_tyre_temp(car, i) <= 0.0) {
            return;
        }

        // The window this class of car actually works in — see
        // `Engineer::tyre_window`, which falls back to the driver's own
        // numbers the moment they set any.
        let Some((min_temp, max_temp)) = judged_tyre_window(
            &self.config.alerts,
            self.car_class,
            self.capabilities.windows_unproven,
        ) else {
            return;
        };
        let ru = self.is_ru();

        if car.speed_kmh <= 100.0 {
            return;
        }

        let mut cold: Vec<usize> = Vec::new();
        let mut hot: Vec<usize> = Vec::new();

        for i in 0..4 {
            let temp = self.judged_tyre_temp(car, i);
            let out_of_band = temp < min_temp || temp > max_temp;
            // Same gate as the pressure and wear alerts. This ran on every
            // frame, so a tyre that stayed cold produced a fresh recommendation
            // dozens of times a second.
            if !self.check_hysteresis(&format!("tyre_temp_{}", i), out_of_band) {
                continue;
            }
            if temp < min_temp {
                cold.push(i);
            } else if temp > max_temp {
                hot.push(i);
            }
        }

        let formatter = self.config.formatter();
        // Which reading this verdict is about. A core temperature runs hotter
        // than the surface it is under, so a driver comparing it with a number
        // from a game that publishes the tread has to be told which they are
        // looking at.
        let measured = if self.capabilities.tyre_edge_temps {
            "tread".tr(ru)
        } else {
            "core".tr(ru)
        };

        if !cold.is_empty() {
            // The coldest of them and not their mean: a mean is a number no
            // wheel on any screen shows.
            let worst = cold
                .iter()
                .map(|i| self.judged_tyre_temp(car, *i))
                .fold(f32::MAX, f32::min);
            recs.push(Recommendation {
                component: "Tyres".tr(ru).to_string(),
                category: "Temperature".tr(ru).to_string(),
                severity: Severity::Warning,
                message: format!(
                    "{} {}: {} ({measured})",
                    Self::corner_phrase(&cold, ru),
                    "COLD".tr(ru),
                    formatter.format_temp(worst)
                ),
                action: "Warm the tyres".tr(ru).to_string(),
                parameters: vec![],
                confidence: 0.95,
                chain: Some(Chain {
                    cause: "not enough energy is going into the tyre to bring it into its window"
                        .tr(ru)
                        .to_string(),
                    effect: format!(
                        "{} {} ({} {})",
                        Self::corner_phrase(&cold, ru),
                        formatter.format_temp(worst),
                        "window from".tr(ru),
                        formatter.format_temp(min_temp)
                    ),
                    confirm: tr_fmt(
                        "the temperature on {0} after a lap at pace: the window starts at {1}",
                        ru,
                        &[
                            &Self::corner_phrase_mid(&cold, ru),
                            &formatter.format_temp(min_temp),
                        ],
                    ),
                    evidence: crate::confidence::Evidence::from_values(
                        cold.iter()
                            .map(|i| min_temp - self.judged_tyre_temp(car, *i)),
                    ),
                }),
            });
        }

        if !hot.is_empty() {
            let worst = hot
                .iter()
                .map(|i| self.judged_tyre_temp(car, *i))
                .fold(f32::MIN, f32::max);
            recs.push(Recommendation {
                component: "Tyres".tr(ru).to_string(),
                category: "Overheat".tr(ru).to_string(),
                severity: Severity::Critical,
                message: format!(
                    "{} {}: {} ({measured})",
                    Self::corner_phrase(&hot, ru),
                    "overheating".tr(ru),
                    formatter.format_temp(worst)
                ),
                action: "Cool the tyres".tr(ru).to_string(),
                parameters: vec![],
                confidence: 0.95,
                // Deliberately vague about the mechanism, because there are
                // three and this rule cannot tell them apart from a temperature
                // alone: too little pressure, too much slip, or a car simply
                // being asked for more than the compound has. Naming one would
                // be a guess dressed as a diagnosis; the check is the same
                // whichever it is.
                chain: Some(Chain {
                    cause: "the tyre is being given more energy than it can shed"
                        .tr(ru)
                        .to_string(),
                    effect: format!(
                        "{} {} ({} {})",
                        Self::corner_phrase(&hot, ru),
                        formatter.format_temp(worst),
                        "window to".tr(ru),
                        formatter.format_temp(max_temp)
                    ),
                    confirm: tr_fmt(
                        "{0} a lap after the change: it should be under {1}",
                        ru,
                        &[
                            &Self::corner_phrase_mid(&hot, ru),
                            &formatter.format_temp(max_temp),
                        ],
                    ),
                    evidence: crate::confidence::Evidence::from_values(
                        hot.iter()
                            .map(|i| self.judged_tyre_temp(car, *i) - max_temp),
                    ),
                }),
            });
        }
    }

    fn analyze_brakes(&mut self, car: &Car, recs: &mut Vec<Recommendation>) {
        let ru = self.is_ru();
        let ceilings: [Option<f32>; 4] = std::array::from_fn(|i| self.brake_ceiling(i));
        let over = |i: usize| ceilings[i].is_some_and(|ceiling| car.brake_temp_c[i] > ceiling);
        // Reported against whichever axle's ceiling was actually exceeded, so
        // the sentence names a number that applies to the corner it is about.
        let max_temp = (0..4)
            .filter(|i| over(*i))
            .filter_map(|i| ceilings[i])
            .fold(f32::MAX, f32::min);

        let mut cooking: Vec<usize> = Vec::new();
        for i in 0..4 {
            // Gated the way the pressure and wear alerts already are. Without
            // it this pushed a fresh recommendation on every single frame the
            // brake was over temperature — dozens a second, burying every
            // other message in the list.
            let too_hot = over(i);
            if self.check_hysteresis(&format!("brake_temp_{}", i), too_hot) && too_hot {
                cooking.push(i);
            }
        }

        if cooking.is_empty() {
            return;
        }

        // Both front brakes overheating is one thing to say, not two. The
        // corner names are FL/FR/RL/RR the way every neighbouring alert says
        // them — this used to number them "Brake 1" to "Brake 4", the only
        // place in the application that did.
        let hottest = cooking
            .iter()
            .map(|i| car.brake_temp_c[*i])
            .fold(0.0_f32, f32::max);
        let formatter = self.config.formatter();

        recs.push(Recommendation {
            component: "Brakes".tr(ru).to_string(),
            category: "Overheat".tr(ru).to_string(),
            severity: Severity::Critical,
            message: format!(
                "{}: {}",
                Self::brakes_overheating(&cooking, ru),
                formatter.format_temp(hottest)
            ),
            action: "Let the brakes cool".tr(ru).to_string(),
            parameters: vec![],
            confidence: 1.0,
            chain: Some(Chain {
                cause: "more energy is going into the brakes than they can shed"
                    .tr(ru)
                    .to_string(),
                effect: format!(
                    "{} {} ({} {})",
                    Self::corner_phrase(&cooking, ru),
                    formatter.format_temp(hottest),
                    "ceiling".tr(ru),
                    formatter.format_temp(max_temp)
                ),
                confirm: tr_fmt(
                    "the peak on {0} through the next lap: {1} is the ceiling",
                    ru,
                    &[
                        &Self::corner_phrase_mid(&cooking, ru),
                        &formatter.format_temp(max_temp),
                    ],
                ),
                evidence: crate::confidence::Evidence::from_values(
                    cooking.iter().map(|i| car.brake_temp_c[*i] - max_temp),
                ),
            }),
        });
    }

    /// How much brake is left, on a game that measures it.
    ///
    /// This is Competizione's answer to tyre wear, which it does not publish:
    /// over a GT3 stint the pads are the consumable that decides the race, and
    /// a driver who has to stop for pads and does not know it loses far more
    /// than a set of tyres.
    ///
    /// **The thresholds are millimetres and they are the honest kind of
    /// approximate.** A GT3 pad in ACC starts around 29 mm and a disc around
    /// 32; teams change pads long before there is nothing left, and the disc
    /// has a minimum well above zero. So the warning is set where a stop
    /// becomes worth planning rather than where the part fails, and the
    /// critical one where it stops being a plan. Both are the first thing to
    /// check against a real stint — see `docs/plan-acc.md` §10 — and neither
    /// is invented from nothing: they are the numbers the game's own dash
    /// treats as low.
    fn analyze_brake_wear(&mut self, car: &Car, recs: &mut Vec<Recommendation>) {
        let ru = self.is_ru();

        // The same guard the tyre-wear rule needs, for the same reason: a
        // session that has not published yet reads as four corners with no
        // brakes left, which is a CRITICAL line at the moment a driver leaves
        // the pits and the fastest way to be ignored for the rest of the race.
        if car.brake_pad_mm.iter().all(|mm| *mm <= 0.0) {
            return;
        }

        let mut low: Vec<usize> = Vec::new();
        let mut critical: Vec<usize> = Vec::new();
        for (i, pad) in car.brake_pad_mm.iter().copied().enumerate() {
            let is_low = pad < PAD_WARNING_MM;
            if !self.check_hysteresis(&format!("pad_{i}"), is_low) || !is_low {
                continue;
            }
            if pad < PAD_CRITICAL_MM {
                critical.push(i);
            } else {
                low.push(i);
            }
        }

        // The disc is a separate part with a separate life, and a car can
        // easily be fine on one and not the other.
        let thin_discs: Vec<usize> = (0..4)
            .filter(|i| {
                let thin = car.brake_disc_mm[*i] > 0.0 && car.brake_disc_mm[*i] < DISC_WARNING_MM;
                self.check_hysteresis(&format!("disc_{i}"), thin) && thin
            })
            .collect();

        let mut push = |corners: &[usize], severity: Severity, disc: bool| {
            if corners.is_empty() {
                return;
            }
            let measure = |i: &usize| {
                if disc {
                    car.brake_disc_mm[*i]
                } else {
                    car.brake_pad_mm[*i]
                }
            };
            let lowest = corners.iter().map(measure).fold(f32::MAX, f32::min);
            let floor = if disc {
                DISC_CRITICAL_MM
            } else {
                PAD_CRITICAL_MM
            };
            let where_ = Self::corner_phrase(corners, ru);
            let where_low = Self::corner_phrase_mid(corners, ru);
            let is_critical = severity == Severity::Critical;
            let what = if disc && corners.len() == 1 {
                "disc thin".tr(ru)
            } else if disc {
                "discs thin".tr(ru)
            } else if is_critical {
                "pads worn out".tr(ru)
            } else {
                "pads low".tr(ru)
            };

            recs.push(Recommendation {
                component: "Brakes".tr(ru).to_string(),
                category: "Wear".tr(ru).to_string(),
                severity,
                message: format!("{} {what}: {lowest:.1} mm", Self::before_noun(corners, ru)),
                action: if is_critical {
                    "Box".tr(ru).to_string()
                } else {
                    "Plan a stop".tr(ru).to_string()
                },
                // Pad and disc thickness is replaced, not set: the action is
                // to stop. Every corner is named in the effect instead, where
                // it is measurement — and all of them rather than the lowest,
                // because one pad going and four going evenly are different
                // problems.
                parameters: Vec::new(),
                confidence: 0.9,
                chain: Some(Chain {
                    cause: "braking energy is worn off the friction material, and there \
                            is a finite amount of it"
                        .tr(ru)
                        .to_string(),
                    effect: {
                        let each = corners
                            .iter()
                            .map(|i| format!("{} {:.1} mm", CORNER_NAMES[*i], measure(i)))
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!("{where_} {lowest:.1} mm \u{2014} {each}")
                    },
                    // Millimetres mean nothing to a driver deciding whether to
                    // stop; how fast they are going does. Two laps apart is
                    // the measurement that answers it, and it is one the
                    // driver can take without any tool but this screen.
                    confirm: tr_fmt(
                        "the same figure on {0} two laps from now: below {1} mm it is a stop \
                         rather than a plan",
                        ru,
                        &[&where_low, &format!("{floor:.0}")],
                    ),
                    // How far below the warning each corner is, rather than
                    // the thickness itself: four pads at 11 mm agree trivially
                    // on the raw number and say nothing about spread.
                    evidence: crate::confidence::Evidence::from_values(corners.iter().map(|i| {
                        measure(i)
                            - if disc {
                                DISC_WARNING_MM
                            } else {
                                PAD_WARNING_MM
                            }
                    })),
                }),
            });
        };

        push(&critical, Severity::Critical, false);
        push(&low, Severity::Warning, false);
        push(&thin_discs, Severity::Warning, true);
    }

    fn analyze_brake_bias(&self, setup: Option<&CarSetup>, recs: &mut Vec<Recommendation>) {
        let ru = self.is_ru();
        let total_lockups = self.stats.lockup_frames_front + self.stats.lockup_frames_rear;

        if total_lockups > 20 {
            let current_bias_str = if let Some(s) = setup {
                tr_fmt(" (now {0} %)", ru, &[&s.brake_bias.to_string()])
            } else {
                "".to_string()
            };

            if self.stats.lockup_frames_front > self.stats.lockup_frames_rear * 2 {
                recs.push(Recommendation {
                    component: "Brakes".tr(ru).to_string(),
                    category: "Bias".tr(ru).to_string(),
                    severity: Severity::Warning,
                    message: tr_fmt(
                        "The front wheels lock under braking{0}",
                        ru,
                        &[&current_bias_str],
                    ),
                    action: "Move the brake bias rearwards".tr(ru).to_string(),
                    parameters: vec![],
                    confidence: 0.85,
                    // Evidence left empty on purpose, and it is not laziness.
                    // What this rule has is two whole-lap counters, and two
                    // counts of *different* things are not two observations of
                    // one — feeding them to `Evidence` would measure how much
                    // the front disagrees with the rear, which is the finding
                    // rather than the corroboration. An empty evidence makes
                    // `confidence_level` fall back to the score above, which is
                    // the honest answer here.
                    chain: Some(Chain {
                        cause: "too much of the braking is landing on the front axle"
                            .tr(ru)
                            .to_string(),
                        effect: tr_fmt(
                            "{0} frames of front lock against {1} at the rear",
                            ru,
                            &[
                                &self.stats.lockup_frames_front.to_string(),
                                &self.stats.lockup_frames_rear.to_string(),
                            ],
                        ),
                        confirm: "front lockups on your next laps, after moving the bias back"
                            .tr(ru)
                            .to_string(),
                        evidence: crate::confidence::Evidence::new(),
                    }),
                });
            } else if self.stats.lockup_frames_rear > self.stats.lockup_frames_front * 2 {
                recs.push(Recommendation {
                    component: "Brakes".tr(ru).to_string(),
                    category: "Bias".tr(ru).to_string(),
                    severity: Severity::Critical,
                    message: tr_fmt(
                        "The rear wheels lock under braking{0}",
                        ru,
                        &[&current_bias_str],
                    ),
                    action: "Move the brake bias forwards".tr(ru).to_string(),
                    parameters: vec![],
                    confidence: 0.95,
                    chain: Some(Chain {
                        cause: "too much of the braking is landing on the rear axle"
                            .tr(ru)
                            .to_string(),
                        effect: tr_fmt(
                            "{0} frames of rear lock against {1} at the front",
                            ru,
                            &[
                                &self.stats.lockup_frames_rear.to_string(),
                                &self.stats.lockup_frames_front.to_string(),
                            ],
                        ),
                        confirm: "rear lockups on your next laps, after moving the bias forward"
                            .tr(ru)
                            .to_string(),
                        evidence: crate::confidence::Evidence::new(),
                    }),
                });
            }
        }
    }

    fn analyze_driving_errors(&mut self, recs: &mut Vec<Recommendation>) {
        let ru = self.is_ru();

        let is_coasting = self.stats.coasting_frames > 60;
        if self.check_hysteresis("coast", is_coasting) && is_coasting {
            recs.push(Recommendation {
                component: "Driving".tr(ru).to_string(),
                category: "Time Loss".tr(ru).to_string(),
                severity: Severity::Info,
                message: "Much coasting: neither throttle nor brake"
                    .tr(ru)
                    .to_string(),
                action: "Keep throttle or brake".tr(ru).to_string(),
                parameters: vec![],
                confidence: 0.7,
                // The whole-lap counters below all carry a chain with empty
                // evidence, and that is the design rather than a gap: one
                // counter is one observation however large it gets, and
                // `Evidence` exists to count observations that *corroborate*
                // each other. An empty one makes `confidence_level` fall back
                // to the score beside it, which is what these rules have always
                // been judged on. What they gain is the other three fields —
                // the mechanism, the measurement, and something to check.
                chain: Some(Chain {
                    cause: "the car is rolling unloaded where it should be braking or driving"
                        .tr(ru)
                        .to_string(),
                    effect: Self::frames_phrase(
                        self.stats.coasting_frames,
                        self.stats.total_frames,
                        ru,
                    ),
                    confirm: "the share of the next lap spent on neither pedal"
                        .tr(ru)
                        .to_string(),
                    evidence: crate::confidence::Evidence::new(),
                }),
            });
        }

        // **One balance, and one finding about it.** These were two
        // independent counters with a threshold each, and a lap understeers
        // in one corner and oversteers in another — so both fired, and the
        // panel carried "High Speed Understeer / More Front Wing" directly
        // above "High Speed Oversteer / More Rear Wing". Two instructions
        // that undo each other are worse than either alone: a driver who
        // follows both has changed nothing and stopped believing the rest.
        //
        // Reported from a session on a 90s Miata, where both lines stood
        // together on a car that has neither wing.
        //
        // The larger count wins, and how much larger it is becomes the
        // confidence: a car that only ever understeers reads exactly as it
        // did before.
        let (understeer, oversteer) = (self.stats.understeer_frames, self.stats.oversteer_frames);
        let leaning = understeer.max(oversteer);
        // A car near its limit does a little of both, and the debrief calls
        // that one balanced: an end has to do it twice as long as the other.
        let stands_out = leaning >= 2 * understeer.min(oversteer);
        // Sixty to the second, and the counters start again after a few
        // seconds: this is one corner. Half a second of it past the whole of
        // the tyre is any corner taken at the limit, so only a slide that goes
        // on is said here, and the balance over a lap is the debrief's to say.
        let long_enough = match self.capabilities.slip_of_grip {
            true => 120,
            false => 30,
        };
        if leaning > long_enough && stands_out && !self.front_unseen() {
            let understeering = understeer >= oversteer;
            let margin = (leaning - understeer.min(oversteer)) as f32 / leaning as f32;
            // 0.5 when the two are level, and the 0.85 these rules have
            // always carried when one of them is the whole story.
            let confidence = 0.5 + 0.35 * margin;

            // The ladder is what this car can actually be changed by. A wing
            // if it has one, the springs or the bar if it has those, and
            // otherwise the four things every car with a setup screen has —
            // which is not a consolation prize on a road car, it is the
            // adjustment that car is actually tuned with.
            let action = if self.wing_to_adjust() {
                if understeering {
                    "More Front Wing / Softer Front".tr(ru)
                } else {
                    "More Rear Wing".tr(ru)
                }
            } else if self.mechanical_balance() {
                if understeering {
                    "Softer Front Springs or Anti-Roll Bar".tr(ru)
                } else {
                    "Softer Rear Springs or Anti-Roll Bar".tr(ru)
                }
            } else if understeering {
                "Lower Front Pressures or More Front Camber".tr(ru)
            } else {
                "Lower Rear Pressures or More Rear Camber".tr(ru)
            };

            recs.push(Recommendation {
                component: "Balance".tr(ru).to_string(),
                category: if understeering {
                    "Understeer".to_string()
                } else {
                    "Oversteer".to_string()
                },
                severity: Severity::Warning,
                message: if understeering {
                    "High Speed Understeer".tr(ru)
                } else {
                    "High Speed Oversteer".tr(ru)
                }
                .to_string(),
                action: action.to_string(),
                parameters: vec![],
                confidence,
                chain: Some(Chain {
                    cause: if understeering {
                        "the front axle runs out of grip before the rear at speed".tr(ru)
                    } else {
                        "the rear axle runs out of grip before the front at speed".tr(ru)
                    }
                    .to_string(),
                    effect: Self::frames_phrase(leaning, self.stats.total_frames, ru),
                    // Deliberately not "the car will understeer less": whether
                    // this is the car or the driving is a different question,
                    // and `driver_vs_car` is what answers it over a stint.
                    confirm: if understeering {
                        "the understeer count on your next laps, after the change".tr(ru)
                    } else {
                        "the oversteer count on your next laps, after the change".tr(ru)
                    }
                    .to_string(),
                    evidence: crate::confidence::Evidence::new(),
                }),
            });
        }

        let is_scrubbing = self.stats.scrubbing_frames > 45;
        if self.check_hysteresis("scrubbing", is_scrubbing) && is_scrubbing {
            let excess = self.stats.current_excess_steer;
            recs.push(Recommendation {
                component: "Driving".tr(ru).to_string(),
                category: "Overdriving".tr(ru).to_string(),
                severity: Severity::Warning,
                message: tr_fmt(
                    "The wheel is turned {0}° too far, and the tyres slide",
                    ru,
                    &[&format!("{excess:.0}")],
                ),
                action: tr_fmt(
                    "Reduce steering angle by {0}°",
                    ru,
                    &[&format!("{excess:.0}")],
                ),
                parameters: vec![],
                confidence: 0.95,
                chain: Some(Chain {
                    cause: "more steering angle than the corner will take, so the tyres scrub"
                        .tr(ru)
                        .to_string(),
                    effect: tr_fmt(
                        "{0}, worst excess {1}°",
                        ru,
                        &[
                            &Self::frames_phrase(
                                self.stats.scrubbing_frames,
                                self.stats.total_frames,
                                ru,
                            ),
                            &format!("{excess:.0}"),
                        ],
                    ),
                    confirm: "the over-rotation count through the same corners next lap"
                        .tr(ru)
                        .to_string(),
                    evidence: crate::confidence::Evidence::new(),
                }),
            });
            self.stats.scrubbing_frames = 0;
            self.stats.current_excess_steer = 0.0;
        }
    }

    /// Fuel, and the two rules that deliberately have no chain.
    ///
    /// Every other rule in this file now states a mechanism, a measurement and
    /// something to check next time. These two do not, and the empty `chain`
    /// below is the finding rather than an omission:
    ///
    /// * there is **no mechanism** to state. "The fuel will not last" is
    ///   arithmetic on what is in the tank, not a chain of cause and effect —
    ///   writing one would mean inventing a story for a subtraction.
    /// * there is **nothing to check next time**, because the check is the same
    ///   number a lap later, and it is already on the screen. `confirm` exists
    ///   to make advice falsifiable; advice that restates its own input is
    ///   falsified by looking at it.
    ///
    /// A `Chain` filled in here would be three fields of ceremony that made the
    /// advice look better researched than it is, and that is the opposite of
    /// what the field is for.
    fn analyze_strategy(&self, car: &Car, session: &Session, recs: &mut Vec<Recommendation>) {
        let ru = self.is_ru();

        if self.stats.fuel_laps_remaining < self.config.alerts.fuel_warning_laps
            && self.stats.fuel_laps_remaining > 0.0
        {
            recs.push(Recommendation {
                component: "Strategy".tr(ru).to_string(),
                category: "Fuel".tr(ru).to_string(),
                severity: Severity::Critical,
                message: tr_fmt(
                    match self.stats.energy_ends_first {
                        true => "Energy left for {0} laps",
                        false => "Fuel left for {0} laps",
                    },
                    ru,
                    &[&format!("{:.1}", self.stats.fuel_laps_remaining)],
                ),
                action: "Box now".tr(ru).to_string(),
                parameters: vec![],
                confidence: 1.0,
                chain: None,
            });
        }

        // **Only a session that ends in a chequered flag.** This asks whether
        // the tank will see the finish, and practice, qualifying and superpole
        // have no finish to see: a clock counting down an hour of practice is
        // not a race distance, and the answer was "Short 5.7 L — save fuel or
        // box" to a driver doing exactly what practice is for. The Strategy
        // tab already knew the difference; the engineer did not, so the same
        // fact reached the driver two different ways.
        //
        // The FUEL LOW warning above is not gated and should not be: running
        // the tank dry ends a practice lap the same way it ends a race one.
        if !session.kind.has_no_finish()
            && (session.session_time_left_ms > 0.0 || session.total_laps > 0)
            && self.stats.fuel_consumption_rate > 0.0
        {
            // Whole laps, not the display fraction: a timed race runs until
            // the leader completes the lap the clock ran out on, and the lap
            // already in progress still has to be finished.
            let laps_remaining_in_race = crate::session_info::SessionTiming::laps_to_fuel_for(
                session.session_time_left_ms,
                session.best_lap_ms,
                session.last_lap_ms,
                session.total_laps,
                session.completed_laps,
                session.track_position,
            );

            if laps_remaining_in_race > 0.0 {
                let fuel_needed = (laps_remaining_in_race * self.stats.fuel_consumption_rate)
                    + self.config.fuel_safety_margin;
                let fuel_diff = car.fuel_litres - fuel_needed;

                if fuel_diff < -1.0 {
                    recs.push(Recommendation {
                        component: "Strategy".tr(ru).to_string(),
                        category: "Race Finish".tr(ru).to_string(),
                        severity: Severity::Warning,
                        message: tr_fmt(
                            "{0} L short of the finish",
                            ru,
                            &[&format!("{:.1}", fuel_diff.abs())],
                        ),
                        action: "Save fuel or stop".tr(ru).to_string(),
                        parameters: vec![Parameter {
                            name: "Need".to_string(),
                            current: car.fuel_litres,
                            target: fuel_needed,
                            unit: "L".to_string(),
                        }],
                        confidence: 0.8,
                        chain: None,
                    });
                }
            }
        }
    }
}

/// Which pressure band a compound belongs to, by name.
///
/// **Matched on substrings because the two games name compounds nothing
/// alike.** Assetto Corsa uses the tyre's own name — `street`, `sport`,
/// `semislick`, `wet` — and Competizione publishes exactly two, `dry_compound`
/// and `wet_compound`, whatever rubber is fitted underneath.
///
/// That difference was written down as a risk before anything measured it: an
/// ACC name matching none of AC's would fall through to the default band. It
/// does fall through, and the default is the right answer — every car in ACC
/// is a racing car on slicks, so `dry_compound` belongs in `Racing`, and
/// `wet_compound` reaches `Wet` on the substring it happens to share. Correct
/// by construction on one game and by luck on the other, which is exactly the
/// kind of thing that survives until somebody edits this list. Hence the
/// tests below naming both games' strings.
fn compound_band(compound_name: &str) -> &'static str {
    if compound_name.contains("street")
        || compound_name.contains("sport")
        || compound_name.contains("eco")
        || compound_name.contains("semislick")
    {
        "Street"
    } else if compound_name.contains("wet") || compound_name.contains("rain") {
        "Wet"
    } else {
        "Racing"
    }
}

#[cfg(test)]
mod compound_tests {
    use super::compound_band;

    /// The names Assetto Corsa publishes.
    #[test]
    fn assetto_corsa_compounds_land_where_they_should() {
        assert_eq!(compound_band("street"), "Street");
        assert_eq!(compound_band("sport"), "Street");
        assert_eq!(compound_band("semislick"), "Street");
        assert_eq!(compound_band("eco"), "Street");
        assert_eq!(compound_band("wet"), "Wet");
        assert_eq!(compound_band("rain"), "Wet");
        assert_eq!(compound_band("slicks (soft)"), "Racing");
    }

    /// The two Competizione publishes, read off the session recording in
    /// `tests_suite`: the graphics page carries `dry_compound` at offset 176.
    /// A GT3 on slicks must not be given a road car's target.
    #[test]
    fn competizione_compounds_land_where_they_should() {
        assert_eq!(
            compound_band("dry_compound"),
            "Racing",
            "every ACC car is a racing car on slicks"
        );
        assert_eq!(compound_band("wet_compound"), "Wet");
    }
}

#[cfg(test)]
mod tests {

    /// **Ten minutes in the garage and the engineer says so**, in the units
    /// the driver chose, and stops once the tyres are back.
    #[test]
    fn the_first_lap_after_a_break_is_called_a_warm_up() {
        use crate::games::reading::Status;
        use std::time::{Duration, Instant};

        let mut engineer = super::Engineer::new(&crate::config::AppConfig::default());
        let session = crate::games::Session {
            status: Status::Live,
            completed_laps: 6,
            ..Default::default()
        };
        let at = |speed_kmh: f32, temp: f32| crate::games::Car {
            speed_kmh,
            tyre_core_temp_c: [temp; 4],
            ..Default::default()
        };

        let start = Instant::now();
        let mut recs = Vec::new();
        engineer.analyze_rejoin(start, &at(180.0, 90.0), &session, &mut recs);
        for second in 1..=600 {
            engineer.analyze_rejoin(
                start + Duration::from_secs(second),
                &at(0.0, 62.0),
                &session,
                &mut recs,
            );
        }
        assert!(recs.is_empty(), "nothing is said while the car stands");

        engineer.analyze_rejoin(
            start + Duration::from_secs(601),
            &at(45.0, 62.0),
            &session,
            &mut recs,
        );
        let said = recs.first().expect("going out again after ten minutes");
        assert_eq!(said.category, "Rejoin");
        assert_eq!(said.severity, Severity::Warning, "28 degrees is cold");
        assert!(said.message.contains("10 min"), "{}", said.message);
        assert!(said.message.contains("28"), "{}", said.message);
        assert!(engineer.warming_up());

        recs.clear();
        engineer.analyze_rejoin(
            start + Duration::from_secs(700),
            &at(200.0, 88.0),
            &session,
            &mut recs,
        );
        assert!(recs.is_empty(), "warm again, and quiet again");
        assert!(!engineer.warming_up());
    }

    /// **The category is the stable half.** `component` goes through the
    /// translator, so a front end matching on it would find nothing the moment
    /// somebody ran the program in Russian — which is the mistake this
    /// question exists to stop anybody making.
    #[test]
    fn a_clipping_finding_knows_it_is_about_the_wheel() {
        let clipping = super::Recommendation {
            component: "Force Feedback".to_string(),
            category: "Clipping".to_string(),
            severity: Severity::Warning,
            message: String::new(),
            action: String::new(),
            parameters: Vec::new(),
            confidence: 0.5,
            chain: None,
        };
        assert!(clipping.is_about_force_feedback());

        let tyres = super::Recommendation {
            category: "Pressure".to_string(),
            ..clipping.clone()
        };
        assert!(!tyres.is_about_force_feedback());
    }

    /// **The number a screen prints and the number a finding quotes are one
    /// number.** The force-feedback screen shows the share of the session
    /// spent clipping; the engineer warns above five percent. Worked out in
    /// two places they would eventually disagree, and a driver would be told
    /// "not clipping" beside a warning that said otherwise.
    #[test]
    fn the_clipping_share_is_one_answer() {
        let mut stats = super::EngineerStats::new();
        assert_eq!(
            stats.ffb_clip_ratio(),
            0.0,
            "nothing has arrived, and that is not a division by nothing"
        );

        stats.total_frames = 200;
        stats.ffb_clip_frames = 0;
        assert_eq!(stats.ffb_clip_ratio(), 0.0);

        stats.ffb_clip_frames = 50;
        assert!((stats.ffb_clip_ratio() - 0.25).abs() < f32::EPSILON);

        stats.ffb_clip_frames = 200;
        assert!((stats.ffb_clip_ratio() - 1.0).abs() < f32::EPSILON);
    }

    /// The threshold the warning uses, stated against the accessor rather than
    /// against arithmetic written out again here.
    #[test]
    fn a_twentieth_of_the_session_is_where_the_warning_starts() {
        let mut stats = super::EngineerStats::new();
        stats.total_frames = 1_000;

        stats.ffb_clip_frames = 49;
        assert!(
            stats.ffb_clip_ratio() <= 0.05,
            "just under is not a warning"
        );

        stats.ffb_clip_frames = 51;
        assert!(stats.ffb_clip_ratio() > 0.05, "just over is");
    }

    /// The simulator publishes zero wear until a lap is done, and so does a
    /// real session before its first update. Neither means the tyres are gone.
    #[test]
    fn wear_of_zero_on_every_corner_is_no_data_rather_than_four_dead_tyres() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);

        let mut car = Car {
            tyre_wear: [0.0; 4],
            ..Default::default()
        };
        let mut recs = Vec::new();
        engineer.analyze_tyre_wear(&car, &mut recs);
        assert!(recs.is_empty(), "no wear data means no wear advice");

        // One corner reporting something plausible is data, and a corner at 40%
        // in that state is worth saying out loud. Alerts are held back for a
        // second before they are reported, so the timer is aged by hand here
        // rather than by sleeping through it.
        car.tyre_wear = [98.0, 97.0, 40.0, 96.0];
        let aged = std::time::Instant::now() - std::time::Duration::from_secs(2);
        engineer
            .alert_timers
            .insert("wear_2".to_string(), (aged, std::time::Instant::now()));

        let mut recs = Vec::new();
        engineer.analyze_tyre_wear(&car, &mut recs);
        assert!(
            recs.iter().any(|rec| rec.message.contains("RL")),
            "the worn corner is reported once there is data: {recs:?}"
        );
    }
    use super::{
        DISC_WARNING_MM, Engineer, PAD_CRITICAL_MM, PAD_WARNING_MM, Severity, WizardProblem,
        hot_pressure, pressure_window,
    };
    use crate::config::{AppConfig, PressureUnit};
    use crate::games::{Capabilities, Car, CarClass, Session};

    /// A stint played back faster than it was driven is judged by its own
    /// clock: a finding that has held for a second of it has held.
    #[test]
    fn a_replayed_stint_is_judged_by_its_own_clock() {
        let mut engineer = Engineer::new(&AppConfig::default());
        let start = std::time::Instant::now();
        engineer.at(start);
        assert!(!engineer.check_hysteresis("hot", true));
        engineer.at(start + std::time::Duration::from_millis(900));
        assert!(!engineer.check_hysteresis("hot", true));
        engineer.at(start + std::time::Duration::from_millis(1_100));
        assert!(engineer.check_hysteresis("hot", true));
        engineer.at(start + std::time::Duration::from_millis(4_000));
        assert!(!engineer.check_hysteresis("hot", false));
    }

    /// Age every alert timer past the one-second hold, so a test does not have
    /// to sleep through it.
    fn age_the_alerts(engineer: &mut Engineer) {
        let aged = std::time::Instant::now() - std::time::Duration::from_secs(2);
        let now = std::time::Instant::now();
        for key in [
            "wear_0",
            "wear_1",
            "wear_2",
            "wear_3",
            "tyre_temp_0",
            "tyre_temp_1",
            "tyre_temp_2",
            "tyre_temp_3",
            "pres_0",
            "pres_1",
            "pres_2",
            "pres_3",
            "brake_temp_0",
            "brake_temp_1",
            "brake_temp_2",
            "brake_temp_3",
            "pad_0",
            "pad_1",
            "pad_2",
            "pad_3",
            "disc_0",
            "disc_1",
            "disc_2",
            "disc_3",
        ] {
            engineer.alert_timers.insert(key.to_string(), (aged, now));
        }
    }

    /// Every rule that has a mechanism states one, and the two that do not say
    /// why in prose next to the `None`.
    ///
    /// Read off the source rather than off the output, and deliberately so: a
    /// behavioural test can only check the rules it manages to trigger, and the
    /// failure this guards against is a *new* rule added six months from now
    /// with `chain: None` copied from its neighbour. There is no telemetry that
    /// would provoke a rule nobody has written yet; there is a `grep`.
    #[test]
    fn no_rule_outside_the_fuel_pair_ships_without_an_explanation() {
        let source = include_str!("engineer.rs");
        let strategy = source
            .find("fn analyze_strategy")
            .expect("analyze_strategy is where the two exceptions live");
        // The function runs to the end of the `impl` block, which is the last
        // thing in it — everything after `mod tests` is this file's own tests
        // and has no rules in it.
        let tests = source.find("\nmod tests {").unwrap_or(source.len());

        let unexplained = source[..strategy].matches("chain: None").count();
        assert_eq!(
            unexplained, 0,
            "a rule before analyze_strategy has no chain. Either give it a \
             cause, an effect and something to check next run, or move it \
             beside the fuel rules and write down why it cannot have one."
        );

        let excused = source[strategy..tests].matches("chain: None").count();
        assert_eq!(
            excused, 2,
            "the fuel rules are the only two without a chain; if that changed, \
             the doc comment on analyze_strategy has to change with it"
        );
    }

    /// The rules a driver sees most can all say why, what, and what to check.
    ///
    /// The companion to the test above: that one proves nothing was left out,
    /// this one proves what was put in is not three empty strings.
    #[test]
    fn the_advice_a_driver_actually_sees_carries_a_usable_chain() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        age_the_alerts(&mut engineer);

        // Over pressure, over temperature, cooking brakes and a worn set, all
        // at once — four different analysers, four different shapes of chain.
        let car = Car {
            tyre_pressure_psi: [31.0, 31.2, 30.8, 31.1],
            tyre_core_temp_c: [120.0; 4],
            tyre_temp_inner_c: [120.0; 4],
            tyre_temp_middle_c: [120.0; 4],
            tyre_temp_outer_c: [120.0; 4],
            brake_temp_c: [900.0, 910.0, 880.0, 895.0],
            tyre_wear: [80.0, 81.0, 79.0, 82.0],
            speed_kmh: 180.0,
            ..Default::default()
        };
        let session = Session {
            surface_grip: 1.0,
            ..Default::default()
        };

        let mut recs = Vec::new();
        engineer.analyze_tyre_pressure(&car, &session, &mut recs);
        engineer.analyze_tyre_temperature(&car, &mut recs);
        engineer.analyze_brakes(&car, &mut recs);
        engineer.analyze_tyre_wear(&car, &mut recs);

        assert!(
            recs.len() >= 4,
            "this state should trip pressure, temperature, brakes and wear: {recs:?}"
        );
        for rec in &recs {
            // Phrased as an assertion rather than an unwrap because the
            // workspace denies `clippy::panic`, and a test is not exempt from a
            // lint that exists so a release build cannot abort on a driver
            // mid-race.
            assert!(
                rec.chain.is_some(),
                "{} produces no chain at all",
                rec.message
            );
            let Some(chain) = rec.chain.as_ref() else {
                continue;
            };
            // Captured by default, and printed anyway on purpose: the
            // simulator's telemetry sits inside every window, so
            // `engineer_probe` never trips these rules and there is nowhere
            // else to *read* the sentences they produce. `cargo test --
            // --nocapture` is that place. A `confirm` that is grammatical and
            // useless is not something an assertion can catch.
            println!(
                "{}\n    why:   {}\n    seen:  {}\n    check: {}",
                rec.message, chain.cause, chain.effect, chain.confirm
            );
            assert!(
                !chain.cause.trim().is_empty(),
                "{} states no mechanism",
                rec.message
            );
            assert!(
                !chain.effect.trim().is_empty(),
                "{} states no measurement",
                rec.message
            );
            // The field the whole idea rests on. Advice nobody can check is not
            // advice, and an empty string here is the failure that would be
            // easiest to ship without noticing.
            assert!(
                !chain.confirm.trim().is_empty(),
                "{} gives nothing to check next run",
                rec.message
            );
        }
    }

    /// Drive `phys` through `update` often enough for the camber average to
    /// have something behind it.
    /// The four flags, one at a time: a game that does not measure a thing
    /// must not have a verdict about it.
    ///
    /// This is the half of `Capabilities` that did not exist. The type was
    /// declared, documented and checked against a real capture, and then
    /// consulted by nobody — so on Assetto Corsa, which measures all four,
    /// nothing ever went wrong, and on the first game that does not it would
    /// have read four defaults as four measurements.
    mod capabilities {
        use super::*;

        /// A car in enough trouble that both gated rules have something to say
        /// about it, and the ungated ones do too.
        fn a_car_in_trouble() -> Car {
            Car {
                speed_kmh: 180.0,
                tyre_pressure_psi: [20.0; 4],
                tyre_wear: [70.0; 4],
                brake_temp_c: [950.0; 4],
                // Cooking, and the inner edge far hotter than the outer: too
                // much negative camber as well as too much heat.
                tyre_temp_inner_c: [140.0; 4],
                tyre_temp_middle_c: [130.0; 4],
                tyre_temp_outer_c: [118.0; 4],
                acc_g: [1.2, 1.0, 0.0],
                ..Default::default()
            }
        }

        /// "Tyres/Overheat", "Brakes/Overheat" — the component as well as the
        /// category, because two different rules both call their finding an
        /// overheat and only one of them rests on a tread temperature.
        fn advice_about(engineer: &mut Engineer, car: &Car) -> Vec<String> {
            age_the_alerts(engineer);
            drive(engineer, car, 1900);
            age_the_alerts(engineer);
            engineer
                .analyze_live(car, &Session::default(), None)
                .into_iter()
                .map(|rec| format!("{}/{}", rec.component, rec.category))
                .collect()
        }

        /// Both halves in one: everything measured says all of it, and nothing
        /// measured says only what does not depend on a measurement the game
        /// withheld. The brakes are in both lists, which is the control — a
        /// silent engineer would pass a test that only checked for absence.
        #[test]
        fn a_game_that_measures_nothing_still_says_what_it_can() {
            let config = AppConfig::default();
            let car = a_car_in_trouble();

            let mut complete = engineer_reading_a_complete_game(&config);
            let said = advice_about(&mut complete, &car);
            for expected in [
                "Tyres/Overheat",
                "Suspension/Camber",
                "Tyres/Wear",
                "Brakes/Overheat",
            ] {
                assert!(said.iter().any(|c| c == expected), "{expected}: {said:?}");
            }
            // The pressure rule names the compound it judged against —
            // "Tyres (Racing)" — so it is matched by what it found.
            assert!(said.iter().any(|c| c.ends_with("/Pressure")), "{said:?}");

            let mut blind = Engineer::new(&config);
            let said = advice_about(&mut blind, &car);
            assert!(
                said.iter().any(|c| c == "Brakes/Overheat"),
                "the brakes rest on no withheld measurement: {said:?}"
            );
            assert!(
                said.iter().any(|c| c.ends_with("/Pressure")),
                "nor does the pressure: {said:?}"
            );
            for withheld in ["Tyres/Overheat", "Suspension/Camber", "Tyres/Wear"] {
                assert!(
                    !said.iter().any(|c| c == withheld),
                    "{withheld} rests on a measurement this game does not make: {said:?}"
                );
            }
        }

        /// **A `Parameter` is a setting somebody can turn**, and four rules
        /// used one to carry a measurement.
        ///
        /// The widget that draws them says so in its own comment — "the
        /// numbers to change and what to change them to" — and CLAUDE.md says
        /// it again. Tyre life, the clip ratio, the camber rule's inner-outer
        /// spread and pad thickness are none of them settings: you pit, you
        /// move the wheel's gain, you change camber in degrees, you replace
        /// pads. Each was drawn as the most prominent half of its finding, and
        /// each was an instruction nobody could follow.
        ///
        /// The two that remain are settings with numbers: a cold pressure and
        /// litres of fuel.
        #[test]
        fn no_rule_offers_a_measurement_as_a_setting() {
            let config = AppConfig::default();
            let mut car = a_car_in_trouble();
            car.tyre_wear = [89.6, 92.0, 93.7, 94.2];
            car.brake_pad_mm = [3.1, 3.3, 4.0, 4.2];
            car.force_feedback = 1.4;

            let mut engineer = engineer_reading_a_complete_game(&config);
            for _ in 0..4 {
                let _ = advice_about(&mut engineer, &car);
            }
            let said = engineer.analyze_live(&car, &Session::default(), None);

            for one in &said {
                for parameter in &one.parameters {
                    let name = parameter.name.to_lowercase();
                    assert!(
                        !(name.contains("life")
                            || name.contains("clip")
                            || name.contains("i-o")
                            || name.contains("pad")
                            || name.contains("disc")),
                        "{}/{} offers `{}` as a setting, and it is a measurement",
                        one.component,
                        one.category,
                        parameter.name
                    );
                }
            }
        }

        /// **A `Parameter` is a setting somebody can turn.**
        ///
        /// The wear rule emitted one per corner — `FL life 89.59 % → 100.00 %`
        /// — and nobody can turn a tyre back to a hundred percent. The screen
        /// drew four rows of instruction that could not be followed, above an
        /// action that could: box. Which corner is worst is still said, in the
        /// effect, where it is an observation rather than an order.
        #[test]
        fn wear_gives_no_setting_to_change_because_there_is_none() {
            let config = AppConfig::default();
            let mut car = a_car_in_trouble();
            car.tyre_wear = [89.6, 92.0, 93.7, 94.2];

            let mut engineer = engineer_reading_a_complete_game(&config);
            let _ = advice_about(&mut engineer, &car);
            let said = engineer.analyze_live(&car, &Session::default(), None);
            let wear = said
                .iter()
                .find(|one| one.category.starts_with("Wear"))
                .expect("a set this far down is worth saying something about");

            assert!(
                wear.parameters.is_empty(),
                "nothing here is a setting: {:?}",
                wear.parameters
            );
            // And the four corners are still there, as measurement.
            let effect = &wear.chain.as_ref().expect("a chain").effect;
            for corner in ["FL", "FR", "RL", "RR"] {
                assert!(effect.contains(corner), "{corner} is missing from {effect}");
            }
        }

        /// **Rake is front ride height minus rear, and one game publishes
        /// neither.**
        ///
        /// The aero rule was protected by nothing but a `!= 0.0` guard on its
        /// own accumulators: with Competizione's zeros the rake is zero at
        /// every speed, so the guard held — until one frame of noise, after
        /// which a driver would be told to stiffen their rear springs because
        /// of a measurement their game never made. The camber rule has had a
        /// capability gate since it was written; this one needed it just as
        /// much and did not have it, and was found when the window started
        /// offering the second game.
        #[test]
        fn without_a_ride_height_there_is_no_rake_verdict() {
            let config = AppConfig::default();
            let mut car = a_car_in_trouble();
            // A rear that has dropped two centimetres at speed, which is what
            // the rule is looking for.
            car.speed_kmh = 200.0;
            car.ride_height_m = [0.050, 0.030];

            let mut complete = engineer_reading_a_complete_game(&config);
            // Twice, because the rule wants a low-speed reading and a
            // high-speed one before it can compare them.
            car.speed_kmh = 70.0;
            let _ = advice_about(&mut complete, &car);
            car.speed_kmh = 200.0;
            let _ = advice_about(&mut complete, &car);

            let mut blind = Engineer::new(&config);
            car.speed_kmh = 70.0;
            let _ = advice_about(&mut blind, &car);
            car.speed_kmh = 200.0;
            let said = advice_about(&mut blind, &car);
            assert!(
                !said.iter().any(|c| c.starts_with("Aerodynamics")),
                "a game that publishes no ride height has no rake to judge: {said:?}"
            );
        }

        /// Tyre wear alone. The rule reads a percentage that counts down from
        /// 100, and an unpublished one reads as zero — which is exactly the
        /// "four tyres WORN OUT" this project has already shipped once.
        #[test]
        fn without_tyre_wear_there_is_no_wear_verdict() {
            let config = AppConfig::default();
            let car = a_car_in_trouble();

            let mut engineer = Engineer::new(&config);
            engineer.update_capabilities(Capabilities {
                tyre_wear: false,
                ..Capabilities::all()
            });
            let said = advice_about(&mut engineer, &car);
            assert!(!said.iter().any(|c| c == "Tyres/Wear"), "{said:?}");
            assert!(
                said.iter().any(|c| c == "Tyres/Overheat"),
                "only the wear flag was taken away: {said:?}"
            );
        }

        /// Somebody with no wheel is not told to lower a gain they have not got.
        ///
        /// Reported by a driver on a pad: the game computes a force whether or
        /// not anything can feel it, so the clipping line arrived every lap
        /// for hardware that is not there.
        #[test]
        fn force_feedback_advice_can_be_switched_off() {
            let clipping_car = || {
                let mut car = a_car_in_trouble();
                car.speed_kmh = 120.0;
                car
            };
            // The rule waits a second before it speaks, which a test cannot
            // sit through: the timer is put back instead.
            let settled = |engineer: &mut Engineer| {
                let now = std::time::Instant::now();
                engineer.alert_timers.insert(
                    "ffb_clip".to_string(),
                    (now - std::time::Duration::from_secs(5), now),
                );
                engineer.stats.total_frames = 1000;
                engineer.stats.ffb_clip_frames = 200;
            };

            let config = AppConfig::default();
            let mut engineer = Engineer::new(&config);
            settled(&mut engineer);
            let mut said = Vec::new();
            engineer.analyze_ffb_clipping(&clipping_car(), &mut said);
            assert_eq!(said.len(), 1, "on by default: {said:?}");
            assert_eq!(said[0].component, "Force Feedback");

            let config = AppConfig {
                alerts: crate::config::AlertsConfig {
                    ffb_advice: false,
                    ..AppConfig::default().alerts
                },
                ..AppConfig::default()
            };
            let mut engineer = Engineer::new(&config);
            settled(&mut engineer);
            let mut said = Vec::new();
            engineer.analyze_ffb_clipping(&clipping_car(), &mut said);
            assert!(said.is_empty(), "switched off and still said it: {said:?}");
        }

        /// **The two halves of a balance cannot both be true.**
        ///
        /// They were two counters with a threshold each, so a lap that
        /// understeered into one corner and oversteered out of another
        /// published both — "More Front Wing" directly above "More Rear
        /// Wing". Reported from a real session.
        #[test]
        fn the_balance_is_one_finding_and_never_both() {
            let config = AppConfig::default();
            let mut engineer = Engineer::new(&config);
            engineer.stats.total_frames = 600;
            engineer.stats.understeer_frames = 120;
            engineer.stats.oversteer_frames = 60;

            let mut said = Vec::new();
            engineer.analyze_driving_errors(&mut said);
            let balance: Vec<&crate::engineer::Recommendation> = said
                .iter()
                .filter(|one| one.component == "Balance")
                .collect();

            assert_eq!(
                balance.len(),
                1,
                "one balance finding, not two: {balance:?}"
            );
            assert_eq!(balance[0].category, "Understeer", "the larger count wins");
            assert!(
                balance[0].confidence < 0.7,
                "a car that does both is not a confident verdict: {}",
                balance[0].confidence
            );

            // Nearly level, and there is nothing to change.
            engineer.stats.oversteer_frames = 90;
            let mut said = Vec::new();
            engineer.analyze_driving_errors(&mut said);
            assert!(said.iter().all(|one| one.component != "Balance"));
        }

        /// Where a slip of 1 is the whole tyre, a car at its limit has half a
        /// second of it in a corner.
        #[test]
        fn a_second_of_sliding_in_a_corner_is_not_a_setup_to_change() {
            let mut engineer = Engineer::new(&AppConfig::default());
            engineer.update_capabilities(crate::games::assetto_corsa::CAPABILITIES);
            let mut balance = |frames| {
                engineer.stats.total_frames = 6000;
                engineer.stats.understeer_frames = frames;
                let mut said = Vec::new();
                engineer.analyze_driving_errors(&mut said);
                said.iter().any(|one| one.component == "Balance")
            };
            assert!(!balance(60));
            assert!(balance(180));
        }

        /// And a car that only ever understeers still reads as it always did.
        #[test]
        fn a_car_that_only_understeers_is_said_with_the_old_confidence() {
            let config = AppConfig::default();
            let mut engineer = Engineer::new(&config);
            engineer.stats.total_frames = 600;
            engineer.stats.understeer_frames = 200;
            engineer.stats.oversteer_frames = 0;

            let mut said = Vec::new();
            engineer.analyze_driving_errors(&mut said);
            let one = said
                .iter()
                .find(|one| one.component == "Balance")
                .expect("a balance finding");
            assert_eq!(one.category, "Understeer");
            assert!((one.confidence - 0.85).abs() < 0.001, "{}", one.confidence);
        }

        /// **Nothing is recommended that the car has not got.**
        ///
        /// The 90s Miata this was reported from adjusts pressures, camber,
        /// toe, gears and fuel — no wing, no bar, no springs — and was being
        /// told to add front wing.
        #[test]
        fn a_car_with_no_wing_and_no_bar_is_told_what_it_can_change() {
            use crate::games::catalogue::Adjustables;
            let config = AppConfig::default();
            let mut engineer = Engineer::new(&config);
            engineer.update_car_adjustables(Some(Adjustables::default()));
            engineer.stats.total_frames = 600;
            engineer.stats.understeer_frames = 200;

            let mut said = Vec::new();
            engineer.analyze_driving_errors(&mut said);
            let one = said
                .iter()
                .find(|one| one.component == "Balance")
                .expect("a balance finding");
            assert!(
                !one.action.contains("Wing") && !one.action.contains("Anti-Roll"),
                "a car with neither was told about both: {}",
                one.action
            );
            assert!(
                one.action.contains("Pressure") || one.action.contains("Camber"),
                "{}",
                one.action
            );
        }

        /// And one that has a wing is still told about it.
        #[test]
        fn a_car_with_a_wing_is_still_told_about_the_wing() {
            use crate::games::catalogue::Adjustables;
            let config = AppConfig::default();
            let mut engineer = Engineer::new(&config);
            engineer.update_car_adjustables(Some(Adjustables {
                wing: true,
                ..Adjustables::default()
            }));
            engineer.stats.total_frames = 600;
            engineer.stats.oversteer_frames = 200;

            let mut said = Vec::new();
            engineer.analyze_driving_errors(&mut said);
            let one = said
                .iter()
                .find(|one| one.component == "Balance")
                .expect("a balance finding");
            assert!(one.action.contains("Wing"), "{}", one.action);
        }

        /// Tread temperature gates the camber advice, and only that.
        ///
        /// It used to gate the temperature band as well, which is what this
        /// test was written for — and it was wrong: the band judges a number,
        /// and a game with no tread has a core reading to judge instead. What
        /// has no substitute is inner minus outer. The car here has neither,
        /// so both stay silent.
        #[test]
        fn without_tread_temperatures_there_is_no_camber_or_temperature_verdict() {
            let config = AppConfig::default();
            let car = a_car_in_trouble();

            let mut engineer = Engineer::new(&config);
            engineer.update_capabilities(Capabilities {
                tyre_edge_temps: false,
                ..Capabilities::all()
            });
            let said = advice_about(&mut engineer, &car);
            assert!(!said.iter().any(|c| c == "Suspension/Camber"), "{said:?}");
            assert!(!said.iter().any(|c| c == "Tyres/Overheat"), "{said:?}");
            assert!(
                said.iter().any(|c| c == "Tyres/Wear"),
                "only the tread flag was taken away: {said:?}"
            );
            assert!(
                said.iter().any(|c| c == "Brakes/Overheat"),
                "the brakes are measured and still cooking: {said:?}"
            );
        }

        /// The same telemetry, two classes of car, two different verdicts.
        ///
        /// This is the whole point of knowing what is being driven. 520 °C at
        /// the front is a GT3 working properly and a road car with boiled
        /// fluid; 78 °C is a warm GT3 tyre and a cold Formula one. One band
        /// for both — which is what this application had — is wrong for almost
        /// every car and merely quiet for the rest.
        #[test]
        fn the_same_numbers_mean_different_things_to_different_cars() {
            let config = AppConfig::default();
            let car = Car {
                speed_kmh: 180.0,
                // Inside a GT3's window (75–100) and under a Formula car's
                // (85–110): the same number, two answers.
                tyre_core_temp_c: [78.0; 4],
                brake_temp_c: [520.0, 520.0, 260.0, 260.0],
                ..Default::default()
            };
            let capabilities = Capabilities {
                tyre_edge_temps: false,
                ..Capabilities::all()
            };

            let verdicts = |class: crate::games::CarClass| {
                let mut engineer = Engineer::new(&config);
                engineer.update_capabilities(capabilities);
                engineer.update_car_class(class);
                age_the_alerts(&mut engineer);
                drive(&mut engineer, &car, 120);
                age_the_alerts(&mut engineer);
                engineer
                    .analyze_live(&car, &Session::default(), None)
                    .into_iter()
                    .map(|rec| format!("{}/{}", rec.component, rec.category))
                    .collect::<Vec<_>>()
            };

            // A GT3 at 78 °C on 520 °C fronts is a car doing its job.
            let gt3 = verdicts(crate::games::CarClass::Gt3);
            assert!(
                !gt3.iter()
                    .any(|v| v == "Tyres/Overheat" || v == "Brakes/Overheat"),
                "nothing here is wrong with a GT3: {gt3:?}"
            );

            // The same readings on a road car are brakes a long way past
            // their ceiling.
            let road = verdicts(crate::games::CarClass::Road);
            assert!(
                road.iter().any(|v| v == "Brakes/Overheat"),
                "520 C is not a road car's brakes: {road:?}"
            );

            // And a Formula car wants its tyres hotter than this, so the same
            // reading is cold rather than fine.
            let formula = verdicts(crate::games::CarClass::Formula);
            assert!(
                formula.iter().any(|v| v == "Tyres/Temperature"),
                "78 C is under a Formula tyre's window: {formula:?}"
            );
        }

        /// **No numbers for this car, no verdict from another's.**
        ///
        /// Two ways of having none: a class the table leaves empty, and a game
        /// the table was never held against. Everything here is far outside
        /// every window there is, so one borrowed band and this speaks.
        #[test]
        fn a_car_with_no_window_is_told_nothing_about_its_tyres() {
            let car = Car {
                speed_kmh: 180.0,
                tyre_pressure_psi: [15.0, 15.0, 40.0, 40.0],
                tyre_core_temp_c: [20.0, 20.0, 160.0, 160.0],
                brake_temp_c: [1_200.0; 4],
                ..Default::default()
            };
            let about = |config: &AppConfig, class: CarClass, unproven: bool| {
                let mut engineer = Engineer::new(config);
                engineer.update_capabilities(Capabilities {
                    tyre_edge_temps: false,
                    tyre_wear: false,
                    windows_unproven: unproven,
                    ..Capabilities::all()
                });
                engineer.update_car_class(class);
                age_the_alerts(&mut engineer);
                drive(&mut engineer, &car, 120);
                age_the_alerts(&mut engineer);
                let mut said: Vec<String> = engineer
                    .analyze_live(&car, &Session::default(), None)
                    .into_iter()
                    .map(|rec| rec.category)
                    .filter(|c| ["Pressure", "Temperature", "Overheat"].contains(&c.as_str()))
                    .collect();
                said.sort();
                said.dedup();
                said
            };
            let all = ["Overheat", "Pressure", "Temperature"];
            let untouched = AppConfig::default();

            for class in [CarClass::Kart, CarClass::StockCar, CarClass::OffRoad] {
                assert!(about(&untouched, class, false).is_empty(), "{class:?}");
            }
            for class in [CarClass::Gt3, CarClass::Prototype, CarClass::Unknown] {
                assert!(about(&untouched, class, true).is_empty(), "{class:?}");
                assert_eq!(
                    about(&untouched, class, false),
                    all,
                    "{class:?}: the control"
                );
            }

            // A driver who typed their own is judged by them, in any car.
            let mut mine = AppConfig::default();
            mine.alerts.tyre_temp_max = 101.0;
            mine.alerts.brake_temp_max = 777.0;
            mine.alerts.tyre_pressure_min = 22.0;
            assert_eq!(about(&mine, CarClass::Kart, false), all);
            assert_eq!(about(&mine, CarClass::Gt3, true), all);
            let target = AppConfig {
                target_hot_pressure_front: 24.0,
                target_hot_pressure_rear: 24.0,
                ..AppConfig::default()
            };
            assert_eq!(about(&target, CarClass::Gt3, true), ["Pressure"]);
        }

        /// A car nobody recognised keeps the driver's own numbers.
        ///
        /// The same distinction the capability flags draw: not knowing and
        /// knowing a default are different answers, and a mod pressed into a
        /// class it may not be in is a wrong verdict rather than a missing one.
        #[test]
        fn an_unknown_car_is_judged_by_the_drivers_own_settings() {
            let config = AppConfig::default();
            let mut engineer = Engineer::new(&config);
            engineer.update_car_class(crate::games::CarClass::Unknown);
            assert_eq!(
                engineer.tyre_window(),
                (config.alerts.tyre_temp_min, config.alerts.tyre_temp_max),
                "an unclassified car is judged by whatever the driver has set"
            );

            // ...and a driver who has set their own numbers keeps them even on
            // a car the table knows.
            let mut mine = AppConfig::default();
            mine.alerts.tyre_temp_min = 88.0;
            mine.alerts.tyre_temp_max = 104.0;
            let mut engineer = Engineer::new(&mine);
            engineer.update_car_class(crate::games::CarClass::Gt3);
            assert_eq!(
                engineer.tyre_window(),
                (88.0, 104.0),
                "a number somebody typed outranks a table"
            );
        }

        /// **The number is one a driver can find.** Two fronts at 108 and 102
        /// were reported as 105, which no table on any screen had in it.
        #[test]
        fn hot_tyres_are_given_the_hottest_of_them() {
            let config = AppConfig::default();
            let car = Car {
                speed_kmh: 180.0,
                tyre_core_temp_c: [131.0, 121.0, 90.0, 90.0],
                ..Default::default()
            };
            let mut engineer = Engineer::new(&config);
            engineer.update_capabilities(Capabilities {
                tyre_edge_temps: false,
                ..Capabilities::all()
            });
            age_the_alerts(&mut engineer);
            drive(&mut engineer, &car, 120);
            age_the_alerts(&mut engineer);
            let advice = engineer.analyze_live(&car, &Session::default(), None);
            let hot = advice
                .iter()
                .find(|rec| rec.category == "Overheat" && rec.component == "Tyres")
                .expect("two tyres over any window");
            assert!(hot.message.contains("131"), "{}", hot.message);
        }

        /// A game that measures the core and not the tread still gets a
        /// temperature verdict — on the core, and saying so.
        ///
        /// This is what Competizione lost by having the band gated with the
        /// camber rule: a driver on tyres a long way outside their window was
        /// told nothing at all, on a game that publishes a perfectly good
        /// reading of them.
        #[test]
        fn a_core_temperature_is_judged_and_named() {
            let config = AppConfig::default();
            // Well over the default 105 °C ceiling, and nothing in the tread
            // fields — which is exactly what ACC's pages look like.
            let car = Car {
                speed_kmh: 180.0,
                tyre_core_temp_c: [128.0; 4],
                ..Default::default()
            };

            let mut engineer = Engineer::new(&config);
            engineer.update_capabilities(Capabilities {
                tyre_edge_temps: false,
                ..Capabilities::all()
            });
            age_the_alerts(&mut engineer);
            drive(&mut engineer, &car, 120);
            age_the_alerts(&mut engineer);
            let advice = engineer.analyze_live(&car, &Session::default(), None);

            let overheat = advice
                .iter()
                .find(|rec| rec.category == "Overheat" && rec.component == "Tyres")
                .expect("a tyre overheating on its core reading is still overheating");
            assert!(
                overheat.message.contains("core"),
                "the verdict has to say which measurement it judged: {}",
                overheat.message
            );
            assert!(
                !advice.iter().any(|rec| rec.category == "Camber"),
                "and the camber rule stays gone: it is inner minus outer"
            );
        }

        /// The other half: a game that publishes neither is still silent.
        #[test]
        fn a_game_with_no_tyre_temperature_at_all_says_nothing_about_it() {
            let config = AppConfig::default();
            let car = Car {
                speed_kmh: 180.0,
                ..Default::default()
            };

            let mut engineer = Engineer::new(&config);
            engineer.update_capabilities(Capabilities::all());
            age_the_alerts(&mut engineer);
            drive(&mut engineer, &car, 120);
            age_the_alerts(&mut engineer);
            let advice = engineer.analyze_live(&car, &Session::default(), None);
            assert!(
                !advice
                    .iter()
                    .any(|rec| rec.component == "Tyres" && rec.category != "Wear"),
                "four zeros are not four frozen tyres: {advice:?}"
            );
        }

        /// Brake wear is the trade Competizione makes: no tyre wear, and what
        /// is left of the pads instead. Neither game gets the other's rule.
        #[test]
        fn brake_wear_is_reported_only_by_a_game_that_measures_it() {
            let config = AppConfig::default();
            let mut car = a_car_in_trouble();
            car.brake_pad_mm = [7.0; 4];
            car.brake_disc_mm = [31.0; 4];

            let mut measures_it = Engineer::new(&config);
            measures_it.update_capabilities(Capabilities::all());
            let said = advice_about(&mut measures_it, &car);
            assert!(
                said.iter().any(|c| c == "Brakes/Wear"),
                "seven millimetres of pad is a stop: {said:?}"
            );

            let mut does_not = Engineer::new(&config);
            does_not.update_capabilities(Capabilities {
                brake_wear: false,
                ..Capabilities::all()
            });
            let said = advice_about(&mut does_not, &car);
            assert!(!said.iter().any(|c| c == "Brakes/Wear"), "{said:?}");
            assert!(
                said.iter().any(|c| c == "Brakes/Overheat"),
                "only the wear flag was taken away: {said:?}"
            );
        }

        /// The same guard tyre wear needs, for the same reason: a session that
        /// has not published yet reads as a car with no brakes left, and four
        /// CRITICAL lines at the moment somebody leaves the pits is how an
        /// engineer gets ignored for the rest of the race.
        #[test]
        fn brakes_nobody_has_measured_are_not_worn_out() {
            let config = AppConfig::default();
            let car = a_car_in_trouble();
            assert_eq!(car.brake_pad_mm, [0.0; 4], "nothing published");

            let mut engineer = Engineer::new(&config);
            engineer.update_capabilities(Capabilities::all());
            let said = advice_about(&mut engineer, &car);
            assert!(!said.iter().any(|c| c == "Brakes/Wear"), "{said:?}");
        }

        /// No pressure on any wheel is nobody measuring; none on one is a
        /// puncture.
        #[test]
        fn four_unmeasured_pressures_are_not_four_flat_tyres() {
            let says_pressure = |tyre_pressure_psi: [f32; 4]| {
                let car = Car {
                    speed_kmh: 180.0,
                    tyre_pressure_psi,
                    ..Default::default()
                };
                let mut engineer = Engineer::new(&AppConfig::default());
                engineer.update_capabilities(Capabilities::all());
                age_the_alerts(&mut engineer);
                drive(&mut engineer, &car, 120);
                age_the_alerts(&mut engineer);
                engineer
                    .analyze_live(&car, &Session::default(), None)
                    .iter()
                    .any(|rec| rec.category.ends_with("Pressure"))
            };
            assert!(!says_pressure([0.0; 4]));
            assert!(says_pressure([0.0, 27.5, 27.5, 27.5]));
        }

        /// A game that publishes no track grip must not have one invented for
        /// it. The pressure target picks up a green-track allowance from
        /// `surface_grip`, and an unpublished zero clamps to the greenest
        /// track there is — so the allowance is added on every lap of every
        /// session, and the driver is told to run pressures nobody asked for.
        #[test]
        fn an_unmeasured_track_grip_adds_nothing_to_the_pressure_target() {
            let config = AppConfig::default();
            // Under the target either way, so the rule fires in both runs and
            // the difference is in the number it names.
            let car = Car {
                speed_kmh: 180.0,
                tyre_pressure_psi: [20.0; 4],
                ..Default::default()
            };
            // Nothing published: zero, which is what a game that does not
            // measure it leaves behind.
            let session = Session::default();

            let target_of = |capabilities: Capabilities| {
                let mut engineer = Engineer::new(&config);
                engineer.update_capabilities(capabilities);
                age_the_alerts(&mut engineer);
                drive(&mut engineer, &car, 120);
                age_the_alerts(&mut engineer);
                engineer
                    .analyze_live(&car, &session, None)
                    .into_iter()
                    .find(|rec| rec.category.ends_with("Pressure"))
                    .and_then(|rec| rec.parameters.first().map(|p| p.target))
            };

            let believed = target_of(Capabilities::all()).expect("a pressure verdict");
            let honest = target_of(Capabilities {
                track_grip: false,
                ..Capabilities::all()
            })
            .expect("a pressure verdict");

            assert!(
                believed > honest,
                "the green-track allowance was added for a grip figure nobody \
                 published: {believed} against {honest}"
            );
            assert!(
                (honest - config.target_tyre_pressure).abs() < 0.01,
                "with no grip measured the target is the driver's own: {honest}"
            );
        }

        /// The stat behind the camber verdict has to stop being collected too.
        ///
        /// Withholding only at the rule would leave `camber_spread` averaging
        /// zero minus zero over a whole stint — a number that reads as a
        /// perfectly cambered car rather than as no reading, and the moment a
        /// flag was flipped back on it would be believed.
        #[test]
        fn an_unmeasured_tread_leaves_no_camber_history_behind() {
            let config = AppConfig::default();
            let car = a_car_in_trouble();

            let mut engineer = Engineer::new(&config);
            engineer.update_capabilities(Capabilities {
                tyre_edge_temps: false,
                ..Capabilities::all()
            });
            drive(&mut engineer, &car, 1900);
            assert_eq!(engineer.stats.camber_frames, [0; 4]);
            assert_eq!(engineer.stats.camber_spread, [0.0; 4]);
        }
    }

    /// An engineer reading a game that measures everything.
    ///
    /// Which is what Assetto Corsa does, and what every test in this file
    /// assumed before the capability flags gated anything. Spelled out rather
    /// than defaulted: the point of the flags is that a rule resting on a
    /// measurement has to be told the measurement exists.
    fn engineer_reading_a_complete_game(config: &AppConfig) -> Engineer {
        let mut engineer = Engineer::new(config);
        engineer.update_capabilities(Capabilities::all());
        engineer
    }

    fn drive(engineer: &mut Engineer, car: &Car, ticks: u32) {
        let session = Session::default();
        let info = crate::session_info::SessionInfo::default();
        for _ in 0..ticks {
            engineer.update(car, &session, &info);
        }
    }

    /// The pressure a car is judged against is its class's, not a GT3's.
    ///
    /// Reported on Overtake as "this app will always give you false
    /// information ... esp when it comes to tyre pressure". A single-seater
    /// works at 21 psi; the advice held every car to the 27.5 psi default, so
    /// a Formula driver sitting exactly on the number was told, on every lap,
    /// to inflate all four.
    #[test]
    fn a_formula_car_at_its_own_pressure_is_not_told_to_inflate() {
        let config = AppConfig::default();
        let session = Session::default();
        let car = Car {
            tyre_pressure_psi: [21.0; 4],
            speed_kmh: 180.0,
            ..Default::default()
        };

        let complaints = |class: CarClass| {
            let mut engineer = engineer_reading_a_complete_game(&config);
            engineer.update_car_class(class);
            age_the_alerts(&mut engineer);
            let mut recs = Vec::new();
            engineer.analyze_tyre_pressure(&car, &session, &mut recs);
            recs
        };

        assert!(
            complaints(CarClass::Formula).is_empty(),
            "a Formula car on 21 psi is on its target: {:?}",
            complaints(CarClass::Formula)
        );
        // The other half of the same test: the rule still fires when the
        // pressure really is wrong for the car. A GT3 wants 27.5.
        assert!(
            !complaints(CarClass::Gt3).is_empty(),
            "a GT3 six and a half psi under its target has a finding to make"
        );
    }

    /// A number somebody typed outranks the table; a default is not a
    /// preference.
    #[test]
    fn the_drivers_own_pressure_outranks_the_class() {
        let untouched = AppConfig::default();
        assert_eq!(hot_pressure(&untouched, CarClass::Formula, None, 0), 21.0);
        assert_eq!(hot_pressure(&untouched, CarClass::Gt3, None, 0), 27.5);
        // Nothing recognised: the driver's own default, which is where every
        // car sat before the class table existed.
        assert_eq!(
            hot_pressure(&untouched, CarClass::Unknown, None, 0),
            untouched.target_hot_pressure_front
        );

        // The window's single slider.
        let single = AppConfig {
            target_tyre_pressure: 24.0,
            ..AppConfig::default()
        };
        assert_eq!(hot_pressure(&single, CarClass::Formula, None, 0), 24.0);

        // The terminal's per-axle pair, which is more specific still.
        let per_axle = AppConfig {
            target_tyre_pressure: 24.0,
            target_hot_pressure_rear: 25.0,
            ..AppConfig::default()
        };
        assert_eq!(hot_pressure(&per_axle, CarClass::Formula, None, 0), 24.0);
        assert_eq!(hot_pressure(&per_axle, CarClass::Formula, None, 2), 25.0);
    }

    /// The car's own number beats the class table, and a typed one beats both.
    ///
    /// The class table cannot help most of Assetto Corsa's grid: GT3, road and
    /// unrecognised all carry 27.5 psi, so a car that wants 21 got the same
    /// wrong figure whether it was classified or not. Its own `tyres.ini` is
    /// the answer, and this is where it enters.
    #[test]
    fn the_car_states_its_own_pressure_and_that_wins() {
        let untouched = AppConfig::default();
        let own = Some((21.5, 20.5));

        assert_eq!(hot_pressure(&untouched, CarClass::Gt3, own, 0), 21.5);
        assert_eq!(hot_pressure(&untouched, CarClass::Gt3, own, 2), 20.5);
        // Including for a car nobody classified, which is the case the class
        // table has nothing at all to say about.
        assert_eq!(hot_pressure(&untouched, CarClass::Unknown, own, 0), 21.5);

        // A number the driver typed still outranks the car.
        let mine = AppConfig {
            target_tyre_pressure: 24.0,
            ..AppConfig::default()
        };
        assert_eq!(hot_pressure(&mine, CarClass::Gt3, own, 0), 24.0);

        // And the band goes with it, or the car sitting on its own pressure
        // trips the alert it should never have been near.
        let (low, high) = pressure_window(&untouched, CarClass::Gt3, own, 0);
        assert!(low < 21.5 && high > 21.5, "{low}–{high} excludes 21.5");
    }

    /// The alert band moves with the target, or the one reading that is right
    /// is the one being complained about.
    #[test]
    fn the_pressure_band_follows_the_class() {
        let untouched = AppConfig::default();
        let (low, high) = pressure_window(&untouched, CarClass::Formula, None, 0);
        assert!(
            low < 21.0 && high > 21.0,
            "a Formula car's own 21 psi fell outside its own band: {low}–{high}"
        );
        let width = high - low;
        let (gt3_low, gt3_high) = pressure_window(&untouched, CarClass::Gt3, None, 0);
        assert!(
            (width - (gt3_high - gt3_low)).abs() < 0.01,
            "the band is as wide as the driver's own, wherever it is centred"
        );

        // Touch either end and it is the driver's band again, unchanged.
        let mut mine = AppConfig::default();
        mine.alerts.tyre_pressure_min = 20.0;
        assert_eq!(
            pressure_window(&mine, CarClass::Formula, None, 0),
            (20.0, 28.5)
        );
    }

    /// A car with no wing is never told to change one.
    ///
    /// From the same review: "I'm setting up a road car, and its telling me to
    /// adjust front downforce." Advice about a part the car does not have is
    /// worse than no advice — it is the line that makes somebody stop
    /// believing the other seven.
    #[test]
    fn a_road_car_is_not_told_about_a_wing_it_does_not_have() {
        let config = AppConfig::default();

        // **One end at a time.** This used to set both counters to 40 and
        // assert that both the front and the rear line came out, which is
        // what the panel was actually doing and what a driver reported: two
        // instructions that undo each other. The rule it was written for —
        // a car with no wing is not told about one — is unchanged, and is
        // what it checks now, one balance at a time.
        let balance = |class: CarClass, understeer: u32, oversteer: u32| {
            let mut engineer = engineer_reading_a_complete_game(&config);
            engineer.update_car_class(class);
            engineer.stats.understeer_frames = understeer;
            engineer.stats.oversteer_frames = oversteer;
            let mut recs = Vec::new();
            engineer.analyze_driving_errors(&mut recs);
            recs.iter()
                .map(|rec| rec.action.clone())
                .collect::<Vec<_>>()
                .join(" | ")
        };

        let pushing = balance(CarClass::Road, 40, 0);
        let loose = balance(CarClass::Road, 0, 40);
        for road in [&pushing, &loose] {
            assert!(
                !road.to_lowercase().contains("wing"),
                "a road car was told about a wing: {road}"
            );
        }
        assert!(
            pushing.contains("Softer Front Springs or Anti-Roll Bar"),
            "the mechanical half of the same fix is what is left: {pushing}"
        );
        assert!(
            loose.contains("Softer Rear Springs or Anti-Roll Bar"),
            "the mechanical half of the same fix is what is left: {loose}"
        );
        assert!(
            balance(CarClass::Gt3, 40, 0)
                .to_lowercase()
                .contains("wing"),
            "a GT3 has a wing and is still told about it"
        );

        // The wizard's lists, the other place a wing is named.
        let wizard = |class: CarClass| {
            let mut engineer = engineer_reading_a_complete_game(&config);
            engineer.update_car_class(class);
            engineer.wizard_problem = WizardProblem::Instability;
            engineer.get_wizard_advice().join(" | ")
        };
        assert!(!wizard(CarClass::Road).to_lowercase().contains("wing"));
        assert!(wizard(CarClass::Formula).to_lowercase().contains("wing"));
        // Dropping a line is not the same as leaving a driver with nothing.
        assert!(!wizard(CarClass::Road).is_empty());
    }

    /// The surface of a tread swings by thirty degrees inside a bend. What the
    /// tyre is like is the average of many, and one hot edge is not it.
    #[test]
    fn one_hot_moment_is_not_the_camber() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        let bend = |inner: f32| Car {
            speed_kmh: 140.0,
            acc_g: [1.2, 0.0, 0.0],
            tyre_temp_inner_c: [inner; 4],
            tyre_temp_middle_c: [85.0; 4],
            tyre_temp_outer_c: [80.0; 4],
            ..Default::default()
        };
        drive(&mut engineer, &bend(87.0), 3000);
        drive(&mut engineer, &bend(118.0), 60);
        let spread = engineer.stats.camber_spread[0];
        assert!((7.0..10.0).contains(&spread), "{spread}");
        let mut recs = Vec::new();
        engineer.analyze_camber(&bend(118.0), &mut recs);
        assert!(recs.is_empty(), "{recs:?}");

        // Changed at the stop, and so begun again there.
        let stopped = Session {
            in_pit_lane: true,
            ..Session::default()
        };
        engineer.update(
            &Car::default(),
            &stopped,
            &crate::session_info::SessionInfo::default(),
        );
        assert_eq!(engineer.stats.camber_frames, [0; 4]);
    }

    /// Out of the pits, round, and past the line with nothing counted: the
    /// next lap's fuel is that lap's alone.
    #[test]
    fn a_lap_out_of_the_pits_is_not_a_lap_of_fuel() {
        let config = AppConfig::default();
        let mut engineer = Engineer::new(&config);
        let info = crate::session_info::SessionInfo::default();
        let mut fuel = 13.0;
        for lap in 0..3 {
            for step in 0..1000 {
                fuel -= 1.3 / 1000.0;
                let car = Car {
                    speed_kmh: 150.0,
                    fuel_litres: fuel,
                    ..Car::default()
                };
                let session = Session {
                    completed_laps: (lap - 1).max(0),
                    track_position: step as f32 / 1000.0,
                    ..Session::default()
                };
                engineer.update(&car, &session, &info);
            }
        }
        let used = engineer.stats.recent_fuel_per_lap.clone();
        assert_eq!(used.len(), 1);
        assert!((used[0] - 1.3).abs() < 0.01, "{used:?}");
    }

    /// A tyre says nothing about camber while the car is upright: both edges
    /// run the same temperature, the spread reads zero, and the old check read
    /// that as "contact patch inefficient" — four Info lines, on every
    /// straight, in the eight the panel has.
    #[test]
    fn a_straight_is_not_a_camber_problem() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);

        let car = Car {
            speed_kmh: 240.0,
            acc_g: [0.0, 1.0, 0.0],
            tyre_temp_inner_c: [90.0; 4],
            tyre_temp_outer_c: [90.0; 4],
            ..Default::default()
        };
        drive(&mut engineer, &car, 600);

        let mut recs = Vec::new();
        engineer.analyze_camber(&car, &mut recs);
        assert!(recs.is_empty(), "ten seconds of straight line: {recs:?}");
    }

    /// The same spread, measured while the tyre is loaded, is a real answer —
    /// and it is one line for all four corners rather than four.
    #[test]
    fn four_corners_wanting_camber_are_one_piece_of_advice() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);

        let car = Car {
            speed_kmh: 160.0,
            acc_g: [1.2, 1.0, 0.0],
            // Outer edge hotter than inner: not enough negative camber.
            tyre_temp_inner_c: [90.0; 4],
            tyre_temp_outer_c: [94.0; 4],
            camber_rad: [
                (-1.5f32).to_radians(),
                (-1.5f32).to_radians(),
                (-1.5f32).to_radians(),
                (-1.5f32).to_radians(),
            ],
            ..Default::default()
        };
        drive(&mut engineer, &car, 1900);

        let mut recs = Vec::new();
        engineer.analyze_camber(&car, &mut recs);

        assert_eq!(recs.len(), 1, "one fact, one line: {recs:?}");
        assert!(
            recs[0].message.starts_with("All four: the outer edge is 4"),
            "and it says which corners: {}",
            recs[0].message
        );
        // The number in the advice is the camber AC reports, not the setup
        // file's step index — `CAMBER_LF VALUE=-9` used to be printed as
        // "now: -9" beside a car the game showed at -1.3°.
        assert!(
            recs[0].action.contains("-1.5°"),
            "the advice names the camber the car is running: {}",
            recs[0].action
        );
    }

    /// The two halves of one piece of camber advice have to agree with each
    /// other, and with the number beside them.
    ///
    /// A driver who has just set three and a half degrees of negative camber
    /// and is told to add more will read the reason before he believes the
    /// action. This used to say the outer shoulder was *not* being loaded —
    /// the reason to take camber out — beside an action that put camber in,
    /// and a message that named no edge at all. Reported from the outside,
    /// which is where wording faults are always found.
    #[test]
    fn the_reason_for_more_camber_is_the_outer_shoulder_working() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);

        let car = Car {
            speed_kmh: 160.0,
            acc_g: [1.2, 1.0, 0.0],
            // Outer edge hotter than inner: not enough negative camber.
            tyre_temp_inner_c: [90.0; 4],
            tyre_temp_outer_c: [96.0; 4],
            ..Default::default()
        };
        drive(&mut engineer, &car, 1900);

        let mut recs = Vec::new();
        engineer.analyze_camber(&car, &mut recs);
        let advice = recs
            .first()
            .expect("an outer edge six degrees hot is advice");

        assert!(
            advice.action.contains("More negative camber"),
            "the action: {}",
            advice.action
        );
        assert!(
            advice.message.contains("the outer edge is 6"),
            "the message has to name the edge the number is about: {}",
            advice.message
        );
        let cause = advice
            .chain
            .as_ref()
            .expect("camber advice carries its reasoning")
            .cause
            .clone();
        assert!(
            cause.contains("outer shoulder takes the load"),
            "the reason has to be the one the action follows from: {cause}"
        );
    }

    /// Inner edges cooking is the other direction, and it is a warning rather
    /// than a note.
    #[test]
    fn inner_edges_cooking_ask_for_less_camber() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);

        let car = Car {
            speed_kmh: 160.0,
            acc_g: [-1.2, 1.0, 0.0],
            tyre_temp_inner_c: [110.0, 110.0, 90.0, 90.0],
            tyre_temp_outer_c: [90.0, 90.0, 82.0, 82.0],
            ..Default::default()
        };
        drive(&mut engineer, &car, 1900);

        let mut recs = Vec::new();
        engineer.analyze_camber(&car, &mut recs);

        assert_eq!(recs.len(), 1, "{recs:?}");
        assert!(
            recs[0].message.starts_with("Fronts: the inner edge is 20"),
            "only the fronts are cooking: {}",
            recs[0].message
        );
        assert_eq!(recs[0].severity, Severity::Warning);
        assert!(
            recs[0].action.contains("Less negative camber"),
            "{}",
            recs[0].action
        );
    }

    /// Automobilista 2, on the way out of the pits: 50 °C on tyres that work
    /// from 70, and a degree between the edges. More camber was the advice.
    #[test]
    fn cold_tyres_and_a_single_degree_say_nothing_of_camber() {
        let said = |inner: f32, outer: f32| {
            let mut engineer = engineer_reading_a_complete_game(&AppConfig::default());
            let car = Car {
                speed_kmh: 160.0,
                acc_g: [1.2, 1.0, 0.0],
                tyre_temp_inner_c: [inner; 4],
                tyre_temp_outer_c: [outer; 4],
                ..Default::default()
            };
            drive(&mut engineer, &car, 1900);
            let mut recs = Vec::new();
            engineer.analyze_camber(&car, &mut recs);
            recs.len()
        };
        let low = AppConfig::default().alerts.tyre_temp_min;
        assert_eq!(said(low - 20.0, low - 19.0), 0, "cold, and a degree");
        assert_eq!(said(low - 20.0, low - 5.0), 0, "cold, whatever it says");
        assert_eq!(said(low - 10.0, low - 40.0), 0, "the other edge too");
        assert_eq!(said(90.0, 91.0), 0, "warm, and a degree");
        assert_eq!(said(91.0, 90.0), 0, "warm, and a degree the other way");
        assert_eq!(said(90.0, 94.0), 1, "warm, and four");
    }

    /// What a newcomer reads has words in it and not a workshop's shorthand.
    #[test]
    fn no_advice_is_in_shorthand() {
        let mut said: Vec<String> = Vec::new();
        for (inner, outer) in [(90.0, 96.0), (110.0, 90.0)] {
            let mut engineer = engineer_reading_a_complete_game(&AppConfig::default());
            let car = Car {
                speed_kmh: 160.0,
                acc_g: [1.2, 1.0, 0.0],
                tyre_temp_inner_c: [inner; 4],
                tyre_temp_outer_c: [outer; 4],
                ..Default::default()
            };
            drive(&mut engineer, &car, 1900);
            let mut recs = Vec::new();
            engineer.analyze_camber(&car, &mut recs);
            for one in recs {
                let chain = one.chain.expect("camber says why");
                said.extend([one.message, one.action, chain.effect, chain.confirm]);
            }
        }
        assert_eq!(said.len(), 8);
        for line in said {
            for short in ["neg.", "ARB", "->", "I-O", "I/M/O", "All four next"] {
                assert!(!line.contains(short), "{line}");
            }
        }
    }

    /// Turned once, by the reader of a game that mirrors the sides, and not
    /// again here: rFactor 2 reads below nought on all four as it is.
    #[test]
    fn the_two_sides_of_the_car_report_camber_on_one_scale() {
        let mirrored = [-1.3f32, 1.3, -2.0, 2.0].map(f32::to_radians);
        let assetto = Car {
            camber_rad: crate::games::reading::leaning_in(mirrored),
            ..Default::default()
        };
        let rfactor = Car {
            camber_rad: [-1.3f32, -1.3, -2.0, -2.0].map(f32::to_radians),
            ..Default::default()
        };
        for car in [assetto, rfactor] {
            for (corner, camber) in [-1.3, -1.3, -2.0, -2.0].into_iter().enumerate() {
                let read = Engineer::camber_degrees(&car, corner);
                assert!((read - camber).abs() < 0.01, "corner {corner}: {read}");
            }
        }
    }

    /// Four corners of one problem used to be four recommendations, which is
    /// every slot the overlay has spent saying one thing — and "FL COLD / FR
    /// COLD / RL COLD / RR COLD" reads as noise rather than as "the tyres are
    /// not up to temperature".
    #[test]
    fn four_cold_tyres_are_one_piece_of_advice() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        age_the_alerts(&mut engineer);

        let car = Car {
            speed_kmh: 180.0,
            tyre_temp_inner_c: [55.0; 4],
            tyre_temp_middle_c: [55.0; 4],
            tyre_temp_outer_c: [55.0; 4],
            ..Default::default()
        };

        let mut recs = Vec::new();
        engineer.analyze_tyre_temperature(&car, &mut recs);

        assert_eq!(recs.len(), 1, "one fact, one line: {recs:?}");
        assert!(
            recs[0].message.contains("All four"),
            "and it says which corners: {}",
            recs[0].message
        );
    }

    #[test]
    fn a_cold_tyre_is_not_asked_for_air() {
        let config = AppConfig::default();
        let said = |temp: f32| {
            let mut engineer = engineer_reading_a_complete_game(&config);
            engineer.car_tyres = Some((26.0, 26.0));
            age_the_alerts(&mut engineer);
            let car = Car {
                speed_kmh: 180.0,
                tyre_temp_inner_c: [temp; 4],
                tyre_temp_middle_c: [temp; 4],
                tyre_temp_outer_c: [temp; 4],
                tyre_pressure_psi: [19.0; 4],
                ..Default::default()
            };
            let mut recs = Vec::new();
            engineer.analyze_tyre_pressure(&car, &Session::default(), &mut recs);
            recs.len()
        };
        assert_eq!(said(55.0), 0, "it is gaining it by itself");
        assert_eq!(said(88.0), 1, "and warm it is a finding");
    }

    /// A GT-R at Spa went out at sixteen psi and came to twenty three, where
    /// the usual rule allows for five.
    #[test]
    fn what_a_tyre_gains_is_measured_where_both_ends_were_seen() {
        use crate::engineer::{ColdPressureCalculator, Warming};
        let at = |core: f32, psi: f32, kmh: f32| Car {
            speed_kmh: kmh,
            air_temp_c: 24.0,
            road_temp_c: 31.0,
            tyre_core_temp_c: [core; 4],
            tyre_pressure_psi: [psi, psi, psi + 0.6, psi + 0.6],
            ..Default::default()
        };
        let session = Session::default();
        let mut warming = Warming::default();
        warming.see(&at(26.0, 16.0, 0.0), &session);
        for (core, psi) in [(60.0, 21.0), (72.0, 23.1)] {
            assert_eq!(warming.gained(), None);
            for _ in 0..100 {
                warming.see(&at(core, psi, 180.0), &session);
            }
            warming.lap_over();
        }
        let gained = warming.gained().expect("cold and warm were both seen");
        assert!((gained[0] - 7.1).abs() < 0.05 && (gained[1] - 7.1).abs() < 0.05);
        let each = warming.gained_each().expect("the same of each");
        assert!(each.iter().all(|one| (one - 7.1).abs() < 0.05), "{each:?}");
        let set = ColdPressureCalculator::from_today(26.0, gained[0]);
        assert!((set.recommended_cold_psi - 18.9).abs() < 0.05);
        // Air let in at a stop: what it was cold is not known any more.
        warming.see(&at(70.0, 25.0, 0.0), &session);
        assert_eq!(warming.gained(), None);
        // And tyres that were never seen cold are not guessed about.
        let mut blankets = Warming::default();
        for _ in 0..3 {
            blankets.see(&at(80.0, 25.0, 180.0), &session);
            blankets.lap_over();
        }
        assert_eq!(blankets.gained(), None);
    }

    /// Two of four is still one line, and it names the axle rather than
    /// listing wheels.
    #[test]
    fn two_hot_fronts_are_named_as_an_axle() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        age_the_alerts(&mut engineer);

        let car = Car {
            speed_kmh: 180.0,
            tyre_temp_inner_c: [130.0, 130.0, 90.0, 90.0],
            tyre_temp_middle_c: [130.0, 130.0, 90.0, 90.0],
            tyre_temp_outer_c: [130.0, 130.0, 90.0, 90.0],
            ..Default::default()
        };

        let mut recs = Vec::new();
        engineer.analyze_tyre_temperature(&car, &mut recs);

        assert_eq!(recs.len(), 1);
        assert!(
            recs[0].message.contains("Fronts"),
            "expected an axle, got: {}",
            recs[0].message
        );
    }

    /// Cold at the front and hot at the back is two different problems, and
    /// grouping must not merge them.
    #[test]
    fn cold_and_hot_stay_separate_problems() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        age_the_alerts(&mut engineer);

        let car = Car {
            speed_kmh: 180.0,
            tyre_temp_inner_c: [50.0, 50.0, 130.0, 130.0],
            tyre_temp_middle_c: [50.0, 50.0, 130.0, 130.0],
            tyre_temp_outer_c: [50.0, 50.0, 130.0, 130.0],
            ..Default::default()
        };

        let mut recs = Vec::new();
        engineer.analyze_tyre_temperature(&car, &mut recs);

        assert_eq!(recs.len(), 2, "{recs:?}");
        assert!(recs.iter().any(|rec| rec.message.contains("Fronts")));
        assert!(recs.iter().any(|rec| rec.message.contains("Rears")));
    }

    /// The threshold that made the engineer cry wolf. `wear_warning - 2` meant
    /// a tyre at 93.9 % life — most of the way through a first stint — came
    /// back as CRITICAL "worn out".
    #[test]
    fn a_tyre_most_of_the_way_through_a_stint_is_not_critical() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        age_the_alerts(&mut engineer);

        let car = Car {
            tyre_wear: [93.0; 4],
            ..Default::default()
        };

        let mut recs = Vec::new();
        engineer.analyze_tyre_wear(&car, &mut recs);

        assert_eq!(recs.len(), 1, "{recs:?}");
        assert_eq!(
            recs[0].severity,
            Severity::Warning,
            "93% life is a warning, not a critical: {}",
            recs[0].message
        );

        // And below the critical threshold it still is one.
        let car = Car {
            tyre_wear: [70.0; 4],
            ..Default::default()
        };
        let mut recs = Vec::new();
        engineer.analyze_tyre_wear(&car, &mut recs);
        assert_eq!(recs[0].severity, Severity::Critical, "{recs:?}");
    }

    /// Assetto Corsa's 96 % is nobody else's: a game it was never held against
    /// is told about its tread only by a number the driver typed.
    #[test]
    fn wear_is_judged_by_no_other_games_scale() {
        let said = |config: &AppConfig, unproven: bool| {
            let mut engineer = engineer_reading_a_complete_game(config);
            engineer.update_capabilities(Capabilities {
                windows_unproven: unproven,
                ..Capabilities::all()
            });
            age_the_alerts(&mut engineer);
            let car = Car {
                tyre_wear: [90.0; 4],
                ..Default::default()
            };
            let mut recs = Vec::new();
            engineer.analyze_tyre_wear(&car, &mut recs);
            recs.len()
        };
        let mut config = AppConfig::default();
        assert_eq!((said(&config, false), said(&config, true)), (1, 0));
        config.alerts.wear_warning = 95.0;
        assert_eq!(said(&config, true), 1, "the driver's own");
        let own = crate::engineer::judged_wear(&config.alerts, true);
        assert_eq!(own, Some((95.0, 85.0)));

        // Only the end was typed, on the page or in the race plan: a warning
        // at 96 would still be the other game's.
        config.alerts = crate::config::AlertsConfig {
            wear_critical: 40.0,
            ..Default::default()
        };
        assert_eq!((said(&config, false), said(&config, true)), (1, 0));
        let judged = |unproven| crate::engineer::judged_wear(&config.alerts, unproven);
        assert_eq!(judged(true), Some((40.0, 40.0)));
        assert_eq!(judged(false), Some((96.0, 40.0)));
    }

    /// "Laps remaining" starts as "not measured", and 99.0 was a bad way to
    /// say it — ninety-nine laps is also a perfectly good answer, so a fresh
    /// set on a short track read as having no data at all.
    #[test]
    fn tyre_life_says_not_measured_with_a_value_laps_cannot_take() {
        let engineer = Engineer::new(&AppConfig::default());
        for (corner, laps) in engineer.stats.tyre_laps_remaining.iter().enumerate() {
            assert!(*laps < 0.0, "corner {corner} should start unmeasured");
        }
    }

    /// The pressure advice printed raw psi while the temperature advice next
    /// to it went through the formatter, so anyone working in bar read their
    /// pressures in one unit on the Dashboard and another in the advice about
    /// them.
    #[test]
    fn pressure_advice_is_in_the_unit_the_driver_chose() {
        let config = AppConfig {
            pressure_unit: PressureUnit::Bar,
            ..AppConfig::default()
        };
        let mut engineer = engineer_reading_a_complete_game(&config);
        age_the_alerts(&mut engineer);

        let car = Car {
            speed_kmh: 120.0,
            tyre_pressure_psi: [20.0; 4],
            ..Default::default()
        };

        let mut recs = Vec::new();
        engineer.analyze_tyre_pressure(&car, &Session::default(), &mut recs);

        assert_eq!(
            recs.len(),
            1,
            "four under-inflated tyres are one line: {recs:?}"
        );
        assert!(
            recs[0].message.contains("bar"),
            "expected bar, got: {}",
            recs[0].message
        );
        assert!(
            !recs[0].message.contains("psi"),
            "and not psi: {}",
            recs[0].message
        );
    }

    /// Both front brakes over temperature is one thing to say. It also has to
    /// name the wheels the way every other alert does — this used to number
    /// them "Brake 1" to "Brake 4".
    #[test]
    fn cooking_brakes_are_grouped_and_named_by_corner() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        age_the_alerts(&mut engineer);

        let car = Car {
            brake_temp_c: [950.0, 950.0, 300.0, 300.0],
            ..Default::default()
        };

        let mut recs = Vec::new();
        engineer.analyze_brakes(&car, &mut recs);

        assert_eq!(recs.len(), 1, "{recs:?}");
        assert!(
            recs[0].message.starts_with("Front brakes overheating: "),
            "{}",
            recs[0].message
        );
        assert!(
            !recs[0].message.contains("Brake 1"),
            "corners are named, not numbered: {}",
            recs[0].message
        );
    }

    /// "Fronts" are tyres and not an adjective: "Fronts brakes overheating"
    /// is what this said.
    #[test]
    fn a_part_of_the_car_is_named_after_the_wheels_it_is_on() {
        use crate::i18n::Translate;
        // In Russian one word is both the tyres and the adjective.
        for (corners, english, in_russian) in [
            (&[0, 1][..], "Front brakes", "Fronts"),
            (&[2, 3], "Rear brakes", "Rears"),
            (&[0, 2], "Left brakes", "Left side"),
            (&[1, 3], "Right brakes", "Right side"),
            (&[0, 1, 2, 3], "All brakes", "All"),
            (&[0, 1, 2], "FL/FR/RL brakes", "FL/FR/RL"),
            (&[2], "RL brake", "RL"),
        ] {
            let said = Engineer::brakes_overheating(corners, false);
            assert_eq!(said, format!("{english} overheating"));
            let what = match corners.len() {
                1 => "brake overheating",
                _ => "brakes overheating",
            };
            assert_eq!(
                Engineer::brakes_overheating(corners, true),
                format!("{} {}", in_russian.tr(true), what.tr(true))
            );
        }
    }

    /// The same of every other part, said by the rules themselves.
    #[test]
    fn no_line_puts_the_tyres_before_a_part() {
        use crate::i18n::Translate;
        let russian = |of: &str, what: &str| format!("{} {}", of.tr(true), what.tr(true));
        for (language, wanted) in [
            (
                crate::config::Language::English,
                ["Front pads low", "RL disc thin", "Rear pressure"].map(str::to_string),
            ),
            (
                crate::config::Language::Russian,
                [
                    russian("Fronts", "pads low"),
                    russian("RL", "disc thin"),
                    format!("{}:", "Rears".tr(true)),
                ],
            ),
        ] {
            let config = AppConfig {
                language,
                ..AppConfig::default()
            };
            let mut engineer = engineer_reading_a_complete_game(&config);
            age_the_alerts(&mut engineer);
            let low = (PAD_WARNING_MM + PAD_CRITICAL_MM) / 2.0;
            let car = Car {
                speed_kmh: 180.0,
                tyre_pressure_psi: [27.5, 27.5, 20.0, 20.0],
                brake_pad_mm: [low, low, 29.0, 29.0],
                brake_disc_mm: [32.0, 32.0, DISC_WARNING_MM - 1.0, 32.0],
                ..Default::default()
            };
            let mut recs = Vec::new();
            engineer.analyze_brake_wear(&car, &mut recs);
            engineer.analyze_tyre_pressure(&car, &Session::default(), &mut recs);
            let said: Vec<_> = recs.iter().map(|rec| rec.message.as_str()).collect();
            for start in wanted {
                assert!(
                    said.iter().any(|said| said.starts_with(&start)),
                    "'{start}' is not among {said:?}"
                );
            }
        }
    }

    /// What all of this is for: the overlay carries eight lines, and a session
    /// with several things wrong has to fit more than one of them in.
    #[test]
    fn several_problems_at_once_still_leave_room_for_each_other() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        age_the_alerts(&mut engineer);

        let car = Car {
            speed_kmh: 180.0,
            tyre_pressure_psi: [20.0; 4],
            tyre_wear: [70.0; 4],
            brake_temp_c: [950.0; 4],
            tyre_temp_inner_c: [130.0; 4],
            tyre_temp_middle_c: [130.0; 4],
            tyre_temp_outer_c: [130.0; 4],
            ..Default::default()
        };

        let recs = engineer.analyze_live(&car, &Session::default(), None);

        // Four distinct problems. Ungrouped this was sixteen lines, and the
        // four the overlay publishes were all about tyre temperature.
        for expected in ["pressure", "worn out", "brakes overheating", "overheating"] {
            assert!(
                recs.iter().any(|rec| rec.message.contains(expected)),
                "'{expected}' did not survive into the top of the list: {:?}",
                recs.iter().map(|r| &r.message).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn tyre_pressure_alert_uses_updated_configuration() {
        let mut config = AppConfig::default();
        config.alerts.tyre_pressure_max = 31.0;
        let mut engineer = engineer_reading_a_complete_game(&config);
        let car = Car {
            speed_kmh: 60.0,
            tyre_pressure_psi: [30.0; 4],
            ..Default::default()
        };
        let session = Session::default();

        let recommendations = engineer.analyze_live(&car, &session, None);
        assert!(!recommendations.iter().any(|rec| rec.category == "Pressure"));

        config.alerts.tyre_pressure_max = 29.0;
        engineer.update_config(&config);

        let past = std::time::Instant::now() - std::time::Duration::from_secs(2);
        for i in 0..4 {
            engineer
                .alert_timers
                .insert(format!("pres_{}", i), (past, past));
        }

        let recommendations = engineer.analyze_live(&car, &session, None);
        assert!(recommendations.iter().any(|rec| rec.category == "Pressure"));
    }

    /// The brake and tyre-temperature alerts had no hysteresis, unlike the
    /// pressure and wear alerts, so they pushed a fresh recommendation on
    /// every frame the condition held.
    #[test]
    fn overheating_alerts_are_not_repeated_every_frame() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        let session = Session::default();
        let car = Car {
            speed_kmh: 150.0,
            brake_temp_c: [1500.0; 4],
            ..Default::default()
        };

        // The gate needs a second of sustained condition before it fires at
        // all, so the first burst produces nothing.
        let mut total = 0;
        for _ in 0..50 {
            total += engineer
                .analyze_live(&car, &session, None)
                .iter()
                .filter(|rec| rec.category == "Overheat")
                .count();
        }
        assert_eq!(
            total, 0,
            "an alert should need a sustained condition, not a single frame"
        );
    }

    /// AC's own fuel_x_lap sits in the unverified tail of the graphics page
    /// and reads zero on lap one regardless, so the whole strategy tab was
    /// gated on a field that may never be populated.
    #[test]
    fn fuel_estimate_falls_back_to_measured_consumption() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        let info = crate::session_info::SessionInfo::default();

        // AC reports nothing, as it does on lap one and as it would
        // permanently if that offset is wrong.
        let session = |laps| Session {
            completed_laps: laps,
            fuel_per_lap: 0.0,
            ..Default::default()
        };
        let car = |fuel| Car {
            fuel_litres: fuel,
            speed_kmh: 120.0,
            ..Default::default()
        };

        // Start the stint with a full tank.
        engineer.update(&car(50.0), &session(0), &info);
        assert_eq!(
            engineer.stats.fuel_laps_remaining, 0.0,
            "nothing measured yet, so no estimate is claimed"
        );

        // Two laps at 2.5 L each.
        engineer.update(&car(47.5), &session(1), &info);
        engineer.update(&car(45.0), &session(2), &info);

        assert!(
            (engineer.stats.fuel_consumption_rate - 2.5).abs() < 0.01,
            "measured burn, got {}",
            engineer.stats.fuel_consumption_rate
        );
        assert!(
            (engineer.stats.fuel_laps_remaining - 18.0).abs() < 0.1,
            "45 L at 2.5 L/lap is 18 laps, got {}",
            engineer.stats.fuel_laps_remaining
        );

        // And a race of thirty laps is told it is short, by that figure.
        let race = Session {
            kind: crate::games::SessionKind::Race,
            total_laps: 30,
            best_lap_ms: 120_000,
            last_lap_ms: 120_000,
            ..session(2)
        };
        let advice = engineer.analyze_live(&car(45.0), &race, None);
        assert!(
            advice.iter().any(|rec| rec.category == "Race Finish"),
            "28 laps at 2.5 L do not fit in 45 L"
        );
    }

    /// A Hypercar's stint is over when its energy is, with fuel in the tank.
    #[test]
    fn a_hybrid_is_told_the_laps_its_energy_has_left() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        let info = crate::session_info::SessionInfo::default();
        let session = |laps| Session {
            completed_laps: laps,
            ..Default::default()
        };
        let car = |fuel, energy| Car {
            fuel_litres: fuel,
            energy,
            speed_kmh: 120.0,
            ..Default::default()
        };
        engineer.update(&car(50.0, Some(0.20)), &session(0), &info);
        engineer.update(&car(47.0, Some(0.16)), &session(1), &info);
        engineer.update(&car(44.0, Some(0.12)), &session(2), &info);
        let laps = engineer.stats.fuel_laps_remaining;
        assert!((laps - 3.0).abs() < 0.01, "{laps}");
        assert!(engineer.stats.energy_ends_first);

        // A stop gives it all back, and there is nothing to count by yet but
        // the fuel.
        engineer.update(&car(41.0, Some(1.0)), &session(3), &info);
        let laps = engineer.stats.fuel_laps_remaining;
        assert!((laps - 41.0 / 3.0).abs() < 0.01, "{laps}");
        assert!(!engineer.stats.energy_ends_first);

        // A car with no such rule is counted by its tank, as ever.
        engineer.update(&car(38.0, None), &session(4), &info);
        assert!(!engineer.stats.energy_ends_first);
    }

    /// **Practice has no finish to run short of.**
    ///
    /// The race-finish check asks whether the tank will see the flag, and it
    /// fired on any session with a clock — which is every session. An hour of
    /// practice on a GT3 became "Short 5.7 L, save fuel or box", advice about
    /// a distance nobody is running.
    #[test]
    fn no_fuel_verdict_about_finishing_a_session_that_does_not_finish() {
        use crate::games::SessionKind;
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        let info = crate::session_info::SessionInfo::default();

        // An hour on the clock, two-minute laps, and not enough fuel for
        // thirty of them.
        let session = |kind| Session {
            kind,
            session_time_left_ms: 3_600_000.0,
            best_lap_ms: 120_000,
            last_lap_ms: 120_000,
            fuel_per_lap: 2.5,
            ..Default::default()
        };
        let car = Car {
            fuel_litres: 30.0,
            speed_kmh: 120.0,
            ..Default::default()
        };

        let said_short = |engineer: &mut Engineer, kind| {
            engineer.update(&car, &session(kind), &info);
            engineer
                .analyze_live(&car, &session(kind), None)
                .iter()
                .any(|rec| rec.category.contains("Race Finish"))
        };

        assert!(
            said_short(&mut engineer, SessionKind::Race),
            "a race is exactly what this advice is for"
        );
        for quiet in [
            SessionKind::Practice,
            SessionKind::Qualifying,
            SessionKind::Superpole,
        ] {
            assert!(
                !said_short(&mut engineer, quiet),
                "{quiet:?} has no finish, so there is nothing to be short for"
            );
        }
    }

    /// **A drifter is not told to fix their oversteer.** The same counters
    /// that make a balance finding in practice say nothing in a drift
    /// session, nor in practice once the driving has been mostly sideways.
    #[test]
    fn drifting_is_not_told_about_its_oversteer() {
        use crate::games::SessionKind;
        let config = AppConfig::default();
        let session = |kind| Session {
            kind,
            ..Default::default()
        };
        let balance = |engineer: &mut Engineer, kind| {
            engineer.stats.total_frames = 600;
            engineer.stats.oversteer_frames = 200;
            engineer
                .analyze_live(&Car::default(), &session(kind), None)
                .iter()
                .any(|rec| rec.component == "Balance")
        };

        let mut racing = Engineer::new(&config);
        assert!(
            balance(&mut racing, SessionKind::Practice),
            "a racer is told"
        );
        let mut drifting = Engineer::new(&config);
        assert!(!balance(&mut drifting, SessionKind::Drift));

        // A drift server is a practice session: the driving decides.
        let mut sideways = Engineer::new(&config);
        let info = crate::session_info::SessionInfo::default();
        let ms = 70.0 / 3.6;
        let car = Car {
            speed_kmh: 70.0,
            local_velocity_ms: [ms * 0.57, 0.0, ms * 0.82],
            ..Default::default()
        };
        for _ in 0..2_000 {
            sideways.update(&car, &session(SessionKind::Practice), &info);
        }
        assert!(sideways.drifting(&session(SessionKind::Practice)));
        assert!(!balance(&mut sideways, SessionKind::Practice));
    }

    /// Burn measured across a refuel is meaningless; the burn before it is
    /// not. Le Mans Ultimate at Monza: 3.0 l a lap, six put in on the third,
    /// and the strategy had nothing to say for the lap and a half after it.
    #[test]
    fn refuelling_leaves_out_that_lap_and_no_other() {
        let config = AppConfig::default();
        let info = crate::session_info::SessionInfo::default();
        let session = |laps| Session {
            completed_laps: laps,
            ..Default::default()
        };
        let car = |fuel| Car {
            fuel_litres: fuel,
            speed_kmh: 120.0,
            ..Default::default()
        };
        // Filled to the brim, and a splash that leaves the lap looking cheap.
        for (filled, at_the_line) in [(60.0, 59.0), (16.5, 16.0)] {
            let mut engineer = engineer_reading_a_complete_game(&config);
            engineer.update(&car(20.0), &session(0), &info);
            engineer.update(&car(17.5), &session(1), &info);
            assert_eq!(engineer.stats.fuel_laps_remaining, 7.0);

            engineer.update(&car(15.5), &session(1), &info);
            engineer.update(&car(filled), &session(1), &info);
            assert_eq!(engineer.stats.fuel_laps_remaining, filled / 2.5);
            engineer.update(&car(at_the_line), &session(2), &info);
            assert_eq!(engineer.stats.recent_fuel_per_lap, [2.5]);
            assert_eq!(engineer.stats.fuel_laps_remaining, at_the_line / 2.5);

            // And the lap after it counts again.
            engineer.update(&car(at_the_line - 3.0), &session(3), &info);
            assert_eq!(engineer.stats.recent_fuel_per_lap, [2.5, 3.0]);
        }
    }

    /// **Half a lap of fuel is not a lap of fuel.** Started halfway round, the
    /// program recorded what was left of that lap as a whole one and the tank
    /// read as holding nearly twice what it did.
    #[test]
    fn a_lap_joined_halfway_is_not_measured() {
        let mut engineer = engineer_reading_a_complete_game(&AppConfig::default());
        let info = crate::session_info::SessionInfo::default();
        let at = |laps, position, current_lap_ms| Session {
            completed_laps: laps,
            track_position: position,
            current_lap_ms,
            ..Default::default()
        };
        let car = |fuel, wear| Car {
            fuel_litres: fuel,
            tyre_wear: [wear; 4],
            speed_kmh: 120.0,
            ..Default::default()
        };

        engineer.update(&car(50.0, 90.0), &at(4, 0.6, 60_000), &info);
        engineer.update(&car(49.0, 89.6), &at(5, 0.0, 0), &info);
        assert_eq!(
            engineer.stats.fuel_consumption_rate, 0.0,
            "a litre was forty percent of a lap"
        );
        assert_eq!(engineer.stats.stint_laps, 0, "and so was the wear");

        engineer.update(&car(46.5, 88.6), &at(6, 0.0, 0), &info);
        assert!(
            (engineer.stats.fuel_consumption_rate - 2.5).abs() < 0.01,
            "the first whole lap is, got {}",
            engineer.stats.fuel_consumption_rate
        );

        // The same after a disconnect: the count from the last session does
        // not make this one's first reading a finished lap.
        engineer.reset_fuel_tracking();
        engineer.update(&car(40.0, 88.0), &at(7, 0.5, 50_000), &info);
        engineer.update(&car(39.0, 87.5), &at(8, 0.0, 0), &info);
        assert_eq!(engineer.stats.fuel_consumption_rate, 0.0);
    }

    /// **A new set starts a new stint**, mid-race and at any speed. The old
    /// base stayed, the wear used came out negative, and the laps left stayed
    /// where the worn set had put them.
    #[test]
    fn a_new_set_of_tyres_is_measured_from_new() {
        let mut engineer = engineer_reading_a_complete_game(&AppConfig::default());
        let info = crate::session_info::SessionInfo::default();
        let mut go = |laps, position, wear: f32| {
            let car = Car {
                tyre_wear: [wear; 4],
                fuel_litres: 50.0,
                speed_kmh: 120.0,
                ..Default::default()
            };
            let session = Session {
                completed_laps: laps,
                track_position: position,
                ..Default::default()
            };
            engineer.update(&car, &session, &info);
            (
                engineer.stats.stint_laps,
                engineer.stats.tyre_laps_remaining[0],
            )
        };

        go(0, 0.0, 100.0);
        go(1, 0.0, 98.0);
        let (laps, worn) = go(2, 0.0, 96.0);
        assert_eq!(laps, 2);
        assert!(worn > 0.0);

        // A wobble is not a pit stop.
        assert_eq!(go(2, 0.4, 96.2).0, 2);

        let (laps, left) = go(2, 0.99, 100.0);
        assert_eq!(laps, 0, "a new set has done no laps");
        assert!(left < 0.0, "and its life is not measured yet, not {left}");

        go(3, 0.0, 99.9);
        let (laps, fresh) = go(4, 0.0, 97.9);
        assert_eq!(laps, 1);
        assert!(
            fresh > worn,
            "two percent a lap from new is more laps than from worn: {fresh} against {worn}"
        );

        // Nothing published for one frame is not a set worn to the canvas,
        // nor is the frame after it a new one.
        assert_eq!(go(4, 0.5, 0.0).0, 1);
        assert_eq!(go(4, 0.5, 97.0).0, 1);
    }

    /// The floor on the road is the car bottoming out. A wheel with little
    /// travel is one going light, and that is what used to be reported.
    #[test]
    fn the_car_bottoms_out_when_its_floor_reaches_the_road() {
        let said = |ride_height_m: [f32; 2], suspension_travel: [f32; 4], measured: bool| {
            let mut engineer = engineer_reading_a_complete_game(&AppConfig::default());
            engineer.update_capabilities(Capabilities {
                ride_height: measured,
                ..Capabilities::all()
            });
            let car = Car {
                ride_height_m,
                suspension_travel,
                speed_kmh: 150.0,
                ..Default::default()
            };
            drive(&mut engineer, &car, 120);
            let aged = std::time::Instant::now() - std::time::Duration::from_secs(2);
            engineer
                .alert_timers
                .insert("bottoming".to_string(), (aged, std::time::Instant::now()));
            let mut recs = Vec::new();
            engineer.analyze_suspension(&car, &mut recs);
            engineer
                .stats
                .bottoming_frames
                .map(|ticks| ticks > 0 && !recs.is_empty())
        };

        let light = [0.001, 0.04, 0.05, 0.05];
        assert_eq!(said([0.110, 0.130], light, true), [false; 4]);
        assert_eq!(said([0.0, 0.0], light, true), [false; 4], "no height yet");
        assert_eq!(
            said([0.001, 0.040], light, false),
            [false; 4],
            "none at all"
        );
        let front = [true, true, false, false];
        assert_eq!(said([0.001, 0.040], [0.05; 4], true), front);
        assert_eq!(said([-0.002, 0.040], [0.05; 4], true), front, "into it");
    }

    /// acc_g is [lateral, vertical, longitudinal]. Aggression used indices 0
    /// and 1, so it summed cornering with the ~1 g of gravity the car carries
    /// even parked, and never looked at braking or acceleration.
    #[test]
    fn aggression_ignores_the_vertical_axis() {
        let config = AppConfig::default();
        let mut engineer = engineer_reading_a_complete_game(&config);
        let session = Session::default();
        let info = crate::session_info::SessionInfo::default();

        // Straight line, steady speed, 1 g down. Nothing aggressive here.
        let cruising = Car {
            speed_kmh: 120.0,
            acc_g: [0.0, 1.0, 0.0],
            ..Default::default()
        };
        for _ in 0..200 {
            engineer.update(&cruising, &session, &info);
        }
        let cruising_aggression = engineer.driving_style.aggression;
        assert!(
            cruising_aggression < 5.0,
            "vertical g must not register as aggression, got {cruising_aggression}"
        );

        // Hard braking. This is the case the old formula could not see at all,
        // because longitudinal g lives at index 2.
        let braking = Car {
            speed_kmh: 120.0,
            acc_g: [0.0, 1.0, -1.8],
            ..Default::default()
        };
        for _ in 0..200 {
            engineer.update(&braking, &session, &info);
        }
        assert!(
            engineer.driving_style.aggression > cruising_aggression + 20.0,
            "braking must raise aggression, got {}",
            engineer.driving_style.aggression
        );
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TyreCornerAdjustment {
    pub corner_name: String,
    pub current_psi: f32,
    pub recommended_delta_psi: f32,
    pub temp_spread_c: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct TyrePressureOptimizer {
    pub corners: [TyreCornerAdjustment; 4],
}

impl TyrePressureOptimizer {
    /// **One target per corner**, because the driver can set the two axles
    /// apart and a class's figure has to reach here the same way it reaches
    /// the advice — through [`hot_pressure`]. This took a single number until
    /// v0.4.5, which is how a screen headed PER-CORNER ADJUSTMENT came to
    /// measure all four against one.
    pub fn calculate(car: &Car, target_psi: [f32; 4]) -> Self {
        let labels = ["FL", "FR", "RL", "RR"];
        let mut corners = Vec::with_capacity(4);

        for (i, label) in labels.iter().enumerate() {
            let p_psi = car.tyre_pressure_psi[i];
            let t_i = car.tyre_temp_inner_c[i];
            let t_o = car.tyre_temp_outer_c[i];
            let spread = t_i - t_o;
            let p_delta = target_psi[i] - p_psi;

            let rec_delta = if p_delta.abs() > 0.5 {
                (p_delta * 10.0).round() / 10.0
            } else if spread > 12.0 {
                -0.3
            } else if spread < -8.0 {
                0.3
            } else {
                0.0
            };

            corners.push(TyreCornerAdjustment {
                corner_name: (*label).to_string(),
                current_psi: p_psi,
                recommended_delta_psi: rec_delta,
                temp_spread_c: spread,
            });
        }

        Self {
            corners: [
                corners[0].clone(),
                corners[1].clone(),
                corners[2].clone(),
                corners[3].clone(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColdPressureEstimate {
    pub target_hot_psi: f32,
    pub recommended_cold_psi: f32,
    pub delta_temp_psi: f32,
    pub delta_grip_psi: f32,
}

pub struct ColdPressureCalculator;

impl ColdPressureCalculator {
    pub fn calculate(
        target_hot_psi: f32,
        ambient_temp_c: f32,
        track_grip: f32,
    ) -> ColdPressureEstimate {
        let temp_diff = (85.0 - ambient_temp_c.clamp(0.0, 50.0)).max(0.0);
        let delta_temp_psi = temp_diff * 0.08;
        let grip_norm = track_grip.clamp(0.80, 1.0);
        let delta_grip_psi = (1.0 - grip_norm) * 1.2;

        let recommended_cold_psi = (target_hot_psi - delta_temp_psi - delta_grip_psi).max(15.0);

        ColdPressureEstimate {
            target_hot_psi,
            recommended_cold_psi: (recommended_cold_psi * 10.0).round() / 10.0,
            delta_temp_psi: (delta_temp_psi * 10.0).round() / 10.0,
            delta_grip_psi: (delta_grip_psi * 10.0).round() / 10.0,
        }
    }

    /// The same from what this set gained today, see [`Warming`]. The road and
    /// the air are in that already.
    pub fn from_today(target_hot_psi: f32, gained_psi: f32) -> ColdPressureEstimate {
        let tenths = |value: f32| (value * 10.0).round() / 10.0;
        ColdPressureEstimate {
            target_hot_psi,
            recommended_cold_psi: tenths((target_hot_psi - gained_psi).max(10.0)),
            delta_temp_psi: tenths(gained_psi),
            delta_grip_psi: 0.0,
        }
    }
}
