//! What is known about this race, and where each number is from.
//!
//! The order is the same for every number: what the driver typed, then what
//! was measured, then what the game says, then — for the three things no
//! game here publishes — an assumption, labelled as one. **The race length is
//! the exception**: in a race the game's own is the race being driven, and
//! one typed beforehand is not.

use super::solve::{Model, Situation};
use super::{
    ASSUMED_PIT_LOSS_S, ASSUMED_REFUEL_L_PER_S, ASSUMED_TYRE_CHANGE_S, Cannot, Doubt, Known,
    Length, Source, Typed,
};
use crate::analyzer::LapData;
use crate::games::{Reading, SessionKind};

/// Laps of fuel looked back over. More would keep the first cold laps of an
/// evening in a number that is about now.
const RECENT: usize = 8;
/// A lap this much slower than the middle one was not a lap at pace: the
/// pits, a spin, a safety car.
const NOT_AT_PACE: f64 = 1.07;
/// Laps before a number worked out from them stops being doubted.
pub const ENOUGH: u32 = 4;
/// How well a trend has to fit before the plan is built on it.
const AGREES: f32 = 0.3;

/// What the program's settings add.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Litres kept in the tank — the engineer's own fuel margin.
    pub reserve_l: f64,
    /// Tread at which the engineer calls a tyre finished, percent. `None`
    /// where the number in the settings is another game's: see
    /// [`judged_wear`](crate::engineer::judged_wear).
    pub worn_out_pct: Option<f64>,
}

impl Settings {
    /// `unproven` is [`Capabilities::windows_unproven`] of the game being
    /// raced.
    ///
    /// [`Capabilities::windows_unproven`]: crate::games::Capabilities::windows_unproven
    pub fn of(config: &crate::config::AppConfig, unproven: bool) -> Self {
        let judged = crate::engineer::judged_wear(&config.alerts, unproven);
        Self {
            reserve_l: f64::from(config.fuel_safety_margin.max(0.0)),
            worn_out_pct: judged.map(|(_, done)| f64::from(done)),
        }
    }
}

/// Every input of a plan. `None` is "nobody has said and nobody has measured".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facts {
    pub length: Option<(Length, Source)>,
    pub tank_l: Option<Known>,
    /// The litres a hybrid burns while its energy lasts. `None` where the car
    /// has no such rule.
    pub litres_a_stint: Option<f64>,
    pub burn_l: Option<Known>,
    /// How much a lap's fuel varies, litres.
    pub spread_l: Option<Known>,
    pub reserve_l: Known,
    /// A lap on fresh tyres, seconds.
    pub lap_s: Option<Known>,
    /// Seconds a lap the pace falls by.
    pub loss_s: Option<Known>,
    /// Percent of tread a lap.
    pub wear_pct: Option<Known>,
    /// The tread a tyre is changed at. `None` where the driver typed none and
    /// the game's scale is not known.
    pub min_tyre_pct: Option<Known>,
    pub pit_loss_s: Known,
    pub refuel_l_per_s: Known,
    pub tyre_change_s: Known,
    pub typed: Typed,
}

/// The laps of this car at this circuit, driven and not read from a file.
fn here<'a>(reading: Option<&Reading>, laps: &'a [LapData]) -> &'a [LapData] {
    let from = laps
        .iter()
        .rposition(|lap| {
            lap.from_file
                || reading.is_some_and(|now| {
                    lap.car_model.trim() != now.fixed.car_model.trim()
                        || lap.track_name.trim() != now.fixed.track.trim()
                })
        })
        .map_or(0, |last| last + 1);
    laps.get(from..).unwrap_or(&[])
}

