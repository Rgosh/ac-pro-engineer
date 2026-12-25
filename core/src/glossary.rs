//! What the engineer's words mean, one line each.
//!
//! **A newcomer meets "understeer", "camber" and "brake bias" in one evening**,
//! and a finding nobody can read is a finding nobody acts on. The handbook
//! ([`crate::guide`]) explains the physics in chapters and holds no one-line
//! definitions, so the lines are here and each names the chapter that has the
//! rest.
//!
//! [`find`] marks the words in a sentence, in the language the sentence is in;
//! a front end underlines them and shows [`Term::meaning`] on hover or click.

use crate::i18n::Translate;

/// One term.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Term {
    /// Never shown: a name for tests and for a front end's memory of which
    /// explanation is open.
    pub id: &'static str,
    /// How it is written, comma separated; the Russian spellings are this
    /// string's entry in the dictionary.
    ///
    /// A plain entry matches the start of a word in any case, so `lockup`
    /// covers "Lockups" and one Russian stem covers its endings. `=FL` is the
    /// whole word exactly as written. `#` stands for digits: `=T#` is any
    /// corner number.
    spelled: &'static str,
    means: &'static str,
    /// The chapter of [`crate::guide::CHAPTERS`] that goes further.
    pub chapter: Option<usize>,
}

impl Term {
    /// What it means, in one line.
    pub fn meaning(&self, ru: bool) -> &str {
        self.means.tr(ru)
    }
}

const fn term(
    id: &'static str,
    spelled: &'static str,
    means: &'static str,
    chapter: Option<usize>,
) -> Term {
    Term {
        id,
        spelled,
        means,
        chapter,
    }
}

pub const TERMS: &[Term] = &[
    term(
        "understeer",
        "understeer,runs out of grip before the rear,running out of grip before the rear",
        "The front tyres slide first, so the car turns less than you ask.",
        Some(12),
    ),
    term(
        "oversteer",
        "oversteer,runs out of grip before the front,running out of grip before the front",
        "The rear tyres slide first, so the back of the car tries to come round.",
        Some(12),
    ),
    term(
        "trail-braking",
        "trail brak,release the brake,ease off the brake",
        "Trail braking: easing off the brake while already turning keeps weight on the front tyres, and they grip more.",
        Some(1),
    ),
    term(
        "apex",
        "apex,through the middle,middle of the corner",
        "The tightest part of the corner, where the car is slowest.",
        Some(1),
    ),
    term(
        "bottoming",
        "bottoming",
        "The floor of the car hits the road, and the tyres lose grip.",
        Some(13),
    ),
    term(
        "lockup",
        "lockup,locking,wheels lock",
        "The wheel stops turning under braking and the tyre slides: too much brake.",
        Some(13),
    ),
    term(
        "coasting",
        "coasting,neither slowing nor accelerating",
        "Rolling with neither the throttle nor the brake pressed.",
        None,
    ),
    term(
        "scrubbing",
        "scrub,over-rotat,wheel is turned",
        "The wheel is turned further than the front tyres can follow, so they drag sideways.",
        None,
    ),
    term(
        "camber",
        "camber",
        "How far the tyre leans in at the top; it decides which edge does the work.",
        Some(4),
    ),
    term(
        "pressure",
        "pressure,=psi,=PSI",
        "How hard the tyre is pumped up. It rises as the tyre warms.",
        Some(4),
    ),
    term(
        "window",
        "=window",
        "The range of temperature in which the tyre grips best.",
        None,
    ),
    term(
        "tread",
        "tread",
        "The outside of the tyre, the part that touches the road.",
        None,
    ),
    term(
        "core",
        "=core",
        "The inside of the tyre, under the tread.",
        None,
    ),
    term(
        "arb",
        "=ARB,anti-roll",
        "Anti-roll bar: it ties the left and right wheels together. Softer gives that end of the car more grip.",
        Some(12),
    ),
    term(
        "wing",
        "wing,downforce",
        "Air pushes the car onto the road: more wing is more grip in fast corners and less speed on the straight.",
        Some(3),
    ),
    term(
        "brake-ducts",
        "brake duct,ducting",
        "Openings that blow air over the brakes. Wider is cooler.",
        None,
    ),
    term(
        "brake-bias",
        "bias",
        "How the braking is shared between the front and rear wheels.",
        Some(13),
    ),
    term(
        "brake-pads",
        "=pads,=pad,=disc",
        "The parts the brakes grip with. They wear thin and are changed in the pits.",
        None,
    ),
    term(
        "kerb",
        "kerb",
        "The striped edge of the track at a corner.",
        Some(10),
    ),
    term(
        "rake",
        "rake",
        "How much higher the back of the car sits than the front.",
        Some(3),
    ),
    term(
        "stint",
        "stint",
        "The laps between leaving the pits and coming back.",
        None,
    ),
    term(
        "springs",
        "spring",
        "They hold the car up. Softer gives that end more grip and lets the car move more.",
        Some(5),
    ),
    term(
        "packers",
        "packer",
        "Spacers that stop the suspension before the floor hits the road.",
        Some(6),
    ),
    term(
        "ride-height",
        "ride height",
        "How far the floor of the car is above the road.",
        Some(13),
    ),
    term(
        "clipping",
        "clipping,=FFB,=Gain",
        "The wheel's motor is at its limit, so you stop feeling what the tyres do. A lower gain brings it back.",
        Some(7),
    ),
    term(
        "abs",
        "=ABS",
        "It stops the wheels locking when you brake hard.",
        None,
    ),
    term(
        "box",
        "=BOX,=Box,=box,=pits",
        "The place beside the track where tyres are changed and fuel is added.",
        None,
    ),
    term(
        "g",
        "=# g",
        "How hard the car is pressed: 1 g is its own weight.",
        None,
    ),
    term(
        "corner-number",
        "=T#",
        "The corner's number, counted from the start line.",
        None,
    ),
    term(
        "reference",
        "reference lap",
        "The lap yours is compared with.",
        None,
    ),
    term("fl", "=FL", "The front left wheel.", None),
    term("fr", "=FR", "The front right wheel.", None),
    term("rl", "=RL", "The rear left wheel.", None),
    term("rr", "=RR", "The rear right wheel.", None),
];

