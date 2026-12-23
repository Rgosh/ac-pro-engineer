//! The log read back by a reader that shares nothing with the writer: every
//! offset below is written out from the published descriptions a second time,
//! and values are scaled the way those say.

use super::*;

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u16(&self, at: usize) -> usize {
        usize::from(u16::from_le_bytes([self.0[at], self.0[at + 1]]))
    }

    fn u32(&self, at: usize) -> usize {
        self.u16(at) | self.u16(at + 2) << 16
    }

    fn text(&self, at: usize, room: usize) -> String {
        let field = &self.0[at..at + room];
        let end = field.iter().position(|&b| b == 0).expect("ended by a zero");
        assert!(field[end..].iter().all(|&b| b == 0), "padded with zeros");
        field[..end].iter().map(|&b| char::from(b)).collect()
    }
}

#[derive(Debug)]
struct ReadChannel {
    name: String,
    short: String,
    unit: String,
    rate: usize,
    values: Vec<f64>,
}

/// Follow the list, checking each link both ways and each block of values
/// against the one before it.
fn channels_in(ld: &[u8]) -> Vec<ReadChannel> {
    let file = Reader(ld);
    assert_eq!(file.u32(0), 0x40, "the marker");
    let mut at = file.u32(8);
    let mut values_at = file.u32(12);
    let mut before = 0;
    let mut out = Vec::new();
    while at != 0 {
        assert_eq!(file.u32(at), before, "the link back");
        assert_eq!(file.u32(at + 8), values_at, "no hole between the blocks");
        let count = file.u32(at + 12);
        let (kind, width) = (file.u16(at + 18), file.u16(at + 20));
        let signed = |at| file.u16(at) as u16 as i16;
        let (offset, times, scale, places) = (
            f64::from(signed(at + 24)),
            f64::from(signed(at + 26)),
            f64::from(signed(at + 28)),
            i32::from(signed(at + 30)),
        );
        let values = ld[values_at..values_at + count * width]
            .chunks_exact(width)
            .map(|raw| match (kind, width) {
                (3, 2) => f64::from(i16::from_le_bytes([raw[0], raw[1]])),
                (7, 4) => f64::from(f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])),
                _ => f64::NAN,
            })
            .map(|raw| (raw / scale * 10f64.powi(-places) + offset) * times)
            .collect();
        assert!(matches!((kind, width), (3, 2) | (7, 4)), "{kind}, {width}");
        out.push(ReadChannel {
            name: file.text(at + 32, 32),
            short: file.text(at + 64, 8),
            unit: file.text(at + 72, 12),
            rate: file.u16(at + 22),
            values,
        });
        values_at += count * width;
        before = at;
        at = file.u32(at + 4);
    }
    assert_eq!(out.len(), file.u32(86), "as many as the header says");
    assert_eq!(values_at, ld.len(), "nothing after the last value");
    out
}

fn find<'a>(channels: &'a [ReadChannel], name: &str) -> &'a ReadChannel {
    channels
        .iter()
        .find(|channel| channel.name == name)
        .expect(name)
}

/// The beacons, in seconds.
fn beacons_in(ldx: &str) -> Vec<f64> {
    ldx.lines()
        .filter(|line| line.contains("<Marker ") && line.contains("ClassName=\"BCN\""))
        .map(|line| {
            let time = line.split("Time=\"").nth(1).expect("a time");
            let time = time.split('"').next().expect("closed");
            time.parse::<f64>().expect("a number") / 1e6
        })
        .collect()
}

