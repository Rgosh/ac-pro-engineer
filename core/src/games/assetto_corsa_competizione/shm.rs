//! Reading Assetto Corsa Competizione's shared memory, and refusing to read
//! anybody else's.
//!
//! ACC publishes under **the same three names Assetto Corsa uses**, because it
//! inherited the interface: `acpmf_physics`, `acpmf_graphics`, `acpmf_static`.
//! The names match and the layouts do not, which is the most dangerous
//! property this pair of games has — a reader that attaches to the wrong one
//! gets numbers, not an error, and then says confident things about them.
//!
//! On Linux the two games mirror into the *same* `/dev/shm` files, so the
//! mapping left behind by a session of one game is still sitting there when
//! the other starts. Running both at once is not a supported state; this file
//! is what stops it being a silent one.
//!
//! # How the two are told apart
//!
//! Both games write a version at the top of the static page saying which
//! shared-memory contract they implement: Assetto Corsa writes `1.7`,
//! Competizione writes `1.9`. That is what a version field is for, and it is
//! the one byte range both games write at the same offset in the same
//! encoding, so it can be read before anything else is trusted.
//!
//! A page that is **all zeros declares nothing**, and is allowed through: the
//! mapping exists before the game has published into it, and there is nothing
//! there to misread yet.

use super::structs::{AccGraphics, AccPhysics, AccStatic, read_acc_string};
use crate::memory::SharedMemory;

#[cfg(target_os = "windows")]
static SHM_MEM_DIR: &str = "Local\\";
#[cfg(not(target_os = "windows"))]
static SHM_MEM_DIR: &str = "/dev/shm/";

static SHM_MEM_PHYSICS: &str = "acpmf_physics";
static SHM_MEM_GRAPHICS: &str = "acpmf_graphics";
static SHM_MEM_STATIC: &str = "acpmf_static";

/// The shared-memory contract this reader was written against.
///
/// Read off a live ACC page rather than a header: the static page of the
/// recording in the repository root reads `1.9`.
pub const SHARED_MEMORY_VERSION: &str = "1.9";

/// Whether a static page was written by a game speaking this reader's
/// contract.
///
/// `Ok(())` for ACC and for a page nothing has published into yet; `Err` with
/// the version it found for anything else, which on this pair of games means
/// Assetto Corsa.
pub fn page_is_ours(stat: &AccStatic) -> Result<(), String> {
    let declared = read_acc_string(&stat.sm_version);
    if declared.is_empty() || declared == SHARED_MEMORY_VERSION {
        return Ok(());
    }
    Err(format!(
        "these pages declare shared-memory version {declared}, and Assetto \
         Corsa Competizione publishes {SHARED_MEMORY_VERSION} — this is \
         another game's mapping under the same name, and reading it with this \
         parser would produce numbers rather than an error"
    ))
}

pub struct Memory {
    physics_mem: SharedMemory<AccPhysics>,
    graphics_mem: SharedMemory<AccGraphics>,
    static_mem: SharedMemory<AccStatic>,

    acc_physics: AccPhysics,
    acc_graphics: AccGraphics,
    acc_static: AccStatic,

    recheck: crate::memory::Recheck,
}

impl Memory {
    pub fn try_connect() -> Result<Self, Box<dyn std::error::Error>> {
        Self::on(SHM_MEM_DIR)
    }

    /// The same three pages under another folder — how the tests publish
    /// some of their own without touching the ones a game may be writing.
    pub(super) fn on(dir: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let mut memory = Self {
            physics_mem: SharedMemory::<AccPhysics>::connect(&Self::get_mem(dir, SHM_MEM_PHYSICS))?,
            graphics_mem: SharedMemory::<AccGraphics>::connect(&Self::get_mem(
                dir,
                SHM_MEM_GRAPHICS,
            ))?,
            static_mem: SharedMemory::<AccStatic>::connect(&Self::get_mem(dir, SHM_MEM_STATIC))?,
            acc_physics: AccPhysics::default(),
            acc_graphics: AccGraphics::default(),
            acc_static: AccStatic::default(),
            recheck: crate::memory::Recheck::default(),
        };
        // Refusing here rather than on the first tick means the caller is told
        // at the point it can still do something about it — pick another game,
        // or say which one is actually publishing.
        memory.refresh()?;
        Ok(memory)
    }

