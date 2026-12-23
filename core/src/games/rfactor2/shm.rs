//! Reading rFactor 2's pages: two of the nine, and one car out of each.
//!
//! The telemetry page is a quarter of a megabyte — 128 cars' worth — and is
//! rewritten every physics step. Copying it whole to read one car would be
//! most of what this program does in a tick, so the mapping is read in place
//! ([`SharedMemory::bytes`]) and only the player's car is copied out.
//!
//! # Torn reads
//!
//! Each page starts with two counters. The plugin bumps the first, writes the
//! page, then bumps the second; a copy taken while they differ, or while
//! either moved during the copy, is half of one update and half of the next.
//! Such a copy is taken again, a few times, and then used anyway — a slightly
//! torn frame beats no frame from a game writing faster than this reads, which
//! is the same choice `SharedMemory::get_stable` makes for the other games.

use super::layout::{self, info, scoring, scoring_vehicle, telemetry, vehicle};
use super::others;
use super::reading::Snapshot;
use crate::games::around::Around;
use crate::memory::SharedMemory;

#[cfg(target_os = "windows")]
static SHM_MEM_DIR: &str = "Local\\";
#[cfg(not(target_os = "windows"))]
static SHM_MEM_DIR: &str = "/dev/shm/";

const TELEMETRY_BYTES: usize = layout::pages::TELEMETRY.1;
const SCORING_BYTES: usize = layout::pages::SCORING.1;
const FORCE_FEEDBACK_BYTES: usize = layout::pages::FORCE_FEEDBACK.1;

/// How many times a torn copy is taken again before it is used anyway.
const TEAR_RETRIES: usize = 4;

/// The two counters at the top of a page.
fn versions(page: &[u8]) -> (u32, u32) {
    let at = |i: usize| u32::from_le_bytes(page[i..i + 4].try_into().unwrap_or_default());
    (at(0), at(4))
}

/// Copy what `copy` takes out of `page`, again while the page's counters say
/// it was being written underneath.
fn stable<R>(page: &[u8], copy: impl Fn(&[u8]) -> Option<R>) -> Option<R> {
    let mut last = None;
    for _ in 0..TEAR_RETRIES {
        let before = versions(page);
        last = copy(page);
        let after = versions(page);
        if before.0 == before.1 && before == after {
            return last;
        }
        std::hint::spin_loop();
    }
    last
}

fn i32_at(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or_default())
}

/// The session, and the player's entry in the scoring page with its id.
///
/// `None` when no car is marked as the player's — at the main menu, and in
/// the moment a session loads.
pub fn player_scoring(page: &[u8]) -> Option<([u8; info::SIZE], [u8; scoring_vehicle::SIZE], i32)> {
    let base = layout::VERSION_BLOCK;
    let info_at = base + scoring::INFO;
    let count = i32_at(page, info_at + info::NUM_VEHICLES).clamp(0, layout::MAX_VEHICLES as i32);
    (0..count as usize).find_map(|n| {
        let at = base + scoring::VEHICLES + n * scoring_vehicle::SIZE;
        let car = page.get(at..at + scoring_vehicle::SIZE)?;
        if car[scoring_vehicle::IS_PLAYER] == 0 {
            return None;
        }
        Some((
            page[info_at..info_at + info::SIZE].try_into().ok()?,
            car.try_into().ok()?,
            i32_at(car, scoring_vehicle::ID),
        ))
    })
}

/// A page's list of cars, from the first entry, and how many it says it has.
fn listed(page: &[u8], count_at: usize, list_at: usize) -> Option<(&[u8], i32)> {
    let base = layout::VERSION_BLOCK;
    Some((page.get(base + list_at..)?, i32_at(page, base + count_at)))
}