/// Every value in terms of the time, straight lines all of them, so that a
/// value between two samples has one right answer.
fn point(time_ms: i32, length_ms: i32) -> TelemetryPoint {
    let t = time_ms as f32 / 1000.0;
    let detail = Detail {
        measured: true,
        tyre_pressure_psi: [26.0, 26.5, 27.0, 27.5],
        suspension_travel: [0.01, 0.02, 0.03, 0.04],
        ride_height_m: [0.05, 0.07],
        fuel_litres: 60.0 - t / 10.0,
        ..Default::default()
    };
    TelemetryPoint {
        distance: time_ms as f32 / length_ms as f32,
        time_ms,
        speed: 100.0 + t,
        gas: 0.5,
        brake: 0.25,
        gear: 1 + time_ms / 10_000,
        steer: -0.125,
        lat_g: 1.5 - t / 10.0,
        lon_g: -2.0,
        slip_avg: 0.0,
        x: t * 2.0,
        y: -t,
        rpms: 5000 + time_ms / 10,
        detail,
    }
}

/// Sampled at uneven times, a dozen a second or so, as a real trace is.
fn lap(number: i32, length_ms: i32) -> LapData {
    let mut time_ms = 13;
    let mut trace = Vec::new();
    while time_ms < length_ms {
        trace.push(point(time_ms, length_ms));
        time_ms += [71, 83, 96, 80][trace.len() % 4];
    }
    LapData {
        lap_number: number,
        lap_time_ms: length_ms,
        valid: true,
        car_model: "ferrari_296".into(),
        track_name: "Spa".into(),
        track_length_m: 7004.0,
        save_date: "2026-03-01".into(),
        timestamp: "00:00:30".into(),
        telemetry_trace: trace,
        ..Default::default()
    }
}

fn log_of(laps: &[LapData]) -> Log {
    let details = Details {
        driver: "Zoë <A&B>".into(),
        event: "A Game".into(),
    };
    build(&laps.iter().collect::<Vec<_>>(), &details).expect("a log")
}

#[test]
fn the_header_and_its_chain_of_blocks_say_who_and_where() {
    let log = log_of(&[lap(0, 40_000)]);
    let file = Reader(&log.ld);
    assert_eq!(file.text(74, 8), "ADL");
    // The lap ended half a minute past midnight and took forty seconds.
    assert_eq!(file.text(94, 16), "28/02/2026");
    assert_eq!(file.text(126, 16), "23:59:50");
    assert_eq!(file.text(158, 64), "Zoë <A&B>", "a byte to a character");
    assert_eq!(file.text(222, 64), "ferrari_296");
    assert_eq!(file.text(350, 64), "Spa");
    assert_eq!(file.u32(1502), 0, "claims no option MoTeC sells");
    let event = file.u32(36);
    assert_eq!(file.text(event, 64), "A Game");
    // Some readers take these two addresses as two bytes and some as four.
    let venue = file.u32(event + 1152);
    assert_eq!(venue, file.u16(event + 1152));
    assert_eq!(file.text(venue, 64), "Spa");
    let vehicle = file.u32(venue + 1098);
    assert_eq!(vehicle, file.u16(venue + 1098));
    assert_eq!(file.text(vehicle, 64), "ferrari_296");
}

#[test]
fn every_channel_has_its_name_unit_and_rate() {
    let log = log_of(&[lap(0, 40_000), lap(1, 41_500)]);
    let channels = channels_in(&log.ld);
    // Twelve a second or so is written at twenty; a tyre at ten.
    assert_eq!(log.rate_hz, 20);
    for (name, unit, rate) in [
        ("Ground Speed", "km/h", 20),
        ("Engine RPM", "rpm", 20),
        ("Gear", "", 20),
        ("Throttle Pos", "%", 20),
        ("G Force Lat", "G", 20),
        ("Lap Distance", "m", 20),
        ("Ride Height R", "mm", 20),
        ("Tyre Pres RR", "psi", 10),
        ("Fuel Level", "l", 10),
    ] {
        let channel = find(&channels, name);
        assert_eq!(
            (channel.unit.as_str(), channel.rate),
            (unit, rate),
            "{name}"
        );
        assert!(
            name.starts_with(&channel.short),
            "{name}: {}",
            channel.short
        );
        // Both laps and a second either side, whatever the rate.
        assert_eq!(channel.values.len() * 1000, 83_500 * rate, "{name}");
    }
    let mut names: Vec<_> = channels.iter().map(|channel| &channel.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), channels.len(), "no name twice");
}

