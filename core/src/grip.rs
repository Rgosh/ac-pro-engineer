//! How much of the tyre a driver actually used, corner by corner.
//!
//! **Everybody draws the friction circle; almost nobody scores it.** A g-g
//! plot is a cloud of dots, and a driver looking at one can see that it is not
//! quite round without being able to say which corner made it that shape. The
//! useful question is per corner and it is answerable: through *this* corner,
//! how close to the car's own limit was the tyre kept, and where in the corner
//! was it let go?
//!
//! # The limit is the car's own, measured
//!
//! Nothing here knows a tyre model and nothing here should. The reference is
//! the largest combined acceleration this car has actually produced in this
//! stint — measured, from the same laps being judged. A car nobody has pushed
//! yet has a small envelope and everything looks close to it, which is honest:
//! the number means "close to what you have shown this car can do", and it
//! says so on screen rather than pretending to know a physical maximum.
//!
//! # Where it is let go matters more than the average
//!
//! A corner held at 95 % throughout is a corner being driven. One at 95 % on
//! entry and 70 % from the apex out is a corner where the driver has stopped
//! asking — usually waiting for the car to rotate — and that is a tenth
//! nobody sees on a lap time. So entry, middle and exit are scored apart.

use crate::analyzer::TelemetryPoint;
use crate::corners::Corner;
use crate::i18n::Translate;
use serde::{Deserialize, Serialize};

/// Below this share of the measured envelope, the tyre is not being asked for
/// much. Two thirds is a car being driven around, not driven.
const LOOSE: f32 = 0.66;

/// How hard one corner was driven, in three parts.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Used {
    pub number: usize,
    /// The share of the envelope used, averaged over each third of the corner.
    pub entry: f32,
    pub middle: f32,
    pub exit: f32,
    /// The best single instant anywhere in it.
    pub peak: f32,
}

impl Used {
    /// The whole corner, as one number.
    pub fn overall(&self) -> f32 {
        (self.entry + self.middle + self.exit) / 3.0
    }

    /// Which third of the corner is the one being left alone, if any.
    ///
    /// **Only when it is clearly the odd one out.** A corner within a few per
    /// cent across all three is a corner being driven, and naming a "weakest
    /// third" of it would be reading noise aloud.
    pub fn let_go(&self) -> Option<Where> {
        let parts = [
            (Where::Entry, self.entry),
            (Where::Middle, self.middle),
            (Where::Exit, self.exit),
        ];
        let worst = parts.iter().min_by(|a, b| a.1.total_cmp(&b.1)).copied()?;
        let best = parts.iter().map(|part| part.1).fold(0.0_f32, f32::max);
        (best - worst.1 > 0.12 && worst.1 < LOOSE).then_some(worst.0)
    }
}

/// Which part of a corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Where {
    Entry,
    Middle,
    Exit,
}

impl Where {
    pub fn label(self) -> &'static str {
        match self {
            Where::Entry => "entry",
            Where::Middle => "the middle",
            Where::Exit => "exit",
        }
    }

    /// What asks more of the tyres there.
    pub fn act(self, ru: bool) -> &'static str {
        match self {
            Where::Entry => "Brake a little later, and let the brake off as the car turns in",
            Where::Middle => "Carry a little more speed through the middle",
            Where::Exit => "Open the throttle earlier",
        }
        .tr(ru)
    }
}

/// Whether the engine is what holds the car back here, and not the tyres.
pub fn out_of_engine(point: &TelemetryPoint) -> bool {
    point.gas >= FLAT
}

/// A lap's corners, scored against what this car has been shown to do.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Grip {
    pub corners: Vec<Used>,
    /// The largest combined g this car produced anywhere in the laps measured.
    ///
    /// On screen beside every number that depends on it, because a percentage
    /// of an unstated reference is a percentage of nothing.
    pub envelope_g: f32,
}

impl Grip {
    /// The corners where the tyre is being left alone, loosest first.
    pub fn loosest(&self) -> Vec<&Used> {
        let mut found: Vec<&Used> = self
            .corners
            .iter()
            .filter(|used| used.overall() < LOOSE)
            .collect();
        found.sort_by(|a, b| a.overall().total_cmp(&b.overall()));
        found
    }
}

