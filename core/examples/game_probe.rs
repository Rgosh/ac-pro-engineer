//! What a game is publishing right now, as this program reads it.
//!
//! The first thing to run against a drafted game — see `games::drafts` and
//! `docs/plan-more-sims.md`:
//!
//! ```text
//! cargo run -p ac_core --example game_probe                          # the ids
//! cargo run -p ac_core --example game_probe automobilista_2 [ticks]
//! cargo run -p ac_core --example game_probe automobilista_2 bridge   # Linux
//! cargo run -p ac_core --example game_probe automobilista_2 save <folder>
//! ```
//!
//! `bridge` prints the command that puts the bridge in the game's prefix, to
//! be run before the game. `save` writes the raw pages out, which is what the
//! layout tests are made from.

use ac_core::games::{drafts, registry};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(id) = args.first() else {
        for game in registry::GAMES {
            let state = match (game.is_playable(), drafts::of(game.id)) {
                (true, _) => "playable",
                (false, Some(_)) => "a draft",
                (false, None) => "planned",
            };
            println!("{:<28} {state}", game.id);
        }
        return;
    };
    let backend = registry::by_id(id).and_then(registry::Game::backend);
    let Some(backend) = backend.or_else(|| drafts::of(id)) else {
        eprintln!("no reader for {id}");
        std::process::exit(2);
    };
    match args.get(1).map(String::as_str) {
        Some("bridge") => bridge(backend.app_id),
        Some("save") => save(
            backend.app_id,
            args.get(2).map(String::as_str).unwrap_or("."),
        ),
        ticks => watch(backend, ticks.and_then(|n| n.parse().ok()).unwrap_or(5)),
    }
}

fn watch(backend: &registry::Backend, ticks: usize) {
    let mut game = match (backend.connect)() {
        Ok(game) => game,
        Err(why) => {
            eprintln!("its pages are not readable: {why}");
            std::process::exit(1);
        }
    };
    for _ in 0..ticks {
        match game.poll() {
            Some(reading) => println!(
                "{:#?}\n{:#?}\n{:#?}\n{:?}\n",
                reading.fixed, reading.session, reading.car, reading.capabilities
            ),
            None => println!("no player's car on the pages"),
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

#[cfg(unix)]
fn bridge(app_id: u32) {
    use ac_core::overlay::bridge;
    let Some(exe) = bridge::installed_executable() else {
        eprintln!("no {} on this machine", bridge::BRIDGE_EXE);
        std::process::exit(1);
    };
    let plan = bridge::how_to_start(app_id, &exe);
    println!("{plan:#?}");
}

#[cfg(not(unix))]
fn bridge(_app_id: u32) {
    println!("Windows needs none: the game's own mappings are read directly");
}

#[cfg(unix)]
fn save(app_id: u32, folder: &str) {
    for page in ac_core::overlay::bridge::pages_for(app_id) {
        let to = std::path::Path::new(folder).join(format!("{}.bin", page.name));
        match std::fs::copy(std::path::Path::new("/dev/shm").join(&page.name), &to) {
            Ok(bytes) => println!("{} — {bytes} bytes", to.display()),
            Err(why) => eprintln!("{}: {why}", page.name),
        }
    }
}

#[cfg(not(unix))]
fn save(_app_id: u32, _folder: &str) {
    eprintln!("only on Linux, where the pages are files");
}
