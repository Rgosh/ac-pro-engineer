//! rFactor 2's circuits: the AI's waypoints and the DRS zones, out of the
//! track's own files.
//!
//! A layout lives in `Installed/Locations/<folder>/<version>/*.mas`, and two
//! files in those archives are what a map needs:
//!
//! | File | What it gives |
//! |---|---|
//! | `<layout>.AIW` | the waypoints the AI drives, with the road's width either side of each, the metres into the lap and the sector; a branch per pit lane |
//! | `<layout>.GDB` | the track's name as the game reports it, and the DRS zones in metres |
//!
//! Both are text. The archives are not: `.mas` is the game's own packed and
//! scrambled format, and this does not decode it. **The game's own
//! `Bin64/ModMgr.exe` does** — it ships with every copy, and `-x` extracts
//! named files — so the two files are taken out with it, once per layout,
//! into this program's cache, and read from there. On Linux it runs through
//! the game's own Proton prefix the way the bridge does.
//!
//! A layout whose archives are encrypted (some paid content is) extracts
//! nothing, and the map is drawn from the car's own coordinates, as on any
//! track with no files.

use crate::track::{DrsZone, LinePoint, TrackData};
use std::path::{Path, PathBuf};
use tracing::{debug, info};

/// What Steam calls the game's folder under `steamapps/common`.
pub const INSTALL_DIR: &str = "rFactor 2";

/// Archives larger than this hold scenery and textures, not a layout's AIW
/// and GDB, and asking the extractor to scan them costs seconds for nothing.
/// The layout archive at Monza is 1.6 MB; its scenery is 80 and 200.
const LARGEST_LAYOUT_ARCHIVE: u64 = 32 * 1024 * 1024;

/// How many location folders are opened looking for one track — the ones
/// whose names look most like it. A track this does not find among them goes
/// without files rather than holding the telemetry thread while every
/// circuit on the machine is unpacked.
const FOLDERS_TRIED: usize = 3;

/// The file that says a folder's archives were already gone through.
const DONE: &str = ".extracted";

/// One waypoint on the AI's path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Waypoint {
    pub pos: [f32; 3],
    /// Metres of road to the left and the right of the waypoint, as the
    /// file names them: `wp_width`'s first two.
    pub left: f32,
    pub right: f32,
    /// Metres into the lap.
    pub metres: f32,
}

/// What an `.AIW` holds that a map uses.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aiw {
    pub lap_length: f32,
    /// The main path, in order round the lap from the line.
    pub line: Vec<Waypoint>,
    /// The first pit lane's path, in the file's order — which is the order it
    /// is driven in.
    pub pit: Vec<[f32; 3]>,
}

fn triple(value: &str) -> Option<[f32; 3]> {
    let mut parts = value
        .trim()
        .trim_start_matches('(')
        .split([',', ')'])
        .map(|part| part.trim().parse::<f32>());
    Some([
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    ])
}

fn numbers(value: &str) -> Vec<f32> {
    value
        .split("//")
        .next()
        .unwrap_or_default()
        .trim()
        .trim_start_matches('(')
        .split([',', ')'])
        .filter_map(|part| part.trim().parse::<f32>().ok())
        .collect()
}

