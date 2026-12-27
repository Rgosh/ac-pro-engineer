//! Following a race, lap by lap.
//!
//! **One call a tick, and nearly every one returns at once.** The plan is
//! worked out again when something it rests on changed: a lap finished, a stop
//! made, a number typed. Between those there is nothing new to know, and a
//! plan that moved with every reading would be a plan nobody could follow.
//!
//! The plan first made in the race is *agreed*: what the driver is following.
//! Each lap a new one is worked out from what is in the tank now, and the
//! agreed one is held against it — which is how "the plan stops holding" is a
//! statement rather than a plan that quietly changed.

use super::facts::{Facts, Settings, gather, racing};
use super::solve::{Cost, Model, Saving, Situation, cost_of_stopping, must_stop, saving_for};
use super::{Cannot, Doubt, Kind, Latest, Plan, Plans, Stop, Typed};
use crate::analyzer::LapData;
use crate::games::Reading;

/// More fuel a lap than planned by this share is worth saying.
const MORE_FUEL: f64 = 0.02;
/// The pace falling this much faster than planned, in seconds a lap.
const MORE_LOSS_S: f64 = 0.05;
/// Fuel a driver can be asked to save. Lifting early finds a few percent; a
/// tenth is already a different way of driving, and the radio asks for no
/// more than that. A judgement, not a measurement.
pub const CAN_BE_SAVED: f64 = 0.10;
/// Litres up in the tank that are a pit stop and not a number settling.
const REFUELLED_L: f32 = 1.0;
/// Tread up by this much is another set, percent — the engineer's own figure.
const NEW_TYRES_PCT: f64 = 0.5;

/// Whether the agreed plan still stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    /// No race yet, or no plan to hold anything against.
    NotRacing,
    Holds,
    /// Still possible, and going the wrong way.
    MoreFuel {
        planned: f64,
        now: f64,
    },
    /// The pace falls faster than planned, in seconds a lap.
    TyresGoing {
        planned: f64,
        now: f64,
    },
    /// The stops agreed no longer cover the race.
    AnotherStop {
        planned: u32,
        needed: u32,
    },
    /// The next stop cannot wait until the lap agreed.
    Sooner {
        planned: u32,
        latest: u32,
        why: Latest,
    },
}

impl Verdict {
    pub fn broken(&self) -> bool {
        matches!(self, Verdict::AnotherStop { .. } | Verdict::Sooner { .. })
    }
}

/// What the radio may say about the plan. Which of them, and when, is decided
/// here; whether this is the moment to talk is the radio's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Call {
    /// Come in at the end of this lap.
    Box { lap: u32, add_l: f64, tyres: bool },
    /// From this lap on the stop can be made.
    WindowOpen { lap: u32, latest: u32 },
    /// Fuel saved now is a stop saved.
    SaveFuel { per_lap_l: f64, stops: u32 },
}

impl Call {
    /// The same call as `other`, whatever its numbers have moved to since.
    pub fn same_as(&self, other: &Call) -> bool {
        match (self, other) {
            (Call::Box { lap: a, .. }, Call::Box { lap: b, .. }) => a == b,
            // One window a stop: a boundary that moves by a lap is not news.
            (Call::WindowOpen { .. }, Call::WindowOpen { .. }) => true,
            (Call::SaveFuel { .. }, Call::SaveFuel { .. }) => true,
            _ => false,
        }
    }
}

/// The race as it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub laps_done: u32,
    pub stops_done: u32,
    pub verdict: Verdict,
    /// The stop to make next: the agreed one while it can be, the
    /// recalculated one when it cannot.
    pub next: Option<Stop>,
    /// Fuel a lap that still reaches the next stop, or the flag.
    pub allowed_l: Option<f64>,
    /// Fuel to save for one stop fewer — or, on the last stint, none at all.
    pub saving: Option<Saving>,
    /// What boxing at the end of this lap would cost.
    pub stop_now: Option<Cost>,
    pub call: Option<Call>,
}

