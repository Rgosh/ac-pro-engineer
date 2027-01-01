//! What the engineer says about a lap that is over.
//!
//! The live engineer in [`crate::engineer`] answers "what is happening"; this
//! answers "what happened", from a [`LapData`] the analyser has finished with.
//! The two are different questions and want different thresholds: a tyre 3 °C
//! outside its window for one corner is noise live and is worth a line in a
//! debrief, because the number here is already an average over a whole lap.
//!
//! This existed before, inside `render_sector_advice` in the terminal's
//! Engineer tab — five hundred lines where the analysis and the ratatui spans
//! were the same code. That made it unusable anywhere else, which is why the
//! in-game panel had live advice and nothing after a lap: there was no way to
//! get at the sentences without drawing them into a terminal. It is data now,
//! and both the terminal and the overlay render the same values.

use crate::analyzer::LapData;
use crate::confidence::Evidence;
use crate::config::AppConfig;
use crate::engineer::{
    Chain, Recommendation, Severity, judged_brake_ceiling, judged_hot_pressure,
    judged_pressure_window, judged_tyre_window,
};
use crate::games::CarClass;
use crate::i18n::Translate;

/// The corners, in the order every array in AC's physics page uses.
const CORNER_NAMES: [&str; 4] = ["FL", "FR", "RL", "RR"];

/// Name a group of corners the way a person would.
///
/// Same shape as the live engineer's version and for the same reason: four
/// lines that each say one wheel is four lines about one problem.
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

