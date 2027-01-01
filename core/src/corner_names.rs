//! What the corners of well-known circuits are called, for the games that do
//! not say.
//!
//! Only Assetto Corsa keeps the names in a file. The circuit is the same one
//! in every game, though, and its corners stand at the same part of the lap:
//! at Monza the slowest points of a lap in Le Mans Ultimate fell inside the
//! stretches Assetto Corsa gives, all seven.
//!
//! **A circuit is known by its name and its length together.** The name alone
//! would put Monza's corners on its oval, and Silverstone's on the National.

use crate::track::{Section, TrackData};

struct Known {
    /// Any one of these, as a whole word of the track's name.
    words: &'static [&'static str],
    length_m: f32,
    /// The name, and the part of the lap it holds.
    corners: &'static [(&'static str, f32, f32)],
}

/// A driven line cuts the corners and measures a little short; two layouts of
/// one place differ by more.
const LENGTH_WITHIN: f32 = 0.025;

const KNOWN: &[Known] = &[
    Known {
        words: &["monza"],
        length_m: 5_793.0,
        corners: &[
            ("Variante del Rettifilo", 0.14, 0.18),
            ("Curva Grande", 0.185, 0.32),
            ("Variante della Roggia", 0.355, 0.39),
            ("Lesmo 1", 0.405, 0.465),
            ("Lesmo 2", 0.475, 0.515),
            ("Variante Ascari", 0.67, 0.735),
            ("Parabolica", 0.87, 0.96),
        ],
    },
    Known {
        words: &["spa", "francorchamps"],
        length_m: 7_004.0,
        corners: &[
            ("La Source", 0.035, 0.07),
            ("Eau Rouge", 0.135, 0.155),
            ("Raidillon", 0.155, 0.2),
            ("Les Combes", 0.325, 0.395),
            ("Bruxelles", 0.41, 0.49),
            ("Pouhon", 0.525, 0.605),
            ("Fagnes", 0.615, 0.685),
            ("Campus", 0.69, 0.73),
            ("Paul Frère", 0.73, 0.785),
            ("Blanchimont", 0.82, 0.915),
            ("Bus Stop", 0.945, 0.98),
        ],
    },
    Known {
        words: &["imola"],
        length_m: 4_909.0,
        corners: &[
            ("Tamburello", 0.12, 0.195),
            ("Villeneuve", 0.25, 0.305),
            ("Tosa", 0.33, 0.37),
            ("Piratella", 0.455, 0.525),
            ("Acque Minerali", 0.54, 0.61),
            ("Variante Alta", 0.67, 0.705),
            ("Rivazza 1", 0.82, 0.855),
            ("Rivazza 2", 0.855, 0.89),
        ],
    },
    Known {
        words: &["mugello"],
        length_m: 5_245.0,
        corners: &[
            ("San Donato", 0.105, 0.16),
            ("Luco", 0.165, 0.19),
            ("Poggio Secco", 0.19, 0.23),
            ("Materassi", 0.265, 0.292),
            ("Borgo San Lorenzo", 0.292, 0.325),
            ("Casanova", 0.35, 0.383),
            ("Savelli", 0.383, 0.42),
            ("Arrabbiata 1", 0.435, 0.488),
            ("Arrabbiata 2", 0.488, 0.535),
            ("Scarperia", 0.56, 0.592),
            ("Palagio", 0.592, 0.625),
            ("Correntaio", 0.66, 0.726),
            ("Biondetti", 0.726, 0.78),
            ("Bucine", 0.815, 0.905),
        ],
    },
    Known {
        words: &["zandvoort"],
        length_m: 4_259.0,
        corners: &[
            ("Tarzan", 0.07, 0.13),
            ("Gerlach", 0.14, 0.195),
            ("Hugenholtz", 0.2, 0.24),
            ("Slotemaker", 0.34, 0.38),
            ("Scheivlak", 0.39, 0.46),
            ("Masters", 0.475, 0.525),
            ("Hans Ernst", 0.72, 0.78),
            ("Kumho", 0.825, 0.87),
            ("Arie Luyendyk", 0.88, 0.945),
        ],
    },
    Known {
        words: &["silverstone"],
        length_m: 5_891.0,
        corners: &[
            ("Abbey", 0.03, 0.067),
            ("Farm", 0.067, 0.105),
            ("Village", 0.12, 0.145),
            ("The Loop", 0.145, 0.172),
            ("Aintree", 0.175, 0.21),
            ("Brooklands", 0.29, 0.332),
            ("Luffield", 0.332, 0.375),
            ("Woodcote", 0.38, 0.44),
            ("Copse", 0.485, 0.535),
            ("Maggotts", 0.565, 0.619),
            ("Becketts", 0.619, 0.669),
            ("Chapel", 0.669, 0.71),
            ("Stowe", 0.81, 0.865),
            ("Vale", 0.873, 0.908),
            ("Club", 0.908, 0.975),
        ],
    },
    Known {
        words: &["laguna", "lagunaseca"],
        length_m: 3_602.0,
        corners: &[
            ("Andretti Hairpin", 0.11, 0.165),
            ("The Corkscrew", 0.66, 0.72),
            ("Rainey Curve", 0.735, 0.79),
        ],
    },
];

