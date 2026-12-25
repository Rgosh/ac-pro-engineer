//! Wait for a game, join it, and keep everything it publishes.
//!
//! ```text
//! cargo run --release -p ac_core --example record_game automobilista_2 <folder>
//! ```
//!
//! For the first drive of a game whose reader is a draft (`games::drafts`).
//! Started before the game or after it: it waits for the game's process, puts
//! the bridge in its prefix, and writes the raw pages to `<folder>` for as
//! long as the game runs, so every question a header leaves open can be asked
//! of the same laps afterwards. It says one line when something changes: the
//! game is there, the pages are there, another car, another circuit, a lap.
//!
//! The file is one `zstd` stream of records: milliseconds since the start as
//! eight bytes, then every page at its full size, in the order they are named
//! on the first line of `<file>.txt`. A record is written only when a page
//! has changed.

#[cfg(not(unix))]
fn main() {
    eprintln!("only on Linux, where the pages are files");
}

#[cfg(unix)]
fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(id), Some(folder)) = (args.next(), args.next()) else {
        eprintln!("record_game <game> <folder>");
        std::process::exit(2);
    };
    let Some(backend) = ac_core::games::drafts::of(&id)
        .or_else(|| ac_core::games::registry::by_id(&id).and_then(|game| game.backend()))
    else {
        eprintln!("{id} is not a game with a reader");
        std::process::exit(2);
    };
    if let Err(why) = linux::run(&id, backend, std::path::Path::new(&folder)) {
        eprintln!("{why}");
        std::process::exit(1);
    }
}

#[cfg(unix)]
mod linux {
    use ac_core::games::registry::Backend;
    use ac_core::overlay::bridge;
    use ac_core::process::is_process_running;
    use std::io::{Read, Write};
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    type Fault = Box<dyn std::error::Error>;

    /// Ten looks a second: a gear change is caught, an hour stays small.
    const EVERY: Duration = Duration::from_millis(100);
    /// The game's own start-up is left alone.
    const LEAVE_IT_TO_START: Duration = Duration::from_secs(15);

    fn there(backend: &Backend) -> bool {
        backend
            .processes
            .iter()
            .any(|name| is_process_running(name))
    }

    pub fn run(id: &str, backend: &Backend, folder: &Path) -> Result<(), Fault> {
        std::fs::create_dir_all(folder)?;
        println!("waiting for {id}");
        loop {
            while !there(backend) {
                std::thread::sleep(Duration::from_secs(2));
            }
            println!("{id} is running");
            std::thread::sleep(LEAVE_IT_TO_START);
            if there(backend)
                && let Err(why) = one_run(id, backend, folder)
            {
                println!("this run was not kept: {why}");
            }
            println!("{id} has closed; waiting for it again");
        }
    }

    /// The bridge, asked to stop rather than killed: killed, it leaves pages
    /// behind that read as a live session.
    struct Bridge(Child);

    impl Bridge {
        fn start(app_id: u32) -> Result<Self, Fault> {
            let exe = bridge::installed_executable().ok_or("no bridge beside this program")?;
            let plan = bridge::how_to_start(app_id, &exe);
            let mut command = Command::new(&plan.program);
            command.args(&plan.args).envs(plan.env);
            if let Some(dir) = &plan.working_dir {
                command.current_dir(dir);
            }
            Ok(Self(
                command
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()?,
            ))
        }
    }

    impl Drop for Bridge {
        fn drop(&mut self) {
            if let Some(mut input) = self.0.stdin.take() {
                let _asked = input.write_all(b"exit\n");
            }
            for _ in 0..100 {
                if !matches!(self.0.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            println!("the bridge did not stop when asked");
        }
    }

    fn one_run(id: &str, backend: &Backend, folder: &Path) -> Result<(), Fault> {
        // On a first launch the prefix is still being made, and a bridge has
        // nowhere to run yet: asked again until there is one.
        let mut joined = loop {
            match Bridge::start(backend.app_id) {
                Ok(bridge) => break bridge,
                Err(why) if there(backend) => {
                    println!("no bridge yet: {why}");
                    std::thread::sleep(Duration::from_secs(10));
                }
                Err(why) => return Err(why),
            }
        };
        let pages = bridge::pages_for(backend.app_id);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        let to = folder.join(format!("{id}-{stamp}.zst"));
        let names: Vec<String> = pages
            .iter()
            .map(|page| format!("{}:{}", page.name, page.bytes))
            .collect();
        std::fs::write(to.with_extension("zst.txt"), names.join(" ") + "\n")?;
        let mut packer = Command::new("zstd")
            .args(["-q", "-3", "-f", "-o"])
            .arg(&to)
            .stdin(Stdio::piped())
            .spawn()?;
        let mut out = packer.stdin.take().ok_or("no way into zstd")?;

        let began = Instant::now();
        let mut before = Vec::new();
        let mut now = Vec::new();
        let mut kept = 0u32;
        let mut reader = None;
        let mut said = String::new();
        let mut gone = 0;
        while gone < 3 {
            for tick in 0..20 {
                std::thread::sleep(EVERY);
                if read(&pages, &mut now) && now != before {
                    if kept == 0 {
                        println!("its pages are being written: {}", to.display());
                    }
                    out.write_all(&(began.elapsed().as_millis() as u64).to_le_bytes())?;
                    out.write_all(&now)?;
                    std::mem::swap(&mut before, &mut now);
                    kept += 1;
                }
                if tick == 0 && kept > 0 {
                    reader = reader.or_else(|| (backend.connect)().ok());
                    let line = reader.as_mut().and_then(|game| game.poll()).map(|r| {
                        format!(
                            "{} at {} {}, {:?} {:?}, lap {}, last {} ms, {:.1} l",
                            r.fixed.car_model,
                            r.fixed.track,
                            r.fixed.track_config,
                            r.session.kind,
                            r.session.status,
                            r.session.completed_laps,
                            r.session.last_lap_ms,
                            // Rounded to ten: only refuelling or a stint shows.
                            (r.car.fuel_litres / 10.0).round() * 10.0,
                        )
                    });
                    if let Some(line) = line.filter(|line| *line != said) {
                        println!("{} s: {line}", began.elapsed().as_secs());
                        said = line;
                    }
                }
            }
            if !matches!(joined.0.try_wait(), Ok(None)) && there(backend) {
                println!("the bridge has stopped by itself; starting it again");
                std::thread::sleep(Duration::from_secs(10));
                if let Ok(again) = Bridge::start(backend.app_id) {
                    joined = again;
                }
            }
            gone = if there(backend) { 0 } else { gone + 1 };
        }
        drop(out);
        packer.wait()?;
        println!("{kept} records kept in {}", to.display());
        Ok(())
    }

    /// Every page, one after another. False when one is not there yet or all
    /// of them are still empty.
    fn read(pages: &[wineshm::Page], into: &mut Vec<u8>) -> bool {
        into.clear();
        for page in pages {
            let start = into.len();
            let Ok(mut file) = std::fs::File::open(Path::new("/dev/shm").join(&page.name)) else {
                return false;
            };
            if file.read_to_end(into).is_err() {
                return false;
            }
            into.resize(start + page.bytes, 0);
        }
        into.iter().any(|&byte| byte != 0)
    }
}
