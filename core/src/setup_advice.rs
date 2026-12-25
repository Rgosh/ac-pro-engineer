//! What a run says about the car's setup.
//!
//! The live engineer judges the tyres while they roll, and stops the moment
//! the car does — which is the moment its driver opens the garage. This asks
//! the same question of a lap that is over, by the same rule and in the same
//! words: [`crate::engineer`] owns both.
//!
//! **A tyre is judged once it is warm.** The first laps out of the pits are
//! under the pressure the tyre will settle at, and a setup changed because of
//! them would be changed the wrong way. So it takes three laps in a row, and
//! until there are three the answer is how many more.

use crate::analyzer::LapData;
use crate::config::AppConfig;
use crate::consistency::{MIN_LAP_MS, RACING_LAP};
use crate::debrief::debrief;
use crate::engineer::{
    Recommendation, Severity, pressure_finding, pressure_targets, pressure_window,
};
use crate::games::CarClass;
use crate::i18n::Translate;

/// Out of the pits, one at pace, and the one that is judged.
pub const LAPS: usize = 3;

/// What there is to say.
#[derive(Debug, Clone)]
pub enum Look {
    /// The tyres are not warm yet: how many laps in a row are left to drive.
    NotYet(usize),
    Run(Box<Run>),
}

/// One warm lap, and what it says about the car.
#[derive(Debug, Clone)]
pub struct Run {
    pub lap_number: i32,
    pub lap_time_ms: i32,
    /// `None` where the game publishes no pressure.
    pub pressures: Option<HotPressures>,
    /// The pressures that are out, each with the numbers it is out by.
    pub findings: Vec<Recommendation>,
    /// What else the lap says about the car, the most serious first. In
    /// words: nobody here knows how many clicks "softer" is.
    pub others: Vec<Recommendation>,
    loudest: Option<usize>,
}

/// The four tyres over a lap, front left first, in psi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotPressures {
    pub psi: [f32; 4],
    /// Where each is right. `None` for a car nobody has a figure for.
    pub band: Option<[(f32, f32); 4]>,
}

impl Run {
    /// The other finding worth opening the garage for: not an observation, and
    /// not the tyres' heat, which the pressures above have answered already.
    pub fn loudest(&self) -> Option<&Recommendation> {
        self.others.get(self.loudest?)
    }
}