/// The corners of a circuit of this name and length, or none.
pub fn of(track: &str, length_m: f32) -> Vec<Section> {
    let name = track.to_lowercase();
    let words = name.split(|one: char| !one.is_alphanumeric());
    let known = KNOWN.iter().find(|known| {
        (length_m / known.length_m - 1.0).abs() <= LENGTH_WITHIN
            && words.clone().any(|word| known.words.contains(&word))
    });
    let corners = known.map_or(&[][..], |known| known.corners);
    corners
        .iter()
        .map(|&(name, from, to)| Section {
            name: name.to_string(),
            from,
            to,
        })
        .collect()
}

/// The names onto a circuit whose own files gave a line and no names.
pub fn fill_in(track: &str, circuit: &mut TrackData) {
    if circuit.sections.is_empty()
        && let Some(last) = circuit.ai_line.last()
    {
        circuit.sections = of(track, last.metres);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(sections: &[Section], place: f32) -> Option<&str> {
        let found = sections.iter().find(|one| one.holds(place));
        found.map(|one| one.name.as_str())
    }

    /// Where the car was slowest on a lap of Monza in Le Mans Ultimate.
    #[test]
    fn monza_in_another_game_has_its_corners_in_their_places() {
        let monza = of("Autodromo Nazionale Monza", 5_766.0);
        for (place, name) in [
            (0.1611, "Variante del Rettifilo"),
            (0.1686, "Variante del Rettifilo"),
            (0.3732, "Variante della Roggia"),
            (0.4304, "Lesmo 1"),
            (0.4966, "Lesmo 2"),
            (0.6909, "Variante Ascari"),
            (0.8917, "Parabolica"),
        ] {
            assert_eq!(at(&monza, place), Some(name), "{place}");
        }
        assert_eq!(at(&monza, 0.02), None, "the straight");
    }

    #[test]
    fn a_circuit_is_known_by_name_and_length() {
        assert!(!of("ks_silverstone", 5_850.0).is_empty());
        assert!(!of("Spa_2022", 6_990.0).is_empty());
        assert!(!of("WeatherTech Raceway Laguna Seca", 3_570.0).is_empty());
        assert!(of("Silverstone National", 2_638.0).is_empty(), "a layout");
        assert!(of("Monza oval", 10_000.0).is_empty());
        assert!(of("Spain", 7_004.0).is_empty(), "half a word");
        assert!(of("", 0.0).is_empty());
    }

    #[test]
    fn no_two_corners_hold_the_same_place() {
        for known in KNOWN {
            for (name, from, to) in known.corners {
                assert!(from < to && *to <= 1.0, "{name}");
            }
            for two in known.corners.windows(2) {
                assert!(two[0].2 <= two[1].1, "{} and {}", two[0].0, two[1].0);
            }
        }
    }
}