    pub fn refresh(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        // **Pages that were made again are not these pages.** Once a second,
        // because it is a `stat` of three files; refusing here is what makes
        // every front end drop this connection and open the new ones, which
        // is all a restart of the program was ever doing.
        if self.recheck.due()
            && (self.static_mem.replaced()
                || self.physics_mem.replaced()
                || self.graphics_mem.replaced())
        {
            return Err(anyhow::format_err!("{}", crate::memory::REPLACED).into());
        }
        // Checked every tick and not only on connecting: a session of the
        // other game can start while this connection is open, and the mapping
        // it writes has the same name and this one's file handle still points
        // at it.
        let stat = self
            .static_mem
            .get()
            .map_err(|e| anyhow::format_err!("Cannot read static: {e:?}"))?;
        page_is_ours(&stat).map_err(|why| anyhow::format_err!("{why}"))?;
        self.acc_static = stat;

        // These two are rewritten by the game while we read them, so they go
        // through the tear-checking read. The static page is written once at
        // session load and does not need it.
        self.acc_physics = self
            .physics_mem
            .get_stable()
            .map_err(|e| anyhow::format_err!("Cannot read physics: {e:?}"))?;
        self.acc_graphics = self
            .graphics_mem
            .get_stable()
            .map_err(|e| anyhow::format_err!("Cannot read graphics: {e:?}"))?;
        Ok(())
    }

    fn get_mem(dir: &str, name: &str) -> String {
        format!("{dir}{name}")
    }

    pub fn physics(&self) -> &AccPhysics {
        &self.acc_physics
    }

    pub fn graphics(&self) -> &AccGraphics {
        &self.acc_graphics
    }

