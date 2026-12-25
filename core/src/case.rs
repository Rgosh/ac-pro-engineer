//! The case for a finding: the four numbers it rests on, and how to go about it.
//!
//! **A sentence and its proof have to come from one place.** "The front left is
//! overheating" is a verdict the engineer reached by holding one reading
//! against one band, and a front end that wants to show the four wheels beside
//! it had to pick the reading and the band again — which is how the window came
//! to paint a tyre green beside the line calling it hot. Here a finding is
//! asked what it was measured by, and the answer carries the values, the band
//! each wheel was judged by and which side of it the wheel stands.
//!
//! * **Only what is judged is judged.** The bands are the `judged_` ones: a car
//!   nobody has numbers for has readings and no verdict, and
//!   [`Stands::Unjudged`] is what says so.
//! * **Only what is measured is there.** A game that publishes no tread wear has
//!   no case about tread wear, rather than four noughts.

use crate::analyzer::LapData;
use crate::config::{AppConfig, PressureUnit};
use crate::engineer::{
    Recommendation, judged_brake_ceiling, judged_hot_pressure, judged_pressure_window,
    judged_tyre_temp, judged_tyre_window, judged_wear,
};
use crate::games::{CarClass, Reading};
use crate::i18n::{Translate, tr_fmt};

/// What was measured at each wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Measure {
    TyreTemp,
    TyrePressure,
    BrakeTemp,
    /// How much of the tyre is left, per cent.
    TyreLeft,
}

/// Which side of its band a wheel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    /// Nobody has a band for this car, so there is nothing to be outside of.
    Unjudged,
    Below,
    Within,
    Above,
}

/// One wheel of it. The values are what the game publishes: °C, psi, per cent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wheel {
    pub value: f32,
    /// The least and the most it should be; `None` for a side that has no end.
    pub least: Option<f32>,
    pub most: Option<f32>,
    /// What to aim for, where one figure is the aim.
    pub target: Option<f32>,
    pub stands: Stands,
}

impl Wheel {
    fn new(value: f32, least: Option<f32>, most: Option<f32>, target: Option<f32>) -> Self {
        let stands = match (least, most) {
            (None, None) => Stands::Unjudged,
            (Some(least), _) if value < least => Stands::Below,
            (_, Some(most)) if value > most => Stands::Above,
            _ => Stands::Within,
        };
        Self {
            value,
            least,
            most,
            target,
            stands,
        }
    }

    /// Whether it is on the wrong side of its band.
    pub fn is_out(&self) -> bool {
        matches!(self.stands, Stands::Below | Stands::Above)
    }
}

/// Four wheels of one measurement: front left, front right, rear left, rear
/// right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Case {
    pub measure: Measure,
    pub wheels: [Wheel; 4],
}

impl Measure {
    /// What a finding was measured by, where it was one number at each wheel.
    pub fn of(finding: &Recommendation) -> Option<Self> {
        let is = |said: &str, english: &str| said == english || said == english.tr(true);
        let about = |english| is(&finding.category, english);
        let brakes = is(&finding.component, "Brakes");
        match () {
            _ if about("Pressure") => Some(Measure::TyrePressure),
            _ if about("Temperature") || about("Overheat") => Some(match brakes {
                true => Measure::BrakeTemp,
                false => Measure::TyreTemp,
            }),
            _ if about("Wear") && !brakes => Some(Measure::TyreLeft),
            _ => None,
        }
    }
}

impl Case {
    /// The car as it is now. `own` is the hot pressure the car states for
    /// itself. `None` where the game does not measure it, or has not yet.
    pub fn now(
        measure: Measure,
        reading: &Reading,
        config: &AppConfig,
        own: Option<(f32, f32)>,
    ) -> Option<Self> {
        let (car, can) = (&reading.car, &reading.capabilities);
        let values: [f32; 4] = match measure {
            Measure::TyreTemp => std::array::from_fn(|wheel| judged_tyre_temp(car, can, wheel)),
            Measure::TyrePressure => car.tyre_pressure_psi,
            Measure::BrakeTemp => car.brake_temp_c,
            Measure::TyreLeft if can.tyre_wear => car.tyre_wear,
            Measure::TyreLeft => return None,
        };
        let class = CarClass::from_id(&reading.fixed.car_model);
        Self::judged(measure, values, config, class, own, can.windows_unproven)
    }