/// A term found in a sentence, as a range of bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub term: &'static Term,
}

/// The terms in `text`, in the order they appear, the first use of each.
///
/// Every range is on character boundaries and none overlap, whatever the text
/// is: it may hold a name that came over the network.
pub fn find(text: &str, ru: bool) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for term in TERMS {
        let first = term
            .spelled
            .tr(ru)
            .split(',')
            .filter_map(|spelling| first_use(text, spelling.trim()))
            .min_by_key(|(start, end)| (*start, usize::MAX - *end));
        if let Some((start, end)) = first {
            found.push(Found { start, end, term });
        }
    }
    found.sort_by_key(|one| (one.start, usize::MAX - one.end));
    let mut reached = 0;
    found.retain(|one| {
        let clear = one.start >= reached;
        if clear {
            reached = one.end;
        }
        clear
    });
    found
}

/// Where one spelling first appears as a word.
fn first_use(text: &str, spelling: &str) -> Option<(usize, usize)> {
    let (exact, pattern) = match spelling.strip_prefix('=') {
        Some(rest) => (true, rest),
        None => (false, spelling),
    };
    if pattern.is_empty() {
        return None;
    }
    let mut before: Option<char> = None;
    for (start, c) in text.char_indices() {
        let word_starts = before.is_none_or(|b| !b.is_alphanumeric());
        before = Some(c);
        if !word_starts {
            continue;
        }
        let Some(length) = matches_here(&text[start..], pattern, exact) else {
            continue;
        };
        let rest = &text[start + length..];
        if exact {
            if rest.chars().next().is_some_and(char::is_alphanumeric) {
                continue;
            }
            return Some((start, start + length));
        }
        // A stem takes the rest of its word with it.
        let ending: usize = rest
            .chars()
            .take_while(|c| c.is_alphanumeric())
            .map(char::len_utf8)
            .sum();
        return Some((start, start + length + ending));
    }
    None
}

