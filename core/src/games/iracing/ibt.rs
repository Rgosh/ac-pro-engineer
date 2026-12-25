//! iRacing's own recordings, `.ibt`, read into the core's laps.
//!
//! The sim writes one while telemetry is switched on (Alt+L in the car), and a
//! recording needs neither the game nor its anti-cheat to be read — so this is
//! the way in where the live game cannot run at all.
//!
//! # The format
//!
//! The live mapping's header with one row buffer instead of four, a 32-byte
//! disk sub-header, then the variable table, the session text, and one row of
//! values after another to the end of the file. What reads a live page here
//! reads a recording: [`Table`], [`SessionInfo`] and [`reading_of`] are shared,
//! so a recorded lap has the signs and units of a live one.
//!
//! Sources, read as documentation:
//! - `irsdk_header` and `irsdk_varBuf` as the `pitwall` crate quotes them:
//!   <https://docs.rs/crate/pitwall/0.1.0/source/src/schema/header.rs>
//! - the disk sub-header's fields and the four structures' sizes:
//!   <https://pkg.go.dev/github.com/teamjorge/ibt/headers>
//! - what each variable is, its unit, and which are "disk only":
//!   <https://sajax.github.io/irsdkdocs/> and
//!   <https://github.com/mpapenbr/goirsdk/blob/v0.6.0/variables.md>
//!
//! Two real recordings have been through it: a GT4 race against AI cars at the
//! Red Bull Ring (build 2023.04.05.02) and a Formula 4 test at Bathurst (build
//! 2026.02.02.02). Seven laps, each time to the sim's own millisecond where
//! it gave one for the same stretch, and every bend the way the road goes.
//! The tests build their files from the descriptions above.
//!
//! # What makes a lap
//!
//! The line crossed twice, on track, with no hole in the time or the position
//! between. Anything else is left out with its [`Reason`]. The sim's `Lap`
//! counter is not used for the split: it is documented to run one ahead for
//! about a second at a race start.

pub mod follow;

use super::line::Line;
use super::reading::reading_of;
use super::session::{self, SessionInfo};
use super::variables::{MOST_VARS, Row, Table, header, var};
use crate::analyzer::{LapData, TelemetryAnalyzer};
use crate::games::page::{f64_at, i32_at};
use crate::games::reading::{COORD_X, COORD_Y, COORD_Z};
use crate::games::{Capabilities, Car, Reading, Session};
use crate::i18n::{Translate, tr_fmt};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// `irsdk_diskSubHeader`, straight after the header.
mod disk {
    pub const START_DATE: usize = super::HEADER;
    pub const START_TIME: usize = START_DATE + 8;
    pub const RECORDS: usize = START_DATE + 28;
    pub const SIZE: usize = 32;
}

const HEADER: usize = 112;
const TICK_RATE: usize = 8;

/// Bounds on what a header may ask for. A row is a few kilobytes and the
/// session text half a megabyte at the most the live mapping has room for.
const LONGEST_ROW: usize = 1024 * 1024;
const LONGEST_SESSION: usize = 4 * 1024 * 1024;
const FASTEST_TICK: i32 = 1000;
const LONGEST_NAME: usize = 256;

/// Half an hour at the sim's sixty a second, and what bounds the memory: only
/// the lap being read and the one before it are held as samples.
const MOST_SAMPLES_IN_A_LAP: usize = 60 * 60 * 30;
const MOST_LAPS: usize = 2000;
const MOST_DROPPED: usize = 1000;

/// The live path's own floor for a lap.
const SHORTEST_LAP_MS: i32 = 10_000;
/// Past this between two samples the sim was not recording.
const LONGEST_HOLE_S: f64 = 0.5;
/// Past this share of a lap between two samples the car was put somewhere.
const LONGEST_JUMP: f32 = 0.05;
/// The sim publishes a lap's time a moment after the line.
const WAIT_FOR_TIME_S: f64 = 5.0;
/// How far the sim's time may be from the one measured here and still be this
/// lap's. The measurement is between two samples a sixtieth apart.
const SAME_LAP_MS: i32 = 100;

/// Behind a car closer than this a driver loses downforce and follows
/// somebody else's braking points...
pub const CLOSE_S: f32 = 1.0;
/// ...and this share of a lap of it is worth a word, in percent.
const WORTH_SAYING: usize = 20;