/// The largest combined acceleration in these laps: the car's own envelope.
///
/// Combined rather than lateral alone, because braking and turning share one
/// tyre — a driver at 1.4 g of braking is using the same rubber a driver at
/// 1.4 g of cornering is.
pub fn envelope(laps: &[&[TelemetryPoint]]) -> f32 {
    laps.iter()
        .flat_map(|lap| lap.iter())
        .map(combined)
        .fold(0.0_f32, f32::max)
}

/// Score one lap's corners against an envelope.
///
/// An envelope of zero — no laps, or a car that never accelerated — scores
/// nothing rather than dividing by it.
pub fn measure(trace: &[TelemetryPoint], corners: &[Corner], envelope_g: f32) -> Grip {
    if envelope_g <= 0.01 {
        return Grip::default();
    }

    let mut scored = Vec::with_capacity(corners.len());
    for corner in corners {
        let inside: Vec<&TelemetryPoint> = trace
            .iter()
            .filter(|point| point.distance >= corner.entry && point.distance <= corner.exit)
            .collect();
        if inside.len() < 3 {
            continue;
        }

        let third = inside.len() / 3;
        let share = |part: &[&TelemetryPoint]| -> f32 {
            if part.is_empty() {
                return 0.0;
            }
            part.iter().map(|point| combined(point)).sum::<f32>() / part.len() as f32 / envelope_g
        };

        scored.push(Used {
            number: corner.number,
            entry: share(&inside[..third]),
            middle: share(&inside[third..third * 2]),
            exit: share(&inside[third * 2..]),
            peak: inside
                .iter()
                .map(|point| combined(point))
                .fold(0.0_f32, f32::max)
                / envelope_g,
        });
    }

    Grip {
        corners: scored,
        envelope_g,
    }
}

/// Past this the throttle is flat: the engine is what holds the car back
/// there and not the tyres, so there was nothing more to ask them for.
const FLAT: f32 = 0.95;
/// How much of the speed range is judged together, km/h.
const BAND_KMH: usize = 20;
/// Slower than this the car is leaving the pits and not cornering.
const ROLLING_KMH: f32 = 40.0;
/// A third of a second at sixty samples a second: fewer in a band is a moment
/// and not what the car can do.
const ENOUGH: usize = 20;
/// A kerb throws the reading for a sample or two. The hardest fiftieth of a
/// band is left out, so that a jolt is not taken for grip.
const JOLTS: usize = 50;
/// How many laps the limit is taken from: the newest ones. It is what the car
/// does on these tyres, and not what it did an hour ago.
const RECENT: usize = 12;
/// Both of these at once is a tyre doing two things.
const BOTH_G: f32 = 0.35;
/// A part of a corner has to last this long before anything is said of it.
const LONG_ENOUGH_MS: i32 = 250;
/// And be this far under the rest of the lap: closer than that, naming one
/// would be reading noise aloud.
const STANDS_OUT: f32 = 0.08;

/// The most this car was shown to hold, by how fast it was going.
///
/// **By speed, because grip is.** A car with wings holds twice at two hundred
/// what it holds at sixty, and against one number for the whole lap every slow
/// corner looks lazy however it was driven. It never falls as the speed rises:
/// what a tyre held slower it can hold faster, and a band that says otherwise
/// is a straight where nobody asked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Limit {
    /// The middle of a band of speed, and the g held there.
    steps: Vec<(f32, f32)>,
}