/// The telemetry of the car with this id. Matched by id rather than by
/// position: the two pages are written at different rates and list the cars
/// in their own orders.
pub fn car_telemetry(page: &[u8], id: i32) -> Option<[u8; vehicle::SIZE]> {
    let base = layout::VERSION_BLOCK;
    let count = i32_at(page, base + telemetry::NUM_VEHICLES).clamp(0, layout::MAX_VEHICLES as i32);
    (0..count as usize).find_map(|n| {
        let at = base + telemetry::VEHICLES + n * vehicle::SIZE;
        let car = page.get(at..at + vehicle::SIZE)?;
        (i32_at(car, vehicle::ID) == id).then(|| car.try_into().ok())?
    })
}

pub struct Memory {
    telemetry_mem: SharedMemory<[u8; TELEMETRY_BYTES]>,
    scoring_mem: SharedMemory<[u8; SCORING_BYTES]>,
    /// Optional: the wheel's force is worth showing and not worth refusing
    /// a connection over.
    force_feedback_mem: Option<SharedMemory<[u8; FORCE_FEEDBACK_BYTES]>>,
    snapshot: Snapshot,
    around: Around,
    recheck: crate::memory::Recheck,
}

impl Memory {
    pub fn try_connect() -> Result<Self, Box<dyn std::error::Error>> {
        Self::on(SHM_MEM_DIR)
    }

    /// The same pages under another folder — how the tests publish some of
    /// their own without touching the ones the plugin may be writing.
    pub(super) fn on(dir: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let page = |(name, _): (&str, usize)| format!("{dir}{name}");
        let memory = Self {
            telemetry_mem: SharedMemory::connect(&page(layout::pages::TELEMETRY))?,
            scoring_mem: SharedMemory::connect(&page(layout::pages::SCORING))?,
            force_feedback_mem: SharedMemory::connect(&page(layout::pages::FORCE_FEEDBACK)).ok(),
            snapshot: Snapshot::default(),
            around: Around::default(),
            recheck: crate::memory::Recheck::default(),
        };
        // A mapping shorter than the plugin's struct is a bridge that sized
        // it wrong, and the plugin will not have opened it. Said now, because
        // otherwise it reads as a game with nobody in the car, for ever.
        for (bytes, (name, wanted)) in [
            (memory.telemetry_mem.bytes().len(), layout::pages::TELEMETRY),
            (memory.scoring_mem.bytes().len(), layout::pages::SCORING),
        ] {
            if bytes < wanted {
                return Err(format!(
                    "{name} is {bytes} bytes and the rFactor 2 plugin writes {wanted} — \
                     the bridge created it too small, and the plugin will not have opened it"
                )
                .into());
            }
        }
        Ok(memory)
    }

