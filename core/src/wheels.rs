//! The four wheels at this moment: every number against what it should be,
//! and the one thing about them worth saying.
//!
//! **No threshold is new here.** The tyre window, the pressure band, the brake
//! ceiling, the wear limits and what counts as a locked wheel are the
//! engineer's, asked through the same functions its rules ask. What this adds
//! is the answer per number, so that a table can colour a cell without
//! judging it, and the answer about all of them, so that a page can open on a
//! sentence.
//!
//! * [`Norms`] is what each number is held against, and is drawn under the
//!   column it belongs to.
//! * [`judge`] is the table: a [`Judged`] for every number that is measured
//!   and has a norm, and `None` for one that is not. Never "fine" by default.
//! * [`Watch`] is the sentence. It holds still: a tread crosses its limit
//!   twice in every corner, and a headline that did the same could not be
//!   read.

use crate::config::{AppConfig, PressureUnit, UnitFormatter};
use crate::engineer::{DISC_CRITICAL_MM, DISC_WARNING_MM};
use crate::engineer::{
    PAD_CRITICAL_MM, PAD_WARNING_MM, judged_brake_ceiling, judged_pressure_window,
    judged_tyre_window, judged_wear, locking, spinning,
};
use crate::games::{Capabilities, Car, CarClass};
use crate::i18n::{Translate, tr_fmt};
use crate::steady::{APPEAR_AFTER, LINGER_FOR};

/// Where a number is, against where it should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    Low,
    Right,
    High,
}

/// A number and what the engineer makes of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Judged {
    pub stands: Stands,
    /// Before anything else, rather than when there is time for it.
    pub urgent: bool,
}

impl Judged {
    const RIGHT: Judged = Judged {
        stands: Stands::Right,
        urgent: false,
    };

    pub fn is_right(self) -> bool {
        self.stands == Stands::Right
    }

    fn low(urgent: bool) -> Self {
        Self {
            stands: Stands::Low,
            urgent,
        }
    }

    fn high(urgent: bool) -> Self {
        Self {
            stands: Stands::High,
            urgent,
        }
    }
}

/// What the numbers of this car are held against. `None` where nobody's
/// numbers are fit to be, or where the game does not measure the thing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Norms {
    /// From and to, °C.
    pub tyre_c: Option<(f32, f32)>,
    /// From and to, psi, by wheel: the two axles may differ.
    pub pressure_psi: Option<[(f32, f32); 4]>,
    /// No more than this, °C, by wheel.
    pub brake_c: Option<[f32; 4]>,
    /// No less than these: percent of tread, millimetres of pad and of disc.
    pub tread: Option<f32>,
    pub pad_mm: Option<f32>,
    pub disc_mm: Option<f32>,
    /// Where the first two of those stop being a plan and become a stop.
    tread_gone: f32,
    /// Whether the game says what is left of a tread.
    treads: bool,
}

impl Norms {
    /// `own` is the pressure the car states for itself, front and rear.
    pub fn of(
        config: &AppConfig,
        class: CarClass,
        own: Option<(f32, f32)>,
        measures: &Capabilities,
    ) -> Self {
        let alerts = &config.alerts;
        let unproven = measures.windows_unproven;
        let band = |i| judged_pressure_window(config, class, own, unproven, i);
        let ceiling: [Option<f32>; 4] =
            std::array::from_fn(|i| judged_brake_ceiling(alerts, class, unproven, i));
        Self {
            tyre_c: judged_tyre_window(alerts, class, unproven),
            pressure_psi: band(0)
                .zip(band(1))
                .zip(band(2).zip(band(3)))
                .map(|((a, b), (c, d))| [a, b, c, d]),
            brake_c: match ceiling {
                [Some(a), Some(b), Some(c), Some(d)] => Some([a, b, c, d]),
                _ => None,
            },
            tread: judged_wear(alerts, unproven)
                .map(|(enough, _)| enough)
                .filter(|_| measures.tyre_wear),
            pad_mm: measures.brake_wear.then_some(PAD_WARNING_MM),
            disc_mm: measures.brake_wear.then_some(DISC_WARNING_MM),
            tread_gone: alerts.wear_critical.min(alerts.wear_warning),
            treads: measures.tyre_wear,
        }
    }

