//! A session as a MoTeC log: the `.ld` i2 opens and the `.ldx` that says where
//! its laps are.
//!
//! The CSV of one lap ([`crate::analyzer::export_lap_to_csv`]) stays; this is
//! every lap at once, already split, with names, units and rates.
//!
//! # Where the layout comes from
//!
//! MoTeC does not publish the format. It is written here from descriptions
//! others published, all under permissive licences, and read as documentation:
//!
//! - the `motec-i2` crate (MIT), whose reader is tested against a log of
//!   MoTeC's own — header, event, venue, vehicle and channel blocks:
//!   <https://docs.rs/motec-i2/0.2.0/motec_i2/>
//! - the `motec-telemetry` crate (MIT) — the same blocks, and the `.ldx` with
//!   its beacons in microseconds: <https://docs.rs/motec-telemetry/>
//! - `TrackDataAnalysis` (MIT) — the same offsets once more, and how a stored
//!   value is scaled: <https://github.com/racer-coder/TrackDataAnalysis>
//! - an `.ldx` as i2 writes one:
//!   <https://github.com/awadell1/Datamaster/wiki/How-Does-Datamaster-Work>
//!
//! **Unconfirmed: that i2 itself opens the result.** i2 was not available
//! where this was written. What is checked is that a reader written apart from
//! this, in the tests, gets every lap and value back.
//!
//! # What is and is not in the file
//!
//! - **Laps are laid end to end**, each as long as its lap time. What was
//!   driven between them is not in a [`LapData`] and is not made up.
//! - **One second is added at each end**, holding the first and the last
//!   values: i2 takes what is before the first beacon as an out lap and after
//!   the last as an in lap, and these two are what it may have.
//! - **The rate is the first of a fixed few that is not below the trace's
//!   own**, and values between two samples are on the line between them. A gear
//!   is not: it stays what it was. No detail is added by a higher rate.
//! - **A lap with a hole in it is left out**, with its [`Skip`] reason, rather
//!   than bridged by a straight line nobody drove.
//! - **A channel that is zero throughout is left out**, and named in
//!   [`Exported::left_out`]: a lap does not say whether that was a zero or
//!   nobody measuring, and a flat line in i2 would say it was a zero.

use crate::analyzer::{Detail, LapData, TelemetryPoint};
use crate::i18n::{Translate, tr_fmt};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The rates a channel may be logged at, in Hz.
const RATES: [u16; 4] = [10, 20, 50, 100];
/// The rate of what changes over a lap rather than over a corner.
const SLOW: u16 = 10;

/// Past this without a sample nobody knows what the car did.
const LONGEST_HOLE_MS: i32 = 2000;
/// What is held before the first lap and after the last.
const MARGIN_MS: u64 = 1000;
/// Hours of driving, and far inside the format's 32-bit addresses.
const LARGEST_LOG: u64 = 512 * 1024 * 1024;

/// What a lap does not say about the session it is from.
#[derive(Debug, Clone, Default)]
pub struct Details {
    pub driver: String,
    /// Shown by i2 as the event: the game's name is a good one.
    pub event: String,
}

/// Why a lap is not in the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// Another car or track than the first lap's.
    Other,
    NoTime,
    NoTrace,
    Hole,
}

impl Skip {
    pub fn text(self, ru: bool) -> &'static str {
        match self {
            Self::Other => "another car or track",
            Self::NoTime => "it has no lap time",
            Self::NoTrace => "it has no telemetry",
            Self::Hole => "part of its telemetry is missing",
        }
        .tr(ru)
    }
}

#[derive(Debug)]
pub enum ExportError {
    /// No lap could be written; why, by lap number.
    NoLaps(Vec<(i32, Skip)>),
    TooLong,
    Io(std::io::Error),
}

impl ExportError {
    pub fn text(&self, ru: bool) -> String {
        match self {
            Self::NoLaps(skipped) => match skipped.first() {
                Some((_, why)) => tr_fmt("No lap to export: {0}", ru, &[why.text(ru)]),
                None => "No lap to export".tr(ru).to_string(),
            },
            Self::TooLong => "Too many laps for one MoTeC log".tr(ru).to_string(),
            Self::Io(error) => tr_fmt(
                "Could not write the MoTeC log: {0}",
                ru,
                &[&error.to_string()],
            ),
        }
    }
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text(false))
    }
}