const EARTH_RADIUS_M: f64 = 6_371_008.8;

/// Every variable the program reads out of a row.
const WANTED: &[&str] = &[
    "SessionTime",
    "SessionNum",
    "IsOnTrack",
    "LapDistPct",
    "LapCompleted",
    "LapLastLapTime",
    "Speed",
    "RPM",
    "Gear",
    "Throttle",
    "Brake",
    "Clutch",
    "SteeringWheelAngle",
    "SteeringWheelAngleMax",
    "LatAccel",
    "LongAccel",
    "VertAccel",
    "FuelLevel",
    "Lat",
    "Lon",
    "LFshockDefl",
    "RFshockDefl",
    "LRshockDefl",
    "RRshockDefl",
    "LFrideHeight",
    "RFrideHeight",
    "LRrideHeight",
    "RRrideHeight",
    "AirTemp",
    "TrackTempCrew",
    "BrakeABSactive",
    "dcBrakeBias",
    "SteeringWheelPctTorque",
    "PlayerTrackSurface",
    "LFspeed",
    "LFpressure",
    "LFtempL",
    "YawRate",
];

/// Without these there is no lap to draw.
const REQUIRED: [&str; 2] = ["LapDistPct", "Speed"];

#[derive(Debug)]
pub enum IbtError {
    Io(std::io::Error),
    /// The header says something no recording says.
    NotARecording,
    /// A variable no lap can be built without.
    Missing(&'static str),
}

impl IbtError {
    pub fn text(&self, ru: bool) -> String {
        match self {
            Self::Io(error) => tr_fmt(
                "Could not read the recording: {0}",
                ru,
                &[&error.to_string()],
            ),
            Self::NotARecording => "This is not an iRacing recording, or it is damaged"
                .tr(ru)
                .to_string(),
            Self::Missing(name) => {
                tr_fmt("The recording has no {0}, so it has no laps", ru, &[name])
            }
        }
    }
}

impl std::fmt::Display for IbtError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text(false))
    }
}

impl std::error::Error for IbtError {}

impl From<std::io::Error> for IbtError {
    fn from(error: std::io::Error) -> Self {
        // A file that ends inside its own header is a damaged file, not a
        // disk that failed.
        match error.kind() {
            std::io::ErrorKind::UnexpectedEof => Self::NotARecording,
            _ => Self::Io(error),
        }
    }
}

/// Why a stretch of a recording is not a lap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    StartedMidLap,
    EndedMidLap,
    LeftTheCar,
    Hole,
    Moved,
    TooShort,
    TooLong,
}

