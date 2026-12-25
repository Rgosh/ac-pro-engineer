//! Recordings built here from the documented layout, by code that shares
//! nothing with the reader: the offsets below are written out a second time
//! on purpose.

use super::*;
use std::io::Cursor;

const FLOAT: i32 = 4;
const DOUBLE: i32 = 5;
const INT: i32 = 2;
const BOOL: i32 = 1;

const RATE: f64 = 60.0;
const TRACK_M: f64 = 6000.0;

pub(super) const SESSION: &str = "---
WeekendInfo:
 TrackLength: 6.00 km
 TrackDisplayName: Somewhere
 TrackConfigName: Long
 TrackLatitude: 50.000000 m
 TrackLongitude: 5.000000 m
SessionInfo:
 Sessions:
 - SessionNum: 0
   SessionType: Practice
DriverInfo:
 DriverCarIdx: 1
 DriverCarRedLine: 7400.000
 Drivers:
 - CarIdx: 1
   UserName: The Driver
   CarScreenName: A GT3
SplitTimeInfo:
 Sectors:
 - SectorNum: 0
   SectorStartPct: 0.000000
 - SectorNum: 1
   SectorStartPct: 0.250000
 - SectorNum: 2
   SectorStartPct: 0.750000
...
";

pub(super) type Sample = Vec<f64>;

/// The variables of the drive below, in the order its samples are in.
pub(super) const VARS: &[(&str, i32)] = &[
    ("SessionTime", DOUBLE),
    ("LapDistPct", FLOAT),
    ("Speed", FLOAT),
    ("Lap", INT),
    ("LapCompleted", INT),
    ("LapLastLapTime", FLOAT),
    ("IsOnTrack", BOOL),
    ("Throttle", FLOAT),
    ("Brake", FLOAT),
    ("Gear", INT),
    ("SteeringWheelAngle", FLOAT),
    ("SteeringWheelAngleMax", FLOAT),
    ("LatAccel", FLOAT),
    ("LongAccel", FLOAT),
    ("Lat", DOUBLE),
    ("Lon", DOUBLE),
    ("RPM", FLOAT),
];
const TIME: usize = 0;
const POSITION: usize = 1;
const LAST_LAP: usize = 5;
const ON_TRACK: usize = 6;