impl Limit {
    /// From these laps, the newest last.
    pub fn of(laps: &[&[TelemetryPoint]]) -> Self {
        let mut bands: Vec<Vec<f32>> = Vec::new();
        for point in laps.iter().rev().take(RECENT).flat_map(|lap| lap.iter()) {
            let g = combined(point);
            if point.speed < ROLLING_KMH || !point.speed.is_finite() || !g.is_finite() {
                continue;
            }
            let band = (point.speed as usize / BAND_KMH).min(40);
            if bands.len() <= band {
                bands.resize(band + 1, Vec::new());
            }
            bands[band].push(g);
        }
        let mut steps: Vec<(f32, f32)> = Vec::new();
        for (band, mut held) in bands.into_iter().enumerate() {
            if held.len() < ENOUGH {
                continue;
            }
            let place = held.len() - 1 - held.len() / JOLTS;
            let (_, g, _) = held.select_nth_unstable_by(place, f32::total_cmp);
            let before = steps.last().map_or(0.0, |(_, g)| *g);
            let middle = (band * BAND_KMH + BAND_KMH / 2) as f32;
            steps.push((middle, g.max(before)));
        }
        Self { steps }
    }

    /// What it holds at this speed, in g. `None` before the car was shown to
    /// hold anything.
    pub fn at(&self, speed_kmh: f32) -> Option<f32> {
        let after = self.steps.partition_point(|(speed, _)| *speed < speed_kmh);
        let found = match (
            after.checked_sub(1).map(|at| self.steps[at]),
            self.steps.get(after),
        ) {
            (Some((slow, low)), Some((fast, high))) => {
                low + (high - low) * (speed_kmh - slow) / (fast - slow).max(1.0)
            }
            (Some((_, g)), None) => g,
            (None, Some((_, g))) => *g,
            (None, None) => return None,
        };
        (found > 0.1).then_some(found)
    }
}

/// One corner of a lap, from the brakes to where the car is straight again.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Through {
    pub number: usize,
    pub apex: f32,
    pub from: f32,
    pub to: f32,
    /// The share of what the tyres could hold that was asked of them, 0..1.
    pub used: f32,
    /// The same into the corner, in the middle of it, and out of it. `None`
    /// where the throttle was flat all the way.
    pub parts: [Option<f32>; 3],
    /// Where the way in becomes the middle, and the middle the way out.
    pub between: [f32; 2],
    /// What the tyres could hold at the slowest speed of it, in g: what the
    /// share is a share of.
    pub can: f32,
}

impl Through {
    pub fn part(&self, which: Where) -> Option<f32> {
        self.parts[match which {
            Where::Entry => 0,
            Where::Middle => 1,
            Where::Exit => 2,
        }]
    }
}

/// How much of the tyres one lap used.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    /// Over every corner, weighed by the time spent in it, 0..1.
    pub used: f32,
    pub corners: Vec<Through>,
    /// Where the most was left: which of [`Self::corners`], and which part.
    /// `None` on a lap that left about as much everywhere.
    pub spare: Option<(usize, Where)>,
    /// The share of the lap, by time, that the tyres turned the car and slowed
    /// or drove it at once, 0..1.
    pub both: f32,
    /// The hardest the car turned, slowed and pulled away, in g.
    pub turning_g: f32,
    pub braking_g: f32,
    pub pulling_g: f32,
}

impl Reading {
    /// What the tyres could hold in the slowest corner of the lap and in the
    /// fastest, in g. The same number twice for a car without wings.
    pub fn limits(&self) -> (f32, f32) {
        let every = || self.corners.iter().map(|one| one.can);
        (
            every().reduce(f32::min).unwrap_or_default(),
            every().reduce(f32::max).unwrap_or_default(),
        )
    }
}