    /// The tread a tyre is changed at, percent, where the game measures it.
    /// The one number the stint, the race plan and the table of the wheels
    /// have in common.
    pub fn change_at(&self) -> Option<f32> {
        self.tread.map(|_| self.tread_gone)
    }

    /// The same with the number the driver typed into the race plan, which is
    /// fit to be said on a game whose own scale nobody knows too.
    pub fn changed_at(mut self, typed: Option<f64>) -> Self {
        if let Some(typed) = typed.filter(|_| self.treads) {
            self.tread_gone = typed as f32;
            let gone = self.tread_gone;
            self.tread = Some(self.tread.map_or(gone, |enough| enough.max(gone)));
        }
        self
    }

    /// Whether there is anything to hold the tyres and the brakes against.
    pub fn any(&self) -> bool {
        self.tyre_c.is_some() || self.pressure_psi.is_some() || self.brake_c.is_some()
    }
}

/// One wheel: a verdict on every number that has one.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Wheel {
    pub core: Option<Judged>,
    /// The mean across the tread, which is what the engineer's temperature
    /// rule reads where the game measures the tread.
    pub tread: Option<Judged>,
    /// Inner, middle and outer: which of them take the tread out of the
    /// window. One edge over it on a tread that is right is how a cambered
    /// tyre works, and is right.
    pub edges: [Option<Judged>; 3],
    pub pressure: Option<Judged>,
    pub brake: Option<Judged>,
    pub wear: Option<Judged>,
    pub pad: Option<Judged>,
    pub disc: Option<Judged>,
    /// High is a wheel that is locked or spinning this instant.
    pub slip: Option<Judged>,
}

impl Wheel {
    /// The tyre's own temperature, by what the engineer reads it from.
    fn heat(&self) -> Option<Judged> {
        self.tread.or(self.core)
    }
}

/// The mean of the tread, °C, where the game measures it.
fn tread_c(car: &Car, wheel: usize) -> f32 {
    (car.tyre_temp_inner_c[wheel] + car.tyre_temp_middle_c[wheel] + car.tyre_temp_outer_c[wheel])
        / 3.0
}

/// Every number of every wheel against its norm.
pub fn judge(car: &Car, measures: &Capabilities, norms: &Norms) -> [Wheel; 4] {
    // Four noughts are a game that has not said, and one is a wheel.
    let said = |all: &[f32; 4]| all.iter().any(|one| *one > 0.0);
    let within = |value: f32, (low, high): (f32, f32), hot: bool| match value {
        value if value > high => Judged::high(hot),
        value if value < low => Judged::low(false),
        _ => Judged::RIGHT,
    };
    let left = |value: f32, enough: f32, gone: f32| match value {
        value if value < gone => Judged::low(true),
        value if value < enough => Judged::low(false),
        _ => Judged::RIGHT,
    };
    std::array::from_fn(|i| {
        let tread = norms
            .tyre_c
            .filter(|_| measures.tyre_edge_temps && said(&car.tyre_temp_middle_c))
            .map(|window| within(tread_c(car, i), window, true));
        let edges = [
            car.tyre_temp_inner_c[i],
            car.tyre_temp_middle_c[i],
            car.tyre_temp_outer_c[i],
        ];
        Wheel {
            core: norms
                .tyre_c
                .filter(|_| said(&car.tyre_core_temp_c))
                .map(|window| within(car.tyre_core_temp_c[i], window, true)),
            tread,
            edges: edges.map(|edge| {
                let (tread, window) = (tread?, norms.tyre_c?);
                let alone = within(edge, window, true);
                Some(if alone.stands == tread.stands {
                    alone
                } else {
                    Judged::RIGHT
                })
            }),
            pressure: norms
                .pressure_psi
                .filter(|_| said(&car.tyre_pressure_psi))
                .map(|bands| within(car.tyre_pressure_psi[i], bands[i], false)),
            brake: norms
                .brake_c
                .filter(|_| said(&car.brake_temp_c))
                .map(|most| match car.brake_temp_c[i] > most[i] {
                    true => Judged::high(true),
                    false => Judged::RIGHT,
                }),
            wear: norms
                .tread
                .filter(|_| said(&car.tyre_wear))
                .map(|enough| left(car.tyre_wear[i], enough, norms.tread_gone)),
            pad: norms
                .pad_mm
                .filter(|_| said(&car.brake_pad_mm))
                .map(|enough| left(car.brake_pad_mm[i], enough, PAD_CRITICAL_MM)),
            disc: norms
                .disc_mm
                .filter(|_| said(&car.brake_disc_mm))
                .map(|enough| left(car.brake_disc_mm[i], enough, DISC_CRITICAL_MM)),
            slip: measures
                .wheel_slip
                .then(|| match locking(car, i) || spinning(car, i) {
                    true => Judged::high(false),
                    false => Judged::RIGHT,
                }),
        }
    })
}