fn middle(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

/// Mean and spread of the last laps' fuel, without the laps that were not one.
fn fuel_driven(laps: &[LapData], recent: usize) -> Option<(f64, Option<f64>, u32)> {
    let used: Vec<f64> = laps
        .iter()
        .map(|lap| f64::from(lap.fuel_used))
        .filter(|litres| litres.is_finite() && *litres > 0.0)
        .collect();
    let typical = middle(&used)?;
    let used: Vec<f64> = used
        .into_iter()
        .rev()
        .filter(|litres| (litres / typical - 1.0).abs() < 0.3)
        .take(recent)
        .collect();
    let count = used.len() as f64;
    let mean = used.iter().sum::<f64>() / count.max(1.0);
    let spread = (used.len() >= 3)
        .then(|| (used.iter().map(|one| (one - mean).powi(2)).sum::<f64>() / (count - 1.0)).sqrt());
    (mean > 0.0).then_some((mean, spread, used.len() as u32))
}

/// The share of a hybrid's stint of energy a lap takes, and the laps it is from.
fn energy_driven(laps: &[LapData], recent: usize) -> Option<(f64, u32)> {
    let used: Vec<f64> = laps
        .iter()
        .map(|lap| f64::from(lap.energy_used))
        .filter(|share| share.is_finite() && *share > 0.0)
        .collect();
    let typical = middle(&used)?;
    let used: Vec<f64> = used
        .into_iter()
        .rev()
        .filter(|share| (share / typical - 1.0).abs() < 0.3)
        .take(recent)
        .collect();
    (!used.is_empty()).then(|| {
        (
            used.iter().sum::<f64>() / used.len() as f64,
            used.len() as u32,
        )
    })
}

/// Mean fuel over the last few laps, for "is it using more now".
pub fn burning_now(reading: Option<&Reading>, laps: &[LapData]) -> Option<f64> {
    let (mean, _, count) = fuel_driven(here(reading, laps), 3)?;
    (count >= 3).then_some(mean)
}

struct Pace {
    /// A lap on fresh tyres, seconds, and the laps it is from.
    fresh_s: f64,
    laps: u32,
    /// Seconds a lap it falls by, and the laps that say so.
    loss: Option<(f64, u32)>,
}

fn seconds(lap: &LapData) -> f64 {
    f64::from(lap.lap_time_ms) / 1000.0
}

/// How slow a lap has to be before it was something other than a lap: the
/// pits, a spin, a safety car. `None` with no valid lap to judge by.
pub fn not_at_pace_s(laps: &[LapData]) -> Option<f64> {
    let valid: Vec<f64> = laps
        .iter()
        .filter(|lap| lap.valid && lap.lap_time_ms > 0)
        .map(seconds)
        .collect();
    middle(&valid).map(|typical| typical * NOT_AT_PACE)
}

/// The newest stretch of laps long enough to say how its pace went, and what
/// it says.
///
/// **A stint at a time.** A trend fitted across a pit stop is a trend of the
/// stop, so the laps are split at every one that was not at pace.
pub fn newest_stint(laps: &[LapData]) -> Option<(&[LapData], crate::stint::Stint)> {
    let slow = not_at_pace_s(laps)?;
    laps.split(|lap| lap.lap_time_ms <= 0 || seconds(lap) >= slow)
        .rev()
        .find_map(|stint| crate::stint::look(stint, false).map(|found| (stint, found)))
}

fn pace_driven(laps: &[LapData]) -> Option<Pace> {
    let valid: Vec<f64> = laps
        .iter()
        .filter(|lap| lap.valid && lap.lap_time_ms > 0)
        .map(seconds)
        .collect();
    let slow = not_at_pace_s(laps)?;
    let at_pace: Vec<f64> = valid.iter().copied().filter(|lap| *lap < slow).collect();
    let trend = newest_stint(laps);
    let mean = at_pace.iter().sum::<f64>() / at_pace.len().max(1) as f64;
    let count = at_pace.len() as u32;
    let Some((stint, found)) = trend else {
        return Some(Pace {
            fresh_s: mean,
            laps: count,
            loss: None,
        });
    };
    // Quicker laps are fuel burning off, not tyres improving: no loss.
    let loss = match found.held && found.agreement >= AGREES {
        true => f64::from(found.per_lap_s.max(0.0)),
        false => 0.0,
    };
    // The mean of a stint is its middle lap, so a lap on fresh tyres is half
    // a stint of loss quicker — and never quicker than the best one driven.
    let best = f64::from(found.best_ms) / 1000.0;
    let fresh = (mean - loss * (stint.len() as f64 - 1.0) / 2.0).max(best.min(mean));
    Some(Pace {
        fresh_s: fresh,
        laps: count,
        loss: Some((loss, found.laps as u32)),
    })
}

/// Percent of tread a lap on the worst wheel, over the laps on one set.
fn wear_driven(laps: &[LapData]) -> Option<(f64, u32)> {
    let ends: Vec<f64> = laps
        .iter()
        .filter_map(|lap| lap.telemetry_trace.last())
        .filter(|point| point.detail.measured)
        .map(|point| {
            f64::from(
                point
                    .detail
                    .tyre_wear
                    .iter()
                    .copied()
                    .fold(f32::MAX, f32::min),
            )
        })
        .filter(|tread| *tread > 0.0 && *tread <= 100.0)
        .collect();
    let last = *ends.last()?;
    // Back while each lap had more tread than the one after: a rise is a set.
    let same = ends
        .windows(2)
        .rev()
        .take_while(|pair| pair[0] >= pair[1] - 0.01)
        .count();
    let first = *ends.get(ends.len() - 1 - same)?;
    let rate = (first - last) / same.max(1) as f64;
    (same >= 2 && rate > 0.001).then_some((rate, same as u32))
}

/// Everything known, from what the front end already holds.
pub fn gather(
    reading: Option<&Reading>,
    laps: &[LapData],
    typed: &Typed,
    settings: &Settings,
) -> Facts {
    let typed = typed.sane();
    let laps = here(reading, laps);
    let said = |value: Option<f64>| value.map(|value| Known::new(value, Source::Typed));
    let or_assumed = |value: Option<f64>, assumed: f64| {
        said(value).unwrap_or(Known::new(assumed, Source::Assumed))
    };
    let burnt = fuel_driven(laps, RECENT);
    let from_the_game = reading
        .map(|now| f64::from(now.session.fuel_per_lap))
        .filter(|litres| litres.is_finite() && *litres > 0.0)
        .map(|litres| Known::new(litres, Source::Game));
    let from_laps = burnt.map(|(mean, _, count)| Known::new(mean, Source::Driven(count)));
    let burn_l = said(typed.fuel_per_lap_l)
        .or(from_laps.filter(|_| burnt.is_some_and(|(_, _, count)| count >= 2)))
        .or(from_the_game)
        .or(from_laps);
    let by_energy =
        energy_driven(laps, RECENT).filter(|_| reading.is_none_or(|now| now.car.energy.is_some()));
    let energy_laps = by_energy.map_or(0, |(_, count)| count);
    let litres_a_stint = by_energy
        .zip(burn_l)
        .map(|((each, _), burn)| burn.value / each);
    let pace = pace_driven(laps);
    let publishes_wear = reading.is_some_and(|now| now.capabilities.tyre_wear);

    Facts {
        length: length(reading, &typed),
        tank_l: said(typed.tank_l).or_else(|| {
            let tank = reading
                .map(|now| f64::from(now.fixed.max_fuel_litres))
                .filter(|litres| litres.is_finite() && *litres > 0.0)?;
            // More than the energy lasts for is weight nobody carries.
            match litres_a_stint.filter(|litres| *litres < tank) {
                Some(litres) => Some(Known::new(litres, Source::Driven(energy_laps))),
                None => Some(Known::new(tank, Source::Game)),
            }
        }),
        litres_a_stint,
        burn_l,
        spread_l: burnt.and_then(|(_, spread, count)| {
            spread.map(|litres| Known::new(litres, Source::Driven(count)))
        }),
        reserve_l: Known::new(settings.reserve_l, Source::Settings),
        lap_s: said(typed.lap_time_s).or(pace
            .as_ref()
            .map(|pace| Known::new(pace.fresh_s, Source::Driven(pace.laps)))),
        loss_s: pace
            .and_then(|pace| pace.loss)
            .map(|(loss, count)| Known::new(loss, Source::Driven(count))),
        wear_pct: publishes_wear
            .then(|| wear_driven(laps))
            .flatten()
            .map(|(rate, count)| Known::new(rate, Source::Driven(count))),
        min_tyre_pct: said(typed.min_tyre_pct).or(settings
            .worn_out_pct
            .map(|tread| Known::new(tread, Source::Settings))),
        pit_loss_s: or_assumed(typed.pit_loss_s, ASSUMED_PIT_LOSS_S),
        refuel_l_per_s: or_assumed(typed.refuel_l_per_s, ASSUMED_REFUEL_L_PER_S),
        tyre_change_s: or_assumed(typed.tyre_change_s, ASSUMED_TYRE_CHANGE_S),
        typed,
    }
}

/// Whether the car is in a race, as opposed to preparing for one.
pub fn racing(reading: Option<&Reading>) -> bool {
    reading.is_some_and(|now| now.session.kind == SessionKind::Race)
}

fn length(reading: Option<&Reading>, typed: &Typed) -> Option<(Length, Source)> {
    let running = reading.filter(|now| now.session.kind == SessionKind::Race);
    if let Some(now) = running {
        let (total, done) = (now.session.total_laps, now.session.completed_laps.max(0));
        if total > 0 {
            return Some((
                Length::Laps(total.saturating_sub(done).max(0) as u32),
                Source::Game,
            ));
        }
        let left = f64::from(now.session.session_time_left_ms) / 1000.0;
        if left.is_finite() && left > 0.0 && left <= super::LONGEST_MINUTES * 60.0 {
            return Some((
                Length::Time {
                    seconds: left,
                    extra_lap: typed.extra_lap,
                },
                Source::Game,
            ));
        }
    }
    let done = running.map_or(0, |now| now.session.completed_laps.max(0) as u32);
    if let Some(laps) = typed.race_laps {
        return Some((Length::Laps(laps.saturating_sub(done)), Source::Typed));
    }
    // Minutes typed before a race say nothing about how many are left of it
    // on a game that publishes no clock, so they plan the race and not the
    // rest of one.
    typed.race_minutes.filter(|_| done == 0).map(|minutes| {
        (
            Length::Time {
                seconds: minutes * 60.0,
                extra_lap: typed.extra_lap,
            },
            Source::Typed,
        )
    })
}

/// What ends a stint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ends {
    Fuel,
    /// Down to the tread they are changed at, not down to the canvas.
    Tyres,
    Clock,
}