/// Read a lap against what the car was shown to hold.
///
/// **Only where there was something to ask for.** With the throttle flat the
/// engine is the limit, and counting that as unused grip would blame every
/// driver of a slow car on the way out of every corner.
///
/// `None` with no corner in it, or nothing to measure it against.
pub fn read(lap: &[TelemetryPoint], corners: &[Corner], limit: &Limit) -> Option<Reading> {
    let begins = crate::corners::begins(corners);
    let mut read = Reading::default();
    // The time of the lap spent on both, and all of it.
    let (mut both_ms, mut lap_ms) = (0, 0);
    for pair in lap.windows(2) {
        let point = &pair[0];
        let ms = (pair[1].time_ms - point.time_ms).max(0);
        lap_ms += ms;
        if point.lat_g.abs() > BOTH_G && point.lon_g.abs() > BOTH_G {
            both_ms += ms;
        }
        read.turning_g = read.turning_g.max(point.lat_g.abs());
        read.braking_g = read.braking_g.max(-point.lon_g);
        read.pulling_g = read.pulling_g.max(point.lon_g);
    }
    if lap_ms > 0 {
        read.both = both_ms as f32 / lap_ms as f32;
    }

    let (mut held, mut whole) = (0.0_f32, 0_i32);
    // Every part of every corner that lasted: how much of it, how long.
    let mut every: Vec<(usize, Where, f32, i32)> = Vec::new();
    for (corner, from) in corners.iter().zip(begins) {
        let ends = [
            corner.entry + (corner.apex - corner.entry) / 2.0,
            corner.apex + (corner.exit - corner.apex) / 2.0,
        ];
        let mut parts = [(0.0_f32, 0_i32); 3];
        let mut slowest = f32::INFINITY;
        let first = lap.partition_point(|point| point.distance < from);
        for pair in lap[first..].windows(2) {
            let point = &pair[0];
            if point.distance > corner.exit {
                break;
            }
            slowest = slowest.min(point.speed);
            let ms = (pair[1].time_ms - point.time_ms).max(0);
            let Some(can) = limit.at(point.speed).filter(|_| !out_of_engine(point)) else {
                continue;
            };
            let part = ends.iter().filter(|end| point.distance > **end).count();
            parts[part].0 += (combined(point) / can).min(1.0) * ms as f32;
            parts[part].1 += ms;
        }
        let share = |(sum, ms): (f32, i32)| (ms > 0).then_some(sum / ms as f32);
        let all = parts
            .iter()
            .fold((0.0, 0), |all, part| (all.0 + part.0, all.1 + part.1));
        let Some(used) = share(all) else { continue };
        let index = read.corners.len();
        for (which, part) in [Where::Entry, Where::Middle, Where::Exit]
            .into_iter()
            .zip(parts)
        {
            if let Some(used) = share(part).filter(|_| part.1 >= LONG_ENOUGH_MS) {
                every.push((index, which, used, part.1));
            }
        }
        held += all.0;
        whole += all.1;
        read.corners.push(Through {
            number: corner.number,
            apex: corner.apex,
            from,
            to: corner.exit,
            used,
            parts: parts.map(share),
            between: ends,
            can: limit.at(slowest).unwrap_or_default(),
        });
    }
    if whole == 0 {
        return None;
    }
    read.used = held / whole as f32;
    // By what was left and for how long: half the grip for a second is worth
    // more than all of it for a tenth.
    let left = |one: &(usize, Where, f32, i32)| (1.0 - one.2) * one.3 as f32;
    read.spare = every
        .iter()
        .filter(|one| one.2 < read.used - STANDS_OUT)
        .max_by(|a, b| left(a).total_cmp(&left(b)))
        .map(|(index, which, ..)| (*index, *which));
    Some(read)
}

/// One moment of a corner: where on the lap, the share of the tyres that was
/// used there, 0..1, and whether it was the engine that had no more to give.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    pub at: f32,
    pub used: f32,
    pub engine: bool,
}

/// What was asked of the tyres all the way through a corner.
pub fn along(lap: &[TelemetryPoint], through: &Through, limit: &Limit) -> Vec<Moment> {
    let first = lap.partition_point(|point| point.distance < through.from);
    lap[first..]
        .iter()
        .take_while(|point| point.distance <= through.to)
        .filter_map(|point| {
            let can = limit.at(point.speed)?;
            Some(Moment {
                at: point.distance,
                used: (combined(point) / can).min(1.0),
                engine: out_of_engine(point),
            })
        })
        .collect()
}