impl Reason {
    pub fn text(self, ru: bool) -> &'static str {
        match self {
            Self::StartedMidLap => "the recording starts in the middle of it",
            Self::EndedMidLap => "the recording ends before the line",
            Self::LeftTheCar => "the car was left during it",
            Self::Hole => "part of it was not recorded",
            Self::Moved => "the car was moved, or went back over the line",
            Self::TooShort => "under ten seconds",
            Self::TooLong => "too long to be a lap",
        }
        .tr(ru)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedLap {
    /// The lap's number as [`LapData::lap_number`] counts, where it is known.
    pub number: Option<i32>,
    pub reason: Reason,
}

/// A recording, as laps.
#[derive(Debug)]
pub struct Recording {
    pub car: String,
    pub track: String,
    pub track_config: String,
    pub driver: String,
    pub tick_rate: i32,
    /// Rows read.
    pub samples: u64,
    pub laps: Vec<LapData>,
    pub dropped: Vec<DroppedLap>,
    /// The numbers of the laps the sim gave no time for; theirs is measured
    /// here, between the two crossings of the line.
    pub timed_here: Vec<i32>,
    /// Of those, the ones the sim did give a time for, but another: it counts
    /// a race's first lap from the lights, and the line is some way on.
    pub said_otherwise: Vec<(i32, i32)>,
    /// Laps driven behind somebody, with how much of each, in percent: another
    /// car less than [`CLOSE_S`] up the road. Only the newer builds record how
    /// far away it is.
    pub in_traffic: Vec<(i32, i32)>,
    /// Percent of the tread left where each tyre is worn most, at the last
    /// time the sim measured it — it does so when the car stops at its pit —
    /// and how many times the line was crossed since the time before.
    pub tread_left: Option<([f32; 4], i32)>,
    /// What this car and this build measured. A number whose flag is off here
    /// is a zero on the lap because nobody measured it.
    pub capabilities: Capabilities,
    /// The variables this recording does not have, by the sim's names. What
    /// is read from them is a zero on the laps and **not a measurement**.
    pub missing: Vec<&'static str>,
    /// The file ends before the number of rows it says it has, or had more
    /// laps than this keeps.
    pub cut_short: bool,
}

impl Recording {
    /// What was found, a line to a lap, for a terminal or a message box.
    pub fn summary(&self, ru: bool) -> String {
        let mut lines = vec![format!(
            "{} · {} · {}",
            self.car,
            format!("{} {}", self.track, self.track_config).trim_end(),
            self.driver
        )];
        let number = |lap: Option<i32>| lap.map_or("?".to_string(), |n| (n + 1).to_string());
        for lap in &self.laps {
            let mut line = format!(
                "{} {}: {}",
                "lap".tr(ru),
                number(Some(lap.lap_number)),
                crate::consistency::lap_time(lap.lap_time_ms)
            );
            let said = self
                .said_otherwise
                .iter()
                .find(|(number, _)| *number == lap.lap_number);
            if let Some((_, said)) = said {
                let said = crate::consistency::lap_time(*said);
                let why = tr_fmt("from line to line; the sim counts {0}", ru, &[&said]);
                line.push_str(&format!(" ({why})"));
            } else if self.timed_here.contains(&lap.lap_number) {
                line.push_str(&format!(" ({})", "measured, the sim gave no time".tr(ru)));
            }
            let behind = |(number, _): &&(i32, i32)| *number == lap.lap_number;
            if let Some((_, share)) = self.in_traffic.iter().find(behind) {
                let share = share.to_string();
                line.push_str(&format!(
                    " · {}",
                    tr_fmt("{0} % of it close behind another car", ru, &[&share])
                ));
            }
            lines.push(line);
        }
        for lap in &self.dropped {
            lines.push(format!(
                "{} {}: {} — {}",
                "lap".tr(ru),
                number(lap.number),
                "left out".tr(ru),
                lap.reason.text(ru)
            ));
        }
        if let Some((left, laps)) = self.tread_left {
            let [a, b, c, d] = left.map(|part| format!("{part:.0}"));
            lines.push(tr_fmt(
                "Tread left at the stop, after {0} times round: front {1} and {2} %, rear {3} and {4} %",
                ru,
                &[&laps.to_string(), &a, &b, &c, &d],
            ));
        }
        if !self.missing.is_empty() {
            lines.push(tr_fmt("Not measured: {0}", ru, &[&self.missing.join(", ")]));
        }
        if self.cut_short {
            lines.push("The recording is not whole".tr(ru).to_string());
        }
        lines.join("\n")
    }
}

/// Where the sim writes its recordings, the likeliest first: the documents of
/// the game's own Windows under Proton, and this computer's.
///
/// The last is there to say where to put one from another machine, whether or
/// not the folder exists yet.
pub fn folders() -> Vec<PathBuf> {
    #[cfg(not(target_os = "windows"))]
    let proton = crate::steam::proton_documents_dir(&super::APP_ID.to_string());
    #[cfg(target_os = "windows")]
    let proton = None;
    [proton, crate::steam::host_documents_dir()]
        .into_iter()
        .flatten()
        .map(|documents| documents.join("iRacing").join("telemetry"))
        .collect()
}

/// The recordings in these folders with when each was written, newest first
/// and no more than `most`.
pub fn recordings(folders: &[PathBuf], most: usize) -> Vec<(PathBuf, std::time::SystemTime)> {
    let is_one = |path: &Path| {
        path.extension()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("ibt"))
    };
    let mut found: Vec<_> = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|files| files.flatten())
        .map(|file| file.path())
        .filter(|path| is_one(path))
        .filter_map(|path| {
            let about = std::fs::metadata(&path).ok().filter(|it| it.is_file())?;
            Some((path, about.modified().ok()?))
        })
        .collect();
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    found.truncate(most);
    found
}