/// Read an `.AIW`.
///
/// `None` when it has no main path — a file that is not an AIW, or one cut
/// short. A waypoint missing its width is kept with no road either side,
/// which the road on the map reads as "not described" rather than as a road
/// of no width; see `Road` in the window.
pub fn parse_aiw(text: &str) -> Option<Aiw> {
    #[derive(Default)]
    struct Partial {
        pos: Option<[f32; 3]>,
        width: Option<(f32, f32)>,
        metres: Option<f32>,
        branch: u32,
    }
    let mut aiw = Aiw::default();
    let mut main: Vec<Waypoint> = Vec::new();
    let mut current: Option<Partial> = None;
    let mut in_waypoints = false;

    let finish = |partial: Option<Partial>, main: &mut Vec<Waypoint>, pit: &mut Vec<_>| {
        let Some(p) = partial else { return };
        let Some(pos) = p.pos else { return };
        match p.branch {
            0 => {
                let (left, right) = p.width.unwrap_or_default();
                main.push(Waypoint {
                    pos,
                    left,
                    right,
                    metres: p.metres.unwrap_or(f32::NAN),
                });
            }
            1 => pit.push(pos),
            _ => {}
        }
    };

    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_waypoints = line.eq_ignore_ascii_case("[Waypoint]");
            continue;
        }
        if !in_waypoints {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "lap_length" => aiw.lap_length = value.trim().parse().unwrap_or_default(),
            "wp_pos" => {
                finish(current.take(), &mut main, &mut aiw.pit);
                current = Some(Partial {
                    pos: triple(value),
                    ..Partial::default()
                });
            }
            "wp_width" => {
                if let (Some(p), [left, right, ..]) = (current.as_mut(), numbers(value).as_slice())
                {
                    p.width = Some((*left, *right));
                }
            }
            "wp_score" => {
                if let (Some(p), [_, metres, ..]) = (current.as_mut(), numbers(value).as_slice()) {
                    p.metres = Some(*metres);
                }
            }
            "wp_branchID" => {
                if let (Some(p), [branch, ..]) = (current.as_mut(), numbers(value).as_slice()) {
                    p.branch = *branch as u32;
                }
            }
            _ => {}
        }
    }
    finish(current.take(), &mut main, &mut aiw.pit);

    // The file starts wherever its author started, not at the line: Monza's
    // first waypoint is 3939 m in. Sorted by the metres it gives each one.
    main.retain(|wp| wp.metres.is_finite());
    main.sort_by(|a, b| a.metres.total_cmp(&b.metres));
    if main.len() < 2 {
        return None;
    }
    if aiw.lap_length <= 0.0 {
        aiw.lap_length = main.last().map(|wp| wp.metres).unwrap_or_default();
    }
    aiw.line = main;
    Some(aiw)
}

/// What a `.GDB` holds that this uses: the name the game reports the track
/// under, and its DRS zones in metres.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gdb {
    pub track_name: String,
    /// Detection, activation, deactivation.
    pub drs_metres: Vec<[f32; 3]>,
}