    /// Copy the player's car out of both pages.
    ///
    /// `Err` when there is no player's car to copy, which is most of the time
    /// the game spends in its menus.
    pub fn refresh(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if self.recheck.due() && (self.telemetry_mem.replaced() || self.scoring_mem.replaced()) {
            return Err(anyhow::format_err!("{}", crate::memory::REPLACED).into());
        }
        let (info, scoring, id) = stable(self.scoring_mem.bytes(), player_scoring)
            .ok_or("rFactor 2 lists no car as the player's")?;
        let telemetry = stable(self.telemetry_mem.bytes(), |page| car_telemetry(page, id))
            .ok_or("rFactor 2 publishes no telemetry for the player's car")?;
        // Each list from one untorn look at its page. The telemetry's own copy
        // of the driver's car is a moment older than these at the most.
        let track_length = f64::from_le_bytes(
            info[info::LAP_DIST..info::LAP_DIST + 8]
                .try_into()
                .unwrap_or_default(),
        );
        let around = stable(self.scoring_mem.bytes(), |scored| {
            stable(self.telemetry_mem.bytes(), |timed| {
                Some(others::around_of(
                    listed(
                        scored,
                        scoring::INFO + info::NUM_VEHICLES,
                        scoring::VEHICLES,
                    )?,
                    listed(timed, telemetry::NUM_VEHICLES, telemetry::VEHICLES)?,
                    &telemetry,
                    track_length,
                ))
            })
        });
        // One double after the version block, written at the wheel's rate,
        // and checked the same way as the large pages.
        let force_feedback = self
            .force_feedback_mem
            .as_ref()
            .and_then(|page| {
                stable(page.bytes(), |bytes| {
                    let at = layout::VERSION_BLOCK;
                    Some(f64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
                })
            })
            .filter(|value| value.is_finite())
            .unwrap_or_default();
        self.snapshot = Snapshot {
            info,
            scoring,
            telemetry,
            force_feedback,
        };
        self.around = around.unwrap_or_default();
        Ok(())
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn around(&self) -> &Around {
        &self.around
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_mid_write_is_read_again() {
        let mut page = vec![0u8; 16];
        page[0..4].copy_from_slice(&2u32.to_le_bytes());
        page[4..8].copy_from_slice(&1u32.to_le_bytes());
        let tries = std::cell::Cell::new(0);
        let got = stable(&page, |_| {
            tries.set(tries.get() + 1);
            Some(())
        });
        // Never settles, so every retry is spent and the last copy returned.
        assert_eq!(tries.get(), TEAR_RETRIES);
        assert!(got.is_some());
    }

    #[test]
    fn the_player_is_found_by_the_flag_and_matched_by_id() {
        let mut scoring = vec![0u8; SCORING_BYTES];
        let info_at = layout::VERSION_BLOCK + scoring::INFO;
        scoring[info_at + info::NUM_VEHICLES..][..4].copy_from_slice(&2i32.to_le_bytes());
        let second = layout::VERSION_BLOCK + scoring::VEHICLES + scoring_vehicle::SIZE;
        scoring[second..][..4].copy_from_slice(&7i32.to_le_bytes());
        scoring[second + scoring_vehicle::IS_PLAYER] = 1;
        let (_, _, id) = player_scoring(&scoring).expect("the second car is the player's");
        assert_eq!(id, 7);

        let mut telemetry = vec![0u8; TELEMETRY_BYTES];
        let base = layout::VERSION_BLOCK;
        telemetry[base + telemetry::NUM_VEHICLES..][..4].copy_from_slice(&3i32.to_le_bytes());
        let third = base + telemetry::VEHICLES + 2 * vehicle::SIZE;
        telemetry[third..][..4].copy_from_slice(&7i32.to_le_bytes());
        telemetry[third + vehicle::GEAR..][..4].copy_from_slice(&4i32.to_le_bytes());
        let car = car_telemetry(&telemetry, 7).expect("car 7 is third on this page");
        assert_eq!(i32_at(&car, vehicle::GEAR), 4);
        assert!(car_telemetry(&telemetry, 8).is_none());
    }

    #[test]
    fn no_player_is_no_reading() {
        assert!(player_scoring(&vec![0u8; SCORING_BYTES]).is_none());
    }

    /// A settled page is copied once.
    #[test]
    fn a_settled_page_is_read_once() {
        let mut page = vec![0u8; 16];
        page[0..4].copy_from_slice(&7u32.to_le_bytes());
        page[4..8].copy_from_slice(&7u32.to_le_bytes());
        let tries = std::cell::Cell::new(0);
        stable(&page, |_| {
            tries.set(tries.get() + 1);
            Some(())
        });
        assert_eq!(tries.get(), 1);
    }

    /// A folder of pages of this test's own, gone when it ends. Not in
    /// `/dev/shm`: the reader maps any file, and the names there are a game's.
    #[cfg(not(target_os = "windows"))]
    struct Pages(std::path::PathBuf);

    #[cfg(not(target_os = "windows"))]
    impl Pages {
        const ID: i32 = 7;

        /// Two cars, the player's second in the scoring and first in the
        /// telemetry, in fourth gear.
        fn published(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("acpe-rf2-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).expect("a scratch folder");
            let pages = Self(folder);

            // Offsets written out: version block, then the plugin's structs.
            let mut scoring = vec![0u8; SCORING_BYTES];
            scoring[12..17].copy_from_slice(b"Monza");
            scoring[12 + 104..][..4].copy_from_slice(&2i32.to_le_bytes());
            scoring[560 + 584..][..4].copy_from_slice(&Self::ID.to_le_bytes());
            scoring[560 + 584 + 196] = 1;
            scoring[560 + 584 + 199] = 5;
            pages.write(layout::pages::SCORING, &scoring);

            let mut telemetry = vec![0u8; TELEMETRY_BYTES];
            telemetry[12..16].copy_from_slice(&2i32.to_le_bytes());
            telemetry[16..20].copy_from_slice(&Self::ID.to_le_bytes());
            telemetry[16 + 352..][..4].copy_from_slice(&4i32.to_le_bytes());
            pages.write(layout::pages::TELEMETRY, &telemetry);

            pages.force(-0.75);
            pages
        }

        fn path(&self, page: (&str, usize)) -> std::path::PathBuf {
            self.0.join(page.0)
        }

        fn write(&self, page: (&str, usize), bytes: &[u8]) {
            std::fs::write(self.path(page), bytes).expect("a page");
        }

        fn force(&self, value: f64) {
            let mut bytes = [0u8; FORCE_FEEDBACK_BYTES];
            bytes[8..].copy_from_slice(&value.to_le_bytes());
            self.write(layout::pages::FORCE_FEEDBACK, &bytes);
        }

        /// The same bytes in a new file under the same name.
        fn made_again(&self, page: (&str, usize)) {
            let bytes = std::fs::read(self.path(page)).expect("the page");
            let fresh = self.0.join("fresh");
            std::fs::write(&fresh, bytes).expect("a new page");
            std::fs::rename(fresh, self.path(page)).expect("under the old name");
        }

        fn connect(&self) -> Result<Memory, String> {
            Memory::on(&format!("{}/", self.0.display())).map_err(|e| e.to_string())
        }
    }

    #[cfg(not(target_os = "windows"))]
    impl Drop for Pages {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// **The torn read itself.** The page is rewritten under the first copy,
    /// the way the plugin does it, and what comes back is the second.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_copy_the_plugin_wrote_over_is_thrown_away() {
        use std::os::unix::fs::FileExt;
        let pages = Pages::published("torn");
        let page = layout::pages::FORCE_FEEDBACK;
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(pages.path(page))
            .expect("the page");
        let mapped = SharedMemory::<[u8; FORCE_FEEDBACK_BYTES]>::connect(
            pages.path(page).to_str().expect("a path"),
        )
        .expect("maps");
        let tries = std::cell::Cell::new(0);
        let got = stable(mapped.bytes(), |bytes| {
            tries.set(tries.get() + 1);
            // Volatile, because the file is changed behind the reference.
            let value = unsafe { std::ptr::read_volatile(&bytes[8]) };
            if tries.get() == 1 {
                // A whole update: both counters move on and agree again, so
                // only the move itself says the first copy is stale.
                file.write_all_at(&[1, 0, 0, 0, 1, 0, 0, 0, 42], 0)
                    .expect("the plugin writes");
            }
            Some(value)
        });
        assert_eq!(got, Some(42));
        assert_eq!(tries.get(), 2);
    }

    #[test]
    fn a_car_past_the_count_is_left_over_from_another_session() {
        let mut scoring = vec![0u8; SCORING_BYTES];
        // The player is in the last slot of all 128.
        scoring[560 + 127 * 584 + 196] = 1;
        scoring[12 + 104..][..4].copy_from_slice(&127i32.to_le_bytes());
        assert!(player_scoring(&scoring).is_none());
        // A count no page can hold is the page's own limit, not a crash.
        scoring[12 + 104..][..4].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(player_scoring(&scoring).is_some());

        let mut telemetry = vec![0u8; TELEMETRY_BYTES];
        telemetry[16 + 127 * 1888..][..4].copy_from_slice(&9i32.to_le_bytes());
        telemetry[12..16].copy_from_slice(&127i32.to_le_bytes());
        assert!(car_telemetry(&telemetry, 9).is_none());
        telemetry[12..16].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(car_telemetry(&telemetry, 9).is_some());
        telemetry[12..16].copy_from_slice(&(-1i32).to_le_bytes());
        assert!(car_telemetry(&telemetry, 9).is_none());
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_tick_is_the_players_car_out_of_every_page() {
        let pages = Pages::published("tick");
        let mut memory = pages.connect().expect("the pages are there");
        memory.refresh().expect("and the player is on them");
        let s = memory.snapshot();
        assert_eq!(&s.info[..5], b"Monza");
        assert_eq!(s.scoring[scoring_vehicle::PLACE], 5);
        assert_eq!(i32_at(&s.telemetry, vehicle::GEAR), 4);
        assert_eq!(s.force_feedback, -0.75);

        // And the same through the door the front ends use.
        use crate::games::Source;
        let mut game = super::super::RFactor2 {
            memory: pages.connect().expect("again"),
        };
        assert_eq!(game.id(), "rfactor2");
        assert!(game.capabilities().tyre_wear && game.capabilities().sectors);
        let reading = game.poll().expect("a reading");
        assert_eq!(reading.fixed.track, "Monza");
        assert_eq!(reading.car.gear, 4);
        assert_eq!(reading.session.position, 5);
        // The other car on the page, and not the driver's as well.
        assert!(game.capabilities().other_cars);
        let around = reading.around.expect("this game lists the others");
        assert_eq!(
            around.cars.iter().map(|car| car.id).collect::<Vec<_>>(),
            [0]
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_tick_with_no_car_to_read_says_which_page_has_none() {
        let pages = Pages::published("no-car");
        let mut memory = pages.connect().expect("connects");
        pages.write(layout::pages::TELEMETRY, &vec![0u8; TELEMETRY_BYTES]);
        let why = memory.refresh().expect_err("no telemetry").to_string();
        assert!(why.contains("no telemetry"), "{why}");
        pages.write(layout::pages::SCORING, &vec![0u8; SCORING_BYTES]);
        let why = memory.refresh().expect_err("no player").to_string();
        assert!(why.contains("no car as the player's"), "{why}");
    }

    /// The wheel's force is worth showing and not worth refusing over.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn no_force_feedback_is_no_force_and_not_a_failure() {
        let pages = Pages::published("force");
        pages.force(f64::NAN);
        let mut memory = pages.connect().expect("connects");
        memory.refresh().expect("reads");
        assert_eq!(memory.snapshot().force_feedback, 0.0);

        std::fs::remove_file(pages.path(layout::pages::FORCE_FEEDBACK)).expect("gone");
        let mut memory = pages.connect().expect("connects without it");
        memory.refresh().expect("reads");
        assert_eq!(memory.snapshot().force_feedback, 0.0);
    }

    /// Eight bytes short is a bridge that forgot the version block, and the
    /// plugin opens none of it.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_page_the_plugin_would_not_open_is_refused_by_name() {
        for page in [layout::pages::TELEMETRY, layout::pages::SCORING] {
            let pages = Pages::published("short");
            pages.write(page, &vec![0u8; page.1 - 8]);
            let why = pages.connect().err().expect("too small");
            assert!(why.contains(page.0), "{why}");
            assert!(why.contains(&page.1.to_string()), "{why}");
        }
    }

    /// Either page made again is enough, and it is asked once a second.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn pages_made_again_end_the_connection() {
        for page in [layout::pages::TELEMETRY, layout::pages::SCORING] {
            let pages = Pages::published("replaced");
            let mut memory = pages.connect().expect("connects");
            memory.refresh().expect("nothing has changed");
            pages.made_again(page);
            memory.refresh().expect("not asked again within the second");
            memory.recheck = crate::memory::Recheck::default();
            let why = memory.refresh().expect_err("replaced").to_string();
            assert_eq!(why, crate::memory::REPLACED);
        }
    }
}