/// Read a recording from disk. Reads the whole file a row at a time, which
/// takes seconds for a long session: not from a thread that draws.
pub fn read_file(path: &Path) -> Result<Recording, IbtError> {
    // A pipe or a device named like a recording never ends.
    if !std::fs::metadata(path)?.is_file() {
        return Err(IbtError::NotARecording);
    }
    read(BufReader::with_capacity(
        256 * 1024,
        std::fs::File::open(path)?,
    ))
}

/// Where everything is, checked against the length of the file.
struct Layout {
    tick_rate: i32,
    vars: (u64, usize),
    session: (u64, usize),
    rows: u64,
    row_length: usize,
    row_count: u64,
    /// The header promises more rows than there are.
    short: bool,
    started: i64,
    started_at: f64,
}

impl Layout {
    fn read(head: &[u8], file: u64) -> Option<Self> {
        let size = |at| usize::try_from(i32_at(head, at)).ok();
        let within = |at: usize, length: usize| (at + length) as u64 <= file;

        let tick_rate = i32_at(head, TICK_RATE);
        let count = size(header::NUM_VARS)?;
        let vars = (size(header::VARS_OFFSET)?, count * var::SIZE);
        let session = (size(header::SESSION_OFFSET)?, size(header::SESSION_LENGTH)?);
        let row_length = size(header::ROW_LENGTH)?;
        let rows = size(header::ROWS + 4)?;
        let fits = (1..=FASTEST_TICK).contains(&tick_rate)
            && (1..=MOST_VARS).contains(&count)
            && (1..=LONGEST_ROW).contains(&row_length)
            && session.1 <= LONGEST_SESSION
            && vars.0 >= HEADER + disk::SIZE
            && rows >= vars.0 + vars.1
            && within(vars.0, vars.1)
            && within(session.0, session.1)
            && within(rows, 0);
        if !fits {
            return None;
        }
        // The count is written when the recording is closed; a sim that
        // crashed leaves a zero, and the rows are there all the same.
        let there = (file - rows as u64) / row_length as u64;
        let said = u64::try_from(i32_at(head, disk::RECORDS)).unwrap_or_default();
        Some(Self {
            tick_rate,
            vars: (vars.0 as u64, vars.1),
            session: (session.0 as u64, session.1),
            rows: rows as u64,
            row_length,
            row_count: match said {
                0 => there,
                said => said.min(there),
            },
            short: said > there,
            started: i64::from_le_bytes(
                head.get(disk::START_DATE..disk::START_TIME)?
                    .try_into()
                    .ok()?,
            ),
            started_at: f64_at(head, disk::START_TIME),
        })
    }
}