/// What can be the matter with a wheel, the one to say first in front.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    BrakesHot,
    TyresHot,
    WornOut,
    PadsDone,
    PressureLow,
    PressureHigh,
    TyresCold,
    DiscsThin,
    PadsLow,
    WearingOut,
}

impl Trouble {
    const ALL: [Trouble; 10] = [
        Trouble::BrakesHot,
        Trouble::TyresHot,
        Trouble::WornOut,
        Trouble::PadsDone,
        Trouble::PressureLow,
        Trouble::PressureHigh,
        Trouble::TyresCold,
        Trouble::DiscsThin,
        Trouble::PadsLow,
        Trouble::WearingOut,
    ];

    fn has(self, wheel: &Wheel) -> bool {
        let is = |one: Option<Judged>, stands| one.is_some_and(|one| one.stands == stands);
        let gone = |one: Option<Judged>| one.is_some_and(|one| one.urgent);
        match self {
            Trouble::BrakesHot => is(wheel.brake, Stands::High),
            Trouble::TyresHot => is(wheel.heat(), Stands::High),
            Trouble::TyresCold => is(wheel.heat(), Stands::Low),
            Trouble::WornOut => gone(wheel.wear),
            Trouble::WearingOut => is(wheel.wear, Stands::Low) && !gone(wheel.wear),
            Trouble::PadsDone => gone(wheel.pad),
            Trouble::PadsLow => is(wheel.pad, Stands::Low) && !gone(wheel.pad),
            Trouble::DiscsThin => is(wheel.disc, Stands::Low),
            // A cold tyre is low because it is cold: air is not what it needs.
            Trouble::PressureLow => {
                is(wheel.pressure, Stands::Low) && !is(wheel.heat(), Stands::Low)
            }
            Trouble::PressureHigh => is(wheel.pressure, Stands::High),
        }
    }

    /// Whether it is something to do now rather than at the next stop.
    pub fn is_urgent(self) -> bool {
        matches!(
            self,
            Trouble::BrakesHot | Trouble::TyresHot | Trouble::WornOut | Trouble::PadsDone
        )
    }

    /// Whether the pressures page is where it is put right.
    pub fn is_pressure(self) -> bool {
        matches!(self, Trouble::PressureLow | Trouble::PressureHigh)
    }

    fn act(self) -> &'static str {
        match self {
            Trouble::BrakesHot => "Brake a little earlier for a lap.",
            Trouble::TyresHot => "Ease off for a few corners.",
            Trouble::TyresCold => "Careful at first: braking and cornering warm them up.",
            Trouble::WornOut | Trouble::WearingOut => "Drive gently and plan a stop.",
            Trouble::PadsDone | Trouble::PadsLow | Trouble::DiscsThin => {
                "Brake gently and plan a stop."
            }
            Trouble::PressureLow => "Add a little air at the next stop.",
            Trouble::PressureHigh => "Let a little air out at the next stop.",
        }
    }
}

/// The page's first line and what stands behind it.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// `None` where nothing is the matter, or nobody can say.
    pub trouble: Option<Trouble>,
    /// The wheels it is about.
    pub wheels: [bool; 4],
    pub say: String,
    /// The numbers that prove it.
    pub why: String,
    pub act: String,
}

/// How long one trouble has been one, wheel by wheel. Seconds.
#[derive(Debug, Clone, Copy, Default)]
struct Held {
    since: Option<f32>,
    last: f32,
    shown: bool,
}

/// Which troubles have lasted long enough to be said.
///
/// The first look says what it sees: a driver who opens the page asked now,
/// and an answer that takes two seconds to appear reads as a wrong one that
/// was put right.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    held: [[Held; 4]; Trouble::ALL.len()],
    looked: Option<f32>,
}