    /// A finished lap: the averages of it, and the hottest the brakes got.
    pub fn of_lap(
        measure: Measure,
        lap: &LapData,
        config: &AppConfig,
        own: Option<(f32, f32)>,
    ) -> Option<Self> {
        let values = match measure {
            Measure::TyreTemp => lap.avg_tyre_temp,
            Measure::TyrePressure => lap.avg_wheels_pressure,
            Measure::BrakeTemp => lap.max_brake_temp,
            // A lap keeps no wear.
            Measure::TyreLeft => return None,
        };
        let class = CarClass::from_id(&lap.car_model);
        Self::judged(measure, values, config, class, own, lap.windows_unproven)
    }

    fn judged(
        measure: Measure,
        values: [f32; 4],
        config: &AppConfig,
        class: CarClass,
        own: Option<(f32, f32)>,
        unproven: bool,
    ) -> Option<Self> {
        // Four noughts are a session that has published nothing yet.
        if values.iter().all(|value| *value <= 0.0) {
            return None;
        }
        let alerts = &config.alerts;
        let wheels = std::array::from_fn(|wheel| {
            let value = values[wheel];
            let (least, most, target) = match measure {
                Measure::TyreTemp => {
                    let band = judged_tyre_window(alerts, class, unproven);
                    (band.map(|band| band.0), band.map(|band| band.1), None)
                }
                Measure::BrakeTemp => {
                    let most = judged_brake_ceiling(alerts, class, unproven, wheel);
                    (None, most, None)
                }
                Measure::TyreLeft => {
                    let least = judged_wear(alerts, unproven).map(|(least, _)| least);
                    (least, None, None)
                }
                Measure::TyrePressure => {
                    let band = judged_pressure_window(config, class, own, unproven, wheel);
                    let target = judged_hot_pressure(config, class, own, unproven, wheel);
                    (band.map(|band| band.0), band.map(|band| band.1), target)
                }
            };
            Wheel::new(value, least, most, target)
        });
        Some(Self { measure, wheels })
    }

    /// The wheels on the wrong side of their band.
    pub fn out(&self) -> Vec<usize> {
        (0..4).filter(|at| self.wheels[*at].is_out()).collect()
    }