fn bytes_at<R: Read + Seek>(source: &mut R, at: u64, length: usize) -> std::io::Result<Vec<u8>> {
    source.seek(SeekFrom::Start(at))?;
    let mut bytes = vec![0; length];
    source.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// A recording open at its first row.
struct Opened<R> {
    source: R,
    layout: Layout,
    table: Table,
    info: SessionInfo,
}

impl<R: Read + Seek> Opened<R> {
    fn new(mut source: R) -> Result<Self, IbtError> {
        let file = source.seek(SeekFrom::End(0))?;
        let head = bytes_at(&mut source, 0, HEADER + disk::SIZE)?;
        let layout = Layout::read(&head, file).ok_or(IbtError::NotARecording)?;

        let table = Table::from_entries(&bytes_at(&mut source, layout.vars.0, layout.vars.1)?);
        let info = SessionInfo::parse(&session::decode(&bytes_at(
            &mut source,
            layout.session.0,
            layout.session.1,
        )?));
        source.seek(SeekFrom::Start(layout.rows))?;
        Ok(Self {
            source,
            layout,
            table,
            info,
        })
    }
}

/// Play a recording from its first row to its last as though the car were
/// being driven: every reading with the sim's clock, in seconds. What the
/// engineer would say of a drive can be heard without the game.
pub fn replay(path: &Path, mut each: impl FnMut(f64, &Reading)) -> Result<(), IbtError> {
    let Opened {
        mut source,
        layout,
        table,
        info,
    } = Opened::new(BufReader::with_capacity(
        256 * 1024,
        std::fs::File::open(path)?,
    ))?;
    let mut bytes = vec![0; layout.row_length];
    let mut line = Line::default();
    for index in 0..layout.row_count {
        source.read_exact(&mut bytes)?;
        let row = table.row(&bytes);
        let time_s = row
            .get("SessionTime")
            .unwrap_or(index as f64 / f64::from(layout.tick_rate));
        let mut reading = reading_of(&row, &info);
        line.settle(&row, &info, &mut reading);
        each(time_s, &reading.held_to_a_game(LONGEST_NAME));
    }
    Ok(())
}

/// Read a recording from anywhere. See [`read_file`].
pub fn read<R: Read + Seek>(source: R) -> Result<Recording, IbtError> {
    let Opened {
        mut source,
        layout,
        table,
        info,
    } = Opened::new(source)?;

    let mut row = vec![0; layout.row_length];
    let missing: Vec<&str> = WANTED
        .iter()
        .copied()
        .filter(|name| !table.row(&row).has(name))
        .collect();
    if let Some(name) = REQUIRED.into_iter().find(|name| missing.contains(name)) {
        return Err(IbtError::Missing(name));
    }

    // What a row has is the same in all of them.
    let can = reading_of(&table.row(&row), &info).capabilities;
    let mut splitter = Splitter::new(&layout, &info, can);
    let mut samples = 0;
    while samples < layout.row_count && splitter.laps.len() < MOST_LAPS {
        source.read_exact(&mut row)?;
        splitter.take(&table.row(&row), samples);
        samples += 1;
    }
    splitter.finish();

    let last = reading_of(&table.row(&row), &info).held_to_a_game(LONGEST_NAME);
    let mut capabilities = last.capabilities;
    capabilities.sectors = splitter.sector_starts.len() > 1;
    Ok(Recording {
        car: splitter.car,
        track: splitter.track,
        track_config: last.fixed.track_config,
        driver: last.fixed.driver_name,
        tick_rate: layout.tick_rate,
        samples,
        laps: splitter.laps,
        dropped: splitter.dropped,
        timed_here: splitter.timed_here,
        said_otherwise: splitter.said_otherwise,
        in_traffic: splitter.in_traffic,
        tread_left: splitter.tread.left,
        capabilities,
        missing,
        cut_short: layout.short || samples < layout.row_count,
    })
}

/// Metres from the track's own published position: east on X and **south**
/// on Z, which is what draws a map with north at the top the way the
/// other games' world axes do. Only a recording has these; the live
/// mapping publishes no position.
fn position_of(row: &Row<'_>, origin: &mut Option<(f64, f64)>) -> Option<[f32; 3]> {
    let (latitude, longitude) = (row.get("Lat")?, row.get("Lon")?);
    let somewhere =
        latitude.abs() <= 90.0 && longitude.abs() <= 180.0 && (latitude != 0.0 || longitude != 0.0);
    if !somewhere {
        return None;
    }
    // The text's position is the same in every recording of a track, so
    // two sessions' lines lie on each other. The first sample is what is
    // left without it.
    let (from_latitude, from_longitude) = *origin.get_or_insert((latitude, longitude));
    let east = (longitude - from_longitude).to_radians()
        * EARTH_RADIUS_M
        * from_latitude.to_radians().cos();
    let north = (latitude - from_latitude).to_radians() * EARTH_RADIUS_M;
    let mut position = [0.0; 3];
    position[COORD_X] = east as f32;
    position[COORD_Y] = row.float("Alt");
    position[COORD_Z] = -north as f32;
    Some(position)
}

/// What one row says that decides where a lap ends.
#[derive(Clone, Copy)]
struct Instant {
    time_s: f64,
    position: f32,
    session: i32,
    last_lap_ms: i32,
}

/// The lap being collected.
struct Open {
    cars: Vec<Car>,
    sessions: Vec<Session>,
    started_s: f64,
    /// When each sector after the first was entered.
    sectors_s: [Option<f64>; 2],
    number: Option<i32>,
    fault: Option<Reason>,
    /// Samples with another car close ahead.
    behind: usize,
}

impl Open {
    fn new(started_s: f64, fault: Option<Reason>) -> Self {
        Self {
            cars: Vec::new(),
            sessions: Vec::new(),
            started_s,
            sectors_s: [None; 2],
            number: None,
            fault,
            behind: 0,
        }
    }

    /// The first fault is the one that matters, and the samples of a lap that
    /// will not be kept are not kept either.
    fn spoil(&mut self, reason: Reason) {
        self.fault.get_or_insert(reason);
        self.cars = Vec::new();
        self.sessions = Vec::new();
    }
}

/// A finished lap, waiting for the sim to say its time.
struct Closed {
    lap: Open,
    ended_s: f64,
    measured_ms: i32,
    /// What the sim called the last lap before the line: a time that has not
    /// changed since is the lap before's.
    before_ms: i32,
    /// A time the sim gave after the line that is not the one measured here.
    other_ms: Option<i32>,
}

/// The tread, which the sim measures only when the car is stopped at its pit.
#[derive(Default)]
struct Tread {
    now: Option<[f32; 4]>,
    /// The line crossed since it was last measured.
    crossed: i32,
    left: Option<([f32; 4], i32)>,
}

impl Tread {
    fn look(&mut self, row: &Row<'_>) {
        let worst = |corner: &str| {
            let part = |edge| row.get(&format!("{corner}wear{edge}"));
            let least = part("L")?.min(part("M")?).min(part("R")?);
            // A share of one, and percent once.
            (0.0..=1.0)
                .contains(&least)
                .then_some((least * 100.0) as f32)
        };
        let [Some(a), Some(b), Some(c), Some(d)] = ["LF", "RF", "LR", "RR"].map(worst) else {
            return;
        };
        let now = [a, b, c, d];
        let Some(before) = self.now.replace(now) else {
            return;
        };
        if before == now {
            return;
        }
        // Up is a new set, and says nothing about the one before it.
        if self.crossed > 0 && (0..4).any(|wheel| now[wheel] < before[wheel]) {
            self.left = Some((now, self.crossed));
        }
        self.crossed = 0;
    }
}

struct Splitter<'a> {
    info: &'a SessionInfo,
    car: String,
    track: String,
    tick_rate: i32,
    started: i64,
    started_at: f64,
    /// Where the map's zero is, in degrees.
    origin: Option<(f64, f64)>,
    /// Empty where the track has more sectors than a lap has room for.
    sector_starts: Vec<f32>,
    analyzer: TelemetryAnalyzer,
    before: Option<Instant>,
    open: Open,
    closed: Option<Closed>,
    laps: Vec<LapData>,
    dropped: Vec<DroppedLap>,
    timed_here: Vec<i32>,
    said_otherwise: Vec<(i32, i32)>,
    in_traffic: Vec<(i32, i32)>,
    tread: Tread,
}