impl Watch {
    /// `now` is seconds on any clock that only goes forward.
    pub fn look(&mut self, now: f32, wheels: &[Wheel; 4]) {
        // Away for longer than anything lingers, or a clock that went back:
        // what was held is about another moment.
        let first = self
            .looked
            .is_none_or(|before| now < before || now - before > LINGER_FOR);
        if first {
            *self = Self::default();
        }
        self.looked = Some(now);
        for (trouble, held) in Trouble::ALL.iter().zip(&mut self.held) {
            for (wheel, held) in wheels.iter().zip(held) {
                if trouble.has(wheel) {
                    let since = *held.since.get_or_insert(now);
                    held.last = now;
                    held.shown |= first || now - since >= APPEAR_AFTER;
                } else if !held.shown || now - held.last > LINGER_FOR {
                    *held = Held::default();
                }
            }
        }
    }

    /// The first thing to say, and the wheels it is about.
    pub fn first(&self) -> Option<(Trouble, [bool; 4])> {
        Trouble::ALL.iter().zip(&self.held).find_map(|(one, held)| {
            let wheels = held.map(|one| one.shown);
            wheels.contains(&true).then_some((*one, wheels))
        })
    }

    /// The same in words.
    pub fn answer(
        &self,
        car: &Car,
        norms: &Norms,
        wheels: &[Wheel; 4],
        units: &UnitFormatter,
        ru: bool,
    ) -> Answer {
        let Some((trouble, which)) = self.first() else {
            return nothing_wrong(norms, wheels, ru);
        };
        Answer {
            trouble: Some(trouble),
            wheels: which,
            say: said(trouble, which, ru),
            why: proof(trouble, which, car, norms, units, ru),
            act: trouble.act().tr(ru).to_string(),
        }
    }
}

fn nothing_wrong(norms: &Norms, wheels: &[Wheel; 4], ru: bool) -> Answer {
    let judged = |of: fn(&Wheel) -> Option<Judged>| wheels.iter().any(|one| of(one).is_some());
    let mut fine: Vec<&str> = Vec::new();
    if judged(Wheel::heat) {
        fine.push("the tyres are warm".tr(ru));
    }
    if judged(|one| one.pressure) {
        fine.push("the pressures are right".tr(ru));
    }
    if judged(|one| one.brake) {
        fine.push("the brakes are not too hot".tr(ru));
    }
    let (say, why, act) = match fine.is_empty() {
        false => (
            "All four wheels are fine",
            sentence(&fine.join(", ")),
            "Keep driving: what goes wrong is said here first.",
        ),
        true if norms.any() => (
            "Nothing measured yet",
            "The game has not published the tyres and the brakes yet."
                .tr(ru)
                .to_string(),
            "Drive out of the pits.",
        ),
        true => (
            "Nothing to judge this car by",
            "The numbers are right, but nobody has checked what is normal for this car here."
                .tr(ru)
                .to_string(),
            "Type a window of your own in the settings, and it is used.",
        ),
    };
    Answer {
        trouble: None,
        wheels: [false; 4],
        say: say.tr(ru).to_string(),
        why,
        act: act.tr(ru).to_string(),
    }
}

/// A sentence out of the pieces of one.
fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), letters.as_str()),
        None => String::new(),
    }
}