impl Live {
    /// Laps to the end of the one the next stop is made on, the lap in
    /// progress among them: 1 is the end of this lap.
    pub fn laps_to_stop(&self) -> Option<u32> {
        self.next
            .map(|stop| stop.lap.saturating_sub(self.laps_done))
    }

    /// The stops still to make, the agreed one first. The plan worked out this
    /// lap may put it on another lap, and a front end drawing that one under
    /// a line about this one would say two things.
    pub fn ahead(&self, plan: &Plan) -> Vec<Stop> {
        let rest = plan.stops.get(1..).unwrap_or_default();
        let after = self.next.map_or(0, |stop| stop.lap);
        let rest = rest.iter().filter(|stop| stop.lap > after);
        self.next.iter().chain(rest).copied().collect()
    }
}

/// Everything a screen draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    pub facts: Facts,
    pub outcome: Result<Plans, Cannot>,
    pub live: Option<Live>,
}

/// What has to change for the plan to be worked out again.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    typed: Typed,
    settings: Settings,
    racing: bool,
    laps_done: i32,
    laps_kept: usize,
    last_lap_ms: i32,
    stops_done: u32,
    total_laps: i32,
    clock: bool,
    tank: u32,
    burn_known: bool,
    rolling: bool,
    car: String,
    track: String,
}

/// The race so far, remembered between readings.
#[derive(Debug, Clone)]
struct Race {
    car: String,
    track: String,
    laps_done: i32,
    joined_late: bool,
    /// The car has left the grid, so the tank is what it is.
    rolling: bool,
    /// The game has shown a race clock, so its running out is the end.
    clock: bool,
    /// What was left on it when it was last read, in milliseconds.
    left_ms: f32,
    stops_done: u32,
    /// The lap this stint began on, and the one its tyres were fitted on.
    stint_from: u32,
    tyres_from: u32,
    lowest_fuel: f32,
    lowest_tread: f64,
    stood: bool,
    refuelled: bool,
    new_tyres: bool,
    agreed: Option<Agreed>,
}

#[derive(Debug, Clone)]
struct Agreed {
    plan: Plan,
    loss_s: f64,
    typed: Typed,
    rolling: bool,
}

/// A race clock that has gained more than this is another race's.
const RESTARTED_MS: f32 = 10_000.0;

/// The race plan as a front end holds it.
#[derive(Debug, Default)]
pub struct Planner {
    asked: Option<Asked>,
    race: Option<Race>,
    board: Option<Board>,
}

/// The least tread on the car, where the game publishes it.
fn tread(reading: &Reading) -> Option<f64> {
    let least = reading
        .car
        .tyre_wear
        .iter()
        .copied()
        .fold(f32::MAX, f32::min);
    (reading.capabilities.tyre_wear && least > 0.0 && least <= 100.0).then_some(f64::from(least))
}

/// How far round the lap the car is, 0 to 1. A car that has just crossed the
/// line can still read as the end of the lap it finished.
fn round_the_lap(reading: &Reading) -> f64 {
    let at = f64::from(reading.session.track_position);
    match at.is_finite() && !(at > 0.9 && reading.session.current_lap_ms < 5_000) {
        true => at.clamp(0.0, 1.0),
        false => 0.0,
    }
}

