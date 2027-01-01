//! rFactor 2: the shared-memory plugin's pages, and reading the player's car
//! out of them.
//!
//! rFactor 2 publishes nothing by itself. Telemetry comes from TheIronWolf's
//! rF2 Shared Memory Map Plugin, which the driver puts in `Bin64/Plugins` and
//! switches on in `UserData/player/CustomPluginVariables.JSON`; it writes nine
//! mappings named `$rFactor2SMMP_<Name>$`. This reader uses two of them —
//! telemetry and scoring — and the layout of both is in [`layout`], pinned to
//! a recording rather than to the header.
//!
//! On Linux the game runs under Proton, so `wineshm.exe` has to be in
//! **rFactor 2's own prefix** (appid 365960) before the game starts, holding
//! all nine sections at the plugin's sizes. The plugin opens them rather than
//! creating its own, and its writes land in `/dev/shm`. See
//! `overlay::bridge::pages_for`.
//!
//! Two things that are true on the owner's machine and cost an afternoon each,
//! in `docs/plan-more-sims.md`: the plugin's `EnableDirectMemoryAccess` must be
//! 0, and the stock TrackIR plugin must be switched off under Proton, or the
//! game dies at startup.

pub mod layout;
pub mod others;
pub mod plugin;
pub mod reading;
pub mod setups;
pub mod shm;
pub mod track;

use crate::games::{Capabilities, GameId, Reading, Source};

/// The identifier this game goes out under. The registry's planned entry used
/// it before there was a reader, and the site's table links to it.
pub const GAME_ID: GameId = "rfactor2";

/// Steam's appid for rFactor 2, and so the Proton prefix the bridge goes in.
pub const APP_ID: u32 = 365_960;

/// The processes that mean rFactor 2 is running. `rFactor2.exe` is the game
/// itself; the launcher Steam starts first is `rF Config.exe`, which is not
/// listed — it is up while nothing can be read, and listing it would say the
/// game is running in its settings dialog.
pub const PROCESS_NAMES: &[&str] = &["rFactor2.exe"];

/// Whether rFactor 2's telemetry can be read on this machine.
///
/// On Linux, whether the bridge has made the telemetry section — without it
/// the plugin has nothing to write into. Whether the plugin is installed and
/// switched on is a separate question this cannot answer: a section that
/// exists and is never written reads as a game with nobody in the car.
pub fn telemetry_is_reachable() -> bool {
    #[cfg(target_os = "windows")]
    {
        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::path::Path::new("/dev/shm")
            .join(layout::pages::TELEMETRY.0)
            .exists()
    }
}

/// A place or a direction of this game's world in the program's own axes — see
/// [`Session::car_position_m`](super::Session::car_position_m).
///
/// This world's z grows to the north. On the recording the car at Monza looks
/// along `(0.9999, 0.0041)` with its left at `(-0.0035, 0.9992)`, where a map
/// needs `(0.0041, -0.9999)`. The circuit's own files are in the same axes,
/// and so is Le Mans Ultimate.
pub(super) fn turned([x, y, north]: [f32; 3]) -> [f32; 3] {
    [x, y, -north]
}

/// What rFactor 2 measures, each traced to the recording of 7 December
/// (Corvette C6, Monza, a driver and then the AI).
///
/// * `tyre_edge_temps` — three tread samples per tyre, all moving. They are
///   left/centre/right rather than inner/middle/outer; `reading::tread_of`
///   turns them. **Withdrawn per reading while the AI drives the car**: the
///   plugin then publishes zeros for every tyre temperature and pressure.
/// * `sectors` — the current sector and both split times move.
/// * `tyre_wear` — 1.0 new and falling, 0.976 after four laps.
/// * `lap_validity` — `mCountLapFlag` went 1 → 2 as laps started counting.
/// * `wind` — published as a vector. Zero on the recording, which had none
///   set; a still day and an unmeasured one are told apart by this flag.
/// * `ride_height` — front and rear, in metres, moving with load.
pub const CAPABILITIES: Capabilities = Capabilities {
    tyre_edge_temps: true,
    sectors: true,
    // Read by `setups` and listed; nothing here writes one, and this flag is
    // what an install button goes by.
    setups: false,
    tyre_wear: true,
    // rFactor 2 models rubbering-in and wetness, and publishes wetness only;
    // a grip fraction made up from it would be invented.
    track_grip: false,
    // No pad or disc wear in the plugin's telemetry.
    brake_wear: false,
    lap_validity: true,
    wind: true,
    ride_height: true,
    // The in-game panel is a CSP app, and CSP is Assetto Corsa's.
    in_game_panel: false,
    // Eight dent zones, not five figures, and which zone is where has not
    // been checked against a crash. See `reading::car_of`.
    damage: false,
    // No aid levels, no aid activity and no engine map in the plugin's
    // telemetry.
    aids: false,
    // The plugin has no delta; the front ends measure one against the best
    // lap they recorded.
    lap_delta: false,
    windows_unproven: false,
    // The scoring page lists every car, and the telemetry page places it.
    other_cars: true,
    // The force has a page of its own in the plugin.
    wheel_slip: true,
    front_slide: true,
    slip_of_grip: false,
    steering: true,
    force_feedback: true,
    wheels_off: true,
    travel_is_droop: false,
};

/// A connection to a running rFactor 2.
pub struct RFactor2 {
    memory: shm::Memory,
}

impl RFactor2 {
    /// Connect to the plugin's pages. Fails when they are not there — on
    /// Linux most often because the bridge is not running in rFactor 2's
    /// prefix — or when they are too small for the plugin to have opened.
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            memory: shm::Memory::try_connect()?,
        })
    }
}

impl Source for RFactor2 {
    fn id(&self) -> GameId {
        GAME_ID
    }

    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    fn poll(&mut self) -> Option<Reading> {
        self.memory.refresh().ok()?;
        // The capabilities come filled in: one of them depends on who is
        // driving, which only the reading knows.
        let mut reading = reading::reading_of(self.memory.snapshot());
        reading.around = Some(self.memory.around().clone());
        Some(reading)
    }
}