/// How many bytes of `text` the pattern takes from its beginning.
fn matches_here(text: &str, pattern: &str, exact: bool) -> Option<usize> {
    let mut rest = text;
    for wanted in pattern.chars() {
        if wanted == '#' {
            let whole = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            if whole.len() == rest.len() {
                return None;
            }
            // "0.15" is one number, and "T5." is a number and a full stop.
            rest = match whole.strip_prefix(['.', ',']) {
                Some(more) if more.starts_with(|c: char| c.is_ascii_digit()) => {
                    more.trim_start_matches(|c: char| c.is_ascii_digit())
                }
                _ => whole,
            };
            continue;
        }
        let c = rest.chars().next()?;
        let same = c == wanted || (!exact && c.to_lowercase().eq(wanted.to_lowercase()));
        if !same {
            return None;
        }
        rest = &rest[c.len_utf8()..];
    }
    Some(text.len() - rest.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(text: &str, ru: bool) -> Vec<&'static str> {
        find(text, ru).iter().map(|one| one.term.id).collect()
    }

    #[test]
    fn a_sentence_gives_up_its_terms_in_order() {
        assert_eq!(
            ids("Lockups: 7 — Open the brake ducts, FL and FR at T5", false),
            vec!["lockup", "brake-ducts", "fl", "fr", "corner-number"]
        );
        let text = "Softer front ARB or more front wing";
        let found = find(text, false);
        assert_eq!(&text[found[0].start..found[0].end], "ARB");
        assert_eq!(&text[found[1].start..found[1].end], "wing");
    }

    /// Whole words, or "FLAT OUT" explains the front left wheel.
    #[test]
    fn a_word_inside_another_is_not_the_term() {
        assert!(ids("FLAT OUT, BOXED, brake, scores", false).is_empty());
        assert_eq!(ids("Brake harder into T12 — 0.15 g short", false).len(), 2);
        assert!(ids("Tyres", false).is_empty());
    }

    /// A stem reaches the end of its word, and a term is marked once.
    #[test]
    fn a_stem_takes_its_ending_and_only_the_first_use() {
        let text = "bottoming, and bottoming again";
        let found = find(text, false);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].start, found[0].end), (0, 9));
    }

    /// Every term explained in both languages, and found in the Russian that
    /// the program itself writes.
    #[test]
    fn russian_sentences_are_marked_too() {
        for term in TERMS {
            assert_ne!(
                term.meaning(true),
                term.meaning(false),
                "{} has no Russian meaning",
                term.id
            );
            assert!(term.meaning(false).chars().count() <= 120, "{}", term.id);
        }
        for (english, id) in [
            ("High Speed Understeer", "understeer"),
            ("The car is bottoming out", "bottoming"),
            ("The rear wheels lock under braking{0}", "lockup"),
            (
                "The wheel is turned {0}° too far, and the tyres slide",
                "scrubbing",
            ),
            ("Less negative camber", "camber"),
            ("Open the brake ducts", "brake-ducts"),
            ("Move the brake bias forwards", "brake-bias"),
            ("Release the brake sooner in {0}", "trail-braking"),
            ("Raise the ride height / stiffer springs", "ride-height"),
            ("Softer rear anti-roll bar or more rear wing", "arb"),
            ("Lockups", "lockup"),
            ("Carry more speed through the middle of {0}", "apex"),
        ] {
            assert!(ids(english, false).contains(&id), "{english}");
            let russian = english.tr(true);
            assert_ne!(russian, english);
            assert!(ids(russian, true).contains(&id), "{russian}: {id}");
        }
    }

    /// The chapter pointed at exists and is about the word.
    #[test]
    fn a_chapter_is_a_real_one() {
        for term in TERMS {
            let Some(chapter) = term.chapter else {
                continue;
            };
            let chapter = &crate::guide::CHAPTERS[chapter];
            let about = std::iter::once(chapter.title)
                .chain(chapter.lines.iter().filter_map(|line| match line {
                    crate::guide::Line::H1(text)
                    | crate::guide::Line::H2(text)
                    | crate::guide::Line::P(text)
                    | crate::guide::Line::Art(text)
                    | crate::guide::Line::BadArt(text)
                    | crate::guide::Line::Secret(text)
                    | crate::guide::Line::Warn(text)
                    | crate::guide::Line::Crit(text)
                    | crate::guide::Line::Fix(text)
                    | crate::guide::Line::Math(text) => Some(*text),
                    crate::guide::Line::Br => None,
                }))
                .any(|text| find(text, false).iter().any(|one| one.term == term));
            assert!(about, "{} is not in {}", term.id, chapter.title);
        }
    }

    /// Text off the network cannot break the ranges.
    #[test]
    fn odd_text_is_cut_on_characters() {
        for text in [
            "",
            "T",
            "T٣ İapex",
            "0. g",
            "ﬀ=FL#T1",
            "🏁pressure🏁FL",
            "T99999999999999999999",
        ] {
            for ru in [false, true] {
                for one in find(text, ru) {
                    assert!(text.get(one.start..one.end).is_some());
                }
            }
        }
    }
}