/// The point of the export: what is read back at any tick is what the car did
/// then, in the lap and at the moment the beacons say.
#[test]
fn a_value_is_the_same_after_the_round_trip() {
    let laps = [lap(3, 40_000), lap(4, 41_537), lap(5, 39_991)];
    let log = log_of(&laps);
    let channels = channels_in(&log.ld);
    let beacons = beacons_in(&log.ldx);
    assert_eq!(log.laps, [3, 4, 5]);

    let mut compared = 0;
    for (n, lap) in laps.iter().enumerate() {
        let last_ms = lap.telemetry_trace.last().expect("samples").time_ms;
        for name in [
            "Ground Speed",
            "G Force Lat",
            "Car Coord Y",
            "Lap Distance",
            "Fuel Level",
        ] {
            let channel = find(&channels, name);
            for (tick, &value) in channel.values.iter().enumerate() {
                let into_ms = (tick as f64 / channel.rate as f64 - beacons[n]) * 1000.0;
                if !(13.0..=f64::from(last_ms)).contains(&into_ms) {
                    continue;
                }
                let t = into_ms / 1000.0;
                let expected = match name {
                    "Ground Speed" => 100.0 + t,
                    "G Force Lat" => 1.5 - t / 10.0,
                    "Car Coord Y" => -t,
                    "Lap Distance" => into_ms / f64::from(lap.lap_time_ms) * 7004.0,
                    _ => 60.0 - t / 10.0,
                };
                assert!(
                    (value - expected).abs() < 0.01,
                    "{name} {t:.3} s into lap {n}: {value}, not {expected}"
                );
                compared += 1;
            }
        }
    }
    assert!(compared > 10_000, "{compared}");
    assert!((find(&channels, "Susp Pos RL").values[500] - 30.0).abs() < 1e-3);
    assert!((find(&channels, "Brake Pos").values[500] - 25.0).abs() < 1e-3);
}

/// Half of third gear is not a gear, and the change happens at the sample
/// that saw it.
#[test]
fn a_gear_is_never_between_two_gears() {
    let channels = channels_in(&log_of(&[lap(0, 40_000)]).ld);
    let gear = find(&channels, "Gear");
    assert!(gear.values.iter().all(|gear| gear.fract() == 0.0));
    let changed = gear
        .values
        .iter()
        .position(|&gear| gear == 2.0)
        .expect("a change") as f64
        / 20.0
        - 1.0;
    assert!((10.0..10.2).contains(&changed), "{changed}");
}

#[test]
fn the_beacons_split_the_log_where_the_laps_are() {
    let laps = [lap(0, 40_000), lap(1, 38_250), lap(2, 41_500)];
    let log = log_of(&laps);
    let beacons = beacons_in(&log.ldx);
    assert_eq!(beacons, [1.0, 41.0, 79.25, 120.75]);
    assert!(log.ldx.contains("Time=\"1.00000000000000000e+06\""));
    assert!(log.ldx.contains("Id=\"Fastest Time\" Value=\"0:38.250\""));
    // The second before the first line is the first of them.
    assert!(log.ldx.contains("Id=\"Fastest Lap\" Value=\"3\""));
    assert!(log.ldx.contains("Id=\"Total Laps\" Value=\"5\""));

    let channels = channels_in(&log.ld);
    let number = find(&channels, "Lap Number");
    let at = |seconds: f64| number.values[(seconds * number.rate as f64) as usize];
    assert_eq!(
        [0.5, 1.0, 40.9, 41.0, 79.2, 79.3, 120.7, 121.0].map(at),
        [0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 0.0]
    );
}

