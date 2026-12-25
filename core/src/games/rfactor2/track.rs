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
    /// In the program's axes and not in the file's, like everything here —
    /// see [`turned`](super::turned).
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
                    pos: triple(value).map(super::turned),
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
pub(super) fn likeness(folder: &str, track: &str) -> usize {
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
fn unpack_in_background(
    version: PathBuf,
    into: PathBuf,
    extract: impl Fn(&Path, &Path) -> bool + Send + 'static,
) {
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
                unpack(&version, &into, extract);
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
///
/// `extract` takes one archive's files into a folder and says whether it ran:
/// [`extract`] everywhere but in the tests, which have no game to run.
fn unpack(version: &Path, into: &Path, extract: impl Fn(&Path, &Path) -> bool) {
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
            let ok = extract(&archive, into);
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
    read_through(&cache_root(), install, track)
}

fn read_through(cache: &Path, install: &Path, track: &str) -> TrackData {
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
        let into = cache.join(folder).join(number);
        if !into.join(DONE).exists() {
            if mod_mgr.exists() {
                let mod_mgr = mod_mgr.clone();
                unpack_in_background(version, into, move |archive, into| {
                    extract(&mod_mgr, archive, into)
                });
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
        assert_eq!(aiw.line[2].pos, [-19.3884, -1.2386, -214.6043]);
        assert_eq!((aiw.line[2].left, aiw.line[2].right), (2.9, 4.475));
    }

    #[test]
    fn the_pit_lane_is_its_own_path() {
        let aiw = parse_aiw(AIW).expect("a path");
        assert_eq!(aiw.pit, [[5.0, 0.0, -6.0]]);
        assert!(aiw.line.iter().all(|wp| wp.pos != [5.0, 0.0, -6.0]));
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

    /// A folder of this test's own, gone when it ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn named(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("pe-rf2-track-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).expect("a scratch folder");
            Self(folder)
        }

        fn folder(&self, name: &str) -> PathBuf {
            let folder = self.0.join(name);
            std::fs::create_dir_all(&folder).expect("a folder");
            folder
        }

        fn file(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
            std::fs::write(&path, text).expect("a file");
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// What the file leaves out decides whether a waypoint is on the line, on
    /// a road of unknown width, or nowhere.
    #[test]
    fn a_waypoint_with_something_missing() {
        let aiw = parse_aiw(
            "\
[waypoint]
wp_pos=(1.0,2.0,3.0)
wp_score=(0,10.0)
wp_pos=(4.0,5.0,6.0)
wp_width=(3.0,3.0)
wp_pos=(7.0,8.0)
wp_score=(0,20.0)
wp_pos=(9.0,9.0,9.0)
wp_score=(0,15.0)
wp_branchID=(2)
wp_pos=(10.0,11.0,12.0)
wp_width=(4.0,5.0)
wp_score=(0,30.0)
[Other]
lap_length=99.0
wp_pos=(0.0,0.0,0.0)
wp_score=(0,40.0)
",
        )
        .expect("two waypoints are a path");
        assert_eq!(
            aiw.line,
            [
                // No width: kept, with no road either side.
                Waypoint {
                    pos: [1.0, 2.0, -3.0],
                    left: 0.0,
                    right: 0.0,
                    metres: 10.0
                },
                // No metres, half a position and the second pit lane are not
                // on the line; nor is anything after the section.
                Waypoint {
                    pos: [10.0, 11.0, -12.0],
                    left: 4.0,
                    right: 5.0,
                    metres: 30.0
                },
            ]
        );
        assert!(aiw.pit.is_empty());
        assert_eq!(aiw.lap_length, 30.0, "no length, so the last waypoint's");
    }

    #[test]
    fn one_waypoint_is_not_a_path() {
        assert!(parse_aiw("[Waypoint]\nwp_pos=(1,2,3)\nwp_score=(0,10)\n").is_none());
    }

    #[test]
    fn a_zone_is_all_three_of_its_marks() {
        let gdb = parse_gdb(
            "\
Track
{
  TrackName = The Track // as the game says it
  TrackName = Another
  rearflapzone
  {
    DetectionLapDist=100.0
    ActivationLapDist=200.0
  }
  RearFlapZone
  {
    TrackName = Not a name
    DetectionLapDist=300.0 // metres
    ActivationLapDist=400.0
    DeactivationLapDist=500.0
  }
  DetectionLapDist=900.0
}
",
        );
        assert_eq!(gdb.track_name, "The Track");
        assert_eq!(gdb.drs_metres, [[300.0, 400.0, 500.0]]);
    }

    #[test]
    fn a_name_is_not_taken_from_inside_a_zone() {
        let gdb = parse_gdb("RearFlapZone\n{\nTrackName=Zone\n}\nTrackName=Track\n");
        assert_eq!(gdb.track_name, "Track");
    }

    #[test]
    fn the_map_is_the_path_in_metres_and_the_zones_in_laps() {
        let aiw = Aiw {
            lap_length: 4000.0,
            line: vec![Waypoint {
                pos: [1.0, 2.0, 3.0],
                left: 4.0,
                right: 5.0,
                metres: 6.0,
            }],
            pit: Vec::new(),
        };
        let gdb = Gdb {
            track_name: String::new(),
            // The last one ends past the line, on the next lap.
            drs_metres: vec![[1000.0, 2000.0, 3000.0], [3500.0, 3800.0, 4400.0]],
        };
        let data = track_data_of(Path::new("/cache/GP.AIW"), &aiw, &gdb);
        assert_eq!(data.source, "/cache/GP.AIW");
        let point = &data.ai_line[0];
        assert_eq!(
            [point.x, point.y, point.z, point.metres],
            [1.0, 2.0, 3.0, 6.0]
        );
        let zones: Vec<[f32; 3]> = data
            .drs
            .iter()
            .map(|zone| [zone.detection, zone.start, zone.end])
            .collect();
        assert_eq!(zones[0], [0.25, 0.5, 0.75]);
        assert_eq!(&zones[1][..2], [0.875, 0.95]);
        assert!((zones[1][2] - 0.1).abs() < 1e-5, "{}", zones[1][2]);
    }

    /// Beside the program's own files, and never in the game's.
    #[test]
    fn what_is_unpacked_is_kept_with_the_programs_own_files() {
        assert_eq!(
            cache_root(),
            crate::config::app_dir().join("tracks/rfactor2")
        );
    }

    #[test]
    fn likeness_counts_the_words_worth_counting() {
        // "Park" and "Circuit", and not "GP", which is on half the folders.
        assert_eq!(likeness("Circuit_GP_Donington_Park", "Park GP Circuit"), 2);
        assert_eq!(likeness("Oulton_Park", "Donington Park"), 1);
        assert_eq!(likeness("", "Monza"), 0);
        assert_eq!(likeness("Monza", "--"), 0);
        assert_eq!(likeness("Monza", "Autodromo di Monza"), 1000);
        assert_eq!(likeness("Monza_1966", "monza"), 1000);
    }

    #[test]
    fn the_newest_version_is_the_highest_number_and_not_the_last_word() {
        let dir = Scratch::named("versions");
        assert_eq!(newest_version(&dir.0), None);
        for version in ["1.9", "1.10", "1.2"] {
            dir.folder(version);
        }
        dir.file("2.0", "a file, not a version");
        assert_eq!(newest_version(&dir.0), Some(dir.0.join("1.10")));
        assert_eq!(newest_version(&dir.0.join("nowhere")), None);
    }

    #[test]
    fn only_an_aiw_is_read_as_one() {
        let dir = Scratch::named("read-aiw");
        let aiw = read_aiw(&dir.file("GP.AIW", AIW)).expect("a path");
        assert_eq!(aiw.line.len(), 3);
        assert_eq!(read_aiw(&dir.file("GP.txt", AIW)), None);
        assert_eq!(read_aiw(&dir.0.join("missing.aiw")), None);
    }

    #[test]
    fn files_are_found_in_any_case_and_in_the_same_order() {
        let dir = Scratch::named("extension");
        for name in ["SRE.gdb", "ACCD.GDB", "GP.gdb", "GP.aiw"] {
            dir.file(name, "");
        }
        assert_eq!(
            with_extension(&dir.0, "gdb"),
            ["ACCD.GDB", "GP.gdb", "SRE.gdb"].map(|name| dir.0.join(name))
        );
    }

    #[test]
    fn the_layout_is_the_one_whose_gdb_has_the_name() {
        let dir = Scratch::named("layout");
        dir.file("Short.GDB", "TrackName = Monza Junior\n");
        dir.file("Short.AIW", "not a path");
        dir.file("GP.gdb", GDB);
        dir.file("gp.aiw", AIW);
        let found = layout_in(&dir.0, " racerfactor monza 2014 ").expect("the GP layout");
        assert_eq!(found.source, dir.0.join("gp.aiw").to_string_lossy());
        assert_eq!((found.ai_line.len(), found.drs.len()), (3, 1));
        assert!(layout_in(&dir.0, "Spa").is_none());
    }

    /// The archives a layout is in are the small ones, and the extractor is
    /// asked about those alone.
    #[test]
    fn only_the_small_archives_are_opened_and_only_once() {
        let dir = Scratch::named("unpack");
        let version = dir.folder("1.0");
        let into = dir.0.join("cache");
        for (name, bytes) in [
            ("layout.MAS", 32 * 1024 * 1024),
            ("scenery.mas", 32 * 1024 * 1024 + 1),
            ("readme.txt", 10),
        ] {
            // Sparse: the length is all that is looked at.
            std::fs::File::create(version.join(name))
                .and_then(|file| file.set_len(bytes))
                .expect("an archive");
        }
        let opened = std::cell::RefCell::new(Vec::new());
        let extract = |archive: &Path, folder: &Path| {
            assert_eq!(folder, into);
            opened.borrow_mut().push(archive.to_path_buf());
            true
        };
        unpack(&version, &into, extract);
        assert_eq!(*opened.borrow(), [version.join("layout.MAS")]);
        assert!(into.join(DONE).exists());
        unpack(&version, &into, extract);
        assert_eq!(opened.borrow().len(), 1, "it was done the first time");
    }

    #[test]
    fn a_folder_is_done_when_the_extractor_ran_and_not_when_it_could_not() {
        let dir = Scratch::named("done");
        let version = dir.folder("1.0");
        // Nothing to open: there is nothing to come back for.
        unpack(&version, &dir.0.join("empty"), |_, _| false);
        assert!(dir.0.join("empty").join(DONE).exists());

        dir.file("1.0/a.mas", "");
        dir.file("1.0/b.mas", "");
        // No Proton: every call fails, and it is asked again next time.
        unpack(&version, &dir.0.join("failed"), |_, _| false);
        assert!(!dir.0.join("failed").join(DONE).exists());
        // One encrypted archive out of two is a folder that was read.
        unpack(&version, &dir.0.join("half"), |archive, _| {
            archive.ends_with("a.mas")
        });
        assert!(dir.0.join("half").join(DONE).exists());
    }

    /// The whole way: from the game's folders to the map, and nothing on the
    /// caller's thread. One test, because the list of folders being unpacked
    /// is the program's and not a test's.
    #[test]
    fn a_track_is_unpacked_behind_the_caller_and_then_read() {
        use std::time::{Duration, Instant};
        let dir = Scratch::named("read");
        let (game, cache) = (dir.folder("game"), dir.folder("cache"));
        let track = "RaceRfactor Monza 2014";
        let location = "game/Installed/Locations/RaceRfactor_Monza_2014";
        let version = dir.folder(&format!("{location}/1.10"));
        dir.folder(&format!("{location}/1.9"));
        dir.folder("game/Installed/Locations/Sebring_12h_Course/1.0");
        let into = cache.join("RaceRfactor_Monza_2014").join("1.10");

        // No extractor beside the game: nothing yet, and nothing started.
        assert!(read_through(&cache, &game, track).ai_line.is_empty());
        assert!(!still_unpacking());

        dir.file(&format!("{location}/1.10/layout.mas"), "");
        let (let_go, wait) = std::sync::mpsc::channel::<()>();
        unpack_in_background(version.clone(), into.clone(), move |_, into| {
            let _ = wait.recv_timeout(Duration::from_secs(20));
            std::fs::write(into.join("GP.GDB"), GDB).is_ok()
                && std::fs::write(into.join("GP.AIW"), AIW).is_ok()
        });
        assert!(still_unpacking());
        // Asked again meanwhile, it is not started again.
        unpack_in_background(version, into.clone(), |_, into| {
            std::fs::write(into.join("twice"), "").is_ok()
        });
        assert!(
            read_through(&cache, &dir.0.join("nowhere"), track)
                .ai_line
                .is_empty()
        );

        let_go.send(()).expect("the extractor is waiting");
        let started = Instant::now();
        while still_unpacking() && started.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!still_unpacking());
        assert!(!into.join("twice").exists());

        let found = read_through(&cache, &game, track);
        assert_eq!(found.source, into.join("GP.AIW").to_string_lossy());
        assert_eq!(found.ai_line.len(), 3);
        // Another circuit's folder is not opened for want of a better one,
        // even with a map in it that would answer.
        for (name, text) in [(DONE, ""), ("Spa.gdb", "TrackName=Spa\n"), ("Spa.aiw", AIW)] {
            dir.file(&format!("cache/Sebring_12h_Course/1.0/{name}"), text);
        }
        assert!(layout_in(&cache.join("Sebring_12h_Course/1.0"), "Spa").is_some());
        assert!(read_through(&cache, &game, "Spa").ai_line.is_empty());
    }
}
