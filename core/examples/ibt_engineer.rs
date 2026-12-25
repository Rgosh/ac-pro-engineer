//! What the engineer says over a recorded iRacing drive, and when.
//!
//! ```bash
//! cargo run --release -p ac_core --example ibt_engineer -- drive.ibt
//! cargo run --release -p ac_core --example ibt_engineer -- drive.ibt ru
//! ```
//!
//! The recording is played tick by tick through the same engineer, the same
//! settling and the same radio as a live drive, by the recording's own clock,
//! so an hour of driving is judged in seconds and answers the same every time.

use ac_core::config::{AppConfig, Language};
use ac_core::engineer::Engineer;
use ac_core::games::{CarClass, iracing::ibt};
use ac_core::radio::Station;
use ac_core::session_info::SessionInfo;
use ac_core::steady::Steady;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Told {
    times: u32,
    seconds: f64,
    first: String,
    now: bool,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("which file? ibt_engineer <recording.ibt> [ru]");
        std::process::exit(2);
    };
    let mut config = AppConfig {
        update_rate: 16,
        ..AppConfig::default()
    };
    if args.next().as_deref() == Some("ru") {
        config.language = Language::Russian;
    }
    config.radio.voice_on = false;

    let mut engineer = Engineer::new(&config);
    let mut steady = Steady::new(1.5, 4.0);
    let mut radio = Station::new();
    let info = SessionInfo::default();
    let (start, mut from, mut last) = (Instant::now(), None, 0.0);
    let mut told: BTreeMap<(String, String), Told> = BTreeMap::new();
    let mut heard = String::new();

    let done = ibt::replay(path.as_ref(), |time_s, reading| {
        let t = time_s - *from.get_or_insert(time_s);
        let passed = (t - last).clamp(0.0, 1.0);
        last = t;
        let (car, session) = (&reading.car, &reading.session);
        let place = format!(
            "{:7.1} s  lap {} at {:3.0} %",
            t,
            session.completed_laps + 1,
            session.track_position * 100.0
        );
        engineer.at(start + Duration::from_secs_f64(t.max(0.0)));
        engineer.update_capabilities(reading.capabilities);
        engineer.update_car_class(CarClass::identify(&reading.fixed.car_model, &[]));
        engineer.update(car, session, &info);
        let advice = steady.settle(t as f32, engineer.analyze_live(car, session, None));

        for told in told.values_mut() {
            told.now = false;
        }
        for said in &advice {
            let one = told
                .entry((said.component.clone(), said.category.clone()))
                .or_default();
            one.now = true;
            one.seconds += passed;
            if one.times == 0 {
                one.first = format!("{place}: {} -> {}", said.message, said.action);
                one.times = 1;
            }
        }

        radio.hold_clock((t.max(0.0) * 1000.0) as u64);
        radio.look(reading);
        radio.tick(
            &config.radio,
            &reading.fixed,
            car,
            session,
            &engineer,
            &advice,
        );
        let line = radio
            .subtitle(&config.radio)
            .map(|said| said.text.clone())
            .unwrap_or_default();
        if line != heard && !line.is_empty() {
            println!("{place}  radio: {line}");
        }
        heard = line;
    });
    if let Err(error) = done {
        eprintln!("{error}");
        std::process::exit(1);
    }
    println!("\non the screen, of {last:.0} seconds:");
    for ((component, category), told) in told {
        println!(
            "{:6.0} s  {component} / {category}\n          {}",
            told.seconds, told.first
        );
    }
}