/// Names come from a game, a server and a file; none of them may close a tag.
#[test]
fn a_hostile_name_stays_a_name() {
    let mut lap = lap(0, 20_000);
    lap.car_model = "\"/><Marker ClassName=\"BCN\" Time=\"5\"/>\u{0}\u{7}\u{416}".repeat(40);
    let log = log_of(&[lap]);
    assert_eq!(beacons_in(&log.ldx).len(), 2);
    assert!(log.ldx.is_ascii());
    assert!(log.ldx.contains("&#1046;") && log.ldx.contains("Zo&#235; &lt;A&amp;B&gt;"));
    assert!(!log.ldx.contains('\u{0}') && !log.ldx.contains('\u{7}'));
    // Every tag that is opened is closed on the spot or later.
    let opened = log.ldx.matches('<').count();
    assert_eq!(opened, log.ldx.matches('>').count());
    channels_in(&log.ld);
}

#[test]
fn a_lap_that_cannot_be_resampled_is_left_out_and_says_why() {
    let good = lap(0, 20_000);
    let mut hole = lap(1, 20_000);
    hole.telemetry_trace
        .retain(|p| !(8000..11_000).contains(&p.time_ms));
    let mut late = lap(2, 20_000);
    late.telemetry_trace.retain(|p| p.time_ms > 5000);
    let mut other = lap(3, 20_000);
    other.track_name = "Monza".into();
    let mut untimed = lap(4, 20_000);
    untimed.lap_time_ms = 0;
    let mut empty = lap(5, 20_000);
    empty.telemetry_trace.clear();
    // A lap file that claims to be a fortnight long.
    let mut endless = lap(6, 20_000);
    endless.lap_time_ms = i32::MAX;

    let log = log_of(&[good, hole.clone(), late, other, untimed, empty, endless]);
    assert_eq!(log.laps, [0]);
    assert_eq!(
        log.skipped,
        [
            (1, Skip::Hole),
            (2, Skip::Hole),
            (3, Skip::Other),
            (4, Skip::NoTime),
            (5, Skip::NoTrace),
            (6, Skip::Hole),
        ]
    );
    assert_eq!(beacons_in(&log.ldx), [1.0, 21.0], "and leaves no gap");

    let refused = build(&[&hole], &Details::default()).expect_err("nothing to write");
    assert!(matches!(&refused, ExportError::NoLaps(why) if why == &[(1, Skip::Hole)]));
    assert_ne!(refused.text(true), refused.text(false));
    assert!(build(&[], &Details::default()).is_err());
}

/// A lap does not say which of its zeros were measured, so neither does the
/// log: the channel is not there, and the caller can say which.
#[test]
fn what_nobody_measured_is_not_a_flat_line() {
    let log = log_of(&[lap(0, 20_000)]);
    let channels = channels_in(&log.ld);
    for name in ["Tyre Temp Inner FL", "Brake Temp RR", "Slip Average"] {
        assert!(channels.iter().all(|channel| channel.name != name));
        assert!(log.left_out.iter().any(|left| left == name), "{name}");
    }

    // A lap from before the detail was kept, among laps that have it.
    let mut old = lap(1, 20_000);
    for point in &mut old.telemetry_trace {
        point.detail = Detail::default();
    }
    old.track_length_m = 0.0;
    let channels = channels_in(&log_of(&[lap(0, 20_000), old]).ld);
    for name in ["Tyre Pres FL", "Fuel Level", "Lap Distance"] {
        assert!(
            channels.iter().all(|channel| channel.name != name),
            "{name}"
        );
    }
    find(&channels, "Lap Position");
    find(&channels, "Ground Speed");
}