fn put(bytes: &mut [u8], at: usize, value: i32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Header, disk sub-header, table, text, rows.
fn file_of(vars: &[(&str, i32)], session: &str, samples: &[Sample]) -> Vec<u8> {
    let size = |kind: i32| match kind {
        BOOL => 1,
        DOUBLE => 8,
        _ => 4,
    };
    let row_length: usize = vars.iter().map(|(_, kind)| size(*kind)).sum();
    let table = 144;
    let text = table + vars.len() * 144;
    let rows = text + session.len() + 1;
    let mut file = vec![0u8; rows];
    for (at, value) in [
        (0, 2),
        (4, 1),
        (8, RATE as i32),
        (16, session.len() as i32 + 1),
        (20, text as i32),
        (24, vars.len() as i32),
        (28, table as i32),
        (32, 1),
        (36, row_length as i32),
        (52, rows as i32),
        (136, 3),
        (140, samples.len() as i32),
    ] {
        put(&mut file, at, value);
    }
    // 2024-06-15 12:00:00 UTC, and the session clock at that moment.
    file[112..120].copy_from_slice(&1_718_452_800i64.to_le_bytes());
    file[120..128].copy_from_slice(&100.0f64.to_le_bytes());
    let mut at = 0;
    for (n, (name, kind)) in vars.iter().enumerate() {
        let entry = table + n * 144;
        put(&mut file, entry, *kind);
        put(&mut file, entry + 4, at as i32);
        put(&mut file, entry + 8, 1);
        file[entry + 16..entry + 16 + name.len()].copy_from_slice(name.as_bytes());
        at += size(*kind);
    }
    file[text..text + session.len()].copy_from_slice(session.as_bytes());
    for sample in samples {
        for ((_, kind), &value) in vars.iter().zip(sample) {
            match *kind {
                BOOL => file.push(value as u8),
                INT => file.extend_from_slice(&(value as i32).to_le_bytes()),
                DOUBLE => file.extend_from_slice(&value.to_le_bytes()),
                _ => file.extend_from_slice(&(value as f32).to_le_bytes()),
            }
        }
    }
    file
}

/// Laps of the given lengths at a steady pace, half a lap before them and a
/// third of one after. The line falls between samples, as it does.
pub(super) fn drive(laps_s: &[f64]) -> Vec<Sample> {
    let mut ends = vec![15.0037];
    for lap in laps_s {
        ends.push(ends[ends.len() - 1] + lap);
    }
    let whole = ends[ends.len() - 1] + 10.0;
    (0..(whole * RATE) as usize)
        .map(|n| {
            let t = n as f64 / RATE;
            let done = ends.iter().filter(|&&end| end <= t).count();
            let (start, length) = match done {
                0 => (ends[0] - 30.0, 30.0),
                n if n < ends.len() => (ends[n - 1], laps_s[n - 1]),
                n => (ends[n - 1], 30.0),
            };
            let position = (t - start) / length;
            // The sim says a lap's time a second after the line, and its lap
            // counter runs one ahead until then.
            let told = ends.iter().filter(|&&end| end + 1.0 <= t).count();
            let last = match told {
                0 | 1 => -1.0,
                n => laps_s[n - 2] + 0.0004,
            };
            let early = i32::from(told < done);
            let around = position * std::f64::consts::TAU;
            vec![
                100.0 + t,
                position,
                TRACK_M / length,
                f64::from(done as i32 + 1 + early),
                f64::from(done as i32 + early),
                last,
                1.0,
                0.75,
                0.25,
                4.0,
                2.0,
                8.0,
                9.806_65,
                -19.613_3,
                50.0 + 0.01 * around.sin(),
                5.0 + 0.01 * around.cos(),
                7000.4,
            ]
        })
        .collect()
}

fn read_drive(samples: &[Sample]) -> Recording {
    read(Cursor::new(file_of(VARS, SESSION, samples))).expect("a recording")
}

#[test]
fn a_recording_is_its_whole_laps() {
    let recording = read_drive(&drive(&[40.0, 38.5, 42.25]));
    assert_eq!(
        (recording.car.as_str(), recording.track.as_str()),
        ("A GT3", "Somewhere")
    );
    assert_eq!(recording.driver, "The Driver");
    assert_eq!(recording.track_config, "Long");
    assert!(!recording.cut_short);

    let times: Vec<i32> = recording.laps.iter().map(|lap| lap.lap_time_ms).collect();
    assert_eq!(times, [40_000, 38_500, 42_250], "the sim's own times");
    assert!(recording.timed_here.is_empty() && recording.said_otherwise.is_empty());
    for lap in &recording.laps {
        assert!(lap.windows_unproven && lap.no_wheel_slip && !lap.no_steering);
    }
    let numbers: Vec<i32> = recording.laps.iter().map(|lap| lap.lap_number).collect();
    assert_eq!(numbers, [1, 2, 3], "not the counter's early step");
    assert_eq!(
        recording.dropped,
        [
            DroppedLap {
                number: Some(0),
                reason: Reason::StartedMidLap
            },
            DroppedLap {
                number: None,
                reason: Reason::EndedMidLap
            },
        ]
    );
}

/// The same signs and units as a live lap: km/h, g, braking negative, left
/// negative, 0 to 1 round the lap, milliseconds from the line.
#[test]
fn a_lap_has_the_units_of_every_other_game() {
    let recording = read_drive(&drive(&[40.0, 40.0]));
    let lap = &recording.laps[0];
    assert_eq!(lap.track_length_m, 6000.0);
    assert!(!lap.track_length_measured);
    assert!((lap.max_speed - 540.0).abs() < 0.01, "{}", lap.max_speed);
    assert!((lap.peak_brake_g - 2.0).abs() < 0.001);
    assert!(lap.from_file);

    let point = &lap.telemetry_trace[lap.telemetry_trace.len() / 2];
    assert_eq!((point.gas, point.brake, point.gear), (0.75, 0.25, 4));
    assert_eq!(point.rpms, 7000);
    assert_eq!(point.steer, -0.25);
    assert!((point.lat_g - 1.0).abs() < 1e-4 && (point.lon_g + 2.0).abs() < 1e-4);
    for point in &lap.telemetry_trace {
        let expected = point.distance * 40_000.0;
        assert!(
            (point.time_ms as f32 - expected).abs() < 5.0,
            "{} ms at {}",
            point.time_ms,
            point.distance
        );
    }
}

#[test]
fn sectors_are_the_times_between_their_lines() {
    let recording = read_drive(&drive(&[40.0]));
    let [first, second, third] = recording.laps[0].sectors;
    assert!((first - 10_000).abs() <= 3 && (second - 20_000).abs() <= 3);
    assert_eq!(first + second + third, 40_000);
    assert!(recording.capabilities.sectors);

    let four = SESSION.replace("...", " - SectorNum: 3\n   SectorStartPct: 0.9\n...");
    let recording = read(Cursor::new(file_of(VARS, &four, &drive(&[40.0])))).expect("a recording");
    assert_eq!(
        recording.laps[0].sectors, [0; 3],
        "four do not fit in three"
    );
    assert!(!recording.capabilities.sectors);
}

/// The disk-only latitude and longitude become a map: metres from the track's
/// published position, east on X and south on the second axis.
#[test]
fn a_recording_has_the_map_the_live_game_has_not() {
    let recording = read_drive(&drive(&[40.0]));
    let lap = &recording.laps[0];
    let quarter = lap
        .telemetry_trace
        .iter()
        .min_by(|a, b| {
            (a.distance - 0.25)
                .abs()
                .total_cmp(&(b.distance - 0.25).abs())
        })
        .expect("a trace");
    // A hundredth of a degree north, on a sphere of the mean radius.
    assert!((quarter.y + 1111.95).abs() < 1.0, "{}", quarter.y);
    assert!(quarter.x.abs() < 15.0, "{}", quarter.x);
    let east = 1111.95 * 50f32.to_radians().cos();
    assert!(
        (lap.bounds_max_x - east).abs() < 1.0,
        "{}",
        lap.bounds_max_x
    );
}

#[test]
fn a_time_the_sim_never_gave_is_measured_at_the_line() {
    let mut samples = drive(&[40.0, 38.5]);
    for sample in &mut samples {
        sample[LAST_LAP] = -1.0;
    }
    let recording = read_drive(&samples);
    let times: Vec<i32> = recording.laps.iter().map(|lap| lap.lap_time_ms).collect();
    assert!((times[0] - 40_000).abs() <= 2 && (times[1] - 38_500).abs() <= 2);
    assert_eq!(recording.timed_here, [1, 2]);

    // The lap before's time, still showing, is not this lap's.
    for sample in &mut samples {
        sample[LAST_LAP] = 39.95;
    }
    assert_eq!(read_drive(&samples).timed_here, [1, 2]);
}

/// A real race at the Red Bull Ring: 1:45.482 from line to line, and 1:50.536
/// to the sim, which had been counting since the lights.
#[test]
fn a_first_lap_counted_from_the_lights_is_said_to_be() {
    let mut samples = drive(&[40.0, 38.5]);
    for sample in &mut samples {
        if (39.0..41.0).contains(&sample[LAST_LAP]) {
            sample[LAST_LAP] = 45.0;
        }
    }
    let recording = read_drive(&samples);
    assert_eq!(recording.timed_here, [1]);
    assert_eq!(recording.said_otherwise, [(1, 45_000)]);
    assert!((recording.laps[0].lap_time_ms - 40_000).abs() <= 2);
    assert!(recording.summary(false).contains("the sim counts 0:45.000"));
}

#[test]
fn a_lap_that_is_not_whole_is_left_out_and_says_why() {
    let laps = [40.0, 40.0, 40.0];
    // Inside the second of the three.
    let middle = (70.0 * RATE) as usize;
    let why = |samples: &[Sample]| {
        let recording = read_drive(samples);
        assert_eq!(recording.laps.len(), 2, "the laps either side stay");
        let dropped = recording.dropped[1].clone();
        assert_eq!(dropped.number, Some(2));
        dropped.reason
    };

    let mut out = drive(&laps);
    out[middle][ON_TRACK] = 0.0;
    assert_eq!(why(&out), Reason::LeftTheCar);

    let mut hole = drive(&laps);
    hole.drain(middle..middle + 60);
    assert_eq!(why(&hole), Reason::Hole);

    let mut back = drive(&laps);
    for sample in &mut back[middle..middle + 300] {
        sample[POSITION] = 0.1;
    }
    assert_eq!(why(&back), Reason::Moved);

    let mut restarted = drive(&laps);
    for sample in &mut restarted[middle..] {
        sample[TIME] -= 50.0;
    }
    assert_eq!(why(&restarted), Reason::Hole);

    let short = read_drive(&drive(&[40.0, 8.0, 40.0]));
    assert_eq!(short.laps.len(), 2);
    assert_eq!(short.dropped[1].reason, Reason::TooShort);
}

/// A variable that is not in the file is named, its capability is off, and it
/// does not become a number on the lap where the lap can say "none".
#[test]
fn a_variable_that_is_not_there_is_not_measured() {
    let recording = read_drive(&drive(&[40.0]));
    for name in ["FuelLevel", "LFrideHeight", "dcBrakeBias"] {
        assert!(recording.missing.contains(&name), "{name}");
    }
    assert!(!recording.missing.contains(&"Speed"));
    let c = recording.capabilities;
    assert!(!c.ride_height && !c.wind && !c.aids && !c.tyre_wear && !c.tyre_edge_temps);
    let lap = &recording.laps[0];
    assert_eq!((lap.avg_pressure, lap.pressure_deviation), (None, None));

    // Without a session clock the rows are counted instead.
    let untimed = |samples: Vec<Sample>| -> Vec<Sample> {
        samples.into_iter().map(|s| s[1..].to_vec()).collect()
    };
    let recording = read(Cursor::new(file_of(
        &VARS[1..],
        SESSION,
        &untimed(drive(&[40.0])),
    )))
    .expect("a recording");
    assert_eq!(recording.laps[0].lap_time_ms, 40_000);

    let renamed: Vec<_> = VARS
        .iter()
        .map(|&(name, kind)| match name {
            "LapDistPct" => ("LapDistPercent", kind),
            _ => (name, kind),
        })
        .collect();
    let refused = read(Cursor::new(file_of(&renamed, SESSION, &drive(&[40.0]))));
    assert!(matches!(refused, Err(IbtError::Missing("LapDistPct"))));
}

/// The names the report of missing variables goes by are the ones the reader
/// asks for.
#[test]
fn every_wanted_variable_can_be_there() {
    let vars: Vec<_> = WANTED.iter().map(|&name| (name, FLOAT)).collect();
    let recording = read(Cursor::new(file_of(
        &vars,
        SESSION,
        &[vec![0.0; WANTED.len()]],
    )))
    .expect("a recording");
    assert!(recording.missing.is_empty(), "{:?}", recording.missing);
    let source = concat!(include_str!("../reading.rs"), include_str!("../ibt.rs"));
    for name in WANTED {
        // The corners' names are put together from two halves.
        let name = match name.get(..2) {
            Some("LF" | "RF" | "LR" | "RR") => name[2..].trim_end_matches(['L', 'M', 'R']),
            _ => name,
        };
        let whole = source.contains(&format!("\"{name}\""));
        let half = ['"', '{'].map(|end| source.contains(&format!("}}{name}{end}")));
        assert!(whole || half.contains(&true), "{name}");
    }
}

#[test]
fn the_summary_names_every_lap_in_both_languages() {
    let recording = read_drive(&drive(&[40.0]));
    let english = recording.summary(false);
    assert!(english.contains("lap 2: 0:40.000"), "{english}");
    assert!(english.contains("lap 1: left out — the recording starts in the middle of it"));
    assert!(english.contains("Not measured: ") && english.contains("FuelLevel"));
    let russian = recording.summary(true);
    assert!(
        russian.contains(Reason::StartedMidLap.text(true)),
        "{russian}"
    );
    assert_ne!(
        Reason::StartedMidLap.text(true),
        Reason::StartedMidLap.text(false)
    );
    assert!(!russian.contains("left out") && !russian.contains("Not measured"));
}

#[test]
fn a_lap_is_dated_when_it_was_driven() {
    let lap = read_drive(&drive(&[40.0])).laps.remove(0);
    let ended = chrono::DateTime::from_timestamp(1_718_452_800 + 55, 0)
        .expect("a date")
        .with_timezone(&chrono::Local);
    assert_eq!(lap.save_date, ended.format("%Y-%m-%d").to_string());
    assert_eq!(lap.timestamp, ended.format("%H:%M:%S").to_string());

    let mut undated = file_of(VARS, SESSION, &drive(&[40.0]));
    undated[112..120].copy_from_slice(&i64::MAX.to_le_bytes());
    let lap = read(Cursor::new(undated)).expect("read").laps.remove(0);
    assert_eq!(lap.save_date, "", "no date is not today's");
}

/// The count is written when the sim closes the file; a crash leaves zero.
#[test]
fn a_recording_nobody_closed_is_still_read() {
    let samples = drive(&[40.0]);
    let mut file = file_of(VARS, SESSION, &samples);
    put(&mut file, 140, 0);
    let recording = read(Cursor::new(&file)).expect("read");
    assert_eq!(recording.laps.len(), 1);
    assert_eq!(recording.samples, samples.len() as u64);
    assert!(!recording.cut_short);

    put(&mut file, 140, samples.len() as i32);
    file.truncate(file.len() - 5000);
    let recording = read(Cursor::new(&file)).expect("read");
    assert!(recording.cut_short);
    assert_eq!(recording.laps.len(), 1);
}

#[test]
fn an_imported_lap_saves_and_loads() {
    let dir = std::env::temp_dir().join(format!("acpe-ibt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("drive.ibt");
    std::fs::write(&path, file_of(VARS, SESSION, &drive(&[40.0]))).expect("write");
    let recording = read_file(&path).expect("read");
    let store = crate::laps::LapStore::with_dir(dir.join("laps"));
    let saved = store.save(&recording.laps[0]).expect("save");
    let back = store.load_path(&saved).expect("load");
    assert_eq!(back.lap_time_ms, 40_000);
    assert_eq!(
        back.telemetry_trace.len(),
        recording.laps[0].telemetry_trace.len()
    );
    assert!(matches!(read_file(&dir), Err(IbtError::NotARecording)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A reader that counts what it is asked for: a header may not size a read
/// past the file it is in.
struct Counting<'a> {
    inner: Cursor<&'a [u8]>,
    largest: usize,
}

impl Read for Counting<'_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        self.largest = self.largest.max(into.len());
        self.inner.read(into)
    }
}

impl Seek for Counting<'_> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(to)
    }
}

fn read_bounded(file: &[u8]) {
    let mut source = Counting {
        inner: Cursor::new(file),
        largest: 0,
    };
    let _ = read(&mut source);
    assert!(
        source.largest <= file.len().max(HEADER + disk::SIZE).max(LONGEST_ROW),
        "asked for {} of {}",
        source.largest,
        file.len()
    );
}

/// One whole lap at six samples a second, so that hundreds of these are quick.
fn small_file() -> Vec<u8> {
    let samples: Vec<Sample> = drive(&[12.0]).into_iter().step_by(10).collect();
    let file = file_of(VARS, SESSION, &samples);
    assert_eq!(read(Cursor::new(&file)).expect("whole").laps.len(), 1);
    file
}

#[test]
fn a_file_cut_anywhere_is_an_answer_and_not_a_panic() {
    let file = small_file();
    let rows = i32_at(&file, 52) as usize;
    for length in (0..rows).chain((rows..file.len()).step_by(97)) {
        read_bounded(&file[..length]);
    }
    assert!(matches!(
        read(Cursor::new(&file[..100])),
        Err(IbtError::NotARecording)
    ));
}

#[test]
fn a_corrupted_file_is_an_answer_and_not_a_panic() {
    let file = small_file();
    // Every number of both headers, at every value that has ever broken one.
    for at in (0..144).step_by(4) {
        for value in [i32::MIN, -1, 0, 1, 143, 65_536, i32::MAX] {
            let mut broken = file.clone();
            put(&mut broken, at, value);
            read_bounded(&broken);
        }
    }
    // Then anywhere, from a generator with a fixed start.
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..400 {
        let mut broken = file.clone();
        for _ in 0..40 {
            // Half of the hits in the header, the table and the text.
            let span = if next() % 2 == 0 { 3500 } else { broken.len() };
            let at = (next() % span.min(broken.len()) as u64) as usize;
            broken[at] = next() as u8;
        }
        read_bounded(&broken);
    }
}

#[test]
fn recordings_are_found_newest_first_and_nothing_else_is() {
    let folder = std::env::temp_dir().join(format!("acpe-ibt-found-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("a folder.ibt")).expect("a scratch folder");
    let start = std::time::SystemTime::UNIX_EPOCH;
    for (name, age) in [
        ("old.ibt", 1),
        ("new.IBT", 3),
        ("middle.ibt", 2),
        ("notes.txt", 4),
    ] {
        let file = std::fs::File::create(folder.join(name)).expect("a file");
        file.set_modified(start + std::time::Duration::from_secs(age))
            .expect("its time");
    }
    let folders = [folder.join("not there"), folder.clone()];
    let found = |most: usize| -> Vec<String> {
        recordings(&folders, most)
            .iter()
            .map(|(path, _)| {
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into()
            })
            .collect()
    };
    assert_eq!(found(9), ["new.IBT", "middle.ibt", "old.ibt"]);
    assert_eq!(found(1), ["new.IBT"]);
    let _ = std::fs::remove_dir_all(&folder);
}

/// The drive with more variables after the ones it has.
pub(super) fn with(
    samples: &[Sample],
    more: &[(&'static str, i32)],
    of: impl Fn(usize) -> Vec<f64>,
) -> Vec<u8> {
    let vars: Vec<_> = VARS.iter().chain(more).copied().collect();
    let samples: Vec<Sample> = samples
        .iter()
        .enumerate()
        .map(|(n, sample)| sample.iter().copied().chain(of(n)).collect())
        .collect();
    file_of(&vars, SESSION, &samples)
}

pub(super) const TYRES: &[(&str, i32)] = &[
    ("LFtempL", FLOAT),
    ("LFtempM", FLOAT),
    ("LFtempR", FLOAT),
    ("RFtempL", FLOAT),
    ("RFtempM", FLOAT),
    ("RFtempR", FLOAT),
    ("LRtempL", FLOAT),
    ("LRtempM", FLOAT),
    ("LRtempR", FLOAT),
    ("RRtempL", FLOAT),
    ("RRtempM", FLOAT),
    ("RRtempR", FLOAT),
    ("LFpressure", FLOAT),
    ("RFpressure", FLOAT),
    ("LRpressure", FLOAT),
    ("RRpressure", FLOAT),
    ("VelocityX", FLOAT),
    ("VelocityY", FLOAT),
    ("YawRate", FLOAT),
    ("LFspeed", FLOAT),
    ("RFspeed", FLOAT),
    ("LRspeed", FLOAT),
    ("RRspeed", FLOAT),
];

/// Eighty degrees, 165 kPa, and the left front locked.
pub(super) fn tyres() -> Vec<f64> {
    let mut row = vec![80.0; 12];
    row.extend([165.0; 4]);
    row.extend([40.0, 0.0, 0.0, 0.0, 40.0, 40.0, 40.0]);
    row
}

#[test]
fn a_recorded_lap_has_its_tyres() {
    let file = with(&drive(&[40.0]), TYRES, |_| tyres());
    let recording = read(Cursor::new(file)).expect("a recording");
    let can = recording.capabilities;
    assert!(can.tyre_edge_temps && can.wheel_slip && !can.front_slide && !can.tyre_wear);
    let lap = &recording.laps[0];
    assert!((lap.avg_pressure.expect("measured") - 23.93).abs() < 0.01);
    assert_eq!(lap.pressure_deviation, None, "nobody named a target");
    assert!(!lap.no_wheel_slip && lap.no_front_slide && lap.front_unseen());
    assert_eq!((lap.understeer_count, lap.scrubbing_incidents), (0, 0));
    let point = &lap.telemetry_trace[10];
    assert_eq!(point.detail.wheel_slip, [1.0, 0.0, 0.0, 0.0]);
}

#[test]
fn a_lap_behind_somebody_says_how_much_of_it() {
    // 150 metres a second, and somebody a hundred metres up the road for the
    // first quarter of the drive's samples or never.
    let drive = drive(&[40.0, 40.0]);
    let quarter = drive.len() / 4;
    let of = |close: usize| {
        let file = with(&drive, &[("CarDistAhead", FLOAT)], |n| {
            vec![if n < close { 100.0 } else { 500_000.0 }]
        });
        read(Cursor::new(file)).expect("a recording")
    };
    assert!(of(0).in_traffic.is_empty());
    let recording = of(quarter);
    assert_eq!(recording.in_traffic.len(), 1);
    let (number, share) = recording.in_traffic[0];
    assert_eq!(number, 1);
    assert!((25..35).contains(&share), "{share}");
    let said = recording.summary(false);
    assert!(
        said.contains(&format!("{share} % of it close behind")),
        "{said}"
    );
}

#[test]
fn the_tread_is_what_the_last_stop_found() {
    let wear: Vec<(&str, i32)> = [
        "LFwearL", "LFwearM", "LFwearR", "RFwearL", "RFwearM", "RFwearR", "LRwearL", "LRwearM",
        "LRwearR", "RRwearL", "RRwearM", "RRwearR",
    ]
    .map(|name| (name, FLOAT))
    .to_vec();
    let drive = drive(&[40.0, 40.0]);
    let of = |after: f64| {
        let last = drive.len() - 5;
        let file = with(&drive, &wear, |n| {
            let left = if n < last { 1.0 } else { after };
            (0..12)
                .map(|edge| left - f64::from(edge == 1 && n >= last) * 0.05)
                .collect()
        });
        read(Cursor::new(file)).expect("a recording")
    };
    let recording = of(0.95);
    let (left, laps) = recording.tread_left.expect("measured at the stop");
    assert_eq!((left.map(f32::round), laps), ([90.0, 95.0, 95.0, 95.0], 3));
    let said = recording.summary(false);
    assert!(said.contains("front 90 and 95 %"), "{said}");
}

/// A real lap: see `core/tests/recordings/README.md`.
fn red_bull_ring() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/recordings/iracing_red_bull_ring.ibt")
}

/// The sim's own numbers, and not ones this project made up.
#[test]
fn a_real_lap_is_read_as_it_was_driven() {
    let recording = read_file(&red_bull_ring()).expect("a recording");
    assert_eq!(recording.track, "Red Bull Ring");
    assert!(recording.missing.is_empty(), "{:?}", recording.missing);
    assert!(!recording.cut_short);
    assert_eq!(recording.laps.len(), 1);
    let lap = &recording.laps[0];
    assert!(
        (lap.lap_time_ms - 105_482).abs() <= 5,
        "{}",
        lap.lap_time_ms
    );
    let counted: Vec<i32> = recording.said_otherwise.iter().map(|it| it.1).collect();
    assert_eq!(counted, [110_536], "from the lights");
    assert_eq!(lap.sectors.iter().sum::<i32>(), lap.lap_time_ms);
    assert!(
        lap.sectors.iter().all(|&ms| ms > 20_000),
        "{:?}",
        lap.sectors
    );

    // Ten corners and mostly to the right, with the two lefts of the middle.
    let ways: Vec<_> = crate::corners::detect(&lap.telemetry_trace)
        .iter()
        .map(|corner| corner.direction)
        .collect();
    use crate::corners::Direction::{Left, Right};
    assert!(ways.ends_with(&[Right, Right, Right]), "{ways:?}");
    assert!(ways.iter().filter(|&&way| way == Right).count() >= 6);
    assert!(ways.windows(2).any(|pair| pair == [Left, Left]), "{ways:?}");

    // A GT4 on slicks: 24 psi, warm, and nobody locked a wheel.
    let psi = lap.avg_pressure.expect("measured");
    assert!((23.0..26.0).contains(&psi), "{psi}");
    assert!(!lap.no_wheel_slip && lap.front_unseen());
    for point in &lap.telemetry_trace {
        let slip = point.detail.wheel_slip;
        assert!(slip.iter().all(|it| (0.0..0.6).contains(it)), "{slip:?}");
    }
}

/// Played as though it were driven, the lap has its time the moment the line
/// is crossed, and not half a second after.
#[test]
fn a_real_lap_has_its_time_at_the_line() {
    let mut laps = 0;
    let mut at_the_line = Vec::new();
    replay(&red_bull_ring(), |_, reading| {
        let session = &reading.session;
        if session.completed_laps > laps {
            laps = session.completed_laps;
            at_the_line.push(session.last_lap_ms);
        }
        let hot = reading.car.tyre_temp_middle_c;
        assert!(hot.iter().all(|it| (30.0..130.0).contains(it)), "{hot:?}");
    })
    .expect("a recording");
    assert_eq!(at_the_line.len(), 1);
    // By the sim's running clock, which is good to a row or so: a tenth of a
    // second here, where one row of six was kept.
    let off = (at_the_line[0] - 110_536).abs();
    assert!(off <= 100, "{at_the_line:?}");
}