impl<'a> Splitter<'a> {
    fn new(layout: &Layout, info: &'a SessionInfo, can: Capabilities) -> Self {
        let starts = &info.sector_starts;
        let usable = (2..=3).contains(&starts.len())
            && starts[0] == 0.0
            && starts.windows(2).all(|pair| pair[0] < pair[1])
            && starts.iter().all(|&start| start < 1.0);
        let mut analyzer = TelemetryAnalyzer::new();
        analyzer.set_track_length(info.track_length_m);
        // Without it a lap says its tyres were judged by windows that hold
        // and that nothing slid, when neither was looked at.
        analyzer.driven_in(can);
        let name = |text: &str| {
            let mut name = text.trim().to_string();
            crate::broadcast::shorten(&mut name, LONGEST_NAME);
            name
        };
        Self {
            info,
            car: name(&info.car),
            track: name(&info.track),
            tick_rate: layout.tick_rate,
            started: layout.started,
            started_at: layout.started_at,
            origin: info.track_at,
            sector_starts: if usable { starts.clone() } else { Vec::new() },
            analyzer,
            before: None,
            open: Open::new(0.0, Some(Reason::StartedMidLap)),
            closed: None,
            laps: Vec::new(),
            dropped: Vec::new(),
            timed_here: Vec::new(),
            said_otherwise: Vec::new(),
            in_traffic: Vec::new(),
            tread: Tread::default(),
        }
    }