impl Planner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn board(&self) -> Option<&Board> {
        self.board.as_ref()
    }

    pub fn call(&self) -> Option<Call> {
        self.board.as_ref()?.live.as_ref()?.call
    }

    /// One tick. Returns whether the board changed.
    pub fn observe(
        &mut self,
        reading: Option<&Reading>,
        laps: &[LapData],
        typed: &Typed,
        settings: &Settings,
    ) -> bool {
        let is_race = racing(reading);
        match reading.filter(|_| is_race) {
            Some(now) => self.follow(now),
            None => self.race = None,
        }
        // Not from inside a stop: the tank is filling, and every answer until
        // it is full is about a stop that has not finished.
        if self.race.as_ref().is_some_and(|race| race.stood) && self.board.is_some() {
            return false;
        }
        let asked = Asked {
            typed: *typed,
            settings: *settings,
            racing: is_race,
            laps_done: reading.map_or(0, |now| now.session.completed_laps),
            laps_kept: laps.len(),
            last_lap_ms: laps.last().map_or(0, |lap| lap.lap_time_ms),
            stops_done: self.race.as_ref().map_or(0, |race| race.stops_done),
            total_laps: reading.map_or(0, |now| now.session.total_laps),
            clock: reading.is_some_and(|now| now.session.session_time_left_ms > 0.0),
            tank: reading.map_or(0, |now| now.fixed.max_fuel_litres.to_bits()),
            burn_known: reading.is_some_and(|now| now.session.fuel_per_lap > 0.0),
            rolling: self.race.as_ref().is_some_and(|race| race.rolling),
            car: reading.map_or_else(String::new, |now| now.fixed.car_model.clone()),
            track: reading.map_or_else(String::new, |now| now.fixed.track.clone()),
        };
        if self.asked.as_ref() == Some(&asked) {
            return false;
        }
        self.asked = Some(asked);
        let facts = gather(reading, laps, typed, settings);
        self.board = Some(match reading.filter(|_| is_race) {
            Some(now) => self.racing_board(facts, now, laps),
            None => Board {
                outcome: facts.plans(&Situation::default()),
                facts,
                live: None,
            },
        });
        true
    }

    /// Laps, stops and tyres, as they happen.
    fn follow(&mut self, now: &Reading) {
        let done = now.session.completed_laps.max(0);
        let fuel = now.car.fuel_litres;
        let tread = tread(now);
        let left_ms = now.session.session_time_left_ms;
        let same = self.race.as_ref().is_some_and(|race| {
            race.car == now.fixed.car_model
                && race.track == now.fixed.track
                && done >= race.laps_done
                // On the first lap a race begun again has done no fewer laps,
                // and is told by its clock, which only runs down.
                && !(done == 0 && left_ms > race.left_ms + RESTARTED_MS)
        });
        if !same {
            // From the pits the car may still be standing, and a plan is not
            // worked out again there.
            self.asked = None;
            self.board = None;
            self.race = Some(Race {
                car: now.fixed.car_model.clone(),
                track: now.fixed.track.clone(),
                laps_done: done,
                joined_late: done > 0,
                rolling: done > 0,
                clock: false,
                left_ms,
                stops_done: 0,
                stint_from: done as u32,
                tyres_from: 0,
                lowest_fuel: fuel,
                lowest_tread: tread.unwrap_or(100.0),
                stood: false,
                refuelled: false,
                new_tyres: false,
                agreed: None,
            });
        }
        let Some(race) = self.race.as_mut() else {
            return;
        };
        race.laps_done = done;
        race.rolling |= now.car.speed_kmh > 10.0;
        race.clock |= now.session.total_laps <= 0 && left_ms > 0.0;
        race.left_ms = left_ms;
        let still = now.car.speed_kmh < 3.0;
        if fuel > race.lowest_fuel + REFUELLED_L {
            race.refuelled = true;
        }
        race.lowest_fuel = race.lowest_fuel.min(fuel);
        if let Some(tread) = tread {
            race.new_tyres |= tread > race.lowest_tread + NEW_TYRES_PCT;
            race.lowest_tread = race.lowest_tread.min(tread);
        }
        // **Standing in the pit lane, or standing while the tank fills** for a
        // game that does not say where the pit lane is. A drive-through is
        // neither, and is not a stop.
        if still && (now.session.in_pit_lane || race.refuelled) {
            race.stood = true;
        }
        let away = race.stood && !now.session.in_pit_lane && now.car.speed_kmh > 40.0;
        if !away {
            return;
        }
        // The grid, and a car sent to the pits before it has done a lap.
        if done > 0 || race.refuelled {
            race.stops_done += 1;
            // Out of the box before the line, the lap in progress is the end
            // of the last stint; after it, the start of the next.
            let from = done as u32 + u32::from(round_the_lap(now) > 0.5);
            race.stint_from = from;
            let agreed = race.agreed.take();
            let changed = match tread {
                Some(_) => race.new_tyres,
                // Not published: as the plan had it, and a set at every stop
                // where there was no plan.
                None => agreed
                    .and_then(|agreed| agreed.plan.stops.first().map(|stop| stop.tyres))
                    .unwrap_or(true),
            };
            if changed {
                race.tyres_from = from;
            }
        }
        race.stood = false;
        race.refuelled = false;
        race.new_tyres = false;
        race.lowest_fuel = fuel;
        race.lowest_tread = tread.unwrap_or(100.0);
    }

    fn racing_board(&mut self, mut facts: Facts, now: &Reading, laps: &[LapData]) -> Board {
        let Some(race) = self.race.as_mut() else {
            return Board {
                outcome: Err(Cannot::NoLength),
                facts,
                live: None,
            };
        };
        let done = race.laps_done.max(0) as u32;
        if race.clock && now.session.session_time_left_ms <= 0.0 {
            return Board {
                outcome: Err(Cannot::Over),
                facts,
                live: None,
            };
        }
        // Everything is counted from the last crossing of the line, so a
        // reading from the middle of a lap is put back to it.
        let round = round_the_lap(now);
        if let Some((super::Length::Time { seconds, .. }, super::Source::Game)) =
            facts.length.as_mut()
            && let Some(lap) = facts.lap_s
        {
            *seconds += round * lap.value;
        }
        let burn = facts.burn_l.map_or(0.0, |known| known.value);
        let stint_laps = done.saturating_sub(race.stint_from);
        let at = Situation {
            laps_done: done,
            fuel_l: race
                .rolling
                .then(|| f64::from(now.car.fuel_litres) + round * burn),
            tyre_age: done.saturating_sub(race.tyres_from),
            tread_pct: tread(now),
            stint_s: f64::from(stint_laps) * facts.lap_s.map_or(0.0, |lap| lap.value),
            stops_done: race.stops_done,
        };
        let mut outcome = facts.plans(&at);
        if race.joined_late
            && let Ok(plans) = outcome.as_mut()
        {
            plans.confidence.doubts.push(Doubt::JoinedLate);
            plans.confidence.grade();
        }
        let live = match (&outcome, facts.model()) {
            (Ok(plans), Ok(model)) => live(race, &facts, &model, plans, &at, now, laps),
            _ => None,
        };
        Board {
            facts,
            outcome,
            live,
        }
    }
}

