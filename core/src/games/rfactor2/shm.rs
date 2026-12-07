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
use super::reading::Snapshot;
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
    recheck: crate::memory::Recheck,
}

impl Memory {
    pub fn try_connect() -> Result<Self, Box<dyn std::error::Error>> {
        let page = |(name, _): (&str, usize)| format!("{SHM_MEM_DIR}{name}");
        let memory = Self {
            telemetry_mem: SharedMemory::connect(&page(layout::pages::TELEMETRY))?,
            scoring_mem: SharedMemory::connect(&page(layout::pages::SCORING))?,
            force_feedback_mem: SharedMemory::connect(&page(layout::pages::FORCE_FEEDBACK)).ok(),
            snapshot: Snapshot::default(),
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
        Ok(())
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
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
}
