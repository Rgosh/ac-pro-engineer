//! The Grand Prix Engineering Handbook — sixteen chapters, and the one copy.
//!
//! **The words live here and the styling does not.** Both front ends draw this
//! text and neither owns it: the terminal renders a [`Line`] as a coloured
//! ratatui span, a graphical front end renders the same one as a heading or a
//! panel, and the chapter itself is written once.
//!
//! That is the same rule the rest of this crate keeps for numbers — a
//! threshold implemented twice is two thresholds that disagree — applied to
//! prose, where it bites harder: two copies of a paragraph do not fail a test
//! when they drift, they simply tell two drivers different things.
//!
//! The kinds are what the writing actually uses. They are not styles: `Secret`
//! is not "yellow italic", it is *the line the chapter exists for*, and a
//! front end is free to draw that however it draws emphasis.

/// One line of a chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// The chapter's own title.
    H1(&'static str),
    /// A section within it.
    H2(&'static str),
    /// Prose.
    P(&'static str),
    /// A diagram drawn out of characters. **It must stay monospace and must
    /// not be wrapped** — any other font, or a line break, and it is nonsense.
    Art(&'static str),
    /// The same, showing what a fault looks like rather than what right looks
    /// like.
    BadArt(&'static str),
    /// The line the chapter exists for.
    Secret(&'static str),
    /// A warning.
    Warn(&'static str),
    /// A symptom, in the troubleshooting chapters.
    Crit(&'static str),
    /// What to change about it.
    Fix(&'static str),
    /// A calculation worth showing.
    Math(&'static str),
    /// A break.
    Br,
}

/// A chapter: what it is called, and what it says.
#[derive(Debug, Clone, Copy)]
pub struct Chapter {
    pub title: &'static str,
    pub lines: &'static [Line],
}

/// Every chapter, in reading order.
pub const CHAPTERS: [Chapter; 16] = [
    Chapter {
        title: "1. Where speed comes from",
        lines: &[
            Line::H1("1. WHERE SPEED COMES FROM"),
            Line::Br,
            Line::H2("FOUR SMALL PATCHES"),
            Line::P(
                "Everything the car does goes through four patches of rubber, each about the size of a hand. Driving is deciding how they are loaded.",
            ),
            Line::P(
                "Braking presses the front ones down, the throttle the rear ones, and turning the outside ones. A patch with more weight on it can do more.",
            ),
            Line::Br,
            Line::H2("THE FRICTION CIRCLE"),
            Line::Art("        Braking"),
            Line::Art("           |"),
            Line::Art("Left ------+------ Right"),
            Line::Art("           |"),
            Line::Art("      Accelerating"),
            Line::Br,
            Line::P(
                "A tyre can slow the car, turn it or push it, or do two of them at once, but only so much in all. Drawn one against the other, the limit is a circle.",
            ),
            Line::Secret(
                "At full braking nothing is left to turn with. Let the brake go as you turn in, and the grip moves from slowing to turning.",
            ),
        ],
    },
    Chapter {
        title: "2. Braking",
        lines: &[
            Line::H1("2. BRAKING"),
            Line::Br,
            Line::H2("WHAT A GOOD STOP LOOKS LIKE"),
            Line::Art("100% |  |\\          hard at once"),
            Line::Art("     |  | \\         less and less"),
            Line::Art("     |  |  \\        a little down to the apex"),
            Line::Art("  0% |__|___\\______"),
            Line::Br,
            Line::P(
                "Hard at once, while the car is fast and straight, then less and less as it slows and turns. Keeping a little brake down to the apex is called trail braking.",
            ),
            Line::Br,
            Line::H2("WHY LETTING GO ALL AT ONCE IS SLOW"),
            Line::BadArt("100% |  |----|     held at full too long"),
            Line::BadArt("     |  |    |     and dropped"),
            Line::BadArt("  0% |__|____|_____"),
            Line::P(
                "The front springs come up the moment the brake is let go, and the weight leaves the front tyres just when they have to turn the car.",
            ),
            Line::Warn(
                "What you feel is understeer: the wheel is turned and the car goes straight on.",
            ),
            Line::Secret("Let go slowly, and the nose stays down and the car turns."),
            Line::Br,
            Line::H2("HOW HOT THE DISCS MAY GET"),
            Line::P(
                "This program's own numbers, for a GT3 car: it warns above 650 °C at the front and 500 °C at the rear. Every class has its own, and all of them stand in SETTINGS, ENGINEER.",
            ),
        ],
    },
    Chapter {
        title: "3. The differential",
        lines: &[
            Line::H1("3. THE DIFFERENTIAL"),
            Line::Br,
            Line::P(
                "It decides how far the two driven wheels may turn at different speeds. In a corner the outside one has further to go.",
            ),
            Line::Br,
            Line::H2("POWER: ON THE THROTTLE"),
            Line::P(
                "More lock: both wheels push together. There is more traction, and the car wants to run wide on the way out.",
            ),
            Line::P("Less lock: the car turns more easily, and the inside wheel may spin."),
            Line::Br,
            Line::H2("COAST: OFF THE THROTTLE"),
            Line::P(
                "More lock: steadier under braking and on the way in. Less lock: it turns in more eagerly, and the rear is looser.",
            ),
            Line::Fix("If the car spins on the way in: more coast lock, or more preload."),
            Line::Fix("If it will not reach the apex: less coast lock."),
        ],
    },
    Chapter {
        title: "4. Wings and rake",
        lines: &[
            Line::H1("4. WINGS AND RAKE"),
            Line::Br,
            Line::P(
                "Air presses the car onto the road, and the faster it goes the harder. Where it presses matters as much as how hard: nearer the front or nearer the rear.",
            ),
            Line::Br,
            Line::H2("THE BALANCE"),
            Line::Art("Front wing    balance    Rear wing"),
            Line::Art("|____________/\\____________|"),
            Line::P(
                "More front wing, and the front grips more in fast corners. More rear wing, and the rear does, but the car is slower on the straight.",
            ),
            Line::Fix(
                "In slow corners the wings do little. There it is bars, springs and the differential.",
            ),
            Line::Br,
            Line::H2("RAKE"),
            Line::P("Rake is how much higher the rear of the car stands than the front."),
            Line::Secret(
                "Raising the rear a little moves the downforce forwards: less understeer in fast corners, without more front wing.",
            ),
            Line::Warn(
                "Raise it too far, and the air under the car lets go. The rear loses its grip all at once.",
            ),
        ],
    },
    Chapter {
        title: "5. Tyre temperature and pressure",
        lines: &[
            Line::H1("5. TYRE TEMPERATURE AND PRESSURE"),
            Line::Br,
            Line::P(
                "Rubber grips when it is warm enough to bend into the road, and lets go again when it is too hot.",
            ),
            Line::Br,
            Line::H2("ACROSS THE TREAD"),
            Line::P(
                "Some games measure the inner edge, the middle and the outer edge apart. The inner one is normally the warmest, because camber leans the tyre onto it.",
            ),
            Line::Art("Inner | Middle | Outer"),
            Line::Art(" 95   |   90   |  82      as it should look, °C"),
            Line::Br,
            Line::Crit("The middle is hotter than both edges"),
            Line::Fix("There is too much pressure. Lower it."),
            Line::Crit("The outer edge is hotter than the inner one"),
            Line::Fix("In corners the tyre rolls onto its outer edge. Use more negative camber."),
            Line::Crit("The inner edge is far hotter than the rest"),
            Line::Fix("Use less negative camber."),
            Line::Br,
            Line::H2("WHAT THIS PROGRAM CALLS RIGHT"),
            Line::P(
                "Its own numbers, for a GT3 car: 75 to 100 °C on the tread, and 27.5 psi with the tyre hot. It speaks up when less than 96 % of the tread is left, and says to change tyres at 85 %.",
            ),
            Line::P(
                "Every class of car has its own, and yours stand in SETTINGS, ENGINEER. If you know better numbers for your car, type them there.",
            ),
        ],
    },
    Chapter {
        title: "6. Springs",
        lines: &[
            Line::H1("6. SPRINGS"),
            Line::Br,
            Line::P("Springs hold the car up and decide how much it leans, dives and squats."),
            Line::P(
                "Softer ones let the tyre follow the road: more grip at that end, above all in slow corners. Stiffer ones hold the car at one height, which is what the wings need in fast ones.",
            ),
            Line::Br,
            Line::H2("THE NUMBER IS NOT THE WHEEL"),
            Line::P(
                "The spring stands part of the way along an arm, so the wheel feels less of it than the number says. Two cars with the same springs are not equally stiff.",
            ),
            Line::Math("wheel rate = spring rate x (motion ratio)^2"),
            Line::Br,
            Line::Secret(
                "Softer springs at the front help against understeer. Softer ones at the rear help when the rear slides on the way out.",
            ),
        ],
    },
    Chapter {
        title: "7. Dampers and packers",
        lines: &[
            Line::H1("7. DAMPERS AND PACKERS"),
            Line::Br,
            Line::H2("BUMP AND REBOUND"),
            Line::P(
                "Bump is how hard the wheel is held back on its way up, over a kerb or a bump. Rebound is the same on its way back down.",
            ),
            Line::P(
                "Too hard, and the wheel skips over the road. Too soft, and the car goes on rocking after the bump has passed.",
            ),
            Line::Br,
            Line::H2("PACKERS"),
            Line::P(
                "Packers are spacers that stop the suspension before the floor of the car meets the road.",
            ),
            Line::Secret(
                "With them a car can have soft springs for the slow corners and still keep its height on a fast straight.",
            ),
        ],
    },
    Chapter {
        title: "8. What the wheel tells you",
        lines: &[
            Line::H1("8. WHAT THE WHEEL TELLS YOU"),
            Line::Br,
            Line::P(
                "The force in the steering comes from the front tyres: they try to run straight, and the wheel pulls against your hands.",
            ),
            Line::Br,
            Line::H2("WHY IT GOES LIGHT"),
            Line::Art("pull |     /--\\"),
            Line::Art("     |    /    \\"),
            Line::Art("     |___/______\\____  how far the tyre is turned"),
            Line::Br,
            Line::P(
                "The further the tyre is turned, the harder it pulls, up to about where it grips best. Past that the pull falls away before the grip does.",
            ),
            Line::Warn(
                "If the wheel goes light in the middle of a corner, do not turn it further. The front tyres are sliding: straighten it a little and wait.",
            ),
            Line::Br,
            Line::H2("CLIPPING"),
            Line::P(
                "When the force asked for is more than the motor can give, everything above the limit feels the same. That is clipping, and a lower FFB gain ends it.",
            ),
        ],
    },
    Chapter {
        title: "9. Fuel",
        lines: &[
            Line::H1("9. FUEL"),
            Line::Br,
            Line::P(
                "Fuel is weight. A full tank makes the car slower everywhere and harder on its tyres, so take what the race needs and a little over. How much that is, the program works out from your own laps.",
            ),
            Line::P(
                "By this program's own rule 1 L is kept in hand at the flag. Another number can be set in SETTINGS.",
            ),
            Line::Br,
            Line::H2("LIFT AND COAST"),
            Line::P(
                "The cheapest way to save: lift before the braking point, roll, then brake as usual.",
            ),
            Line::Art("throttle |____"),
            Line::Art("         |    \\____________"),
            Line::Art("          full   coast   brake"),
            Line::Fix(
                "Lift a little before the place you brake at, and brake where you always do.",
            ),
            Line::Secret(
                "The ends of the longest straights give the most: the last metres there burn the most fuel for the least time.",
            ),
        ],
    },
    Chapter {
        title: "10. Comparing two laps",
        lines: &[
            Line::H1("10. COMPARING TWO LAPS"),
            Line::Br,
            Line::P(
                "Laps are compared by place and not by the clock: the same metre of the same corner, once on each lap.",
            ),
            Line::Br,
            Line::H2("SLOWED TOO MUCH"),
            Line::BadArt("speed |  \\    /--  the other lap"),
            Line::BadArt("      |   \\__/  /-- you"),
            Line::BadArt("      |     \\__/"),
            Line::P(
                "The lowest point of your line is under the other one, and you stay slower down the whole next straight. Brake a little less and carry the speed in.",
            ),
            Line::Br,
            Line::H2("LATE ON THE THROTTLE"),
            Line::P(
                "The lines part after the apex: the other lap is at full throttle earlier. Go on the throttle once, when the car already points out of the corner.",
            ),
            Line::Secret(
                "Look for where the difference starts to grow, not for where it is largest.",
            ),
        ],
    },
    Chapter {
        title: "11. Where the engine is",
        lines: &[
            Line::H1("11. WHERE THE ENGINE IS"),
            Line::Br,
            Line::H2("AT THE FRONT"),
            Line::P(
                "Steady under braking and on the throttle, and slower to turn. It tends to run wide.",
            ),
            Line::Fix("Give it time to turn: a slower way in, and an early and straight way out."),
            Line::Br,
            Line::H2("IN THE MIDDLE"),
            Line::P("Turns the quickest of the three, and lets go the quickest."),
            Line::Fix(
                "Be smooth with the wheel and the pedals: the rear answers every sharp movement.",
            ),
            Line::Br,
            Line::H2("BEHIND THE REAR WHEELS"),
            Line::P("The most traction on the way out, and a light nose on the way in."),
            Line::Fix(
                "Keep a little brake on into the corner, so the front stays loaded, and do not lift in the middle of it.",
            ),
            Line::Br,
            Line::H2("KERBS"),
            Line::P(
                "A low kerb can be driven over and makes the corner wider. A high one lifts the car off its tyres. Learn which is which on a slow lap.",
            ),
        ],
    },
    Chapter {
        title: "12. Driving in the rain",
        lines: &[
            Line::H1("12. DRIVING IN THE RAIN"),
            Line::Br,
            Line::P(
                "A wet road has less grip, and every movement has to be slower: the brake, the wheel and the throttle.",
            ),
            Line::Br,
            Line::H2("THE CAR IN THE WET"),
            Line::Fix(
                "Soften the anti-roll bars and the springs: the car has to lean to find grip.",
            ),
            Line::Fix("Raise the car a little, so that the floor does not ride on the water."),
            Line::Fix("Use more wing. The straights are slower anyway, and grip is worth more."),
            Line::Br,
            Line::H2("THE LINE IN THE WET"),
            Line::P(
                "The line everybody drives is covered in rubber, and in the wet that is the slippery part. Try driving beside it.",
            ),
            Line::Warn(
                "Water stands in the same places every lap. Cross them straight and off the brake.",
            ),
        ],
    },
    Chapter {
        title: "13. What to change: turning",
        lines: &[
            Line::H1("13. WHAT TO CHANGE: TURNING"),
            Line::Br,
            Line::P("One change at a time, the first one first, and a few laps before the next."),
            Line::Br,
            Line::Crit("It runs wide in slow corners: understeer"),
            Line::Fix("1. A softer front anti-roll bar."),
            Line::Fix("2. Softer front springs."),
            Line::Fix("3. More negative camber at the front."),
            Line::Br,
            Line::Crit("The rear slides on the way out: oversteer"),
            Line::Fix("1. A softer rear anti-roll bar, or softer rear springs."),
            Line::Fix("2. A slightly lower rear."),
            Line::Fix("3. More traction control, where the car has it."),
            Line::Br,
            Line::Crit("It is slow to change direction"),
            Line::Fix("1. Stiffer anti-roll bars at both ends."),
            Line::Fix("2. A little toe-out at the front."),
        ],
    },
    Chapter {
        title: "14. What to change: braking and bumps",
        lines: &[
            Line::H1("14. WHAT TO CHANGE: BRAKING AND BUMPS"),
            Line::Br,
            Line::Crit("The front wheels are locking"),
            Line::Fix("1. Move the brake bias to the rear, one step at a time."),
            Line::Fix("2. Less brake pressure, where the car has it."),
            Line::Br,
            Line::Crit("The rear is restless under braking"),
            Line::Fix("1. Move the brake bias to the front."),
            Line::Fix("2. More coast lock in the differential."),
            Line::Br,
            Line::Crit("The floor hits the road on the straight: bottoming"),
            Line::Fix("1. More packers, if the car is right everywhere else."),
            Line::Fix("2. A higher ride height, or stiffer springs."),
        ],
    },
    Chapter {
        title: "15. When no numbers arrive",
        lines: &[
            Line::H1("15. WHEN NO NUMBERS ARRIVE"),
            Line::Br,
            Line::P(
                "The program reads what the game publishes. While it says that it is waiting, nothing is being published, or it cannot be seen from here.",
            ),
            Line::Fix(
                "Start the game and get into a car on the track. In the menus there is nothing to read.",
            ),
            Line::Fix("Check that the game chosen here is the one that is running."),
            Line::P(
                "In Assetto Corsa, Competizione, Assetto Corsa EVO, RaceRoom, Le Mans Ultimate and iRacing there is nothing to switch on. rFactor 2 needs a plugin. In Automobilista 2 open Options, System and set Use Shared Memory to Project CARS 2.",
            ),
            Line::Br,
            Line::H2("Linux and Steam Deck"),
            Line::P(
                "The game runs inside Proton, and its numbers stay in there. A small bridge, wineshm.exe, carries them out.",
            ),
            Line::Fix("1. Keep wineshm.exe in the folder with the program."),
            Line::Fix(
                "2. Install protontricks, and not as a Flatpak: a Flatpak has its own /dev/shm, and the numbers land where nothing can see them.",
            ),
            Line::Fix(
                "3. Press START on the first screen. The bridge is started and stopped with the game.",
            ),
        ],
    },
    Chapter {
        title: "16. When a lap is not kept",
        lines: &[
            Line::H1("16. WHEN A LAP IS NOT KEPT"),
            Line::Br,
            Line::P(
                "A lap that left the track is not counted by the game, and it is never used as your best one.",
            ),
            Line::P(
                "A lap that began in the pits or was not finished has no time, so there is nothing to compare.",
            ),
            Line::Br,
            Line::H2("A SETUP DOES NOT DOWNLOAD"),
            Line::P("The game makes the folder for setups the first time you save one."),
            Line::Fix("Save any setup in the game once, then try again."),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// **A number in the handbook is the one the program judges by**, and not
    /// one from a book: whoever changes the table is told here to change the
    /// sentence too.
    #[test]
    fn the_numbers_are_the_ones_the_program_goes_by() {
        let said = |chapter: usize| -> String {
            CHAPTERS[chapter]
                .lines
                .iter()
                .map(|line| match line {
                    Line::P(text) => *text,
                    _ => "",
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let gt3 = crate::games::CarClass::Gt3
            .window()
            .expect("GT3 is in the table");
        let settings = crate::config::AppConfig::default();
        let (low, high) = gt3.tyre_c;
        for (chapter, wanted) in [
            (1, format!("{:.0} °C at the front", gt3.brake_front_max_c)),
            (1, format!("{:.0} °C at the rear", gt3.brake_rear_max_c)),
            (4, format!("{low:.0} to {high:.0} °C")),
            (4, format!("{} psi", gt3.hot_pressure_psi)),
            (4, format!("{:.0} % of", settings.alerts.wear_warning)),
            (4, format!("at {:.0} %", settings.alerts.wear_critical)),
            (8, format!("{:.0} L is kept", settings.fuel_safety_margin)),
        ] {
            assert!(said(chapter).contains(&wanted), "{wanted}");
        }
    }
}