/// How many laps each of the three things that end a stint still lasts.
/// `None` is one nobody has measured, and never a nought.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lasts {
    pub fuel: Option<f64>,
    pub tyres: Option<f64>,
    pub clock: Option<f64>,
}

impl Lasts {
    /// Whichever runs out first.
    pub fn first(&self) -> Option<(Ends, f64)> {
        [
            (Ends::Fuel, self.fuel),
            (Ends::Tyres, self.tyres),
            (Ends::Clock, self.clock),
        ]
        .into_iter()
        .filter_map(|(what, laps)| laps.map(|laps| (what, laps)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

impl Facts {
    /// The litres that will be burnt before the next stop: all there are, or as
    /// many as go with a hybrid's energy where that is gone first.
    pub fn litres_to_use(&self, now: &Reading) -> f64 {
        let fuel = f64::from(now.car.fuel_litres);
        now.car
            .energy
            .zip(self.litres_a_stint)
            .map_or(fuel, |(left, whole)| fuel.min(f64::from(left) * whole))
    }

    /// How far what the car has now goes, at the rates the plan rests on. The
    /// fuel is to an empty tank: what is kept in hand is the plan's business.
    pub fn lasts(&self, now: &Reading) -> Lasts {
        let over = |left: f64, each: Option<Known>| {
            let each = each.map(|known| known.value).filter(|each| *each > 0.0)?;
            (left.is_finite() && left >= 0.0).then_some(left / each)
        };
        let tread = now.car.tyre_wear.iter().copied().fold(f32::MAX, f32::min);
        let measured = now.capabilities.tyre_wear && tread > 0.0 && tread <= 100.0;
        let left_s = f64::from(now.session.session_time_left_ms) / 1000.0;
        let ends = left_s > 0.0 && left_s <= super::LONGEST_MINUTES * 60.0;
        Lasts {
            fuel: over(self.litres_to_use(now), self.burn_l),
            tyres: self.min_tyre_pct.and_then(|least| {
                over(
                    (f64::from(tread) - least.value).max(0.0),
                    self.wear_pct.filter(|_| measured),
                )
            }),
            clock: over(left_s, self.lap_s.filter(|_| ends)),
        }
    }

    /// The numbers the arithmetic runs on, or the first one missing.
    pub fn model(&self) -> Result<Model, Cannot> {
        let (length, _) = self.length.ok_or(Cannot::NoLength)?;
        let burn = self.burn_l.ok_or(Cannot::NoFuelPerLap)?;
        let lap = self.lap_s.ok_or(Cannot::NoLapTime)?;
        let tank = self.tank_l.ok_or(Cannot::NoTank)?;
        let value = |known: Option<Known>| known.map(|known| known.value);
        let model = Model {
            length,
            tank_l: tank.value,
            burn_l: burn.value,
            spread_l: value(self.spread_l),
            reserve_l: self.reserve_l.value,
            lap_s: lap.value,
            loss_s: value(self.loss_s),
            // Wear with no end to it stops nobody: the plan is made without
            // it, and says so.
            wear_pct: value(self.wear_pct.filter(|_| self.min_tyre_pct.is_some())),
            min_tyre_pct: value(self.min_tyre_pct).unwrap_or(0.0),
            lane_s: self.pit_loss_s.value,
            refuel_l_per_s: self.refuel_l_per_s.value,
            tyre_change_s: self.tyre_change_s.value,
            together: self.typed.together,
            refuelling: self.typed.refuelling,
            mandatory: self.typed.mandatory_stops,
            max_stint_s: self.typed.max_stint_min.map(|minutes| minutes * 60.0),
        };
        model.check()?;
        Ok(model)
    }

    /// What makes a plan built on these less sure. `stops` and `tyres` are
    /// whether it has any: an assumed refuelling rate costs a plan without a
    /// stop nothing.
    pub fn doubts(&self, stops: bool, tyres: bool) -> Vec<Doubt> {
        let mut doubts = Vec::new();
        match self.burn_l.map(|known| known.from) {
            Some(Source::Driven(laps)) if laps < ENOUGH => {
                doubts.push(Doubt::FuelFromFewLaps(laps));
            }
            Some(Source::Driven(_)) | None => {}
            Some(_) => doubts.push(Doubt::FuelNotMeasured),
        }
        if let (Some(burn), Some(spread)) = (self.burn_l, self.spread_l)
            && spread.value / burn.value > 0.05
        {
            doubts.push(Doubt::FuelVaries(spread.value / burn.value));
        }
        match self.lap_s.map(|known| known.from) {
            Some(Source::Driven(laps)) if laps < ENOUGH => {
                doubts.push(Doubt::PaceFromFewLaps(laps));
            }
            Some(Source::Driven(_)) | None => {}
            Some(_) => doubts.push(Doubt::PaceNotMeasured),
        }
        if stops && self.pit_loss_s.from == Source::Assumed {
            doubts.push(Doubt::PitLossAssumed);
        }
        if stops && self.typed.refuelling && self.refuel_l_per_s.from == Source::Assumed {
            doubts.push(Doubt::RefuelAssumed);
        }
        if tyres && self.tyre_change_s.from == Source::Assumed {
            doubts.push(Doubt::TyreChangeAssumed);
        }
        if self.wear_pct.is_none() {
            doubts.push(Doubt::TyresNotMeasured);
        } else if self.min_tyre_pct.is_none() {
            doubts.push(Doubt::TyreLimitNotKnown);
        }
        if self.loss_s.is_none() {
            doubts.push(Doubt::PaceLossNotMeasured);
        }
        doubts
    }

    /// Plans from here, with the doubts these numbers carry.
    pub fn plans(&self, at: &Situation) -> Result<super::Plans, Cannot> {
        let mut plans = super::solve::plans(&self.model()?, at)?;
        let stops = plans.plans.iter().any(|plan| !plan.stops.is_empty());
        let tyres = plans
            .plans
            .iter()
            .any(|plan| plan.stops.iter().any(|stop| stop.tyres));
        plans.confidence.doubts.extend(self.doubts(stops, tyres));
        plans.confidence.grade();
        Ok(plans)
    }
}

impl super::Confidence {
    /// Low when a number the stops themselves rest on is not a measurement of
    /// this car here; fair when only their price is in doubt.
    pub fn grade(&mut self) {
        let serious = self.doubts.iter().any(|doubt| {
            matches!(
                doubt,
                Doubt::FuelFromFewLaps(_)
                    | Doubt::FuelNotMeasured
                    | Doubt::FuelVaries(_)
                    | Doubt::JoinedLate
            )
        });
        self.sure = match (serious, self.doubts.is_empty()) {
            (true, _) => super::Sure::Low,
            (false, false) => super::Sure::Fair,
            (false, true) => super::Sure::Good,
        };
    }
}