impl std::error::Error for ExportError {}

impl From<std::io::Error> for ExportError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// A log ready to be written.
#[derive(Debug)]
pub struct Log {
    pub ld: Vec<u8>,
    pub ldx: String,
    /// The numbers of the laps in it, as [`LapData::lap_number`] counts.
    pub laps: Vec<i32>,
    pub skipped: Vec<(i32, Skip)>,
    /// Channels that were zero throughout, by the name they would have had.
    pub left_out: Vec<String>,
    /// The rate of the driver's inputs, in Hz.
    pub rate_hz: u16,
}

/// A log written to disk.
#[derive(Debug, Clone)]
pub struct Exported {
    /// The `.ld`; the `.ldx` is beside it under the same name.
    pub path: PathBuf,
    pub laps: Vec<i32>,
    pub skipped: Vec<(i32, Skip)>,
    pub left_out: Vec<String>,
    pub rate_hz: u16,
}

impl Exported {
    /// What was written, for a status line.
    pub fn text(&self, ru: bool) -> String {
        let mut text = tr_fmt(
            "MoTeC log: {0} laps, {1}",
            ru,
            &[
                &self.laps.len().to_string(),
                &self.path.display().to_string(),
            ],
        );
        if !self.skipped.is_empty() {
            let count = self.skipped.len().to_string();
            let _ = write!(text, " ({})", tr_fmt("laps left out: {0}", ru, &[&count]));
        }
        text
    }
}

/// The laps that belong in one log with the selected one: the same car and
/// track, and driven here or loaded from a file as it was.
pub fn session_of(laps: &[LapData], selected: usize) -> Vec<&LapData> {
    let Some(of) = laps.get(selected) else {
        return Vec::new();
    };
    laps.iter()
        .filter(|lap| {
            lap.car_model == of.car_model
                && lap.track_name == of.track_name
                && lap.from_file == of.from_file
        })
        .collect()
}

/// Write these laps as one log in `folder`, under a name of its own.
pub fn save(laps: &[&LapData], details: &Details, folder: &Path) -> Result<Exported, ExportError> {
    let Some(first) = laps.first() else {
        return Err(ExportError::NoLaps(Vec::new()));
    };
    let name = format!(
        "{}_{}_{}.ld",
        crate::laps::safe(&first.car_model),
        crate::laps::safe(&first.track_name),
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
    );
    export(laps, details, &folder.join(name))
}

/// Write these laps as one log at `path`, and its `.ldx` beside it.
pub fn export(laps: &[&LapData], details: &Details, path: &Path) -> Result<Exported, ExportError> {
    let log = build(laps, details)?;
    let is_ld = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ld"));
    let path = match is_ld {
        true => path.to_path_buf(),
        false => {
            let mut name = path.as_os_str().to_os_string();
            name.push(".ld");
            PathBuf::from(name)
        }
    };
    // The laps first: a log without them opens as one long lap, and looks
    // like a finished export.
    crate::atomic_file::write_atomic(&path.with_extension("ldx"), log.ldx.as_bytes())?;
    crate::atomic_file::write_atomic(&path, &log.ld)?;
    Ok(Exported {
        path,
        laps: log.laps,
        skipped: log.skipped,
        left_out: log.left_out,
        rate_hz: log.rate_hz,
    })
}

// ---- The channels.

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// On the line between two samples.
    Smooth,
    /// A count: what it was until it is something else.
    Whole,
}

struct Channel {
    name: String,
    unit: &'static str,
    kind: Kind,
    slow: bool,
    /// Out of [`Detail`], which an older lap has none of.
    detail: bool,
    index: usize,
    of: fn(&TelemetryPoint, usize) -> f32,
}