fn live(
    race: &mut Race,
    facts: &Facts,
    model: &Model,
    plans: &Plans,
    at: &Situation,
    now: &Reading,
    laps: &[LapData],
) -> Option<Live> {
    let typed = facts.typed;
    let fresh = plans.followed(typed.follow)?;
    // A number typed is a plan asked for again, and so is a stop made; and
    // the one drawn on the grid gives way to one from the fuel really aboard.
    if race
        .agreed
        .as_ref()
        .is_none_or(|agreed| agreed.typed != typed || agreed.rolling != race.rolling)
    {
        race.agreed = Some(Agreed {
            plan: fresh.clone(),
            loss_s: model.loss_s.unwrap_or(0.0),
            typed,
            rolling: race.rolling,
        });
    }
    let agreed = race.agreed.as_ref()?;
    let left = fresh.laps.saturating_sub(at.laps_done);
    let (needed, latest, why) = must_stop(model, at, left)?;
    // The agreed stops still ahead. One whose lap has gone by unmade is still
    // owed, so it counts.
    let planned = agreed.plan.stops.len() as u32;
    let ahead = agreed
        .plan
        .stops
        .first()
        .filter(|stop| stop.lap > at.laps_done);

    let burning = super::facts::burning_now(Some(now), laps);
    let verdict = if needed > planned {
        Verdict::AnotherStop { planned, needed }
    } else if let Some(stop) = ahead.filter(|stop| stop.lap > latest) {
        Verdict::Sooner {
            planned: stop.lap,
            latest,
            why,
        }
    } else if let Some(now) = burning.filter(|now| *now > agreed.plan.burn_l * (1.0 + MORE_FUEL)) {
        Verdict::MoreFuel {
            planned: agreed.plan.burn_l,
            now,
        }
    } else if let Some(now) = model
        .loss_s
        .filter(|now| *now > agreed.loss_s + MORE_LOSS_S)
    {
        Verdict::TyresGoing {
            planned: agreed.loss_s,
            now,
        }
    } else {
        Verdict::Holds
    };

    // The agreed stop with today's fuel in it, or the recalculated one.
    let next = match ahead.filter(|stop| stop.lap <= latest && !verdict.broken()) {
        Some(stop) => {
            let recalculated = fresh.stops.first();
            Some(Stop {
                add_l: match recalculated {
                    Some(other) if other.lap == stop.lap => other.add_l,
                    _ => stop.add_l,
                },
                ..*stop
            })
        }
        None => fresh.stops.first().copied(),
    };
    let to_go = next
        .map_or(fresh.laps, |stop| stop.lap)
        .saturating_sub(at.laps_done);
    let allowed_l = at
        .fuel_l
        .filter(|_| to_go > 0)
        .map(|litres| (litres - model.reserve_l).max(0.0) / f64::from(to_go));
    // One stop fewer than what is needed now. A race that saved a stop is
    // longer by the laps the stop would have cost, when it is to a clock.
    let saving = needed.checked_sub(1).and_then(|fewer| {
        let more = match model.length {
            super::Length::Time { .. } => fresh
                .stops
                .first()
                .map_or(0, |stop| (stop.seconds / model.lap_s).ceil() as u32),
            super::Length::Laps(_) => 0,
        };
        saving_for(model, at, left + more, fewer)
    });
    let this_lap = at.laps_done + 1;
    let call = typed.follow.and_then(|_| {
        // The race has to be under way: a call on the grid is about nothing.
        at.fuel_l?;
        let last_chance = needed > 0 && this_lap == latest;
        if let Some(stop) = next.filter(|stop| stop.lap == this_lap || last_chance) {
            return Some(Call::Box {
                lap: this_lap,
                add_l: stop.add_l,
                tyres: stop.tyres,
            });
        }
        if needed > planned
            && let Some(saving) = saving.filter(|saving| saving.share <= CAN_BE_SAVED)
        {
            return Some(Call::SaveFuel {
                per_lap_l: saving.per_lap_l,
                stops: saving.stops,
            });
        }
        next.filter(|stop| {
            // A window as wide as the race so far says nothing when it opens.
            stop.window.earliest > race.stint_from + 1
                && (stop.window.earliest..stop.lap).contains(&this_lap)
        })
        .map(|stop| Call::WindowOpen {
            lap: stop.lap,
            latest: stop.window.latest,
        })
    });
    Some(Live {
        laps_done: at.laps_done,
        stops_done: race.stops_done,
        verdict,
        next,
        allowed_l,
        saving,
        stop_now: at
            .fuel_l
            .and_then(|_| cost_of_stopping(model, at, this_lap)),
        call,
    })
}

/// The plan followed, by name, for a front end that shows one.
pub fn followed(board: &Board) -> Option<(&Plan, Kind)> {
    let plan = board
        .outcome
        .as_ref()
        .ok()?
        .followed(board.facts.typed.follow)?;
    Some((plan, plan.kind))
}
