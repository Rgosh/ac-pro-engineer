//! Saved laps as one MoTeC log, or an iRacing recording as one.
//!
//! ```bash
//! cargo run -p ac_core --example motec_export -- out.ld lap1.json lap2.json
//! cargo run -p ac_core --example motec_export -- out.ld drive.ibt
//! ```
//!
//! Writes `out.ld` and `out.ldx`; open the first in i2.

use ac_core::games::iracing::ibt;
use ac_core::laps::LapStore;
use ac_core::motec::{self, Details};
use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(out) = args.next() else {
        eprintln!("motec_export <out.ld> <lap.json | recording.ibt>...");
        std::process::exit(2);
    };
    let store = LapStore::new();
    let mut details = Details::default();
    let mut laps = Vec::new();
    for file in args {
        let path = Path::new(&file);
        let read = if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ibt"))
        {
            ibt::read_file(path)
                .map(|recording| {
                    details.driver = recording.driver;
                    details.event = "iRacing".to_string();
                    recording.laps
                })
                .map_err(|error| error.to_string())
        } else {
            store.load_path(path).map(|lap| vec![lap])
        };
        match read {
            Ok(read) => laps.extend(read),
            Err(error) => eprintln!("{file}: {error}"),
        }
    }
    let laps: Vec<_> = laps.iter().collect();
    match motec::export(&laps, &details, Path::new(&out)) {
        Ok(done) => {
            println!("{}, at {} Hz", done.text(false), done.rate_hz);
            for (number, why) in &done.skipped {
                println!("lap {} left out: {}", number + 1, why.text(false));
            }
            println!("zero throughout, so left out: {}", done.left_out.join(", "));
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