/// Everything a lap's trace carries, by the names MoTeC's own logs use where
/// one is known. Signs are this program's: braking and left are negative.
fn channels() -> Vec<Channel> {
    let mut all = Vec::new();
    let mut add = |name: &str, unit, kind, of| {
        all.push(Channel {
            name: name.to_string(),
            unit,
            kind,
            slow: false,
            detail: false,
            index: 0,
            of,
        });
    };
    add("Ground Speed", "km/h", Kind::Smooth, |p, _| p.speed);
    add("Engine RPM", "rpm", Kind::Smooth, |p, _| p.rpms as f32);
    add("Gear", "", Kind::Whole, |p, _| p.gear as f32);
    add("Throttle Pos", "%", Kind::Smooth, |p, _| p.gas * 100.0);
    add("Brake Pos", "%", Kind::Smooth, |p, _| p.brake * 100.0);
    // No unit: some games publish an angle and some a share of the lock.
    add("Steering", "", Kind::Smooth, |p, _| p.steer);
    add("G Force Lat", "G", Kind::Smooth, |p, _| p.lat_g);
    add("G Force Long", "G", Kind::Smooth, |p, _| p.lon_g);
    add("Slip Average", "", Kind::Smooth, |p, _| p.slip_avg);
    add("Car Coord X", "m", Kind::Smooth, |p, _| p.x);
    add("Car Coord Y", "m", Kind::Smooth, |p, _| p.y);

    let mut detail = |name: String, unit, slow, index, of| {
        all.push(Channel {
            name,
            unit,
            kind: Kind::Smooth,
            slow,
            detail: true,
            index,
            of,
        });
    };
    type Of = fn(&TelemetryPoint, usize) -> f32;
    let single: [(&str, &str, bool, Of); 10] = [
        ("G Force Vert", "G", false, |p, _| p.detail.vertical_g),
        ("Clutch Pos", "%", false, |p, _| p.detail.clutch * 100.0),
        ("Steering Force", "%", false, |p, _| {
            p.detail.force_feedback * 100.0
        }),
        ("TC Active", "", false, |p, _| p.detail.tc_in_action),
        ("ABS Active", "", false, |p, _| p.detail.abs_in_action),
        ("Wheels Off Track", "", false, |p, _| {
            f32::from(p.detail.tyres_off)
        }),
        ("Fuel Level", "l", true, |p, _| p.detail.fuel_litres),
        ("Brake Bias", "%", true, |p, _| p.detail.brake_bias * 100.0),
        ("Air Temp", "C", true, |p, _| p.detail.air_temp_c),
        ("Track Temp", "C", true, |p, _| p.detail.road_temp_c),
    ];
    for (name, unit, slow, of) in single {
        detail(name.to_string(), unit, slow, 0, of);
    }
    for (index, end) in ["F", "R"].into_iter().enumerate() {
        detail(format!("Ride Height {end}"), "mm", false, index, |p, i| {
            p.detail.ride_height_m[i] * 1000.0
        });
    }
    let corner: [(&str, &str, bool, Of); 12] = [
        ("Susp Pos", "mm", false, |p, i| {
            p.detail.suspension_travel[i] * 1000.0
        }),
        ("Wheel Load", "", false, |p, i| p.detail.wheel_load[i]),
        ("Wheel Slip", "", false, |p, i| p.detail.wheel_slip[i]),
        ("Camber", "deg", false, |p, i| {
            p.detail.camber_rad[i].to_degrees()
        }),
        ("Tyre Temp Core", "C", true, |p, i| {
            p.detail.tyre_core_temp_c[i]
        }),
        ("Tyre Temp Inner", "C", true, |p, i| {
            p.detail.tyre_temp_inner_c[i]
        }),
        ("Tyre Temp Centre", "C", true, |p, i| {
            p.detail.tyre_temp_middle_c[i]
        }),
        ("Tyre Temp Outer", "C", true, |p, i| {
            p.detail.tyre_temp_outer_c[i]
        }),
        ("Tyre Pres", "psi", true, |p, i| {
            p.detail.tyre_pressure_psi[i]
        }),
        ("Tyre Tread", "%", true, |p, i| p.detail.tyre_wear[i]),
        ("Brake Temp", "C", true, |p, i| p.detail.brake_temp_c[i]),
        ("Brake Pad", "mm", true, |p, i| p.detail.brake_pad_mm[i]),
    ];
    for (name, unit, slow, of) in corner {
        for (index, wheel) in ["FL", "FR", "RL", "RR"].into_iter().enumerate() {
            detail(format!("{name} {wheel}"), unit, slow, index, of);
        }
    }
    all
}