    fn take(&mut self, row: &Row<'_>, index: u64) {
        let reading = reading_of(row, self.info).held_to_a_game(LONGEST_NAME);
        let now = Instant {
            time_s: row
                .get("SessionTime")
                .unwrap_or(index as f64 / f64::from(self.tick_rate)),
            position: reading.session.track_position,
            session: row.int("SessionNum"),
            last_lap_ms: reading.session.last_lap_ms,
        };

        if let Some(before) = self.before {
            let passed = now.time_s - before.time_s;
            if passed == 0.0 {
                return;
            }
            let moved = now.position - before.position;
            if now.session != before.session || !(0.0..=LONGEST_HOLE_S).contains(&passed) {
                self.open.spoil(Reason::Hole);
            } else if moved < 0.0 && moved + 1.0 <= LONGEST_JUMP {
                self.cross_the_line(before, now);
            } else if moved.abs() > LONGEST_JUMP {
                self.open.spoil(Reason::Moved);
            }
        }
        if row.is("IsReplayPlaying") || (row.has("IsOnTrack") && !row.is("IsOnTrack")) {
            self.open.spoil(Reason::LeftTheCar);
        }
        self.tread.look(row);
        self.settle_the_time(now);
        self.keep(row, reading, now);
        self.before = Some(now);
    }

    /// The moment a point round the lap was passed, between two samples.
    fn moment(before: Instant, now: Instant, moved: f32, to_point: f32) -> f64 {
        let share = if moved > 0.0 { to_point / moved } else { 1.0 };
        before.time_s + (now.time_s - before.time_s) * f64::from(share.clamp(0.0, 1.0))
    }

    fn cross_the_line(&mut self, before: Instant, now: Instant) {
        self.close_pending(None);
        self.tread.crossed += 1;
        let left = 1.0 - before.position;
        let line_s = Self::moment(before, now, left + now.position, left);
        let mut lap = std::mem::replace(&mut self.open, Open::new(line_s, None));
        let measured_ms = ((line_s - lap.started_s) * 1000.0).round() as i32;
        if measured_ms <= SHORTEST_LAP_MS {
            lap.fault.get_or_insert(Reason::TooShort);
        }
        match lap.fault {
            Some(reason) => self.drop_lap(lap.number, reason),
            None => {
                self.closed = Some(Closed {
                    lap,
                    ended_s: line_s,
                    measured_ms,
                    before_ms: before.last_lap_ms,
                    other_ms: None,
                });
            }
        }
    }

    fn drop_lap(&mut self, number: Option<i32>, reason: Reason) {
        if self.dropped.len() < MOST_DROPPED {
            self.dropped.push(DroppedLap { number, reason });
        }
    }

    fn settle_the_time(&mut self, now: Instant) {
        let Some(closed) = &mut self.closed else {
            return;
        };
        let said = now.last_lap_ms;
        if said != closed.before_ms && (said - closed.measured_ms).abs() <= SAME_LAP_MS {
            self.close_pending(Some(said));
            return;
        }
        if said != closed.before_ms && said > 0 {
            closed.other_ms = Some(said);
        }
        if !(0.0..=WAIT_FOR_TIME_S).contains(&(now.time_s - closed.ended_s)) {
            self.close_pending(None);
        }
    }

    fn keep(&mut self, row: &Row<'_>, mut reading: Reading, now: Instant) {
        // Half way round, where the counter's early step at the line is over.
        // A lap that will be dropped is numbered too, so the driver can tell
        // which one it was.
        if self.open.number.is_none() && row.has("LapCompleted") && now.position > 0.5 {
            self.open.number = Some(reading.session.completed_laps);
        }
        if self.open.cars.len() >= MOST_SAMPLES_IN_A_LAP {
            self.open.spoil(Reason::TooLong);
        }
        if self.open.fault.is_some() {
            return;
        }
        if let Some(before) = self.before {
            for (slot, &start) in self
                .open
                .sectors_s
                .iter_mut()
                .zip(self.sector_starts.iter().skip(1))
            {
                if slot.is_none() && before.position < start && now.position >= start {
                    *slot = Some(Self::moment(
                        before,
                        now,
                        now.position - before.position,
                        start - before.position,
                    ));
                }
            }
        }
        // The sim's own clock for the lap is an estimate; the line is not.
        reading.session.current_lap_ms = ((now.time_s - self.open.started_s) * 1000.0) as i32;
        if let Some(position) = position_of(row, &mut self.origin) {
            reading.session.car_position_m = position;
        }
        // Half a thousand kilometres is the sim's "nobody".
        let speed = row.float("Speed");
        let close = row
            .get("CarDistAhead")
            .is_some_and(|away| away > 0.0 && away as f32 <= speed * CLOSE_S);
        self.open.behind += usize::from(close);
        self.open.cars.push(reading.car);
        self.open.sessions.push(reading.session);
    }

