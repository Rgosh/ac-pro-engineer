//! Whether this machine is ready to drive each game, as the launchers say it.
//!
//! ```bash
//! cargo run -p ac_core --example readiness_probe
//! ```
//!
//! Asks only; nothing is installed. `-- set-up` does what the launchers'
//! set-up button does, for a machine with no launcher open: it calls
//! `readiness::fix_all` and then asks again.

fn main() {
    if std::env::args().nth(1).as_deref() == Some("set-up") {
        for done in ac_core::readiness::fix_all(false) {
            println!("{}: {:?}", done.what, done.outcome);
        }
        println!();
    }
    let readiness = ac_core::readiness::survey(false);
    for check in &readiness.machine {
        println!("{:?}  {}: {}", check.state, check.what, check.detail);
    }
    for game in &readiness.games {
        let badge = if game.planned.is_some() {
            "PLANNED"
        } else if !game.installed() {
            "NOT INSTALLED"
        } else if game.ready() {
            "READY"
        } else {
            "NEEDS SETUP"
        };
        println!("\n{} — {badge}", game.name);
        for check in &game.checks {
            println!("  {:?}  {}: {}", check.state, check.what, check.detail);
        }
    }
    println!("\nanything to set up: {}", readiness.fixable());
}