    /// The wheel furthest out of its band, and by how much.
    pub fn worst(&self) -> Option<(usize, f32)> {
        self.out()
            .into_iter()
            .map(|at| {
                let wheel = &self.wheels[at];
                let away = match wheel.stands {
                    Stands::Below => wheel.least.map_or(0.0, |least| least - wheel.value),
                    _ => wheel.most.map_or(0.0, |most| wheel.value - most),
                };
                (at, away)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The case in one sentence, the wheel by its whole name: "The front left
    /// tyre is at 105 °C, and this car wants 75–100". `None` where every wheel
    /// is where it should be, or nobody can say.
    pub fn said(&self, config: &AppConfig, ru: bool) -> Option<String> {
        let (at, _) = self.worst()?;
        let wheel = &self.wheels[at];
        let units = config.formatter();
        let number = |value: f32| match self.measure {
            Measure::TyrePressure => {
                let decimals = match config.pressure_unit {
                    PressureUnit::Bar => 2,
                    _ => 1,
                };
                format!("{:.decimals$}", units.pressure_val(value))
            }
            Measure::TyreLeft => format!("{value:.0}"),
            _ => format!("{:.0}", units.temp_val(value)),
        };
        let unit = match self.measure {
            Measure::TyrePressure => units.pressure_symbol().tr(ru),
            Measure::TyreLeft => "%",
            _ => units.temp_symbol(),
        };
        let value = format!("{} {unit}", number(wheel.value));
        let name = wheel_name(at, ru);
        Some(match (self.measure, wheel.least, wheel.most) {
            (Measure::TyreLeft, Some(least), _) => tr_fmt(
                "{0}: {1} of the tyre left; under {2} % is where to think of a stop.",
                ru,
                &[name, &value, &number(least)],
            ),
            (_, Some(least), Some(most)) => tr_fmt(
                "{0}: {1}, and this car wants {2} to {3}.",
                ru,
                &[name, &value, &number(least), &number(most)],
            ),
            (_, _, Some(most)) => tr_fmt(
                "{0}: {1}, and it should stay under {2}.",
                ru,
                &[name, &value, &number(most)],
            ),
            (_, Some(least), None) => tr_fmt(
                "{0}: {1}, and it should be over {2}.",
                ru,
                &[name, &value, &number(least)],
            ),
            (_, None, None) => return None,
        })
    }

    /// How to go about it on the next lap, where the finding only says what:
    /// "Cool the tyres" is an order, and this is the way to carry it out.
    pub fn practise(&self, ru: bool) -> Option<&'static str> {
        let (at, _) = self.worst()?;
        Some(
            match (self.measure, self.wheels[at].stands) {
                (Measure::TyreTemp, Stands::Above) => {
                    "For two laps brake a little more gently and open the throttle only when the wheel is nearly straight: it is sliding that heats a tyre."
                }
                (Measure::TyreTemp, _) => {
                    "Drive two laps at full pace: braking and cornering warm a tyre, weaving down a straight hardly does."
                }
                (Measure::BrakeTemp, _) => {
                    "For a lap lift a little earlier and brake shorter. In the garage, open the brake ducts."
                }
                (Measure::TyrePressure, _) => {
                    "It is set in the garage, with the tyres cold: change it by the difference, then drive three laps and look again."
                }
                (Measure::TyreLeft, _) => {
                    "Brake and turn more gently until the stop, and plan the stop now."
                }
            }
            .tr(ru),
        )
    }
}

/// A wheel by its whole name: nobody on a first evening knows what FL is.
pub fn wheel_name(wheel: usize, ru: bool) -> &'static str {
    match wheel {
        0 => "Front left",
        1 => "Front right",
        2 => "Rear left",
        _ => "Rear right",
    }
    .tr(ru)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::indexing_slicing)]
    use super::*;
    use crate::engineer::Severity;

    fn finding(component: &str, category: &str) -> Recommendation {
        Recommendation {
            component: component.to_string(),
            category: category.to_string(),
            severity: Severity::Warning,
            ..Recommendation::default()
        }
    }

    fn a_gt3() -> Reading {
        let mut reading = Reading::default();
        reading.fixed.car_model = "ks_ferrari_488_gt3".to_string();
        reading.capabilities.tyre_edge_temps = true;
        reading
    }

    #[test]
    fn a_finding_knows_what_it_was_measured_by_in_either_language() {
        for ru in [false, true] {
            let of = |component: &str, category: &str| {
                Measure::of(&finding(component.tr(ru), category.tr(ru)))
            };
            assert_eq!(of("Tyres", "Overheat"), Some(Measure::TyreTemp));
            assert_eq!(of("Brakes", "Overheat"), Some(Measure::BrakeTemp));
            // The debrief files the brakes under another word than the live one.
            assert_eq!(of("Brakes", "Temperature"), Some(Measure::BrakeTemp));
            assert_eq!(of("Tyres (GT3)", "Pressure"), Some(Measure::TyrePressure));
            assert_eq!(of("Tyres", "Wear"), Some(Measure::TyreLeft));
            // Pads are millimetres, and not how much tyre is left.
            assert_eq!(of("Brakes", "Wear"), None);
            assert_eq!(of("Balance", "Understeer"), None);
        }
    }

    /// The four wheels are judged by the band the advice was: 102 °C on a GT3
    /// is over, whatever the raw alert range of 70 to 105 says.
    #[test]
    fn the_band_is_the_one_the_advice_is_written_against() {
        let mut reading = a_gt3();
        for tread in [
            &mut reading.car.tyre_temp_inner_c,
            &mut reading.car.tyre_temp_middle_c,
            &mut reading.car.tyre_temp_outer_c,
        ] {
            *tread = [102.0, 95.0, 90.0, 60.0];
        }
        let config = AppConfig::default();
        let case = Case::now(Measure::TyreTemp, &reading, &config, None).expect("it is measured");
        let stands: Vec<Stands> = case.wheels.iter().map(|wheel| wheel.stands).collect();
        assert_eq!(
            stands,
            [Stands::Above, Stands::Within, Stands::Within, Stands::Below]
        );
        assert_eq!(case.out(), [0, 3]);
        assert_eq!(case.worst().map(|(at, _)| at), Some(3));
    }

    /// A game the table was never checked against has readings and no verdict,
    /// and nothing is said about them.
    #[test]
    fn nobody_is_judged_by_another_games_numbers() {
        let mut reading = a_gt3();
        reading.capabilities.windows_unproven = true;
        reading.car.tyre_pressure_psi = [40.0; 4];
        reading.car.brake_temp_c = [1_500.0; 4];
        let config = AppConfig::default();
        for measure in [Measure::TyrePressure, Measure::BrakeTemp] {
            let case = Case::now(measure, &reading, &config, None).expect("it is measured");
            assert!(
                case.wheels
                    .iter()
                    .all(|wheel| wheel.stands == Stands::Unjudged && wheel.target.is_none())
            );
            assert_eq!(case.said(&config, false), None);
            assert_eq!(case.practise(false), None);
        }
        // Unless the car says what it wants itself.
        let own = Some((26.0, 25.0));
        let case = Case::now(Measure::TyrePressure, &reading, &config, own).expect("measured");
        assert_eq!(case.wheels[0].target, Some(26.0));
        assert_eq!(case.wheels[2].target, Some(25.0));
        assert_eq!(case.wheels[0].stands, Stands::Above);
    }

    #[test]
    fn what_is_not_measured_has_no_case() {
        let reading = a_gt3();
        let config = AppConfig::default();
        for measure in [
            Measure::TyreTemp,
            Measure::TyrePressure,
            Measure::BrakeTemp,
            Measure::TyreLeft,
        ] {
            assert_eq!(Case::now(measure, &reading, &config, None), None);
            assert_eq!(
                Case::of_lap(measure, &LapData::default(), &config, None),
                None
            );
        }
    }

    #[test]
    fn the_worst_wheel_is_named_in_words() {
        let mut reading = a_gt3();
        reading.car.brake_temp_c = [905.0, 700.0, 400.0, 400.0];
        let config = AppConfig::default();
        let case = Case::now(Measure::BrakeTemp, &reading, &config, None).expect("measured");
        let said = case.said(&config, false).expect("one of them is cooking");
        assert!(said.starts_with("Front left: 905 °C"), "{said}");
        // And in Russian, with nothing left in English.
        let said = case.said(&config, true).expect("in either language");
        assert!(said.contains("905 °C"), "{said}");
        let latin = |text: &str| {
            text.chars()
                .any(|one| one.is_ascii_alphabetic() && one != 'C')
        };
        assert!(!latin(&said), "{said}");
        assert!(!latin(case.practise(true).unwrap_or("nothing")));
    }

    #[test]
    fn bar_is_written_to_the_hundredth() {
        let mut reading = a_gt3();
        reading.car.tyre_pressure_psi = [33.0, 27.5, 27.5, 27.5];
        let mut config = AppConfig::default();
        let case = Case::now(Measure::TyrePressure, &reading, &config, None).expect("measured");
        assert!(
            case.said(&config, false)
                .is_some_and(|said| said.contains("33.0 psi"))
        );
        config.pressure_unit = PressureUnit::Bar;
        assert!(
            case.said(&config, false)
                .is_some_and(|said| said.contains("2.28 bar"))
        );
    }
}
