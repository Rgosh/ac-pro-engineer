//! The recording the sim is writing **while the car is being driven**.
//!
//! The live mapping has no temperature, pressure or speed of a wheel on the
//! move, and no place of the car; the recording has all four, a row a tick. So where telemetry is
//! switched on (Alt+L in the car) the file is read as it grows, and its last
//! whole row is put beside the live reading.
//!
//! Only the file of this very session: its clock has to stand where the live
//! one stands. Anything else, and a file nobody lets us open, leaves the
//! reading as it was, with nothing said about the tyres.
//!
//! **Unconfirmed.** The reading of the rows is proven on real recordings. That
//! the sim lets another program open the file it is writing, and how late the
//! rows reach it, has been seen by nobody here.

use super::*;
use crate::games::iracing::reading::put_tyres;
use std::fs::File;
use std::time::{Duration, Instant as Clock};

/// How often a new recording is looked for while there is none.
const LOOK_AGAIN: Duration = Duration::from_secs(4);
/// How far behind the live clock a row may be and still be told of: a tread
/// changes over seconds.
const LATEST_S: f64 = 3.0;
/// A slide is over in less than this, so with rows later than it there is no
/// word about slip at all.
const PROMPT_S: f64 = 0.25;

/// A recording open for reading while it is written.
struct Growing {
    file: File,
    table: Table,
    rows: u64,
    row: Vec<u8>,
    /// No row of it has come later than [`PROMPT_S`] yet.
    prompt: bool,
    /// Where the map's zero is, in degrees.
    origin: Option<(f64, f64)>,
}

impl Growing {
    fn open(path: &Path) -> Option<Self> {
        let mut file = File::open(path).ok()?;
        let length = file.metadata().ok().filter(|it| it.is_file())?.len();
        let head = bytes_at(&mut file, 0, HEADER + disk::SIZE).ok()?;
        let layout = Layout::read(&head, length)?;
        let entries = bytes_at(&mut file, layout.vars.0, layout.vars.1).ok()?;
        Some(Self {
            file,
            table: Table::from_entries(&entries),
            rows: layout.rows,
            row: vec![0; layout.row_length],
            prompt: true,
            origin: None,
        })
    }

    /// The last row that is there whole.
    fn last(&mut self) -> Option<Row<'_>> {
        let length = self.file.metadata().ok()?.len();
        let size = self.row.len() as u64;
        let whole = length.checked_sub(self.rows)? / size;
        let at = self.rows + whole.checked_sub(1)? * size;
        self.file.seek(SeekFrom::Start(at)).ok()?;
        self.file.read_exact(&mut self.row).ok()?;
        Some(self.table.row(&self.row))
    }
}

/// Finds the recording being written and keeps to it.
pub struct Follower {
    folders: Vec<PathBuf>,
    growing: Option<Growing>,
    looked: Option<Clock>,
}

impl Follower {
    pub fn new(folders: Vec<PathBuf>) -> Self {
        Self {
            folders,
            growing: None,
            looked: None,
        }
    }

    /// Put what the recording says of the tyres on a live reading.
    pub fn add_to(&mut self, live: &Row<'_>, info: &SessionInfo, reading: &mut Reading) {
        if self.growing.is_none() {
            if self.looked.is_some_and(|at| at.elapsed() < LOOK_AGAIN) {
                return;
            }
            self.looked = Some(Clock::now());
            self.growing = recordings(&self.folders, 1)
                .first()
                .and_then(|(path, _)| Growing::open(path));
        }
        let Some(growing) = &mut self.growing else {
            return;
        };
        if add(growing, live, info, reading).is_none() {
            // Another session's, or closed and a new one begun.
            self.growing = None;
        }
    }
}

