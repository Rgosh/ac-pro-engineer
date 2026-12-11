//! rFactor 2's player car, as the engineer sees it, once a second.
//!
//! The first thing to run when rFactor 2 is up and the screens are empty: it
//! says whether the plugin's pages are there, whether a car is marked as the
//! player's, and what every number reads after conversion — Celsius, psi,
//! inner and outer the right way round.
//!
//! ```bash
//! cargo run -p ac_core --example rfactor2_probe
//! ```

use ac_core::games::Source;
use ac_core::games::rfactor2::RFactor2;

fn main() {
    // `rfactor2_probe track "RaceRfactor Monza 2014"`: what the track's own
    // files give the map, extracted on the first run and cached after.
    let args: Vec<String> = std::env::args().collect();
    let problems = ac_core::games::rfactor2::plugin::problems_here();
    if problems.is_empty() {
        println!("plugin: installed and set up");
    }
    for problem in problems {
        println!("plugin: {}", problem.describe());
    }
    // `rfactor2_probe plugin <folder>`: download the plugin from its author's
    // link and install it into a scratch copy of the game's folders.
    if args.get(1).map(String::as_str) == Some("plugin") {
        let into = std::path::PathBuf::from(
            args.get(2)
                .cloned()
                .unwrap_or_else(|| "/tmp/pe-rf2-plugin".into()),
        );
        let started = std::time::Instant::now();
        match ac_core::games::rfactor2::plugin::download()
            .and_then(|archive| ac_core::games::rfactor2::plugin::install_from(&archive, &into))
        {
            Ok(()) => println!(
                "installed into {} in {:.1?}; problems now: {:?}",
                into.display(),
                started.elapsed(),
                ac_core::games::rfactor2::plugin::problems(&into)
            ),
            Err(why) => println!("not installed: {why}"),
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("track") {
        let name = args
            .get(2)
            .map(String::as_str)
            .unwrap_or("RaceRfactor Monza 2014");
        let started = std::time::Instant::now();
        let mut data = ac_core::games::registry::track_data("rfactor2", name, "");
        // The first visit unpacks on a thread of its own; ask again until it
        // is done, as a front end does.
        while data.is_empty() && ac_core::games::rfactor2::track::still_unpacking() {
            std::thread::sleep(std::time::Duration::from_millis(250));
            data = ac_core::games::registry::track_data("rfactor2", name, "");
        }
        println!(
            "{name}: {} points of the AI's path, {} DRS zones, from {:?}, in {:.1?}",
            data.ai_line.len(),
            data.drs.len(),
            data.source,
            started.elapsed()
        );
        if let (Some(first), Some(last)) = (data.ai_line.first(), data.ai_line.last()) {
            println!(
                "  from {:.0} m at ({:.0}, {:.0}) to {:.0} m",
                first.metres, first.x, first.z, last.metres
            );
        }
        for zone in &data.drs {
            println!(
                "  DRS {:.3} → {:.3} (detection {:.3})",
                zone.start, zone.end, zone.detection
            );
        }
        return;
    }
    let mut game = match RFactor2::connect() {
        Ok(game) => game,
        Err(why) => {
            eprintln!("rFactor 2's pages are not readable: {why}");
            std::process::exit(1);
        }
    };
    let ticks: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(5);
    for _ in 0..ticks {
        match game.poll() {
            None => println!("no player's car on the pages"),
            Some(r) => {
                let (c, s, f) = (&r.car, &r.session, &r.fixed);
                println!(
                    "{} · {} · {} · {:?} {:?} lap {} pos {} sector {} valid {}",
                    f.car_model,
                    f.track,
                    f.driver_name,
                    s.status,
                    s.kind,
                    s.completed_laps + 1,
                    s.position,
                    s.current_sector + 1,
                    s.lap_is_valid
                );
                println!(
                    "  {:.0} km/h gear {} {} rpm/{} thr {:.2} brk {:.2} steer {:.3} rad fuel {:.1}/{:.0} l",
                    c.speed_kmh,
                    c.gear,
                    c.rpm,
                    f.max_rpm,
                    c.throttle,
                    c.brake,
                    c.steer_angle,
                    c.fuel_litres,
                    f.max_fuel_litres
                );
                println!(
                    "  lap {} ms last {} best {} last sector {} · at {:.3} of {:.0} m · g {:?}",
                    s.current_lap_ms,
                    s.last_lap_ms,
                    s.best_lap_ms,
                    s.last_sector_ms,
                    s.track_position,
                    f.track_length_m,
                    c.acc_g
                );
                for (i, name) in ["FL", "FR", "RL", "RR"].iter().enumerate() {
                    println!(
                        "  {name} {:.1} psi  I/M/O {:.0}/{:.0}/{:.0}  core {:.0}  brake {:.0} °C  wear {:.1}%  camber {:.2}°  slip {:.2}",
                        c.tyre_pressure_psi[i],
                        c.tyre_temp_inner_c[i],
                        c.tyre_temp_middle_c[i],
                        c.tyre_temp_outer_c[i],
                        c.tyre_core_temp_c[i],
                        c.brake_temp_c[i],
                        c.tyre_wear[i],
                        c.camber_rad[i].to_degrees(),
                        c.wheel_slip[i]
                    );
                }
                println!(
                    "  ride {:?} m  bias {:.2}  air {:.1} road {:.1}  compound {}  edge temps measured: {}",
                    c.ride_height_m,
                    c.brake_bias,
                    c.air_temp_c,
                    c.road_temp_c,
                    s.compound,
                    r.capabilities.tyre_edge_temps
                );
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
