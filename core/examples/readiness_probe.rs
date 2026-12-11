//! Whether this machine is ready to drive each game, as the launchers say it.
//!
//! ```bash
//! cargo run -p ac_core --example readiness_probe
//! ```
//!
//! Asks only; nothing is installed. The launchers' set-up button is what
//! calls `readiness::fix_all`.

fn main() {
    let readiness = ac_core::readiness::survey();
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