    pub fn stat(&self) -> &AccStatic {
        &self.acc_static
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mapping nothing has published into yet says nothing about which game
    /// made it, and there is nothing in it to misread.
    #[test]
    fn an_empty_page_is_not_somebody_elses() {
        assert!(page_is_ours(&AccStatic::default()).is_ok());
    }

    #[test]
    fn our_own_version_is_accepted() {
        let mut stat = AccStatic::default();
        for (slot, unit) in stat
            .sm_version
            .iter_mut()
            .zip(SHARED_MEMORY_VERSION.encode_utf16())
        {
            *slot = unit;
        }
        assert!(page_is_ours(&stat).is_ok());
    }

    /// Assetto Corsa's contract, in Competizione's reader. The layouts differ
    /// from offset 252 of the graphics page onward, so this is the check that
    /// keeps the difference from being read as telemetry.
    #[test]
    fn another_games_version_is_refused_by_name() {
        let mut stat = AccStatic::default();
        for (slot, unit) in stat.sm_version.iter_mut().zip("1.7".encode_utf16()) {
            *slot = unit;
        }
        let refusal = page_is_ours(&stat).expect_err("1.7 is not Competizione");
        assert!(refusal.contains("1.7"), "{refusal}");
        assert!(refusal.contains("1.9"), "{refusal}");
    }

    /// A folder of pages of this test's own, gone when it ends. Not in
    /// `/dev/shm`: the reader maps any file, and the names there are a game's.
    #[cfg(not(target_os = "windows"))]
    struct Pages(std::path::PathBuf);

    #[cfg(not(target_os = "windows"))]
    impl Pages {
        /// Third gear at 213.5 km/h, live, on a seven-lap race. The offsets
        /// are the game's, written out.
        fn published(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("acpe-acc-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).expect("a scratch folder");
            let pages = Self(folder);

            let mut physics = vec![0u8; 800];
            physics[0..4].copy_from_slice(&11i32.to_le_bytes());
            physics[16..20].copy_from_slice(&4i32.to_le_bytes());
            physics[28..32].copy_from_slice(&213.5f32.to_le_bytes());
            pages.write(SHM_MEM_PHYSICS, &physics);

            let mut graphics = vec![0u8; 1588];
            graphics[0..4].copy_from_slice(&12i32.to_le_bytes());
            graphics[4..8].copy_from_slice(&2i32.to_le_bytes());
            graphics[172..176].copy_from_slice(&7i32.to_le_bytes());
            pages.write(SHM_MEM_GRAPHICS, &graphics);

            pages.version("1.9");
            pages
        }

        fn write(&self, page: &str, bytes: &[u8]) {
            std::fs::write(self.0.join(page), bytes).expect("a page");
        }

        /// The static page as a game speaking this version writes it.
        fn version(&self, version: &str) {
            let mut stat = vec![0u8; 820];
            for (slot, unit) in stat
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(version.encode_utf16())
            {
                slot.copy_from_slice(&unit.to_le_bytes());
            }
            stat[400..404].copy_from_slice(&3i32.to_le_bytes());
            self.write(SHM_MEM_STATIC, &stat);
        }

        /// The same bytes in a new file under the same name.
        fn made_again(&self, page: &str) {
            let bytes = std::fs::read(self.0.join(page)).expect("the page");
            self.write("fresh", &bytes);
            std::fs::rename(self.0.join("fresh"), self.0.join(page)).expect("the old name");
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

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_connection_has_read_all_three_pages() {
        let pages = Pages::published("three");
        let mut memory = pages.connect().expect("the pages are there");
        assert_eq!(memory.physics().speed_kmh, 213.5);
        assert_eq!(memory.graphics().number_of_laps, 7);
        assert_eq!(memory.stat().sector_count, 3);

        // And a tick reads them again.
        let mut physics = vec![0u8; 800];
        physics[28..32].copy_from_slice(&90.25f32.to_le_bytes());
        pages.write(SHM_MEM_PHYSICS, &physics);
        memory.refresh().expect("reads");
        assert_eq!(memory.physics().speed_kmh, 90.25);
    }

    /// The other game can start while this connection is open, and it writes
    /// into the same files.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn the_other_game_is_refused_on_connecting_and_on_every_tick() {
        let pages = Pages::published("other");
        let mut memory = pages.connect().expect("ours");
        pages.version("1.7");
        let why = memory.refresh().expect_err("not ours any more").to_string();
        assert!(why.contains("1.7"), "{why}");
        assert!(pages.connect().is_err());
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_page_missing_or_cut_short_is_not_a_connection() {
        for (page, says) in [
            (SHM_MEM_PHYSICS, "physics"),
            (SHM_MEM_GRAPHICS, "graphics"),
            (SHM_MEM_STATIC, "static"),
        ] {
            let pages = Pages::published("short");
            pages.write(page, &[0u8; 100]);
            let why = pages.connect().err().expect("too short");
            assert!(why.contains(says), "{why}");
            std::fs::remove_file(pages.0.join(page)).expect("gone");
            assert!(pages.connect().is_err(), "{page}");
        }
    }

    /// Any one page made again is enough, and it is asked once a second.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn pages_made_again_end_the_connection() {
        for page in [SHM_MEM_PHYSICS, SHM_MEM_GRAPHICS, SHM_MEM_STATIC] {
            let pages = Pages::published("replaced");
            let mut memory = pages.connect().expect("connects");
            pages.made_again(page);
            memory.refresh().expect("not asked again within the second");
            memory.recheck = crate::memory::Recheck::default();
            let why = memory.refresh().expect_err("replaced").to_string();
            assert_eq!(why, crate::memory::REPLACED, "{page}");
        }
    }

    /// The door the front ends use, all the way to the program's own reading.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_poll_is_a_reading_with_what_this_game_measures() {
        use crate::games::Source;
        use crate::games::reading::Status;
        let pages = Pages::published("poll");
        let mut game = super::super::Competizione {
            memory: pages.connect().expect("connects"),
        };
        assert_eq!(game.id(), "assetto_corsa_competizione");
        let reading = game.poll().expect("a reading");
        assert_eq!(reading.car.gear, 3);
        assert_eq!(reading.session.status, Status::Live);
        // Pads and discs, and neither tyre wear nor the tread.
        for capabilities in [game.capabilities(), reading.capabilities] {
            assert!(capabilities.brake_wear && capabilities.sectors);
            assert!(!capabilities.tyre_wear && !capabilities.tyre_edge_temps);
        }
        pages.version("1.7");
        assert!(game.poll().is_none(), "Assetto Corsa took the pages");
    }
}