/// Everything worth saying about one finished lap, most severe first.
///
/// Ordered rather than merely collected: the panel draws the first few and the
/// terminal draws them all, so which line is first decides what a driver reads
/// at a glance.
pub fn debrief(lap: &LapData, config: &AppConfig) -> Vec<Recommendation> {
    let ru = config.language == crate::config::Language::Russian;
    let fmt = config.formatter();
    let alerts = &config.alerts;
    // **The same bands the live engineer judges by.** This read the raw alert
    // range, which is 70–105 °C and 800 °C for every car ever made — so the
    // live feed called a GT3's front-left overheating at 102 °C and the
    // debrief of that very lap came back "clean", because a GT3's window
    // closes at 100 and the alert range does not. One car, one lap, two
    // answers, and the driver has no way to tell which one to believe.
    let class = CarClass::from_id(&lap.car_model);
    let unproven = lap.windows_unproven;
    let tyre_band = judged_tyre_window(alerts, class, unproven);
    let (tyre_min, tyre_max) = tyre_band.unwrap_or_default();
    // Every figure below is a whole-lap average, so each observation is worth
    // far more than one reading — which is exactly what `averaged_over` is
    // for. Without it two corners agreeing over five thousand samples each
    // count as two samples and the finding comes back "low confidence", which
    // is the opposite of true. One observation stays Low whatever it is
    // averaged over, and that is the core's deliberate answer rather than
    // something to work around.
    let per_observation = lap.telemetry_trace.len().max(1) as u32;
    let mut out: Vec<Recommendation> = Vec::new();

    // **Every finding states its case.** A line that says what to change and
    // not why is a warning light; the mechanism, the measurement it produced
    // and — the field that matters most — what to look at on the next run to
    // know whether the change worked are what make it an engineer's. The live
    // rules have carried a chain since v0.3.7 and these did not, so a driver
    // who read the debrief got strictly less than one who watched the live
    // feed of the same lap.
    let mut push = |component: &str,
                    category: &str,
                    severity: Severity,
                    message: String,
                    action: String,
                    cause: String,
                    effect: String,
                    confirm: String,
                    evidence: Evidence| {
        out.push(Recommendation {
            component: component.to_string(),
            category: category.to_string(),
            severity,
            message,
            action,
            parameters: Vec::new(),
            confidence: 0.9,
            chain: Some(Chain {
                cause,
                effect,
                confirm,
                evidence,
            }),
        });
    };

    // --- pressures -------------------------------------------------------
    //
    // Averaged over the lap, so the target is the middle of the configured
    // band rather than either edge of it.
    let target = (alerts.tyre_pressure_min + alerts.tyre_pressure_max) / 2.0;
    let mut over: Vec<usize> = Vec::new();
    let mut under: Vec<usize> = Vec::new();
    // Nothing to be over or under in a car nobody has numbers for, unless the
    // driver typed a band. The rule is the live engineer's.
    let defaults = crate::config::AlertsConfig::default();
    let typed = alerts.tyre_pressure_min != defaults.tyre_pressure_min
        || alerts.tyre_pressure_max != defaults.tyre_pressure_max;
    let judged = typed || judged_hot_pressure(config, class, None, unproven, 0).is_some();
    for (corner, &psi) in lap.avg_wheels_pressure.iter().enumerate().take(4) {
        // A lap that published no pressure at all is not a lap with flat
        // tyres. The live engineer learned this about wear; the same zero
        // arrives here from a session that ended before the analyser had
        // anything to average.
        if psi <= 0.0 || !judged {
            continue;
        }
        if psi > alerts.tyre_pressure_max {
            over.push(corner);
        } else if psi < alerts.tyre_pressure_min {
            under.push(corner);
        }
    }
    for (corners, high) in [(&over, true), (&under, false)] {
        if corners.is_empty() {
            continue;
        }
        let average = corners
            .iter()
            .map(|c| lap.avg_wheels_pressure[*c])
            .sum::<f32>()
            / corners.len() as f32;
        push(
            "Tyres".tr(ru),
            "Pressure".tr(ru),
            Severity::Warning,
            format!(
                "{} {} {} ({} {})",
                corner_phrase(corners, ru),
                if high { "over".tr(ru) } else { "under".tr(ru) },
                fmt.format_pressure(average),
                "target".tr(ru),
                fmt.format_pressure(target)
            ),
            if high {
                "Take pressure out".tr(ru)
            } else {
                "Put pressure in".tr(ru)
            }
            .to_string(),
            if high {
                "the tyre is running hotter than the cold setting allowed for, and pressure follows temperature"
            } else {
                "the tyre never reached the temperature the cold setting was chosen for"
            }
            .tr(ru)
            .to_string(),
            format!(
                "{} {} ({} {})",
                corner_phrase(corners, ru),
                fmt.format_pressure(average),
                "target".tr(ru),
                fmt.format_pressure(target)
            ),
            "the same corners' hot pressure on the next run, after changing the cold setting by the difference"
                .tr(ru)
                .to_string(),
            Evidence::from_values(corners.iter().map(|c| lap.avg_wheels_pressure[*c])).averaged_over(per_observation),
        );
    }

    // --- tyre temperature window -----------------------------------------
    let mut cold: Vec<usize> = Vec::new();
    let mut hot: Vec<usize> = Vec::new();
    for (corner, &temp) in lap.avg_tyre_temp.iter().enumerate().take(4) {
        if temp <= 0.0 || tyre_band.is_none() {
            continue;
        }
        if temp > tyre_max {
            hot.push(corner);
        } else if temp < tyre_min {
            cold.push(corner);
        }
    }
    for (corners, is_hot) in [(&hot, true), (&cold, false)] {
        if corners.is_empty() {
            continue;
        }
        // The one furthest out, as the live engineer has it.
        let temps = corners.iter().map(|c| lap.avg_tyre_temp[*c]);
        let worst = match is_hot {
            true => temps.fold(f32::MIN, f32::max),
            false => temps.fold(f32::MAX, f32::min),
        };
        // **Pressure is only blamed where it is out of its own window.** Hot
        // tyres came with "less pressure" beside a page that said the four
        // pressures were right and to leave them.
        let pressure_too = corners.iter().any(|wheel| {
            let psi = lap.avg_wheels_pressure[*wheel];
            let window = judged_pressure_window(config, class, None, unproven, *wheel);
            window
                .is_some_and(|(low, high)| psi > 0.0 && if is_hot { psi > high } else { psi < low })
        });
        push(
            "Tyres".tr(ru),
            "Temperature".tr(ru),
            if is_hot {
                Severity::Warning
            } else {
                Severity::Info
            },
            format!(
                "{} {} {}",
                corner_phrase(corners, ru),
                if is_hot {
                    "over temperature".tr(ru)
                } else {
                    "cold".tr(ru)
                },
                fmt.format_temp(worst)
            ),
            match (is_hot, pressure_too) {
                (true, true) => "Less pressure / ease off",
                (true, false) => "Ease off: slide the tyres less",
                (false, true) => "More pressure / work them harder",
                (false, false) => "Work them harder",
            }
            .tr(ru)
            .to_string(),
            if is_hot {
                "more energy is going into the tyre each lap than it can shed"
            } else {
                "the tyre is not being asked for enough to reach its working range"
            }
            .tr(ru)
            .to_string(),
            format!(
                "{} {} ({} {}–{})",
                corner_phrase(corners, ru),
                fmt.format_temp(worst),
                "window".tr(ru),
                fmt.format_temp(tyre_min),
                fmt.format_temp(tyre_max)
            ),
            "whether those corners come back inside the window on the next full lap"
                .tr(ru)
                .to_string(),
            Evidence::from_values(corners.iter().map(|c| lap.avg_tyre_temp[*c]))
                .averaged_over(per_observation),
        );
    }

    // --- camber, per axle -------------------------------------------------
    //
    // Inner minus outer, keeping the sign, averaged across the axle. The sign
    // is the whole message: an outer edge hotter than the inner one is a car
    // short of negative camber, and reading the magnitude alone gives exactly
    // the opposite advice. Per axle rather than per corner because a lap has
    // corners both ways and one wheel on its own reads the track's handedness
    // as a setup problem.
    // And only of a tyre that worked: a cold one is not on its shoulders yet.
    let warm = crate::engineer::edges_speak_from(alerts, class, unproven);
    for (axle, pair) in [(0usize, [0usize, 1usize]), (1, [2, 3])] {
        let spreads: Vec<f32> = pair
            .iter()
            .filter(|c| (lap.avg_tyre_temp_i[**c] + lap.avg_tyre_temp_o[**c]) / 2.0 >= warm)
            .filter(|c| lap.avg_tyre_temp_i[**c] > 0.0 && lap.avg_tyre_temp_o[**c] > 0.0)
            .map(|c| lap.avg_tyre_temp_i[*c] - lap.avg_tyre_temp_o[*c])
            .collect();
        if spreads.is_empty() {
            continue;
        }
        let spread = spreads.iter().sum::<f32>() / spreads.len() as f32;
        let where_ = if axle == 0 { "Front" } else { "Rear" }.tr(ru);
        if spread > 12.0 {
            push(
                "Suspension".tr(ru),
                "Camber".tr(ru),
                Severity::Warning,
                crate::engineer::edge_hotter(where_, spread, &fmt, ru),
                "Less negative camber".tr(ru).to_string(),
                "the tyre is leaning far enough that the inner shoulder carries the corner alone"
                    .tr(ru)
                    .to_string(),
                crate::engineer::edge_hotter(where_, spread, &fmt, ru),
                "the same edges on your next laps: the inner one less than 12° hotter"
                    .tr(ru)
                    .to_string(),
                Evidence::from_values(spreads.iter().copied()).averaged_over(per_observation),
            );
        } else if spread <= -crate::engineer::EDGE_NOISE_C {
            push(
                "Suspension".tr(ru),
                "Camber".tr(ru),
                Severity::Info,
                crate::engineer::edge_hotter(where_, spread, &fmt, ru),
                "More negative camber".tr(ru).to_string(),
                "the tyre is standing too upright, so the outer shoulder takes the load in a corner"
                    .tr(ru)
                    .to_string(),
                crate::engineer::edge_hotter(where_, spread, &fmt, ru),
                "the same edges on your next laps: the inner one 4° to 12° hotter"
                    .tr(ru)
                    .to_string(),
                Evidence::from_values(spreads.iter().copied()).averaged_over(per_observation),
            );
        }
    }

    // --- brakes -----------------------------------------------------------
    let mut cooking: Vec<usize> = Vec::new();
    for (corner, &peak) in lap.max_brake_temp.iter().enumerate().take(4) {
        // Per axle, because that is how brakes work — a rear at 520 °C is
        // cooking and a front at 520 °C is working.
        if judged_brake_ceiling(alerts, class, unproven, corner).is_some_and(|max| peak > max) {
            cooking.push(corner);
        }
    }
    if !cooking.is_empty() {
        let peak = cooking
            .iter()
            .map(|c| lap.max_brake_temp[*c])
            .fold(f32::MIN, f32::max);
        push(
            "Brakes".tr(ru),
            "Temperature".tr(ru),
            Severity::Critical,
            format!(
                "{} {}",
                crate::engineer::Engineer::brakes_overheating(&cooking, ru),
                fmt.format_temp(peak)
            ),
            "Open the brake ducts".tr(ru).to_string(),
            "the brakes are putting more heat in per lap than the ducting takes out"
                .tr(ru)
                .to_string(),
            format!(
                "{} {} {}",
                corner_phrase(&cooking, ru),
                "peaked at".tr(ru),
                fmt.format_temp(peak)
            ),
            "the peak on those corners next run — it should fall, and the pedal should stop going long"
                .tr(ru)
                .to_string(),
            Evidence::from_values(cooking.iter().map(|c| lap.max_brake_temp[*c])).averaged_over(per_observation),
        );
    }

    // --- balance and ride height ------------------------------------------
    //
    // Ported from the terminal's Engineer tab, which had these and the panel
    // did not. `avg_ride_height` is [front, rear]: AC publishes no per-corner
    // height, and a left-versus-right roll check used to live here comparing
    // two numbers that are the same by construction — always exactly 0.0, so
    // the warning was unreachable.
    //
    // **The height is in metres and the threshold is in millimetres.** It used
    // to be compared as it stands against 15.0, and an ordinary ride height of
    // 0.06 m clears `> 0.0` and is comfortably under 15, so every lap that
    // published a height at all was warned for bottoming out — and told the
    // driver it was at "0 mm", which is the same number printed with the same
    // mistake. It went unseen because the only fixture with ride heights in it
    // holds 25.0 and 55.0, both above the threshold by accident.
    const BOTTOMING_MM: f32 = 15.0;
    let heights_mm = lap.avg_ride_height.map(|height| height * 1000.0);
    let bottoming = heights_mm
        .iter()
        .any(|height| *height > 0.0 && *height < BOTTOMING_MM);
    if bottoming {
        let lowest = heights_mm
            .iter()
            .copied()
            .filter(|height| *height > 0.0)
            .fold(f32::MAX, f32::min);
        push(
            "Aero".tr(ru),
            "Ride height".tr(ru),
            Severity::Warning,
            format!("{} ({:.0} mm)", "Bottoming out".tr(ru), lowest),
            "Raise the ride height / stiffer springs".tr(ru).to_string(),
            "the floor is reaching the road under load, and a floor on the road makes no downforce"
                .tr(ru)
                .to_string(),
            format!("{} {:.0} mm", "lowest average height".tr(ru), lowest),
            "whether the height stays above 15 mm through the fastest compression next run"
                .tr(ru)
                .to_string(),
            Evidence::default(),
        );
    }

    // Counted over the lap, so a single moment does not make a verdict. Two of
    // each is noise in a car being driven near the limit.
    // A car near its limit does a little of both, so one end has to do it
    // twice as often: 14 against 9 is a balanced car and not a setup to change.
    let stands_out = |one: i32, other: i32| one > 2 && one >= 2 * other;
    // Between the two ends of the car, so nothing is said where only one was
    // looked at.
    if lap.front_unseen() {
    } else if stands_out(lap.oversteer_count, lap.understeer_count) {
        push(
            "Balance".tr(ru),
            "Oversteer".tr(ru),
            Severity::Info,
            format!("{}: {}x", "Oversteer".tr(ru), lap.oversteer_count),
            "Softer rear anti-roll bar or more rear wing"
                .tr(ru)
                .to_string(),
            "the rear axle is running out of grip before the front"
                .tr(ru)
                .to_string(),
            format!(
                "{}: {}x, {} {}x",
                "Oversteer".tr(ru),
                lap.oversteer_count,
                "against understeer".tr(ru),
                lap.understeer_count
            ),
            "whether the two counts move towards each other on the next lap"
                .tr(ru)
                .to_string(),
            Evidence::default(),
        );
    } else if stands_out(lap.understeer_count, lap.oversteer_count) {
        push(
            "Balance".tr(ru),
            "Understeer".tr(ru),
            Severity::Info,
            format!("{}: {}x", "Understeer".tr(ru), lap.understeer_count),
            "Softer front anti-roll bar or more front wing"
                .tr(ru)
                .to_string(),
            "the front axle is running out of grip before the rear"
                .tr(ru)
                .to_string(),
            format!(
                "{}: {}x, {} {}x",
                "Understeer".tr(ru),
                lap.understeer_count,
                "against oversteer".tr(ru),
                lap.oversteer_count
            ),
            "whether the two counts move towards each other on the next lap"
                .tr(ru)
                .to_string(),
            Evidence::default(),
        );
    }

    // --- how it was driven ------------------------------------------------
    //
    // The setup lines above are worth more than these, so they come first and
    // these fill whatever room is left.
    if lap.lockup_count > 2 {
        push(
            "Driving".tr(ru),
            "Braking".tr(ru),
            Severity::Info,
            format!("{}: {}", "Lockups".tr(ru), lap.lockup_count),
            "Ease onto the pedal / more ABS".tr(ru).to_string(),
            "the front tyres are being asked to stop the car faster than they can hold"
                .tr(ru)
                .to_string(),
            format!("{}: {}", "Lockups".tr(ru), lap.lockup_count),
            "the lockup count on the next lap — it is the cheapest tenth on the table"
                .tr(ru)
                .to_string(),
            Evidence::default(),
        );
    }
    if lap.scrubbing_incidents > 2 {
        push(
            "Driving".tr(ru),
            "Steering".tr(ru),
            Severity::Info,
            format!(
                "{}: {}x, {:.0}°",
                "Over-rotation".tr(ru),
                lap.scrubbing_incidents,
                lap.max_steering_over_rotation
            ),
            "Less steering — the tyres are scrubbing".tr(ru).to_string(),
            "more lock is being applied than the front tyres can turn into direction"
                .tr(ru)
                .to_string(),
            format!(
                "{}: {}x, {} {:.0}°",
                "Over-rotation".tr(ru),
                lap.scrubbing_incidents,
                "worst".tr(ru),
                lap.max_steering_over_rotation
            ),
            "the count next lap, and whether the front tyres come back down in temperature"
                .tr(ru)
                .to_string(),
            Evidence::default(),
        );
    }
    if lap.coasting_percent > 15.0 {
        push(
            "Driving".tr(ru),
            "Pedals".tr(ru),
            Severity::Info,
            format!("{} {:.0}%", "Coasting".tr(ru), lap.coasting_percent),
            "Get back on the throttle sooner".tr(ru).to_string(),
            "there is time on the lap where the car is neither slowing nor accelerating"
                .tr(ru)
                .to_string(),
            format!(
                "{} {:.0}%",
                "of the lap coasting".tr(ru),
                lap.coasting_percent
            ),
            "the coasting figure next lap — under 10% is where it should sit"
                .tr(ru)
                .to_string(),
            Evidence::default(),
        );
    }

    // Most severe first, and stable within a severity so the same lap always
    // reads the same way.
    out.sort_by(|a, b| {
        b.severity
            .partial_cmp(&a.severity)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyzer::LapData;

    /// A lap with nothing in it. Every average is zero, which is a session
    /// that published nothing rather than a car with flat, frozen tyres — the
    /// same mistake the live engineer made about wear for eleven releases.
    #[test]
    fn an_empty_lap_says_nothing() {
        let lap = LapData::default();
        let advice = debrief(&lap, &AppConfig::default());
        assert!(advice.is_empty(), "{advice:?}");
    }

    /// The pressure block had no test of its own, and `cargo mutants` walked
    /// straight through it: the band edges, the midpoint the target is taken
    /// from and the average printed back all survived being rewritten.
    #[test]
    fn pressure_advice_uses_the_band_edges_and_reports_the_average() {
        let config = AppConfig::default();
        let (min, max) = (
            config.alerts.tyre_pressure_min,
            config.alerts.tyre_pressure_max,
        );

        // Sitting exactly on an edge is inside the band, not outside it.
        let on_the_edge = LapData {
            avg_wheels_pressure: [max, max, min, min],
            ..Default::default()
        };
        let advice = debrief(&on_the_edge, &config);
        assert!(
            !advice.iter().any(|r| r.category.contains("Pressure")),
            "the edges are in the band: {advice:?}"
        );

        // Over on both fronts, and the number quoted is their mean rather than
        // either one of them.
        let over = LapData {
            avg_wheels_pressure: [max + 1.0, max + 3.0, min + 0.5, min + 0.5],
            ..Default::default()
        };
        let advice = debrief(&over, &config);
        let line = advice
            .iter()
            .find(|r| r.category.contains("Pressure"))
            .expect("two fronts over the band produce a pressure line");
        let mean = ((max + 1.0) + (max + 3.0)) / 2.0;
        assert!(
            line.message.contains(&format!("{mean:.1}")),
            "the mean of the two that were over, not one of them: {}",
            line.message
        );
        assert!(
            line.message.to_lowercase().contains("front"),
            "named as an axle: {}",
            line.message
        );
    }

    /// The three driving lines and their thresholds, which nothing pinned:
    /// lockups and over-rotation are episode counts with the same noise floor
    /// as the balance rule, and coasting is a share of the lap.
    #[test]
    fn the_driving_lines_have_the_thresholds_they_claim() {
        let config = AppConfig::default();
        let clean = LapData {
            avg_wheels_pressure: [27.5; 4],
            avg_tyre_temp: [90.0; 4],
            max_brake_temp: [500.0; 4],
            avg_ride_height: [0.062, 0.078],
            ..Default::default()
        };

        let quiet = LapData {
            lockup_count: 2,
            scrubbing_incidents: 2,
            coasting_percent: 15.0,
            ..clean.clone()
        };
        let advice = debrief(&quiet, &config);
        assert!(
            !advice.iter().any(|r| r.component.contains("Driving")),
            "sitting on every threshold is under all of them: {advice:?}"
        );

        let busy = LapData {
            lockup_count: 3,
            scrubbing_incidents: 3,
            coasting_percent: 18.0,
            max_steering_over_rotation: 12.0,
            ..clean
        };
        let advice = debrief(&busy, &config);
        let driving: Vec<_> = advice
            .iter()
            .filter(|r| r.component.contains("Driving"))
            .collect();
        assert_eq!(driving.len(), 3, "one line each: {advice:?}");
        assert!(
            driving.iter().all(|r| r.severity == Severity::Info),
            "how it was driven never outranks what the car did"
        );
    }

    /// Which way the car is out of balance, and the threshold under it.
    /// `cargo mutants` could turn the `>` between the two counts into `<` —
    /// swapping the advice for its opposite — and nothing failed.
    #[test]
    fn the_balance_line_names_the_end_that_is_actually_loose() {
        let config = AppConfig::default();
        let base = LapData {
            avg_wheels_pressure: [27.5; 4],
            avg_tyre_temp: [90.0; 4],
            max_brake_temp: [500.0; 4],
            avg_ride_height: [0.062, 0.078],
            ..Default::default()
        };

        let loose_rear = LapData {
            oversteer_count: 9,
            understeer_count: 3,
            ..base.clone()
        };
        let advice = debrief(&loose_rear, &config);
        let line = advice
            .iter()
            .find(|r| r.category.contains("steer"))
            .expect("nine episodes of oversteer is a balance line");
        assert!(
            line.message.contains("Oversteer"),
            "the rear is the loose end: {}",
            line.message
        );
        assert!(
            line.action.contains("rear"),
            "and the fix is at the rear: {}",
            line.action
        );

        let pushing = LapData {
            oversteer_count: 3,
            understeer_count: 9,
            ..base.clone()
        };
        let advice = debrief(&pushing, &config);
        let line = advice
            .iter()
            .find(|r| r.category.contains("steer"))
            .expect("nine episodes of understeer is a balance line");
        assert!(
            line.message.contains("Understeer"),
            "the front is the one letting go: {}",
            line.message
        );

        // Two of anything is a car being driven near the limit, and the two
        // counts being equal says nothing about balance either way.
        let noise = LapData {
            oversteer_count: 2,
            understeer_count: 1,
            ..base.clone()
        };
        assert!(
            !debrief(&noise, &config)
                .iter()
                .any(|r| r.category.contains("steer")),
            "two is the noise floor"
        );
        let even = LapData {
            oversteer_count: 9,
            understeer_count: 9,
            ..base
        };
        assert!(
            !debrief(&even, &config)
                .iter()
                .any(|r| r.category.contains("steer")),
            "as much of one as the other is not a verdict"
        );
    }

    /// **The bug this test exists for shipped.** `avg_ride_height` is in
    /// metres and the threshold was written in millimetres, so an ordinary
    /// 60 mm of ride height compared as 0.06 against 15 and every lap was
    /// warned for bottoming out — at "0 mm", the same mistake printed back.
    #[test]
    fn an_ordinary_ride_height_is_not_bottoming_out() {
        let config = AppConfig::default();
        let ordinary = LapData {
            avg_wheels_pressure: [27.5; 4],
            avg_tyre_temp: [90.0; 4],
            max_brake_temp: [500.0; 4],
            // 62 mm front, 78 mm rear, as metres — what Assetto Corsa
            // publishes for a car sitting normally.
            avg_ride_height: [0.062, 0.078],
            ..Default::default()
        };
        assert!(
            !debrief(&ordinary, &config)
                .iter()
                .any(|r| r.category.contains("Ride height")),
            "60 mm is not the floor"
        );
    }

    /// And it still fires when the car really is on the deck, in the units it
    /// prints.
    #[test]
    fn a_car_on_the_floor_is_reported_in_millimetres() {
        let config = AppConfig::default();
        let scraping = LapData {
            avg_wheels_pressure: [27.5; 4],
            avg_tyre_temp: [90.0; 4],
            max_brake_temp: [500.0; 4],
            avg_ride_height: [0.009, 0.070],
            ..Default::default()
        };
        let advice = debrief(&scraping, &config);
        let line = advice
            .iter()
            .find(|r| r.category.contains("Ride height"))
            .expect("9 mm at the front is bottoming out");
        assert!(
            line.message.contains("9 mm"),
            "the lowest corner, in millimetres: {}",
            line.message
        );
    }

    /// A game that publishes no ride height says nothing, rather than
    /// reporting zero as a car welded to the tarmac.
    #[test]
    fn an_unpublished_ride_height_is_not_bottoming_out() {
        let config = AppConfig::default();
        let unmeasured = LapData {
            avg_wheels_pressure: [27.5; 4],
            avg_tyre_temp: [90.0; 4],
            max_brake_temp: [500.0; 4],
            avg_ride_height: [0.0, 0.0],
            ..Default::default()
        };
        assert!(
            !debrief(&unmeasured, &config)
                .iter()
                .any(|r| r.category.contains("Ride height")),
            "Competizione publishes none of this"
        );
    }

    /// The camber rule is the one that has shipped wrong verdicts before, and
    /// its guards were untested: a corner with no tread reading must not join
    /// the axle average, and the threshold is a spread of more than twelve
    /// degrees, not twelve.
    #[test]
    fn camber_ignores_a_corner_with_no_tread_reading() {
        let config = AppConfig::default();

        // The front left is cooking on its inner edge; the front right
        // published nothing. The axle verdict must come from the one corner
        // that was measured, not from an average with a zero in it.
        let half_measured = LapData {
            avg_wheels_pressure: [27.5; 4],
            avg_tyre_temp: [90.0; 4],
            avg_tyre_temp_i: [104.0, 0.0, 92.0, 92.0],
            avg_tyre_temp_o: [86.0, 0.0, 88.0, 88.0],
            max_brake_temp: [500.0; 4],
            ..Default::default()
        };
        let advice = debrief(&half_measured, &config);
        let camber: Vec<_> = advice
            .iter()
            .filter(|r| r.category.contains("Camber"))
            .collect();
        assert_eq!(camber.len(), 1, "one axle, one line: {advice:?}");
        assert!(
            camber[0].message.to_lowercase().contains("front"),
            "the axle that had a reading: {}",
            camber[0].message
        );

        // A game that publishes no tread temperature at all says nothing,
        // rather than reporting a spread of zero as perfect camber.
        let unmeasured = LapData {
            avg_wheels_pressure: [27.5; 4],
            avg_tyre_temp: [90.0; 4],
            avg_tyre_temp_i: [0.0; 4],
            avg_tyre_temp_o: [0.0; 4],
            max_brake_temp: [500.0; 4],
            ..Default::default()
        };
        assert!(
            !debrief(&unmeasured, &config)
                .iter()
                .any(|r| r.category.contains("Camber")),
            "no tread temperatures is not a camber verdict"
        );
    }

    /// **Hot tyres at the right pressure are not a pressure problem.** One
    /// page said to take pressure out while the page of the pressures said
    /// they were right and to leave them.
    #[test]
    fn hot_tyres_are_blamed_on_the_pressure_only_when_it_is_too_high() {
        let config = AppConfig::default();
        let says = |psi: f32, temp: f32| {
            let lap = LapData {
                car_model: "ks_ferrari_488_gt3".to_string(),
                avg_tyre_temp: [temp, temp + 5.0, 90.0, 90.0],
                avg_wheels_pressure: [psi, psi, 27.5, 27.5],
                ..Default::default()
            };
            let advice = debrief(&lap, &config);
            let found = advice.into_iter().find(|one| one.category == "Temperature");
            found
                .map(|one| (one.message, one.action))
                .unwrap_or_default()
        };
        let (message, action) = says(27.5, 110.0);
        assert!(message.contains("115"), "the hottest of them: {message}");
        assert_eq!(action, "Ease off: slide the tyres less");
        assert_eq!(says(34.0, 110.0).1, "Less pressure / ease off");
        assert_eq!(says(27.5, 40.0).1, "Work them harder");
        assert_eq!(says(15.0, 40.0).1, "More pressure / work them harder");
        // Not measured is not low.
        assert_eq!(says(0.0, 40.0).1, "Work them harder");
    }

    /// The temperature window, which is the same shape as the pressure one
    /// and was equally untested: edges inside the band, the worst reported,
    /// and a hot tyre outranking a cold one in severity.
    #[test]
    fn temperature_advice_uses_the_band_edges_and_ranks_hot_above_cold() {
        let config = AppConfig::default();
        let (min, max) = (config.alerts.tyre_temp_min, config.alerts.tyre_temp_max);

        let on_the_edge = LapData {
            avg_tyre_temp: [max, max, min, min],
            avg_wheels_pressure: [27.5; 4],
            ..Default::default()
        };
        let advice = debrief(&on_the_edge, &config);
        assert!(
            !advice.iter().any(|r| r.category.contains("Temperature")),
            "the edges are in the band: {advice:?}"
        );

        // The same rule as the live engineer's: a lap from a game the windows
        // were never held against, and a car with no window, are not judged.
        for (car, unproven) in [("ks_ferrari_488_gt3", true), ("Ford Late Model", false)] {
            let far_out = |windows_unproven| LapData {
                car_model: car.to_string(),
                windows_unproven,
                avg_tyre_temp: [160.0, 160.0, 20.0, 20.0],
                avg_wheels_pressure: [15.0, 15.0, 40.0, 40.0],
                max_brake_temp: [1_200.0; 4],
                ..Default::default()
            };
            let advice = debrief(&far_out(unproven), &AppConfig::default());
            assert!(
                !advice
                    .iter()
                    .any(|r| ["Pressure", "Temperature"].contains(&r.category.as_str())),
                "{car}: {advice:?}"
            );
        }

        let both_ends = LapData {
            avg_tyre_temp: [max + 10.0, max + 20.0, min - 10.0, min - 10.0],
            avg_wheels_pressure: [27.5; 4],
            ..Default::default()
        };
        let advice = debrief(&both_ends, &config);
        let temps: Vec<_> = advice
            .iter()
            .filter(|r| r.category.contains("Temperature"))
            .collect();
        assert_eq!(
            temps.len(),
            2,
            "one line for the hot pair, one for the cold"
        );
        assert_eq!(
            temps[0].severity,
            Severity::Warning,
            "overheating outranks being cold"
        );
        let hottest = max + 20.0;
        assert!(
            temps[0].message.contains(&format!("{hottest:.0}")),
            "the hotter of the two that were hot: {}",
            temps[0].message
        );
    }

    /// Zero is not a flat tyre. A session that ended before the analyser had
    /// anything to average leaves zeros, and they must not become advice.
    #[test]
    fn an_unpublished_pressure_is_not_a_flat_tyre() {
        let lap = LapData {
            avg_wheels_pressure: [0.0; 4],
            avg_tyre_temp: [90.0; 4],
            ..Default::default()
        };
        let advice = debrief(&lap, &AppConfig::default());
        assert!(
            !advice.iter().any(|r| r.category.contains("Pressure")),
            "{advice:?}"
        );
    }

    fn healthy_lap() -> LapData {
        LapData {
            avg_wheels_pressure: [27.5; 4],
            avg_tyre_temp: [90.0; 4],
            avg_tyre_temp_i: [92.0; 4],
            avg_tyre_temp_o: [84.0; 4],
            max_brake_temp: [500.0; 4],
            ..Default::default()
        }
    }

    #[test]
    fn a_good_lap_is_quiet() {
        let advice = debrief(&healthy_lap(), &AppConfig::default());
        assert!(advice.is_empty(), "{advice:?}");
    }

    /// The bug this module was written around: `abs()` on the spread sent a
    /// car short of camber to the branch that takes camber out.
    #[test]
    fn an_outer_edge_running_hot_asks_for_more_camber() {
        let mut lap = healthy_lap();
        // Outer 13 °C hotter than the inner edge, on the front axle only.
        lap.avg_tyre_temp_i[0] = 84.0;
        lap.avg_tyre_temp_i[1] = 84.0;
        lap.avg_tyre_temp_o[0] = 97.0;
        lap.avg_tyre_temp_o[1] = 97.0;

        let advice = debrief(&lap, &AppConfig::default());
        let camber: Vec<_> = advice.iter().filter(|r| r.category == "Camber").collect();
        assert_eq!(camber.len(), 1, "one axle, one line: {advice:?}");
        assert!(camber[0].message.contains("Front"), "{}", camber[0].message);
        assert!(
            camber[0].action.contains("More negative camber"),
            "an outer edge that is hotter wants MORE camber, not less: {}",
            camber[0].action
        );
    }

    #[test]
    fn an_inner_edge_cooking_asks_for_less() {
        let mut lap = healthy_lap();
        lap.avg_tyre_temp_i[2] = 105.0;
        lap.avg_tyre_temp_i[3] = 105.0;
        lap.avg_tyre_temp_o[2] = 85.0;
        lap.avg_tyre_temp_o[3] = 85.0;

        let advice = debrief(&lap, &AppConfig::default());
        let camber: Vec<_> = advice.iter().filter(|r| r.category == "Camber").collect();
        assert_eq!(camber.len(), 1, "{advice:?}");
        assert!(camber[0].message.contains("Rear"));
        assert!(camber[0].action.contains("Less negative camber"));
    }

    /// Four corners of one problem are one line here too.
    #[test]
    fn four_over_inflated_tyres_are_one_line() {
        let mut lap = healthy_lap();
        lap.avg_wheels_pressure = [31.0; 4];

        let advice = debrief(&lap, &AppConfig::default());
        let pressure: Vec<_> = advice.iter().filter(|r| r.category == "Pressure").collect();
        assert_eq!(pressure.len(), 1, "{advice:?}");
        assert!(
            pressure[0].message.contains("All four"),
            "{}",
            pressure[0].message
        );
    }

    /// Cooking brakes outrank a note about coasting, whatever order they were
    /// found in.
    #[test]
    fn the_worst_thing_is_first() {
        let mut lap = healthy_lap();
        lap.coasting_percent = 40.0;
        lap.max_brake_temp = [900.0; 4];

        let advice = debrief(&lap, &AppConfig::default());
        assert!(!advice.is_empty());
        assert_eq!(advice[0].severity, Severity::Critical, "{advice:?}");
    }
}