pub fn parse_gdb(text: &str) -> Gdb {
    let mut gdb = Gdb::default();
    let mut zone: Option<[Option<f32>; 3]> = None;
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default().trim();
        if line.eq_ignore_ascii_case("RearFlapZone") {
            zone = Some([None; 3]);
            continue;
        }
        if line == "}" {
            if let Some([Some(d), Some(a), Some(e)]) = zone.take() {
                gdb.drs_metres.push([d, a, e]);
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let number = || value.parse::<f32>().ok();
        match (key, zone.as_mut()) {
            ("TrackName", None) if gdb.track_name.is_empty() => gdb.track_name = value.to_string(),
            ("DetectionLapDist", Some(z)) => z[0] = number(),
            ("ActivationLapDist", Some(z)) => z[1] = number(),
            ("DeactivationLapDist", Some(z)) => z[2] = number(),
            _ => {}
        }
    }
    gdb
}

/// The two files as the program's own [`TrackData`]: the AI's path as the
/// line, and the DRS zones as fractions of the lap.
///
/// `source` is **the AIW itself**, not its folder: one location unpacks to
/// every layout it has, and a front end that reads the road's width out of
/// the file has to be told which one.
pub fn track_data_of(source: &Path, aiw: &Aiw, gdb: &Gdb) -> TrackData {
    let length = aiw.lap_length.max(1.0);
    TrackData {
        source: source.to_string_lossy().into_owned(),
        ai_line: aiw
            .line
            .iter()
            .map(|wp| LinePoint {
                x: wp.pos[0],
                y: wp.pos[1],
                z: wp.pos[2],
                metres: wp.metres,
            })
            .collect(),
        drs: gdb
            .drs_metres
            .iter()
            .map(|[detection, start, end]| DrsZone {
                detection: (detection / length).rem_euclid(1.0),
                start: (start / length).rem_euclid(1.0),
                end: (end / length).rem_euclid(1.0),
            })
            .collect(),
        ..TrackData::default()
    }
}

/// Where this program keeps what it took out of rFactor 2's archives.
fn cache_root() -> PathBuf {
    crate::config::app_dir().join("tracks").join("rfactor2")
}

/// Lower-case letters and digits only, for comparing a folder's name with
/// the name the game reports.
fn plain(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// How much a location folder's name looks like the track's: one contains
/// the other, then words in common.
fn likeness(folder: &str, track: &str) -> usize {
    let (f, t) = (plain(folder), plain(track));
    if f.is_empty() || t.is_empty() {
        return 0;
    }
    if f.contains(&t) || t.contains(&f) {
        return 1000;
    }
    track
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| word.len() >= 4)
        .filter(|word| f.contains(&word.to_ascii_lowercase()))
        .count()
}

/// The newest version folder of a location: rFactor 2 keeps every installed
/// version side by side and loads the latest.
fn newest_version(location: &Path) -> Option<PathBuf> {
    std::fs::read_dir(location)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .max_by_key(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| {
                    name.split('.')
                        .map(|part| part.parse::<u32>().unwrap_or(0))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
}

/// Read an AIW off the disk, for a front end handed one as a track's source.
pub fn read_aiw(path: &Path) -> Option<Aiw> {
    let is_aiw = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("aiw"));
    if !is_aiw {
        return None;
    }
    parse_aiw(&String::from_utf8_lossy(&std::fs::read(path).ok()?))
}

/// Run the game's extractor: take every AIW and GDB out of `archive` into
/// `into`.
fn extract(mod_mgr: &Path, archive: &Path, into: &Path) -> bool {
    #[cfg(unix)]
    let command = {
        // Through the game's own Proton, as the bridge is: a bare `wine`
        // is not guaranteed to be installed, and Proton is.
        let Some(start) = wineshm::launch::game::how_to_start(super::APP_ID) else {
            return false;
        };
        let (program, args) = start.command(mod_mgr);
        let mut command = std::process::Command::new(program);
        command.args(args).envs(start.env());
        // A Windows path, so Wine does not have to guess what `/home` is.
        let windows = format!("Z:{}", archive.to_string_lossy().replace('/', "\\"));
        command.arg("-q").arg(format!("-x{windows}"));
        command
    };
    #[cfg(not(unix))]
    let command = {
        let mut command = std::process::Command::new(mod_mgr);
        command
            .arg("-q")
            .arg(format!("-x{}", archive.to_string_lossy()));
        command
    };
    let mut command = command;
    command
        .args(["*.aiw", "*.gdb"])
        .current_dir(into)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The folders being unpacked right now, by the thread [`read`] started.
static UNPACKING: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Whether a track's files are still being taken out of its archives — the
/// answer to "is this track's map coming, or is there none".
pub fn still_unpacking() -> bool {
    !UNPACKING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_empty()
}

/// Unpack a folder on a thread of its own, once.
///
/// **Not on the caller's thread.** The first visit to a layout runs the
/// extractor a few times under Proton — 13.6 s at Monza — and the caller is
/// the thread that reads the game; telemetry stood still for all of it. The
/// map arrives when this finishes and the caller asks again.
fn unpack_in_background(mod_mgr: PathBuf, version: PathBuf, into: PathBuf) {
    {
        let mut busy = UNPACKING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if busy.contains(&into) {
            return;
        }
        busy.push(into.clone());
    }
    let spawned = std::thread::Builder::new()
        .name("rf2-unpack".to_string())
        .spawn({
            let into = into.clone();
            move || {
                unpack(&mod_mgr, &version, &into);
                UNPACKING
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .retain(|folder| folder != &into);
            }
        });
    if spawned.is_err() {
        UNPACKING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|folder| folder != &into);
    }
}

/// Take the layout files out of one version folder, unless that was done.
fn unpack(mod_mgr: &Path, version: &Path, into: &Path) {
    if into.join(DONE).exists() || std::fs::create_dir_all(into).is_err() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(version) else {
        return;
    };
    let (mut tried, mut worked) = (0, 0);
    for archive in entries.flatten().map(|entry| entry.path()) {
        let is_mas = archive
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mas"));
        let small = archive
            .metadata()
            .is_ok_and(|meta| meta.len() <= LARGEST_LAYOUT_ARCHIVE);
        if is_mas && small {
            let ok = extract(mod_mgr, &archive, into);
            debug!("rFactor 2: extracted from {} ({ok})", archive.display());
            tried += 1;
            worked += usize::from(ok);
        }
    }
    // **Marked done only if the extractor ran.** Every call failing is no
    // Proton found, or no extractor that starts — not a track with no files —
    // and marking it done would leave it without a map until somebody
    // emptied the cache by hand.
    if tried == 0 || worked > 0 {
        let _ = std::fs::write(into.join(DONE), b"");
    }
}

/// The files in `folder` with this extension, any case, sorted.
///
/// Sorted because one location can carry several events under one track
/// name — Monza's unpacks to GP, ACCD and SRE, three league variants with
/// the same name and the same path — and the same one should be picked every
/// time.
fn with_extension(folder: &Path, wanted: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case(wanted))
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// The layout in an unpacked folder whose GDB names this track, read.
fn layout_in(folder: &Path, track: &str) -> Option<TrackData> {
    for gdb_path in with_extension(folder, "gdb") {
        let text = String::from_utf8_lossy(&std::fs::read(&gdb_path).ok()?).into_owned();
        let gdb = parse_gdb(&text);
        if !gdb.track_name.trim().eq_ignore_ascii_case(track.trim()) {
            continue;
        }
        let stem = gdb_path.file_stem()?.to_string_lossy().to_lowercase();
        let aiw_path = with_extension(folder, "aiw").into_iter().find(|path| {
            path.file_stem()
                .is_some_and(|s| s.to_string_lossy().to_lowercase() == stem)
        })?;
        let text = String::from_utf8_lossy(&std::fs::read(&aiw_path).ok()?).into_owned();
        let aiw = parse_aiw(&text)?;
        return Some(track_data_of(&aiw_path, &aiw, &gdb));
    }
    None
}

/// Everything rFactor 2's files say about the track the game reports as
/// `track`, or an empty [`TrackData`] where they say nothing this can read.
///
/// The first visit to a layout starts the game's extractor over its small
/// archives on a thread of its own and returns nothing yet; ask again while
/// [`still_unpacking`] says so. Every visit after reads the cache.
pub fn read(install: &Path, track: &str) -> TrackData {
    let mod_mgr = install.join("Bin64").join("ModMgr.exe");
    let locations = install.join("Installed").join("Locations");
    let Ok(entries) = std::fs::read_dir(&locations) else {
        return TrackData::default();
    };
    let mut folders: Vec<(usize, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .map(|path| {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            (likeness(&name.unwrap_or_default(), track), path)
        })
        .filter(|(score, _)| *score > 0)
        .collect();
    folders.sort_by_key(|(score, _)| std::cmp::Reverse(*score));

    for (_, location) in folders.into_iter().take(FOLDERS_TRIED) {
        let Some(version) = newest_version(&location) else {
            continue;
        };
        let (Some(folder), Some(number)) = (location.file_name(), version.file_name()) else {
            continue;
        };
        let into = cache_root().join(folder).join(number);
        if !into.join(DONE).exists() {
            if mod_mgr.exists() {
                unpack_in_background(mod_mgr.clone(), version.clone(), into);
            }
            continue;
        }
        if let Some(found) = layout_in(&into, track) {
            info!("rFactor 2: {track} read from {}", into.display());
            return found;
        }
    }
    TrackData::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three of Monza's waypoints, verbatim but for the fields this does not
    /// read, out of order as the file has them, and one from the pit lane.
    const AIW: &str = "\
//[[gMa1.002f (c)2016    ]] [[            ]]
[Features]
pitlanes=1
[Waypoint]
trackstate=0
lap_length=5804.180664
sector_1_length=2005.199341
sector_2_length=3800.199707
wp_pos=(-19.3884,-1.2386,214.6043)
wp_perp=(-0.8810,-0.0050,0.4731)
wp_width=(2.900,4.475,15.790,9.771) // road left, road right, far left, far right
wp_score=(2,3939.381) // sector ID, distance into lap
wp_branchID=(0) // 0 = main, 1...whatever pit lanes
wp_pos=(-21.5347,-1.2524,210.0885)
wp_width=(2.675,5.700,17.030,9.816)
wp_score=(0,12.500)
wp_branchID=(0)
wp_pos=(5.0,0.0,6.0)
wp_width=(3.000,3.000,4.000,4.000)
wp_score=(0,40.000)
wp_branchID=(1)
wp_pos=(-23.5532,-1.2803,205.5141)
wp_width=(3.650,4.950,18.159,9.955)
wp_score=(1,2500.000)
wp_branchID=(0)
";

    #[test]
    fn the_path_is_put_in_order_from_the_line() {
        let aiw = parse_aiw(AIW).expect("a path");
        assert!((aiw.lap_length - 5804.18).abs() < 0.01);
        let metres: Vec<f32> = aiw.line.iter().map(|wp| wp.metres).collect();
        assert_eq!(metres, [12.5, 2500.0, 3939.381]);
        assert_eq!(aiw.line[2].pos, [-19.3884, -1.2386, 214.6043]);
        assert_eq!((aiw.line[2].left, aiw.line[2].right), (2.9, 4.475));
    }

    #[test]
    fn the_pit_lane_is_its_own_path() {
        let aiw = parse_aiw(AIW).expect("a path");
        assert_eq!(aiw.pit, [[5.0, 0.0, 6.0]]);
        assert!(aiw.line.iter().all(|wp| wp.pos != [5.0, 0.0, 6.0]));
    }

    #[test]
    fn a_file_with_no_path_is_not_a_track() {
        assert!(parse_aiw("[Features]\npitlanes=1\n").is_none());
    }

    /// Monza's own GDB, cut down: the name the game reports, and a DRS zone.
    const GDB: &str = "\
Monza_GP
{
  TrackName = RaceRfactor Monza 2014
  Length = 5.793 km / 3.600 Miles
  RearFlapZone
  {
    MinimumCrossings=4
    DetectionLapDist=2770.0
    ActivationLapDist=3201.2
    DeactivationLapDist=3843
  }
}
";

    #[test]
    fn the_name_and_the_drs_zones_are_read() {
        let gdb = parse_gdb(GDB);
        assert_eq!(gdb.track_name, "RaceRfactor Monza 2014");
        assert_eq!(gdb.drs_metres, [[2770.0, 3201.2, 3843.0]]);

        let aiw = parse_aiw(AIW).expect("a path");
        let data = track_data_of(Path::new("/cache/monza"), &aiw, &gdb);
        assert_eq!(data.ai_line.len(), 3);
        let zone = &data.drs[0];
        assert!((zone.start - 3201.2 / 5804.18).abs() < 1e-4);
    }

    #[test]
    fn the_folder_that_looks_like_the_track_is_tried_first() {
        let track = "RaceRfactor Monza 2014";
        assert!(likeness("RaceRfactor_Monza_2014", track) > likeness("Sebring_12h_Course", track));
        assert_eq!(likeness("Sebring_12h_Course", track), 0);
        assert!(likeness("Monza", "Autodromo Nazionale Monza") > 0);
    }
}