// ---- The laps.

struct Sample<'a> {
    time_ms: i32,
    /// Round the lap, 0..1, with the line's two sides told apart.
    position: f32,
    point: &'a TelemetryPoint,
}

struct Lap<'a> {
    number: i32,
    starts_ms: u64,
    length_ms: u64,
    track_length_m: f32,
    samples: Vec<Sample<'a>>,
}

/// A lap's samples by time, or why there is nothing to resample.
fn samples_of(lap: &LapData) -> Result<Vec<Sample<'_>>, Skip> {
    if lap.lap_time_ms <= 0 {
        return Err(Skip::NoTime);
    }
    let share = |point: &TelemetryPoint| point.time_ms as f32 / lap.lap_time_ms as f32;
    let mut samples: Vec<Sample<'_>> = lap
        .telemetry_trace
        .iter()
        .filter(|point| (0..=lap.lap_time_ms).contains(&point.time_ms))
        .filter(|point| is_finite(point))
        .map(|point| Sample {
            time_ms: point.time_ms,
            // The clock and the position are not reset in the same instant,
            // so a lap can begin at 0.999 and end at 0.001.
            position: match point.distance {
                early if early > 0.9 && share(point) < 0.1 => 0.0,
                late if late < 0.1 && share(point) > 0.9 => 1.0,
                position => position.clamp(0.0, 1.0),
            },
            point,
        })
        .collect();
    // The trace is kept in the order of distance.
    samples.sort_by_key(|sample| sample.time_ms);
    samples.dedup_by_key(|sample| sample.time_ms);

    let (Some(first), Some(last)) = (samples.first(), samples.last()) else {
        return Err(Skip::NoTrace);
    };
    let whole = first.time_ms <= LONGEST_HOLE_MS
        && lap.lap_time_ms - last.time_ms <= LONGEST_HOLE_MS
        && samples
            .windows(2)
            .all(|pair| pair[1].time_ms - pair[0].time_ms <= LONGEST_HOLE_MS);
    if whole { Ok(samples) } else { Err(Skip::Hole) }
}

/// A lap file is somebody's text, and `1e39` in it is an infinity in an `f32`.
fn is_finite(point: &TelemetryPoint) -> bool {
    let p = point;
    let numbers = [
        p.distance, p.speed, p.gas, p.brake, p.steer, p.lat_g, p.lon_g, p.slip_avg, p.x, p.y,
    ];
    let Detail {
        measured: _,
        tyres_off: _,
        tyre_core_temp_c,
        tyre_temp_inner_c,
        tyre_temp_middle_c,
        tyre_temp_outer_c,
        tyre_pressure_psi,
        tyre_wear,
        brake_temp_c,
        brake_pad_mm,
        wheel_load,
        wheel_slip,
        wheel_turning,
        suspension_travel,
        camber_rad,
        ride_height_m,
        vertical_g,
        clutch,
        fuel_litres,
        brake_bias,
        tc_in_action,
        abs_in_action,
        force_feedback,
        air_temp_c,
        road_temp_c,
    } = p.detail;
    let corners = [
        tyre_core_temp_c,
        tyre_temp_inner_c,
        tyre_temp_middle_c,
        tyre_temp_outer_c,
        tyre_pressure_psi,
        tyre_wear,
        brake_temp_c,
        brake_pad_mm,
        wheel_load,
        wheel_slip,
        suspension_travel,
        camber_rad,
    ];
    numbers
        .iter()
        .chain(corners.iter().flatten())
        .chain(wheel_turning.iter().flatten())
        .chain(&ride_height_m)
        .chain(&[
            vertical_g,
            clutch,
            fuel_litres,
            brake_bias,
            tc_in_action,
            abs_in_action,
            force_feedback,
            air_temp_c,
            road_temp_c,
        ])
        .all(|number| number.is_finite())
}