    fn close_pending(&mut self, said_ms: Option<i32>) {
        let Some(closed) = self.closed.take() else {
            return;
        };
        let number = closed
            .lap
            .number
            .unwrap_or_else(|| self.laps.last().map_or(0, |lap| lap.lap_number + 1));
        let time_ms = said_ms.unwrap_or(closed.measured_ms);
        let share = closed.lap.behind * 100 / closed.lap.cars.len().max(1);
        if share >= WORTH_SAYING {
            self.in_traffic.push((number, share as i32));
        }
        if said_ms.is_none() {
            self.timed_here.push(number);
            if let Some(other) = closed.other_ms {
                self.said_otherwise.push((number, other));
            }
        }
        self.analyzer.process_lap(
            number,
            time_ms,
            &closed.lap.cars,
            &closed.lap.sessions,
            self.sectors_of(&closed, time_ms),
            self.car.clone(),
            self.track.clone(),
            // Nobody has said what this car's pressure should be, and what is
            // worked out against this one is withdrawn below.
            0.0,
            (1000.0 / f64::from(self.tick_rate)).round().max(1.0) as u64,
        );
        let Some(mut lap) = self.analyzer.laps.last().cloned() else {
            return;
        };
        self.keep_only_the_best();

        // Four tyres at zero psi for a whole lap is nobody measuring them.
        lap.avg_pressure = lap.avg_pressure.filter(|&psi| psi > 0.0);
        lap.pressure_deviation = None;
        lap.radar_stats.tyre_mgmt = 0.5;
        (lap.save_date, lap.timestamp) = self.when(closed.ended_s);
        lap.from_file = true;
        self.laps.push(lap);
    }

    /// The analyser compares each lap with the best so far and measures every
    /// lap it holds again when one is added; one is all it needs here.
    fn keep_only_the_best(&mut self) {
        let best = self.analyzer.best_lap_index.unwrap_or_default();
        if best < self.analyzer.laps.len() {
            self.analyzer.laps.swap(0, best);
        }
        self.analyzer.laps.truncate(1);
        self.analyzer.best_lap_index = self.analyzer.best_lap_index.map(|_| 0);
    }

    fn sectors_of(&self, closed: &Closed, time_ms: i32) -> [i32; 3] {
        let ms = |from: f64, to: f64| ((to - from) * 1000.0).round() as i32;
        let start = closed.lap.started_s;
        match (self.sector_starts.len(), closed.lap.sectors_s) {
            (2, [Some(second), _]) => {
                let first = ms(start, second);
                [first, time_ms - first, 0]
            }
            (3, [Some(second), Some(third)]) => {
                let (first, middle) = (ms(start, second), ms(second, third));
                [first, middle, time_ms - first - middle]
            }
            _ => [0; 3],
        }
    }

    /// The date and the time of day a lap ended, empty when the file does not
    /// say when it was started.
    fn when(&self, time_s: f64) -> (String, String) {
        const A_WEEK_S: f64 = 7.0 * 24.0 * 3600.0;
        let since = Some(time_s - self.started_at)
            .filter(|since| (0.0..A_WEEK_S).contains(since))
            .unwrap_or_default();
        Some(self.started)
            .filter(|&started| (1..=i64::from(u32::MAX)).contains(&started))
            .and_then(|started| chrono::DateTime::from_timestamp(started + since as i64, 0))
            .map(|at| at.with_timezone(&chrono::Local))
            .map(|at| {
                (
                    at.format("%Y-%m-%d").to_string(),
                    at.format("%H:%M:%S").to_string(),
                )
            })
            .unwrap_or_default()
    }

    fn finish(&mut self) {
        self.close_pending(None);
        let reason = self.open.fault.unwrap_or(Reason::EndedMidLap);
        if self.before.is_some() {
            self.drop_lap(self.open.number, reason);
        }
    }
}

#[cfg(test)]
mod tests;
