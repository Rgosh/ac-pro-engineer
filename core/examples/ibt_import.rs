//! The laps in an iRacing recording, and which were left out and why.
//!
//! ```bash
//! cargo run --release -p ac_core --example ibt_import -- drive.ibt
//! cargo run --release -p ac_core --example ibt_import -- drive.ibt save
//! ```
//!
//! Reads only. `save` puts the laps among the driver's saved ones, where both
//! front ends load a lap from. Needs neither the game nor its anti-cheat.

use ac_core::games::iracing::ibt;
use ac_core::laps::LapStore;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("which file? ibt_import <recording.ibt> [save]");
        std::process::exit(2);
    };
    let recording = match ibt::read_file(path.as_ref()) {
        Ok(recording) => recording,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    println!("{}", recording.summary(false));
    println!(
        "{} samples at {} Hz",
        recording.samples, recording.tick_rate
    );
    if args.next().as_deref() == Some("save") {
        let store = LapStore::new();
        for lap in &recording.laps {
            match store.save(lap) {
                Ok(path) => println!("saved {}", path.display()),
                Err(error) => eprintln!("{error}"),
            }
        }
    }
}