/// The first rate not below what the laps were sampled at.
fn rate_of(laps: &[Lap<'_>]) -> u16 {
    let mut steps: Vec<i32> = laps
        .iter()
        .flat_map(|lap| lap.samples.windows(2))
        .map(|pair| pair[1].time_ms - pair[0].time_ms)
        .collect();
    steps.sort_unstable();
    let fastest = RATES[RATES.len() - 1];
    let Some(&step) = steps.get(steps.len() / 2) else {
        return RATES[0];
    };
    // A twentieth of slack: 50 ms is 20 Hz, and so is 49.
    let own = 1000.0 / step.max(1) as f32 * 0.95;
    RATES
        .into_iter()
        .find(|&rate| f32::from(rate) >= own)
        .unwrap_or(fastest)
}

/// How many samples a channel has over the whole log.
fn count_of(length_ms: u64, rate: u16) -> u64 {
    (length_ms * u64::from(rate)).div_ceil(1000)
}

/// One value per tick over the whole log, out of the two samples around it.
/// Where there is a sample on one side only, that one is held.
fn resample(
    laps: &[Lap<'_>],
    length_ms: u64,
    rate: u16,
    kind: Kind,
    of: impl Fn(&Lap<'_>, &Sample<'_>) -> f32,
) -> Vec<f32> {
    let mut out = Vec::with_capacity(count_of(length_ms, rate) as usize);
    let (mut at, mut next) = (0, 0);
    for tick in 0..count_of(length_ms, rate) {
        let now_ms = tick as f64 * 1000.0 / f64::from(rate);
        while at + 1 < laps.len() && now_ms >= laps[at + 1].starts_ms as f64 {
            (at, next) = (at + 1, 0);
        }
        let lap = &laps[at];
        let into_ms = now_ms - lap.starts_ms as f64;
        while next < lap.samples.len() && f64::from(lap.samples[next].time_ms) <= into_ms {
            next += 1;
        }
        // `next` is the first sample after this tick.
        let after = lap.samples.get(next);
        let before = next.checked_sub(1).and_then(|n| lap.samples.get(n));
        out.push(match (before, after) {
            (Some(before), Some(after)) => {
                let (a, b) = (of(lap, before), of(lap, after));
                match kind {
                    Kind::Whole => a,
                    Kind::Smooth => {
                        let span = f64::from(after.time_ms - before.time_ms);
                        let share = (into_ms - f64::from(before.time_ms)) / span;
                        (f64::from(a) + (f64::from(b) - f64::from(a)) * share) as f32
                    }
                }
            }
            (Some(only), None) | (None, Some(only)) => of(lap, only),
            (None, None) => 0.0,
        });
    }
    out
}

// ---- The file.

/// Where each block is. The event, venue and vehicle are where MoTeC's own
/// sample log has them: closer together, a reader that takes their addresses
/// as four bytes and not two would read into the next block's text.
const EVENT: usize = 0x06E2;
const VENUE: usize = 0x1336;
const VEHICLE: usize = 0x1F54;
const CHANNELS: usize = 0x3448;
const CHANNEL_SIZE: usize = 124;

struct Stored {
    name: String,
    unit: &'static str,
    rate: u16,
    kind: Kind,
    values: Vec<f32>,
}

impl Stored {
    fn width(kind: Kind) -> usize {
        match kind {
            Kind::Smooth => 4,
            Kind::Whole => 2,
        }
    }
}

/// Everything but the writing. What a front end wants is [`save`].
pub fn build(laps: &[&LapData], details: &Details) -> Result<Log, ExportError> {
    let mut whole: Vec<Lap<'_>> = Vec::new();
    let mut skipped = Vec::new();
    let mut end_ms = MARGIN_MS;
    let first = laps.first();
    for lap in laps {
        let same = first.is_some_and(|first| {
            first.car_model == lap.car_model && first.track_name == lap.track_name
        });
        let samples = if same {
            samples_of(lap)
        } else {
            Err(Skip::Other)
        };
        match samples {
            Ok(samples) => {
                let length_ms = u64::from(lap.lap_time_ms.unsigned_abs());
                whole.push(Lap {
                    number: lap.lap_number,
                    starts_ms: end_ms,
                    length_ms,
                    track_length_m: lap.track_length_m,
                    samples,
                });
                end_ms += length_ms;
            }
            Err(why) => skipped.push((lap.lap_number, why)),
        }
    }
    let (Some(first), false) = (first, whole.is_empty()) else {
        return Err(ExportError::NoLaps(skipped));
    };

    let length_ms = end_ms + MARGIN_MS;
    let rate = rate_of(&whole);
    let detailed = whole
        .iter()
        .flat_map(|lap| &lap.samples)
        .all(|sample| sample.point.detail.measured);
    let (present, absent): (Vec<_>, Vec<_>) = channels().into_iter().partition(|channel| {
        (detailed || !channel.detail)
            && whole
                .iter()
                .flat_map(|lap| &lap.samples)
                .any(|sample| (channel.of)(sample.point, channel.index) != 0.0)
    });

    let rate_for = |channel: &Channel| if channel.slow { SLOW.min(rate) } else { rate };
    // Three more below, of four bytes at most, before anything is allocated.
    let bytes: u64 = present
        .iter()
        .map(|c| count_of(length_ms, rate_for(c)) * Stored::width(c.kind) as u64)
        .sum::<u64>()
        + 3 * 4 * count_of(length_ms, rate);
    if bytes > LARGEST_LOG {
        return Err(ExportError::TooLong);
    }

    let mut stored = vec![Stored {
        name: "Lap Number".into(),
        unit: "",
        rate,
        kind: Kind::Whole,
        values: lap_numbers(&whole, length_ms, end_ms, rate),
    }];
    stored.push(Stored {
        name: "Lap Position".into(),
        unit: "%",
        rate,
        kind: Kind::Smooth,
        values: resample(&whole, length_ms, rate, Kind::Smooth, |_, sample| {
            sample.position * 100.0
        }),
    });
    if whole
        .iter()
        .all(|lap| lap.track_length_m.is_finite() && lap.track_length_m > 0.0)
    {
        stored.push(Stored {
            name: "Lap Distance".into(),
            unit: "m",
            rate,
            kind: Kind::Smooth,
            values: resample(&whole, length_ms, rate, Kind::Smooth, |lap, sample| {
                sample.position * lap.track_length_m
            }),
        });
    }
    stored.extend(present.iter().map(|channel| Stored {
        name: channel.name.clone(),
        unit: channel.unit,
        rate: rate_for(channel),
        kind: channel.kind,
        values: resample(
            &whole,
            length_ms,
            rate_for(channel),
            channel.kind,
            |_, sample| (channel.of)(sample.point, channel.index),
        ),
    }));

    let about = About::of(first, details);
    Ok(Log {
        ld: ld_of(&about, &stored),
        ldx: ldx_of(&about, &whole, end_ms),
        laps: whole.iter().map(|lap| lap.number).collect(),
        skipped,
        left_out: absent.into_iter().map(|channel| channel.name).collect(),
        rate_hz: rate,
    })
}

/// The lap's number as the screens count it, and zero in the two margins.
fn lap_numbers(laps: &[Lap<'_>], length_ms: u64, end_ms: u64, rate: u16) -> Vec<f32> {
    let mut at = 0;
    (0..count_of(length_ms, rate))
        .map(|tick| {
            let now_ms = tick * 1000 / u64::from(rate);
            while at + 1 < laps.len() && now_ms >= laps[at + 1].starts_ms {
                at += 1;
            }
            match (laps[at].starts_ms..end_ms).contains(&now_ms) {
                true => laps[at].number.saturating_add(1) as f32,
                false => 0.0,
            }
        })
        .collect()
}

/// Who, what, where and when, as both files say it.
struct About<'a> {
    driver: &'a str,
    event: &'a str,
    car: &'a str,
    track: &'a str,
    /// `dd/mm/yyyy` and `hh:mm:ss`, or empty when the lap does not say.
    date: String,
    time: String,
}

const COMMENT: &str = "Pro Engineer: laps laid end to end, first and last second held";

impl<'a> About<'a> {
    fn of(lap: &'a LapData, details: &'a Details) -> Self {
        // A lap is stamped when it ends; a log is dated when it starts.
        let started = chrono::NaiveDateTime::parse_from_str(
            &format!("{} {}", lap.save_date, lap.timestamp),
            "%Y-%m-%d %H:%M:%S",
        )
        .ok()
        .and_then(|ended| {
            ended.checked_sub_signed(chrono::Duration::milliseconds(lap.lap_time_ms.into()))
        });
        let said = |how: &str| {
            started
                .map(|started| started.format(how).to_string())
                .unwrap_or_default()
        };
        Self {
            driver: details.driver.trim(),
            event: details.event.trim(),
            car: &lap.car_model,
            track: &lap.track_name,
            date: said("%d/%m/%Y"),
            time: said("%H:%M:%S"),
        }
    }
}

fn put(file: &mut [u8], at: usize, bytes: &[u8]) {
    file[at..at + bytes.len()].copy_from_slice(bytes);
}

fn put_u16(file: &mut [u8], at: usize, value: u16) {
    put(file, at, &value.to_le_bytes());
}

fn put_u32(file: &mut [u8], at: usize, value: usize) {
    // Under `LARGEST_LOG`, which is checked before any of this.
    put(file, at, &(value as u32).to_le_bytes());
}

/// A fixed field, one byte a character, always ended by a zero.
fn put_text(file: &mut [u8], at: usize, room: usize, text: &str) {
    for (n, character) in text.chars().take(room - 1).enumerate() {
        file[at + n] = u8::try_from(u32::from(character)).unwrap_or(b'?');
    }
}

fn ld_of(about: &About<'_>, channels: &[Stored]) -> Vec<u8> {
    let data = CHANNELS + channels.len() * CHANNEL_SIZE;
    let total: usize = channels
        .iter()
        .map(|channel| channel.values.len() * Stored::width(channel.kind))
        .sum();
    let mut file = Vec::with_capacity(data + total);
    file.resize(data, 0);

    put_u32(&mut file, 0, 0x40);
    put_u32(&mut file, 8, CHANNELS);
    put_u32(&mut file, 12, data);
    put_u32(&mut file, 36, EVENT);
    // What MoTeC's sample log has here, whose meaning nobody has published;
    // both MIT writers repeat it. The logger named is an ADL, as it is there.
    put_u16(&mut file, 66, 0x4240);
    put_u16(&mut file, 68, 0x000F);
    put_u32(&mut file, 70, 12_007);
    put_text(&mut file, 74, 8, "ADL");
    put_u16(&mut file, 82, 420);
    put_u16(&mut file, 84, 0x0080);
    put_u32(&mut file, 86, channels.len());
    put_u32(&mut file, 90, 0x0001_0064);
    put_text(&mut file, 94, 16, &about.date);
    put_text(&mut file, 126, 16, &about.time);
    put_text(&mut file, 158, 64, about.driver);
    put_text(&mut file, 222, 64, about.car);
    put_text(&mut file, 350, 64, about.track);
    // The number at 1502 stays zero. Other writers put there what is said to
    // mark a log made with MoTeC's paid "Pro Logging"; this one was not.
    put_text(&mut file, 1572, 64, COMMENT);

    put_text(&mut file, EVENT, 64, about.event);
    put_text(&mut file, EVENT + 128, 1024, COMMENT);
    put_u32(&mut file, EVENT + 1152, VENUE);
    put_text(&mut file, VENUE, 64, about.track);
    put_u32(&mut file, VENUE + 1098, VEHICLE);
    put_text(&mut file, VEHICLE, 64, about.car);

    let mut values_at = data;
    for (n, channel) in channels.iter().enumerate() {
        let at = CHANNELS + n * CHANNEL_SIZE;
        let width = Stored::width(channel.kind);
        if n > 0 {
            put_u32(&mut file, at, at - CHANNEL_SIZE);
        }
        if n + 1 < channels.len() {
            put_u32(&mut file, at + 4, at + CHANNEL_SIZE);
        }
        put_u32(&mut file, at + 8, values_at);
        put_u32(&mut file, at + 12, channel.values.len());
        put_u16(&mut file, at + 16, 4);
        put_u16(&mut file, at + 18, if width == 4 { 7 } else { 3 });
        put_u16(&mut file, at + 20, width as u16);
        put_u16(&mut file, at + 22, channel.rate);
        // Offset, multiplier, scale, decimal places: the value as it is.
        put_u16(&mut file, at + 26, 1);
        put_u16(&mut file, at + 28, 1);
        put_text(&mut file, at + 32, 32, &channel.name);
        put_text(&mut file, at + 64, 8, &channel.name);
        put_text(&mut file, at + 72, 12, channel.unit);
        values_at += channel.values.len() * width;
    }
    for channel in channels {
        for value in &channel.values {
            match channel.kind {
                Kind::Smooth => file.extend_from_slice(&value.to_le_bytes()),
                Kind::Whole => file.extend_from_slice(&(*value as i16).to_le_bytes()),
            }
        }
    }
    file
}

/// Text for an attribute. Anything past ASCII is written as its number,
/// because the file names no encoding and i2 calls it Windows' own.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            ' '..='~' => out.push(character),
            // XML has no way to write these at all.
            control if control.is_control() => out.push(' '),
            other => {
                let _ = write!(out, "&#{};", u32::from(other));
            }
        }
    }
    out
}