/// `laps` are this session's, oldest first. `own` is the car's own figure, as
/// in [`crate::engineer::hot_pressure`].
pub fn look(
    laps: &[LapData],
    car: &str,
    config: &AppConfig,
    class: CarClass,
    own: Option<(f32, f32)>,
) -> Look {
    let driven: Vec<&LapData> = laps
        .iter()
        .filter(|lap| !lap.from_file && lap.car_model == car && lap.lap_time_ms >= MIN_LAP_MS)
        .collect();
    let best = driven
        .iter()
        .filter(|lap| lap.valid)
        .map(|lap| lap.lap_time_ms)
        .min();
    let at_pace =
        |lap: &LapData| best.is_some_and(|best| lap.lap_time_ms as f32 <= best as f32 * RACING_LAP);
    let warm = driven
        .windows(LAPS)
        .rev()
        .find(|run| run[LAPS - 1].valid && run[1..].iter().all(|lap| at_pace(lap)));
    let Some(lap) = warm.map(|run| run[LAPS - 1]) else {
        let in_a_row = driven.iter().rev().take_while(|lap| at_pace(lap)).count();
        // The lap out of the pits counts as one of them.
        let with_the_first = in_a_row + usize::from(in_a_row < driven.len());
        return Look::NotYet(LAPS.saturating_sub(with_the_first).max(1));
    };

    let ru = config.language == crate::config::Language::Russian;
    let unproven = lap.windows_unproven;
    let grip = (lap.track_grip > 0.0).then_some(lap.track_grip);
    let psi = lap.avg_wheels_pressure;
    // One tyre at nought is a puncture; four are a game that says nothing.
    let measured = psi.iter().any(|one| *one > 0.0);
    let target = pressure_targets(config, class, own, unproven, grip).filter(|_| measured);
    let band =
        target.map(|_| std::array::from_fn(|wheel| pressure_window(config, class, own, wheel)));
    let mut findings = Vec::new();
    if let (Some(target), Some(band)) = (target, band) {
        let band: [(f32, f32); 4] = band;
        let out = |low: bool| -> Vec<usize> {
            (0..4)
                .filter(|&wheel| match low {
                    true => psi[wheel] < band[wheel].0,
                    false => psi[wheel] > band[wheel].1,
                })
                .collect()
        };
        for (corners, inflate) in [(out(false), false), (out(true), true)] {
            let tyres = "Tyres".tr(ru).to_string();
            findings.extend(pressure_finding(
                config, tyres, &corners, inflate, &psi, &target,
            ));
        }
    }
    let others: Vec<Recommendation> = debrief(lap, config)
        .into_iter()
        // The pressures are answered above, and driving is not a setup.
        .filter(|one| one.category != "Pressure".tr(ru) && one.component != "Driving".tr(ru))
        .collect();
    let loudest = others
        .iter()
        .position(|one| one.severity >= Severity::Warning && one.component != "Tyres".tr(ru));
    Look::Run(Box::new(Run {
        lap_number: lap.lap_number,
        lap_time_ms: lap.lap_time_ms,
        pressures: measured.then_some(HotPressures { psi, band }),
        findings,
        others,
        loudest,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lap(number: i32, time_ms: i32, psi: [f32; 4]) -> LapData {
        LapData {
            lap_number: number,
            lap_time_ms: time_ms,
            valid: true,
            car_model: "bmw_z4_gt3".into(),
            avg_wheels_pressure: psi,
            ..LapData::default()
        }
    }

    fn asked(laps: &[LapData]) -> Look {
        look(
            laps,
            "bmw_z4_gt3",
            &AppConfig::default(),
            CarClass::Gt3,
            None,
        )
    }

    fn more(laps: &[LapData]) -> usize {
        let more = match asked(laps) {
            Look::NotYet(more) => Some(more),
            Look::Run(_) => None,
        };
        more.expect("too early to judge")
    }

    fn judged(laps: &[LapData]) -> Box<Run> {
        let run = match asked(laps) {
            Look::NotYet(_) => None,
            Look::Run(run) => Some(run),
        };
        run.expect("three laps are enough")
    }

    const RIGHT: [f32; 4] = [27.5; 4];

    #[test]
    fn cold_tyres_are_not_judged() {
        let cold = [24.0; 4];
        assert_eq!(more(&[]), 3);
        assert_eq!(more(&[lap(1, 100_000, cold)]), 2);
        assert_eq!(more(&[lap(1, 100_000, cold), lap(2, 99_000, cold)]), 1);
        // Out of the pits again: the two before the stop are not in a row
        // with the ones after it.
        let after_a_stop = [
            lap(1, 100_000, cold),
            lap(2, 99_000, cold),
            lap(3, 160_000, cold),
            lap(4, 99_500, cold),
        ];
        assert_eq!(more(&after_a_stop), 1);
    }

    #[test]
    fn the_newest_warm_lap_of_this_car_is_the_one_judged() {
        let mut laps = vec![
            lap(1, 104_000, [24.0; 4]),
            lap(2, 99_000, RIGHT),
            lap(3, 99_200, [29.4, 29.2, 27.6, 27.4]),
        ];
        let mut another = lap(9, 90_000, RIGHT);
        another.car_model = "another".into();
        laps.push(another);
        let run = judged(&laps);
        assert_eq!(run.lap_number, 3);
        assert_eq!(run.findings.len(), 1, "{:?}", run.findings);
        let finding = &run.findings[0];
        let named: Vec<&str> = finding.parameters.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(named, ["FL", "FR"]);
        assert!(
            finding
                .chain
                .as_ref()
                .is_some_and(|c| !c.confirm.is_empty())
        );
    }

    #[test]
    fn a_car_that_is_right_has_its_proof_and_no_finding() {
        let laps = [1, 2, 3].map(|n| lap(n, 99_000, RIGHT));
        let run = judged(&laps);
        assert!(run.findings.is_empty());
        let band = run.pressures.and_then(|p| p.band).expect("a GT3 has one");
        assert!(band.iter().all(|(low, high)| *low < 27.5 && *high > 27.5));
    }

    #[test]
    fn nothing_measured_is_nothing_said() {
        let laps = [1, 2, 3].map(|n| lap(n, 99_000, [0.0; 4]));
        let run = judged(&laps);
        assert_eq!(run.pressures, None);
        assert!(run.findings.is_empty());
    }

    #[test]
    fn driving_is_not_a_setup_and_an_observation_is_not_a_reason() {
        let mut laps = [1, 2, 3].map(|n| lap(n, 99_000, RIGHT));
        laps[2].lockup_count = 9;
        laps[2].understeer_count = 6;
        laps[2].avg_ride_height = [0.012, 0.05];
        let run = judged(&laps);
        assert!(run.others.iter().all(|one| one.component != "Driving"));
        assert!(run.others.iter().any(|one| one.component == "Balance"));
        assert_eq!(
            run.loudest().map(|one| one.category.as_str()),
            Some("Ride height")
        );
        laps[2].avg_ride_height = [0.05, 0.05];
        let run = judged(&laps);
        assert!(run.loudest().is_none());
    }
}