/// Lateral and longitudinal together, as the tyre feels them.
fn combined(point: &TelemetryPoint) -> f32 {
    (point.lat_g * point.lat_g + point.lon_g * point.lon_g).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corners::Direction;

    fn point(distance: f32, lat: f32, lon: f32) -> TelemetryPoint {
        TelemetryPoint {
            distance,
            time_ms: (distance * 90_000.0) as i32,
            speed: 150.0,
            gas: 0.0,
            brake: 0.0,
            gear: 3,
            steer: 0.0,
            lat_g: lat,
            lon_g: lon,
            slip_avg: 0.0,
            x: 0.0,
            y: 0.0,
            rpms: 6000,
            detail: crate::analyzer::Detail::default(),
        }
    }

    fn corner() -> Corner {
        Corner {
            number: 7,
            direction: Direction::Left,
            entry: 0.0,
            apex: 0.5,
            exit: 1.0,
            entry_speed: 200.0,
            min_speed: 90.0,
            exit_speed: 180.0,
            peak_lat_g: 1.5,
            brake_point: None,
            braking: None,
            throttle_point: None,
            throttle_delay_ms: None,
            entry_time_ms: 0,
            exit_time_ms: 0,
        }
    }

    /// The envelope is the biggest combined g anywhere, not the biggest
    /// lateral one — braking and turning share a tyre.
    #[test]
    fn the_envelope_is_the_car_at_its_hardest() {
        let lap = vec![
            point(0.1, 1.0, 0.0),
            point(0.2, 0.0, 1.8),
            point(0.3, 0.9, 0.9),
        ];
        let found = envelope(&[lap.as_slice()]);
        assert!(
            (found - 1.8).abs() < 0.001,
            "the hardest instant was 1.8 g, got {found}"
        );
    }

    /// A corner driven hard on entry and given up at the exit is named, and
    /// the part that was given up is named with it.
    #[test]
    fn the_third_of_the_corner_being_left_alone_is_named() {
        let mut lap = Vec::new();
        for step in 0..9 {
            let distance = step as f32 / 8.0;
            // Hard for the first two thirds, half as hard for the last.
            let g = if step < 6 { 1.9 } else { 0.6 };
            lap.push(point(distance, g, 0.0));
        }
        let measured = measure(&lap, &[corner()], 2.0);
        let used = measured.corners[0];

        assert!(used.entry > 0.9, "entry came out {}", used.entry);
        assert!(used.exit < 0.5, "exit came out {}", used.exit);
        assert_eq!(used.let_go(), Some(Where::Exit));
        assert!((used.peak - 0.95).abs() < 0.01);
    }

    /// A corner driven evenly has no weakest third, however hard it was.
    #[test]
    fn an_even_corner_is_not_accused_of_anything() {
        let lap: Vec<TelemetryPoint> = (0..9)
            .map(|step| point(step as f32 / 8.0, 1.9, 0.0))
            .collect();
        let measured = measure(&lap, &[corner()], 2.0);
        assert_eq!(measured.corners[0].let_go(), None);
        assert!(measured.loosest().is_empty());

        // And one driven evenly but gently is loose without being accused of
        // a particular third — the whole corner is the answer there.
        let gentle: Vec<TelemetryPoint> = (0..9)
            .map(|step| point(step as f32 / 8.0, 0.8, 0.0))
            .collect();
        let measured = measure(&gentle, &[corner()], 2.0);
        assert_eq!(measured.corners[0].let_go(), None);
        assert_eq!(measured.loosest().len(), 1);
    }

    /// A lap of one corner: braked for from 0.2, turned from 0.4 to 0.8, and
    /// `g` at each place on it, sixty samples a second.
    fn driven(g: impl Fn(f32) -> (f32, f32), gas: impl Fn(f32) -> f32) -> Vec<TelemetryPoint> {
        (0..=600)
            .map(|step| {
                let at = step as f32 / 600.0;
                let (lat, lon) = g(at);
                TelemetryPoint {
                    time_ms: step * 1_000 / 60,
                    gas: gas(at),
                    ..point(at, lat, lon)
                }
            })
            .collect()
    }

    fn turned() -> Corner {
        Corner {
            entry: 0.4,
            apex: 0.6,
            exit: 0.8,
            brake_point: Some(0.2),
            ..corner()
        }
    }

    /// Half the grip on the way in is found, and named by where it was.
    #[test]
    fn where_the_most_was_left_is_named() {
        let lap = driven(
            |at| match at {
                at if at < 0.2 => (0.0, 0.0),
                at if at < 0.5 => (0.0, -1.0),
                at if at < 0.8 => (2.0, 0.0),
                _ => (0.0, 0.0),
            },
            |_| 0.0,
        );
        let limit = Limit::of(&[&lap]);
        assert_eq!(limit.at(150.0), Some(2.0));
        let read = read(&lap, &[turned()], &limit).expect("a corner was driven");
        assert_eq!(read.spare, Some((0, Where::Entry)));
        let one = read.corners[0];
        assert!((one.part(Where::Entry).expect("driven") - 0.5).abs() < 0.02);
        assert!((one.part(Where::Exit).expect("driven") - 1.0).abs() < 0.02);
        // Half of the time at a half, the rest at all of it.
        assert!((read.used - 0.75).abs() < 0.02, "{}", read.used);
        assert!((read.braking_g - 1.0).abs() < 1e-6);
        assert!((read.turning_g - 2.0).abs() < 1e-6);
        assert_eq!(one.can, 2.0);
        assert_eq!(read.limits(), (2.0, 2.0));
        let all = along(&lap, &one, &limit);
        assert!(all.iter().all(|now| (one.from..=one.to).contains(&now.at)));
        let before = |now: &&Moment| now.at < one.between[0] - 0.01;
        assert!(all.iter().filter(before).all(|now| now.used == 0.5));
        assert!(all.iter().all(|now| !now.engine));
    }

    /// With the throttle flat it is the engine that is out, not the driver.
    #[test]
    fn a_flat_throttle_is_not_grip_left_over() {
        let lap = driven(
            |at| if at < 0.7 { (2.0, 0.0) } else { (0.4, 0.2) },
            |at| if at < 0.7 { 0.3 } else { 1.0 },
        );
        let read = read(&lap, &[turned()], &Limit::of(&[&lap])).expect("a corner was driven");
        assert_eq!(read.spare, None);
        assert_eq!(read.corners[0].part(Where::Exit), None);
        assert!(read.used > 0.99, "{}", read.used);
    }

    /// A slow corner is judged by what the car holds slowly.
    #[test]
    fn the_limit_goes_with_the_speed_and_never_falls() {
        let at = |speed: f32, g: f32| -> Vec<TelemetryPoint> {
            (0..100)
                .map(|step| TelemetryPoint {
                    speed,
                    ..point(step as f32 / 100.0, g, 0.0)
                })
                .collect()
        };
        let (slow, fast, straight) = (at(70.0, 1.2), at(190.0, 2.4), at(270.0, 0.2));
        let limit = Limit::of(&[&slow, &fast, &straight]);
        assert_eq!(limit.at(70.0), Some(1.2));
        assert_eq!(limit.at(190.0), Some(2.4));
        assert_eq!(limit.at(270.0), Some(2.4));
        assert!((limit.at(130.0).expect("between") - 1.8).abs() < 0.01);
        // One sample over a kerb is not what the car holds.
        let mut jolted = slow.clone();
        jolted[40].lat_g = 6.0;
        assert_eq!(Limit::of(&[&jolted]).at(70.0), Some(1.2));
    }

    /// Nothing driven is nothing said, and never a share of nothing.
    #[test]
    fn with_nothing_to_measure_against_there_is_no_reading() {
        assert_eq!(Limit::of(&[]).at(100.0), None);
        let lap = driven(|_| (0.0, 0.0), |_| 0.0);
        assert_eq!(read(&lap, &[turned()], &Limit::of(&[&lap])), None);
        assert_eq!(read(&[], &[], &Limit::default()), None);
    }

    /// No envelope, no percentages — rather than a division by nothing.
    #[test]
    fn a_car_that_has_never_been_pushed_is_scored_against_nothing() {
        let lap = vec![point(0.1, 0.0, 0.0), point(0.2, 0.0, 0.0)];
        assert_eq!(measure(&lap, &[corner()], 0.0), Grip::default());
        assert_eq!(envelope(&[lap.as_slice()]), 0.0);
    }
}