/// `1.23456000000000000e+08`, as C writes it and i2 does.
fn as_c_writes(value: f64) -> String {
    let text = format!("{value:.17e}");
    match text.split_once('e') {
        Some((digits, power)) => {
            let power: i32 = power.parse().unwrap_or_default();
            let sign = if power < 0 { '-' } else { '+' };
            format!("{digits}e{sign}{:02}", power.abs())
        }
        None => text,
    }
}

fn ldx_of(about: &About<'_>, laps: &[Lap<'_>], end_ms: u64) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\"?>\n\
         <LDXFile Locale=\"English_United States.1252\" DefaultLocale=\"C\" Version=\"1.6\">\n \
         <Layers>\n  <Layer>\n   <MarkerBlock>\n    \
         <MarkerGroup Name=\"Beacons\" Index=\"3\">\n",
    );
    // The line, each time it was crossed, in microseconds from the start.
    let crossings: Vec<u64> = laps
        .iter()
        .map(|lap| lap.starts_ms)
        .chain([end_ms])
        .collect();
    for (n, crossed_ms) in crossings.iter().enumerate() {
        let _ = writeln!(
            out,
            "     <Marker Version=\"100\" ClassName=\"BCN\" Name=\"Manual.{}\" Flags=\"77\" Time=\"{}\"/>",
            n + 1,
            as_c_writes(*crossed_ms as f64 * 1000.0),
        );
    }
    out.push_str("    </MarkerGroup>\n   </MarkerBlock>\n  </Layer>\n  <Details>\n");
    let mut detail = |kind: &str, id: &str, value: &str| {
        if !value.is_empty() {
            let _ = writeln!(out, "   <{kind} Id=\"{id}\" Value=\"{}\"/>", escaped(value));
        }
    };
    detail("String", "Event", about.event);
    detail("String", "Venue", about.track);
    detail("String", "Driver", about.driver);
    detail("String", "Vehicle Id", about.car);
    detail("String", "Short Comment", COMMENT);
    detail("DateTime", "Log Date", &about.date);
    detail("DateTime", "Log Time", &about.time);
    // Counted with the second before the first line as a lap, as i2 does.
    detail("String", "Total Laps", &(laps.len() + 2).to_string());
    if let Some((n, fastest)) = laps.iter().enumerate().min_by_key(|(_, lap)| lap.length_ms) {
        let ms = fastest.length_ms;
        detail(
            "String",
            "Fastest Time",
            &format!("{}:{:02}.{:03}", ms / 60_000, ms % 60_000 / 1000, ms % 1000),
        );
        detail("String", "Fastest Lap", &(n + 2).to_string());
    }
    out.push_str("  </Details>\n </Layers>\n</LDXFile>\n");
    out
}

#[cfg(test)]
mod tests;