/// The trouble and where it is.
///
/// Brakes go by the axle and tyres by the wheel: the first is what a driver
/// can move the balance between, the second is what they can feel.
fn said(trouble: Trouble, which: [bool; 4], ru: bool) -> String {
    let wheels: Vec<usize> = (0..4).filter(|i| which[*i]).collect();
    let where_ = crate::first_hour::wheels(&wheels, ru);
    let axle = |both: &str, front: &str, rear: &str| {
        let (ahead, behind) = (which[0] || which[1], which[2] || which[3]);
        match (ahead, behind) {
            (true, true) => both.tr(ru).to_string(),
            (true, false) => front.tr(ru).to_string(),
            _ => rear.tr(ru).to_string(),
        }
    };
    let tyre = |one: &str, more: &str| match wheels.len() {
        1 => tr_fmt(one, ru, &[&where_]),
        _ => capital(&tr_fmt(more, ru, &[&where_])),
    };
    match trouble {
        Trouble::BrakesHot => axle(
            "The brakes are too hot",
            "The front brakes are too hot",
            "The rear brakes are too hot",
        ),
        Trouble::PadsDone => axle(
            "The brake pads are gone",
            "The front brake pads are gone",
            "The rear brake pads are gone",
        ),
        Trouble::PadsLow => axle(
            "The brake pads are getting thin",
            "The front brake pads are getting thin",
            "The rear brake pads are getting thin",
        ),
        Trouble::DiscsThin => axle(
            "The brake discs are getting thin",
            "The front brake discs are getting thin",
            "The rear brake discs are getting thin",
        ),
        Trouble::TyresHot => tyre("The {0} tyre is too hot", "{0} tyres are too hot"),
        Trouble::TyresCold => tyre("The {0} tyre is cold", "{0} tyres are cold"),
        Trouble::WornOut => tyre("The {0} tyre is worn out", "{0} tyres are worn out"),
        Trouble::WearingOut => tyre("The {0} tyre is wearing out", "{0} tyres are wearing out"),
        Trouble::PressureLow => tr_fmt("Pressure too low: {0}", ru, &[&where_]),
        Trouble::PressureHigh => tr_fmt("Pressure too high: {0}", ru, &[&where_]),
    }
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), letters.as_str()),
        None => String::new(),
    }
}