fn add(
    growing: &mut Growing,
    live: &Row<'_>,
    info: &SessionInfo,
    reading: &mut Reading,
) -> Option<()> {
    let mut prompt = growing.prompt;
    let mut origin = growing.origin.or(info.track_at);
    let row = growing.last()?;
    let behind = live.get("SessionTime")? - row.get("SessionTime")?;
    let same = live.get("SessionUniqueID") == row.get("SessionUniqueID");
    // A row ahead of the live page is one written since it was copied.
    if !same || !(-0.5..=LATEST_S).contains(&behind) {
        return None;
    }
    prompt &= behind <= PROMPT_S;
    let (slip, can) = (reading.car.wheel_slip, reading.capabilities.wheel_slip);
    put_tyres(&row, &mut reading.car, &mut reading.capabilities);
    if prompt {
        // A map, which the page has nothing for.
        if let Some(position) = position_of(&row, &mut origin) {
            reading.session.car_position_m = position;
        }
    } else {
        reading.car.wheel_slip = slip;
        reading.capabilities.wheel_slip = can;
    }
    (growing.prompt, growing.origin) = (prompt, origin);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{SESSION, TYRES, VARS, drive, tyres, with};
    use super::*;
    use std::io::Write;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("acpe-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&path).expect("a folder");
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The live page at a moment: the same row, with nothing of the tyres.
    fn live(follower: &mut Follower, time_s: f64) -> Reading {
        let entry = |name: &str, kind: i32, at: i32| {
            let mut entry = vec![0u8; var::SIZE];
            entry[..4].copy_from_slice(&kind.to_le_bytes());
            entry[4..8].copy_from_slice(&at.to_le_bytes());
            entry[8..12].copy_from_slice(&1i32.to_le_bytes());
            entry[16..16 + name.len()].copy_from_slice(name.as_bytes());
            entry
        };
        let table = Table::from_entries(&entry("SessionTime", 5, 0));
        let bytes = time_s.to_le_bytes();
        let row = table.row(&bytes);
        let info = SessionInfo::parse(SESSION);
        let mut reading = reading_of(&row, &info);
        assert!(!reading.capabilities.tyre_edge_temps);
        follower.add_to(&row, &info, &mut reading);
        reading
    }

    #[test]
    fn the_file_being_written_gives_the_tyres_beside_the_live_page() {
        let folder = Folder::new("follow");
        let mut whole = with(&drive(&[40.0]), TYRES, |_| tyres());
        // While it is written nobody has counted its rows.
        whole[140..144].fill(0);
        let size: usize = VARS
            .iter()
            .chain(TYRES)
            .map(|(_, kind)| match kind {
                1 => 1,
                5 => 8,
                _ => 4,
            })
            .sum();
        let rows = whole.len() - drive(&[40.0]).len() * size;

        // Ten rows and a half: the clock of the tenth is 100.15.
        let path = folder.0.join("now.ibt");
        std::fs::write(&path, &whole[..rows + 10 * size + size / 2]).expect("a file");
        let mut follower = Follower::new(vec![folder.0.clone()]);
        let r = live(&mut follower, 100.2);
        assert!(r.capabilities.tyre_edge_temps && r.capabilities.wheel_slip);
        assert_eq!(r.car.tyre_temp_middle_c, [80.0; 4]);
        assert_eq!(r.car.wheel_slip, [1.0, 0.0, 0.0, 0.0]);
        assert_ne!(r.session.car_position_m, [0.0; 3], "and a map");

        // A second late: the temperature still holds, a slide does not.
        let r = live(&mut follower, 101.2);
        assert!(r.capabilities.tyre_edge_temps && !r.capabilities.wheel_slip);
        assert_eq!(r.car.wheel_slip, [0.0; 4]);
        assert_eq!(r.session.car_position_m, [0.0; 3]);

        // It grows, and the newest row is the one read.
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .and_then(|mut file| {
                file.write_all(&whole[rows + 10 * size + size / 2..rows + 600 * size])
            })
            .expect("more of it");
        assert!(live(&mut follower, 110.0).capabilities.tyre_edge_temps);

        // Not this session's any more.
        assert!(!live(&mut follower, 500.0).capabilities.tyre_edge_temps);
        assert!(follower.growing.is_none());
        assert!(
            !live(&mut follower, 110.0).capabilities.tyre_edge_temps,
            "looked just now"
        );
    }

    #[test]
    fn a_file_that_is_no_recording_changes_nothing() {
        let folder = Folder::new("follow-nonsense");
        std::fs::write(folder.0.join("a.ibt"), [7u8; 40]).expect("a file");
        let mut follower = Follower::new(vec![folder.0.clone()]);
        assert!(!live(&mut follower, 100.0).capabilities.tyre_edge_temps);
        assert!(
            !live(&mut Follower::new(Vec::new()), 100.0)
                .capabilities
                .wheel_slip
        );
    }
}