/// The clock and the position are reset an instant apart, and a value from a
/// file may be no number at all.
#[test]
fn the_ends_of_a_lap_are_its_ends() {
    let mut lap = lap(0, 20_000);
    lap.telemetry_trace[0].distance = 0.999;
    let last = lap.telemetry_trace.len() - 1;
    lap.telemetry_trace[last].distance = 0.0005;
    lap.telemetry_trace[50].speed = f32::INFINITY;
    lap.telemetry_trace[60].detail.fuel_litres = f32::NAN;
    // As the analyser leaves it: in the order of distance.
    lap.telemetry_trace
        .sort_by(|a, b| a.distance.total_cmp(&b.distance));
    let channels = channels_in(&log_of(&[lap]).ld);
    let position = &find(&channels, "Lap Position").values;
    assert!(
        position.windows(2).all(|pair| pair[1] >= pair[0]),
        "never backwards"
    );
    assert_eq!((position[0], position[position.len() - 1]), (0.0, 100.0));
    for channel in &channels {
        assert!(
            channel.values.iter().all(|v| v.is_finite()),
            "{}",
            channel.name
        );
    }
    let speed = &find(&channels, "Ground Speed").values;
    assert!(speed.iter().all(|speed| (100.0..=120.0).contains(speed)));
}

#[test]
fn the_rate_is_never_below_the_trace_s_own() {
    for (step_ms, rate) in [
        (100, 10),
        (83, 20),
        (50, 20),
        (49, 20),
        (33, 50),
        (10, 100),
        (2, 100),
    ] {
        let mut lap = lap(0, 12_000);
        lap.telemetry_trace = (0..12_000 / step_ms)
            .map(|n| point(n * step_ms, 12_000))
            .collect();
        assert_eq!(log_of(&[lap]).rate_hz, rate, "{step_ms} ms");
    }
}

#[test]
fn a_log_too_long_for_the_format_is_refused_before_it_is_built() {
    let mut long = lap(0, 20_000);
    // Nine hours of a sample every two seconds.
    long.lap_time_ms = 9 * 3_600_000;
    long.telemetry_trace = (0..long.lap_time_ms / 2000)
        .map(|n| point(n * 2000, long.lap_time_ms))
        .collect();
    assert_eq!(log_of(std::slice::from_ref(&long)).rate_hz, 10);
    let laps = vec![&long; 40];
    assert!(matches!(
        build(&laps, &Details::default()),
        Err(ExportError::TooLong)
    ));
}

/// What the export key writes: the selected lap's own session, whole.
#[test]
fn a_session_is_the_laps_that_belong_with_the_selected_one() {
    let mut loaded = lap(9, 20_000);
    loaded.from_file = true;
    let mut elsewhere = lap(2, 20_000);
    elsewhere.track_name = "Monza".into();
    let laps = [lap(0, 20_000), loaded, elsewhere, lap(1, 20_000)];
    let numbers = |selected| -> Vec<i32> {
        session_of(&laps, selected)
            .iter()
            .map(|lap| lap.lap_number)
            .collect()
    };
    assert_eq!(numbers(3), [0, 1]);
    assert_eq!(numbers(1), [9], "a loaded lap is not this session's");
    assert!(numbers(4).is_empty());

    let done = Exported {
        path: "a/b.ld".into(),
        laps: vec![0, 1],
        skipped: vec![(2, Skip::Hole)],
        left_out: Vec::new(),
        rate_hz: 20,
    };
    assert_eq!(
        done.text(false),
        "MoTeC log: 2 laps, a/b.ld (laps left out: 1)"
    );
    assert_ne!(done.text(true), done.text(false));
}

#[test]
fn the_two_files_are_written_side_by_side() {
    let dir = std::env::temp_dir().join(format!("acpe-motec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut lap = lap(0, 20_000);
    lap.car_model = "../488 GT3.evo".into();
    let done = save(&[&lap], &Details::default(), &dir).expect("written");
    assert_eq!(
        done.path.parent(),
        Some(dir.as_path()),
        "no path from a name"
    );
    assert_eq!(done.path.extension().and_then(|e| e.to_str()), Some("ld"));
    channels_in(&std::fs::read(&done.path).expect("the log"));
    let ldx = std::fs::read_to_string(done.path.with_extension("ldx")).expect("the laps");
    assert_eq!(beacons_in(&ldx).len(), 2);

    let named = export(&[&lap], &Details::default(), &dir.join("my.lap")).expect("written");
    assert_eq!(named.path, dir.join("my.lap.ld"));
    assert!(dir.join("my.lap.ldx").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