/// The worst of the wheels it is about, and what it should be.
fn proof(
    trouble: Trouble,
    which: [bool; 4],
    car: &Car,
    norms: &Norms,
    units: &UnitFormatter,
    ru: bool,
) -> String {
    let on_the_tread = car.tyre_temp_middle_c.iter().any(|one| *one > 0.0);
    let values: [f32; 4] = match trouble {
        Trouble::BrakesHot => car.brake_temp_c,
        Trouble::TyresHot | Trouble::TyresCold => {
            std::array::from_fn(
                |i| match car.tyre_temp_middle_c.iter().any(|one| *one > 0.0) {
                    true => tread_c(car, i),
                    false => car.tyre_core_temp_c[i],
                },
            )
        }
        Trouble::WornOut | Trouble::WearingOut => car.tyre_wear,
        Trouble::PadsDone | Trouble::PadsLow => car.brake_pad_mm,
        Trouble::DiscsThin => car.brake_disc_mm,
        Trouble::PressureLow | Trouble::PressureHigh => car.tyre_pressure_psi,
    };
    let highest = matches!(
        trouble,
        Trouble::BrakesHot | Trouble::TyresHot | Trouble::PressureHigh
    );
    let worst = (0..4).filter(|i| which[*i]).max_by(|a, b| {
        let (a, b) = (values[*a], values[*b]);
        if highest {
            a.total_cmp(&b)
        } else {
            b.total_cmp(&a)
        }
    });
    let Some(worst) = worst else {
        return String::new();
    };
    let value = values[worst];
    // A bar is ten times what a tenth of a psi is, and is written finer.
    let fine = match units.pressure_unit {
        PressureUnit::Psi => 1,
        PressureUnit::Bar => 2,
        PressureUnit::Kpa => 0,
    };
    let degrees = |c: f32| format!("{:.0}", units.temp_val(c));
    let pressed = |psi: f32| format!("{:.*}", fine, units.pressure_val(psi));
    let hot = format!("{} {}", degrees(value), units.temp_symbol());
    let known = match trouble {
        Trouble::BrakesHot => norms.brake_c.map(|most| {
            tr_fmt(
                "{0}, and {1} is the most they should reach.",
                ru,
                &[&hot, &degrees(most[worst])],
            )
        }),
        Trouble::TyresHot | Trouble::TyresCold => norms.tyre_c.map(|(low, high)| {
            let said = match on_the_tread {
                true => "{0} across the tread, and the tyre works at {1}–{2}.",
                false => "{0}, and the tyre works at {1}–{2}.",
            };
            tr_fmt(said, ru, &[&hot, &degrees(low), &degrees(high)])
        }),
        Trouble::PressureLow | Trouble::PressureHigh => norms.pressure_psi.map(|bands| {
            let (low, high) = bands[worst];
            let now = format!("{} {}", pressed(value), units.pressure_symbol());
            tr_fmt(
                "{0}, and it should be {1}–{2}.",
                ru,
                &[&now, &pressed(low), &pressed(high)],
            )
        }),
        Trouble::WornOut | Trouble::WearingOut => Some(tr_fmt(
            "{0} % of the tread is left.",
            ru,
            &[&format!("{value:.0}")],
        )),
        Trouble::PadsDone | Trouble::PadsLow | Trouble::DiscsThin => {
            Some(tr_fmt("{0} mm is left.", ru, &[&format!("{value:.1}")]))
        }
    };
    known.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GT3: CarClass = CarClass::Gt3;

    /// A GT3 with nothing the matter with it.
    fn fine() -> Car {
        Car {
            speed_kmh: 180.0,
            throttle: 1.0,
            tyre_core_temp_c: [85.0; 4],
            tyre_temp_inner_c: [88.0; 4],
            tyre_temp_middle_c: [85.0; 4],
            tyre_temp_outer_c: [82.0; 4],
            tyre_pressure_psi: [27.5; 4],
            tyre_wear: [99.0; 4],
            brake_temp_c: [400.0; 4],
            brake_pad_mm: [28.0; 4],
            brake_disc_mm: [32.0; 4],
            ..Car::default()
        }
    }

    fn norms(measures: &Capabilities) -> Norms {
        Norms::of(&AppConfig::default(), GT3, None, measures)
    }

    fn units() -> UnitFormatter {
        AppConfig::default().formatter()
    }

    fn asked(car: &Car, measures: &Capabilities) -> Answer {
        let norms = norms(measures);
        let wheels = judge(car, measures, &norms);
        let mut watch = Watch::default();
        watch.look(0.0, &wheels);
        watch.answer(car, &norms, &wheels, &units(), false)
    }

    #[test]
    fn a_car_with_nothing_wrong_is_said_to_be_fine() {
        let all = Capabilities::all();
        let wheels = judge(&fine(), &all, &norms(&all));
        for wheel in wheels {
            let every = [
                wheel.core,
                wheel.tread,
                wheel.pressure,
                wheel.brake,
                wheel.wear,
                wheel.pad,
                wheel.disc,
                wheel.slip,
            ];
            assert!(every.iter().all(|one| one.is_some_and(Judged::is_right)));
        }
        let answer = asked(&fine(), &all);
        assert_eq!(answer.trouble, None);
        assert_eq!(answer.say, "All four wheels are fine");
        assert_eq!(
            answer.why,
            "The tyres are warm, the pressures are right, the brakes are not too hot."
        );
    }

    /// **One number to change a tyre at.** The table said "from 96", the stint
    /// 85 and the plan 60, about one set of tyres.
    #[test]
    fn a_tyre_is_changed_at_what_the_plan_says() {
        let all = Capabilities::all();
        let own = norms(&all);
        assert_eq!(own.change_at(), Some(85.0));
        let typed = own.changed_at(Some(60.0));
        assert_eq!(typed.change_at(), Some(60.0));
        let worn = Car {
            tyre_wear: [59.0, 80.0, 97.0, 99.0],
            ..fine()
        };
        let wear = |norms: &Norms| judge(&worn, &all, norms).map(|wheel| wheel.wear);
        let [gone, low, right, _] = wear(&typed);
        assert_eq!(gone, Some(Judged::low(true)));
        assert_eq!(low, Some(Judged::low(false)));
        assert_eq!(right, Some(Judged::RIGHT));
        assert_eq!(wear(&own)[1], Some(Judged::low(true)));
        // A game without wear has nothing to change at.
        let silent = norms(&Capabilities::default());
        assert_eq!(silent.change_at(), None);
        assert_eq!(silent.changed_at(Some(60.0)).change_at(), None);
        // One whose scale is not known has what the driver typed, alone.
        let unproven = norms(&Capabilities {
            windows_unproven: true,
            ..all
        });
        assert_eq!(unproven.change_at(), None);
        let typed = unproven.changed_at(Some(60.0));
        assert_eq!((typed.change_at(), typed.tread), (Some(60.0), Some(60.0)));
    }

    /// The table and the advice must be about the same numbers.
    #[test]
    fn the_norms_are_the_engineers() {
        let config = AppConfig::default();
        let norms = norms(&Capabilities::all());
        assert_eq!(
            norms.tyre_c,
            Some(crate::engineer::tyre_window(&config.alerts, GT3))
        );
        let brakes = norms.brake_c.expect("a GT3 has a ceiling");
        assert_eq!(
            brakes[2],
            crate::engineer::brake_ceiling(&config.alerts, GT3, 2)
        );
        assert!(brakes[0] > brakes[2], "the axles are two");
        let bands = norms.pressure_psi.expect("a GT3 has a pressure");
        assert_eq!(
            bands[0],
            crate::engineer::pressure_window(&config, GT3, None, 0)
        );
    }

    #[test]
    fn what_is_not_measured_is_not_judged() {
        let nothing = Capabilities::default();
        let car = Car {
            brake_pad_mm: [0.0; 4],
            tyre_wear: [0.0; 4],
            ..fine()
        };
        let wheel = judge(&car, &nothing, &norms(&nothing))[0];
        assert_eq!(wheel.tread, None);
        assert_eq!(wheel.wear, None);
        assert_eq!(wheel.pad, None);
        assert_eq!(wheel.slip, None);
        assert!(wheel.core.is_some(), "and the core is");
        // Measured, and not said yet: four noughts are not four flat tyres.
        let all = Capabilities::all();
        let wheel = judge(&Car::default(), &all, &norms(&all))[0];
        assert_eq!(
            (wheel.core, wheel.pressure, wheel.brake),
            (None, None, None)
        );
        assert_eq!(asked(&Car::default(), &all).say, "Nothing measured yet");
    }

    #[test]
    fn without_a_norm_nobody_is_told_that_all_is_well() {
        let unproven = Capabilities {
            windows_unproven: true,
            ..Capabilities::default()
        };
        let answer = asked(&fine(), &unproven);
        assert_eq!(answer.trouble, None);
        assert_eq!(answer.say, "Nothing to judge this car by");
    }

    #[test]
    fn the_wheel_that_is_in_trouble_is_named() {
        let mut car = fine();
        car.tyre_temp_inner_c[0] = 112.0;
        car.tyre_temp_middle_c[0] = 104.0;
        car.tyre_temp_outer_c[0] = 102.0;
        car.tyre_pressure_psi[3] = 24.0;
        let answer = asked(&car, &Capabilities::all());
        assert_eq!(answer.trouble, Some(Trouble::TyresHot));
        assert_eq!(answer.wheels, [true, false, false, false]);
        assert_eq!(answer.say, "The front left tyre is too hot");
        // The inner edge of a tread that is right is not a trouble of its own.
        let mut cambered = fine();
        cambered.tyre_temp_inner_c = [104.0; 4];
        let all = Capabilities::all();
        let [hot, ..] = judge(&car, &all, &norms(&all));
        let [good, ..] = judge(&cambered, &all, &norms(&all));
        assert!(
            hot.edges
                .iter()
                .all(|one| one.is_some_and(|one| one.urgent))
        );
        assert!(
            good.edges
                .iter()
                .all(|one| one.is_some_and(Judged::is_right))
        );
        assert_eq!(
            answer.why,
            "106 °C across the tread, and the tyre works at 75–100."
        );
    }

    /// Forty seconds into a race the page asked for air at the next stop, for
    /// four tyres that were gaining it by themselves.
    #[test]
    fn a_cold_tyre_is_cold_before_it_is_soft() {
        let mut car = fine();
        car.tyre_temp_inner_c = [55.0; 4];
        car.tyre_temp_middle_c = [54.0; 4];
        car.tyre_temp_outer_c = [53.0; 4];
        car.tyre_pressure_psi = [19.0; 4];
        let answer = asked(&car, &Capabilities::all());
        assert_eq!(answer.trouble, Some(Trouble::TyresCold));
        // Too much in one that is cold will only be more.
        car.tyre_pressure_psi = [33.0; 4];
        let answer = asked(&car, &Capabilities::all());
        assert_eq!(answer.trouble, Some(Trouble::PressureHigh));
    }

    /// Somebody who reads bar everywhere else is not told a psi here.
    #[test]
    fn the_proof_is_in_the_drivers_own_units() {
        let mut car = fine();
        car.tyre_pressure_psi = [24.5; 4];
        let bar = UnitFormatter::new(PressureUnit::Bar, crate::config::TempUnit::Celsius);
        let norms = norms(&Capabilities::all());
        let said = proof(Trouble::PressureLow, [true; 4], &car, &norms, &bar, false);
        assert!(said.starts_with("1.69 bar, and it"), "{said}");
    }

    #[test]
    fn brakes_are_said_by_the_axle_and_come_first() {
        let mut car = fine();
        car.tyre_temp_middle_c = [170.0; 4];
        car.brake_temp_c[1] = 700.0;
        let answer = asked(&car, &Capabilities::all());
        assert_eq!(answer.say, "The front brakes are too hot");
        assert!(answer.why.starts_with("700 °C"), "{}", answer.why);
    }

    #[test]
    fn two_wheels_with_one_trouble_are_one_sentence() {
        let mut car = fine();
        for wheel in [2, 3] {
            car.tyre_pressure_psi[wheel] = 24.5;
        }
        let answer = asked(&car, &Capabilities::all());
        assert_eq!(answer.say, "Pressure too low: both rear");
        assert_eq!(answer.why, "24.5 psi, and it should be 26.2–28.8.");
    }

    /// A tread over its limit in one corner and back on the straight does not
    /// change the headline; one that stays over does, and it does not blink
    /// off the moment it is back.
    #[test]
    fn the_headline_holds_still() {
        let all = Capabilities::all();
        let norms = norms(&all);
        let good = judge(&fine(), &all, &norms);
        let hot = Car {
            tyre_temp_middle_c: [170.0; 4],
            ..fine()
        };
        let hot = judge(&hot, &all, &norms);
        let mut watch = Watch::default();
        watch.look(0.0, &good);
        for step in 1..10 {
            let wheels = if step % 2 == 0 { &hot } else { &good };
            watch.look(step as f32, wheels);
            assert_eq!(watch.first(), None, "at {step} s");
        }
        for step in 0..30 {
            watch.look(10.0 + step as f32 * 0.1, &hot);
        }
        assert_eq!(watch.first(), Some((Trouble::TyresHot, [true; 4])));
        watch.look(13.5, &good);
        assert!(watch.first().is_some(), "it lingers");
        watch.look(17.4, &good);
        assert_eq!(watch.first(), None);
    }

    /// Opened again after a while, the page says what is true now.
    #[test]
    fn the_first_look_does_not_wait() {
        let all = Capabilities::all();
        let norms = norms(&all);
        let good = judge(&fine(), &all, &norms);
        let mut car = fine();
        car.brake_temp_c = [900.0; 4];
        let hot = judge(&car, &all, &norms);
        let mut watch = Watch::default();
        watch.look(0.0, &hot);
        assert!(watch.first().is_some());
        watch.look(60.0, &good);
        assert_eq!(watch.first(), None);
    }

    #[test]
    fn a_locked_wheel_is_seen_and_a_loaded_one_is_not() {
        let all = Capabilities::all();
        let mut car = fine();
        car.wheel_slip = [0.3, 0.05, 0.05, 0.05];
        let norms = norms(&all);
        let slip = |car: &Car| judge(car, &all, &norms).map(|one| one.slip.map(Judged::is_right));
        assert_eq!(slip(&car)[0], Some(true), "sliding is not locking");
        car.brake = 0.8;
        assert_eq!(slip(&car)[0], Some(false));
        assert_eq!(slip(&car)[1], Some(true));
    }

    #[test]
    fn every_trouble_has_its_words_in_both_languages() {
        for ru in [false, true] {
            for trouble in Trouble::ALL {
                for which in [
                    [true, false, false, false],
                    [true; 4],
                    [false, false, true, true],
                ] {
                    let all = Capabilities::all();
                    let words = [
                        said(trouble, which, ru),
                        proof(trouble, which, &fine(), &norms(&all), &units(), ru),
                        trouble.act().tr(ru).to_string(),
                    ];
                    for said in words {
                        assert!(!said.is_empty() && !said.contains('{'), "{said}");
                        let latin = said.replace("psi", "").replace("°C", "");
                        assert!(
                            !ru || !latin.chars().any(|c| c.is_ascii_alphabetic()),
                            "{said}"
                        );
                    }
                }
            }
        }
    }
}
