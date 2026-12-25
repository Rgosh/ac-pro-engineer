//! Two setups side by side, and one setup with the engineer's change in it.
//!
//! **A driver does not read a setup, they read what is different about it.**
//! A GT3 file holds fifty-odd numbers, half of them clicks counted from a
//! bottom the file does not name, and every wheel four times over. What is
//! worth showing is the handful that differ, in words, with both sides of the
//! car as one line where both sides agree.
//!
//! # A number is shown as the garage shows it
//!
//! Setting 5 of an anti-roll bar is "5 clicks", because that is what the
//! driver will see and press. Its stiffness is in the car's sheet and helps
//! nobody find the button. A unit is written only where the game leaves no
//! doubt what it is.
//!
//! # What is not claimed
//!
//! Nothing here says one setup is faster. It says what is different and what
//! raising each setting does to a car in general, and a setting one of the
//! two files does not state is counted, never compared with a zero.

use crate::games::assetto_corsa::setup_sheet::{
    Adjustment, Advice, Form, SavedSetup, new_path, read_values, with_values,
};
use crate::i18n::{Translate, tr_fmt};
use crate::setup_words::SetupWords;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The part of the garage a setting belongs to, in the order they are shown:
/// what a newcomer can change safely first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Tyres,
    Brakes,
    Wings,
    Suspension,
    Alignment,
    Dampers,
    Drivetrain,
    Electronics,
    Fuel,
    /// A setting nobody here has a word for, under the game's own name.
    Other,
}

impl Group {
    pub fn title(self, ru: bool) -> &'static str {
        match self {
            Group::Tyres => "Tyres",
            Group::Brakes => "Brakes",
            Group::Wings => "Wings",
            Group::Suspension => "Suspension",
            Group::Alignment => "Wheel angles",
            Group::Dampers => "Dampers",
            Group::Drivetrain => "Drivetrain",
            Group::Electronics => "Electronics",
            Group::Fuel => "Fuel",
            Group::Other => "Other",
        }
        .tr(ru)
    }
}

/// Where on the car.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// The setting is the car's, not a wheel's.
    Car,
    AllFour,
    Front,
    Rear,
    FrontLeft,
    FrontRight,
    RearLeft,
    RearRight,
}

impl Place {
    /// Empty for [`Place::Car`]: there is nothing to add.
    pub fn title(self, ru: bool) -> &'static str {
        match self {
            Place::Car => return "",
            Place::AllFour => "all four wheels",
            Place::Front => "front",
            Place::Rear => "rear",
            Place::FrontLeft => "front left",
            Place::FrontRight => "front right",
            Place::RearLeft => "rear left",
            Place::RearRight => "rear right",
        }
        .tr(ru)
    }
}

/// One line of a comparison.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub group: Group,
    pub place: Place,
    /// The setting, in English for [`Translate`] — or the game's own name for
    /// one nobody here has a word for.
    pub name: String,
    /// What it does, one line, in English for [`Translate`].
    pub means: Option<&'static str>,
    pub from: String,
    pub to: String,
    /// `°`, `psi`, `L`, `%` or `clicks`, for [`Translate`]. Empty where the
    /// game does not say.
    pub unit: &'static str,
    /// Whether `to` is the higher number. `None` where the two are words.
    pub up: Option<bool>,
    /// Where the two stand in what this car allows. `None` without its sheet,
    /// and for a setting the sheet has no range for.
    pub travel: Option<Travel>,
    /// The adjustments behind this line, one a wheel.
    pub keys: Vec<String>,
}

/// A line to draw a setting on: its two ends as the garage shows them, and
/// how far along it each setup is, from 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Travel {
    pub low: String,
    pub high: String,
    pub from: f32,
    pub to: f32,
    /// How many presses there are from one end to the other.
    pub presses: u32,
}

impl Change {
    /// The setting's name in the driver's language.
    pub fn title(&self, ru: bool) -> String {
        match self.name.strip_prefix("Gear ") {
            Some(gear) => tr_fmt("Gear {0}", ru, &[gear]),
            None => self.name.as_str().tr(ru).to_string(),
        }
    }
}

/// What is different between two setups.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Comparison {
    /// By [`Group`], front of the car first.
    pub changes: Vec<Change>,
    /// Settings both state and agree on.
    pub same: usize,
    /// Settings only one of the two states, so nothing can be said of them.
    pub only_one_says: usize,
}

struct Known {
    /// The adjustment's key without its wheel.
    key: &'static str,
    group: Group,
    /// An end of the car that is in the key itself: `ARB_FRONT`.
    place: Place,
    name: &'static str,
    means: &'static str,
    unit: &'static str,
}

const fn known(
    key: &'static str,
    group: Group,
    place: Place,
    name: &'static str,
    unit: &'static str,
    means: &'static str,
) -> Known {
    Known {
        key,
        group,
        place,
        name,
        means,
        unit,
    }
}

const BAR: &str = "Ties the left and right wheels together. Stiffer takes grip from that end of the car and gives it to the other.";
const DIFF: &str = "How firmly the driven wheels are locked together. Higher is steadier and turns less willingly.";
const PRELOAD: &str = "The locking that is there even with no throttle and no brake.";
const GEAR: &str = "A longer gear is faster at the top and slower to get there.";

/// Assetto Corsa's settings. In the order they are listed within a group.
const KNOWN: &[Known] = &[
    known(
        "PRESSURE",
        Group::Tyres,
        Place::Car,
        "Cold pressure",
        "psi",
        "The air in the tyre before it warms up. Driving raises it, and what matters is where it ends up hot.",
    ),
    known(
        "TYRES",
        Group::Tyres,
        Place::Car,
        "Tyre compound",
        "",
        "Which of the car's tyres is fitted, by its place in the game's list. Softer grips more and wears sooner.",
    ),
    known(
        "FRONT_BIAS",
        Group::Brakes,
        Place::Car,
        "Brake bias to the front",
        "%",
        "The front's share of the braking. Higher is steadier and locks the front wheels sooner; lower helps the car turn and can spin it.",
    ),
    known(
        "BRAKE_POWER_MULT",
        Group::Brakes,
        Place::Car,
        "Brake power",
        "%",
        "How hard the brakes bite at full pedal. Lower makes it harder to lock a wheel.",
    ),
    known(
        "WING_1",
        Group::Wings,
        Place::Car,
        "Wing 1",
        "",
        "On most cars the front wing or splitter. More of it gives more front grip in fast corners.",
    ),
    known(
        "WING_2",
        Group::Wings,
        Place::Car,
        "Wing 2",
        "",
        "On most cars the rear wing. More of it steadies the car in fast corners and costs speed on the straight.",
    ),
    known(
        "ARB_FRONT",
        Group::Suspension,
        Place::Front,
        "Anti-roll bar",
        "",
        BAR,
    ),
    known(
        "ARB_REAR",
        Group::Suspension,
        Place::Rear,
        "Anti-roll bar",
        "",
        BAR,
    ),
    known(
        "SPRING_RATE",
        Group::Suspension,
        Place::Car,
        "Springs",
        "",
        "They hold the car up. Stiffer takes grip from that end of the car and lets it move less.",
    ),
    known(
        "ROD_LENGTH",
        Group::Suspension,
        Place::Car,
        "Ride height",
        "",
        "How high that end of the car sits. Lower grips better until the floor touches the road.",
    ),
    known(
        "PACKER_RANGE",
        Group::Suspension,
        Place::Car,
        "Suspension travel",
        "",
        "How far the wheel can move before it meets the stop.",
    ),
    known(
        "BUMP_STOP_RATE",
        Group::Suspension,
        Place::Car,
        "Bump stop stiffness",
        "",
        "How hard the stop is at the end of the travel.",
    ),
    known(
        "CAMBER",
        Group::Alignment,
        Place::Car,
        "Camber",
        "°",
        "How far the tyre leans in at the top. More lean grips better in corners and worse under braking.",
    ),
    known(
        "TOE_OUT",
        Group::Alignment,
        Place::Car,
        "Toe",
        "",
        "Whether the wheels point slightly in or out, seen from above. It changes how eagerly the car turns in, and it heats the tyres.",
    ),
    known(
        "DAMP_BUMP",
        Group::Dampers,
        Place::Car,
        "Bump",
        "",
        "How firmly the damper resists being pressed together as weight arrives.",
    ),
    known(
        "DAMP_REBOUND",
        Group::Dampers,
        Place::Car,
        "Rebound",
        "",
        "How firmly the damper resists stretching as weight leaves.",
    ),
    known(
        "DAMP_FAST_BUMP",
        Group::Dampers,
        Place::Car,
        "Fast bump",
        "",
        "The same as bump, over kerbs and sharp bumps.",
    ),
    known(
        "DAMP_FAST_REBOUND",
        Group::Dampers,
        Place::Car,
        "Fast rebound",
        "",
        "The same as rebound, over kerbs and sharp bumps.",
    ),
    known(
        "DIFF_POWER",
        Group::Drivetrain,
        Place::Car,
        "Differential, on the throttle",
        "%",
        DIFF,
    ),
    known(
        "DIFF_COAST",
        Group::Drivetrain,
        Place::Car,
        "Differential, off the throttle",
        "%",
        DIFF,
    ),
    known(
        "DIFF_PRELOAD",
        Group::Drivetrain,
        Place::Car,
        "Differential preload",
        "",
        PRELOAD,
    ),
    known(
        "FINAL_RATIO",
        Group::Drivetrain,
        Place::Car,
        "Final drive",
        "",
        "Which of the car's final drives is fitted, by its place in the game's list. It moves every gear at once.",
    ),
    known(
        "INTERNAL_GEAR",
        Group::Drivetrain,
        Place::Car,
        "Gear",
        "",
        GEAR,
    ),
    known(
        "ENGINE_LIMITER",
        Group::Drivetrain,
        Place::Car,
        "Engine limiter",
        "%",
        "How high the engine may rev. Lower is easier on it and slower.",
    ),
    known(
        "ABS",
        Group::Electronics,
        Place::Car,
        "ABS",
        "",
        "It stops the wheels locking when you brake hard.",
    ),
    known(
        "TRACTION_CONTROL",
        Group::Electronics,
        Place::Car,
        "Traction control",
        "",
        "It stops the driven wheels spinning when you press the throttle.",
    ),
    known(
        "FUEL",
        Group::Fuel,
        Place::Car,
        "Fuel",
        "L",
        "What the car starts with. Every litre is weight.",
    ),
];

const WHEELS: [(&str, Place); 4] = [
    ("_LF", Place::FrontLeft),
    ("_RF", Place::FrontRight),
    ("_LR", Place::RearLeft),
    ("_RR", Place::RearRight),
];

/// `CAMBER_LF` → `CAMBER` and the front left.
fn wheel_of(key: &str) -> (&str, Option<usize>) {
    for (at, (ending, _)) in WHEELS.iter().enumerate() {
        if let Some(family) = key.strip_suffix(ending) {
            return (family, Some(at));
        }
    }
    (key, None)
}

/// A setting as it is about to be shown.
#[derive(Clone, PartialEq)]
struct Shown {
    text: String,
    unit: &'static str,
    number: f64,
    /// As the file has it.
    read: f64,
}

/// `read` out of a setup file, as the garage shows it.
fn shown(key: &str, unit: &'static str, adjustment: Option<&Adjustment>, read: f64) -> Shown {
    let form = adjustment.and_then(|a| a.form_of(read));
    let (number, unit) = match (form, adjustment) {
        (Some(Form::Click | Form::Steps), _) if key != "ENGINE_LIMITER" => (read, "clicks"),
        (Some(form), Some(adjustment)) => (adjustment.as_value(read, form), unit),
        // Without the car's sheet a camber is still known to be in tenths, and
        // the rest is known to be in something only where the number could not
        // be a place in a list.
        _ if key.starts_with("CAMBER") && read.abs() > 15.0 => (read / 10.0, unit),
        _ if key.starts_with("PRESSURE_") && (15.0..=60.0).contains(&read) => (read, unit),
        _ if key == "FRONT_BIAS" && (40.0..=85.0).contains(&read) => (read, unit),
        _ if key == "FUEL" => (read, unit),
        _ => (read, ""),
    };
    let text = match key.starts_with("CAMBER") {
        true => format!("{number:.1}"),
        false => plain(number),
    };
    Shown {
        text,
        unit,
        number,
        read,
    }
}

fn plain(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Both ends of a setting, and where the two setups are between them.
fn travel(adjustment: &Adjustment, unit: &'static str, from: f64, to: f64) -> Option<Travel> {
    let (from_form, to_form) = (adjustment.form_of(from)?, adjustment.form_of(to)?);
    let across = adjustment.max - adjustment.min;
    if across <= 0.0 || from_form != to_form {
        return None;
    }
    let along = |read| {
        let value = adjustment.as_value(read, from_form);
        (((value - adjustment.min) / across) as f32).clamp(0.0, 1.0)
    };
    let end = |value| {
        let read = adjustment.as_written(value, from_form);
        shown(&adjustment.key, unit, Some(adjustment), read).text
    };
    Some(Travel {
        low: end(adjustment.min),
        high: end(adjustment.max),
        from: along(from),
        to: along(to),
        presses: (across / adjustment.fine_step()).round().max(0.0) as u32,
    })
}

/// What is different between two of Assetto Corsa's setup files, given as
/// their text.
///
/// `sheet` is the car's own — `None` for a car that is not installed, whose
/// numbers are then shown as the file has them and in no unit.
pub fn compare(sheet: Option<&[Adjustment]>, from: &str, to: &str) -> Comparison {
    let (from, to) = (read_values(from), read_values(to));
    compare_values(sheet, &from, &to, false)
}

/// Every setting of one setup, in the lines and the order a comparison has:
/// `from` and `to` are the same, and `travel` is where the setting stands.
pub fn contents(sheet: Option<&[Adjustment]>, text: &str) -> Vec<Change> {
    let read = read_values(text);
    let mut lines = compare_values(sheet, &read, &read, true).changes;
    lines.iter_mut().for_each(|line| line.up = None);
    lines
}

/// `everything` is the ones both agree on too.
fn compare_values(
    sheet: Option<&[Adjustment]>,
    from: &BTreeMap<String, f64>,
    to: &BTreeMap<String, f64>,
    everything: bool,
) -> Comparison {
    let mut out = Comparison::default();
    // A family's changes, a wheel each; whatever is not a wheel's is alone.
    let mut families: BTreeMap<String, [Option<(Shown, Shown)>; 4]> = BTreeMap::new();
    let mut found: Vec<(usize, u32, Change)> = Vec::new();
    for (key, was) in from {
        let Some(is) = to.get(key) else {
            out.only_one_says += 1;
            continue;
        };
        let adjustment = sheet.and_then(|sheet| sheet.iter().find(|a| a.key == *key));
        let (family, wheel) = wheel_of(key);
        let unit = place_in_list(family).map_or("", |at| KNOWN[at].unit);
        let was = shown(key, unit, adjustment, *was);
        let is = shown(key, unit, adjustment, *is);
        if (was.number - is.number).abs() < 1e-6 {
            out.same += 1;
            if !everything {
                continue;
            }
        }
        match wheel {
            Some(wheel) => {
                families.entry(family.to_string()).or_default()[wheel] = Some((was, is));
            }
            None => found.push(change(sheet, family, None, vec![key.clone()], was, is)),
        }
    }
    out.only_one_says += to.keys().filter(|key| !from.contains_key(*key)).count();

    for (family, wheels) in families {
        let mut push = |place: Place, at: &[usize]| {
            if let Some((was, is)) = &wheels[at[0]] {
                let keys = at
                    .iter()
                    .map(|wheel| format!("{family}{}", WHEELS[*wheel].0))
                    .collect();
                found.push(change(
                    sheet,
                    &family,
                    Some(place),
                    keys,
                    was.clone(),
                    is.clone(),
                ));
            }
        };
        let (front, rear) = (wheels[0] == wheels[1], wheels[2] == wheels[3]);
        if front && rear && wheels[0] == wheels[2] {
            push(Place::AllFour, &[0, 1, 2, 3]);
            continue;
        }
        for (pair, together, place) in [(0, front, Place::Front), (2, rear, Place::Rear)] {
            if together {
                push(place, &[pair, pair + 1]);
            } else {
                push(WHEELS[pair].1, &[pair]);
                push(WHEELS[pair + 1].1, &[pair + 1]);
            }
        }
    }
    found.sort_by(|a, b| {
        (a.2.group, a.0, a.2.place, a.1, &a.2.name)
            .cmp(&(b.2.group, b.0, b.2.place, b.1, &b.2.name))
    });
    out.changes = found.into_iter().map(|(_, _, change)| change).collect();
    out
}

fn place_in_list(family: &str) -> Option<usize> {
    let family = match family.starts_with("INTERNAL_GEAR_") {
        true => "INTERNAL_GEAR",
        false => family,
    };
    KNOWN.iter().position(|known| known.key == family)
}

/// The line, where it stands in the list, and its number among its like.
fn change(
    sheet: Option<&[Adjustment]>,
    family: &str,
    place: Option<Place>,
    keys: Vec<String>,
    from: Shown,
    to: Shown,
) -> (usize, u32, Change) {
    let at = place_in_list(family);
    let known = at.map(|at| &KNOWN[at]);
    // `INTERNAL_GEAR_2` is first gear: reverse is the game's number one.
    let gear = family
        .strip_prefix("INTERNAL_GEAR_")
        .and_then(|n| n.parse::<u32>().ok())
        .and_then(|n| n.checked_sub(1));
    let own_name = || {
        sheet
            .and_then(|sheet| sheet.iter().find(|a| a.key == keys[0]))
            .map(|a| a.name.clone())
            .unwrap_or_else(|| family.to_string())
    };
    let name = match (known, gear) {
        (Some(_), Some(gear)) => format!("Gear {gear}"),
        // Which wing is which is the car's business, and its sheet says.
        (Some(known), _) if known.key.starts_with("WING_") && sheet.is_some() => wing(own_name()),
        (Some(known), _) => known.name.to_string(),
        (None, _) => own_name(),
    };
    let travel = known
        .zip(sheet.and_then(|sheet| sheet.iter().find(|a| a.key == keys[0])))
        .and_then(|(known, a)| travel(a, known.unit, from.read, to.read));
    let line = Change {
        travel,
        group: known.map_or(Group::Other, |known| known.group),
        place: place
            .or(known.map(|known| known.place))
            .unwrap_or(Place::Car),
        name,
        means: known.map(|known| known.means),
        up: Some(to.number > from.number),
        from: from.text,
        to: to.text,
        unit: to.unit,
        keys,
    };
    (at.unwrap_or(KNOWN.len()), gear.unwrap_or(0), line)
}

/// The handful of ways the game's cars write the same few words.
fn wing(name: String) -> String {
    let lower = name.to_lowercase();
    match ["splitter", "spoiler", "front", "rear"]
        .iter()
        .position(|word| lower.contains(word))
    {
        Some(0) if lower.contains("front") => "Front splitter".into(),
        Some(1) if lower.contains("front") => "Front spoiler".into(),
        Some(2) => "Front wing".into(),
        Some(3) => "Rear wing".into(),
        _ => name,
    }
}

/// What is different between two setups a game saved in its own words —
/// rFactor 2's and Le Mans Ultimate's.
///
/// The values are the file's own words. So are the names of the settings this
/// program has no word for.
pub fn compare_words(from: &SetupWords, to: &SetupWords) -> Comparison {
    let mut out = Comparison::default();
    let diffs = from.differences(to);
    out.same = from
        .applying()
        .filter(|line| {
            to.get(&line.section, &line.key)
                .is_some_and(|other| other.words == line.words && other.index == line.index)
        })
        .count();
    for diff in diffs {
        let (Some(was), Some(is)) = (diff.current, diff.reference) else {
            out.only_one_says += 1;
            continue;
        };
        worded(&mut out.changes, &diff.section, diff.name, was, is);
    }
    in_order(&mut out.changes);
    out
}

/// [`contents`] of a setup saved in the game's own words.
pub fn contents_words(setup: &SetupWords) -> Vec<Change> {
    let mut lines = Vec::new();
    for one in setup.applying() {
        let (was, is) = (one.words.clone(), one.words.clone());
        worded(&mut lines, &one.section, one.name().to_string(), was, is);
    }
    in_order(&mut lines);
    lines
}

/// The settings both games have, by rFactor 2's name for each, and the end of
/// the car that is in the name itself. Only what the same word means on any
/// car: what is not here keeps the name its file gives it.
const WORDED: &[(&str, Place, &str)] = &[
    ("Pressure", Place::Car, "PRESSURE"),
    ("RearBrake", Place::Car, "FRONT_BIAS"),
    ("BrakePressure", Place::Car, "BRAKE_POWER_MULT"),
    ("FW", Place::Car, "WING_1"),
    ("RW", Place::Car, "WING_2"),
    ("FrontAntiSway", Place::Front, "ARB_FRONT"),
    ("RearAntiSway", Place::Rear, "ARB_REAR"),
    ("Spring", Place::Car, "SPRING_RATE"),
    ("RideHeight", Place::Car, "ROD_LENGTH"),
    ("Camber", Place::Car, "CAMBER"),
    ("FrontToeIn", Place::Front, "TOE_OUT"),
    ("RearToeIn", Place::Rear, "TOE_OUT"),
    ("SlowBump", Place::Car, "DAMP_BUMP"),
    ("SlowRebound", Place::Car, "DAMP_REBOUND"),
    ("FastBump", Place::Car, "DAMP_FAST_BUMP"),
    ("FastRebound", Place::Car, "DAMP_FAST_REBOUND"),
    ("DiffPower", Place::Car, "DIFF_POWER"),
    ("DiffCoast", Place::Car, "DIFF_COAST"),
    ("DiffPreload", Place::Car, "DIFF_PRELOAD"),
    ("RevLimit", Place::Car, "ENGINE_LIMITER"),
    ("AntilockBrakeSystemMap", Place::Car, "ABS"),
    ("TractionControlMap", Place::Car, "TRACTION_CONTROL"),
    ("Fuel", Place::Car, "FUEL"),
];

/// In the order a garage is walked through; what nobody here has a word for
/// stays as its file lists it, last.
fn in_order(lines: &mut [Change]) {
    lines.sort_by_key(|line| line.group);
}

/// One more line in the game's words. Both sides of an axle saying the same is
/// one line: the file lists left and then right, so the one to join is already
/// there.
fn worded(lines: &mut Vec<Change>, section: &str, name: String, was: String, is: String) {
    let place = match section {
        "FRONTLEFT" => Place::FrontLeft,
        "FRONTRIGHT" => Place::FrontRight,
        "REARLEFT" => Place::RearLeft,
        "REARRIGHT" => Place::RearRight,
        _ => Place::Car,
    };
    let other_side = match place {
        Place::FrontRight => Some((Place::FrontLeft, Place::Front)),
        Place::RearRight => Some((Place::RearLeft, Place::Rear)),
        _ => None,
    };
    let key = format!("{section}/{name}");
    let same_as = WORDED.iter().find(|(theirs, ..)| *theirs == name);
    let known = same_as.and_then(|(_, _, key)| KNOWN.iter().find(|known| known.key == *key));
    let name = match (known, name.strip_prefix("Gear")) {
        (Some(known), _) if known.key == "WING_1" => "Front wing".to_string(),
        (Some(known), _) if known.key == "WING_2" => "Rear wing".to_string(),
        (Some(known), _) => known.name.to_string(),
        (None, Some(gear)) if gear.parse::<u8>().is_ok() => format!("Gear {gear}"),
        _ => name,
    };
    let place = match same_as {
        Some((_, end, _)) if place == Place::Car => *end,
        _ => place,
    };
    let gear = name.starts_with("Gear ");
    if let Some((left, both)) = other_side
        && let Some(line) = lines.iter_mut().find(|line| {
            line.place == left && line.name == name && line.from == was && line.to == is
        })
    {
        line.place = both;
        line.keys.push(key);
        return;
    }
    lines.push(Change {
        group: match known {
            Some(known) => known.group,
            None if gear => Group::Drivetrain,
            None => Group::Other,
        },
        place,
        name,
        means: known.map(|known| known.means).or(gear.then_some(GEAR)),
        from: was,
        to: is,
        unit: "",
        up: None,
        travel: None,
        keys: vec![key],
    });
}

/// A setup with the engineer's changes in it, ready to be saved beside the
/// one it came from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Suggestion {
    /// The whole file.
    pub text: String,
    /// What is different from the original.
    pub changes: Vec<Change>,
    /// Settings the engineer wants past the end of what this car allows. The
    /// change above goes as far as it can; this is so nobody expects the rest.
    pub at_the_end: Vec<String>,
}

/// `original` with `advice` in it — or `None` where it changes nothing: the
/// file does not mention those settings, or they are already at the end of
/// their travel.
pub fn suggest(original: &str, sheet: &[Adjustment], advice: &[Advice]) -> Option<Suggestion> {
    let read = read_values(original);
    let mut wanted = BTreeMap::new();
    let mut at_the_end = Vec::new();
    for one in advice {
        let Some(adjustment) = sheet.iter().find(|a| a.key == one.key) else {
            continue;
        };
        let Some(present) = read.get(&one.key) else {
            continue;
        };
        let Some(form) = adjustment.form_of(*present) else {
            continue;
        };
        let now = adjustment.as_value(*present, form);
        let target = now + one.by;
        if target < adjustment.min - adjustment.fine_step() / 2.0
            || target > adjustment.max + adjustment.fine_step() / 2.0
        {
            at_the_end.push(one.key.clone());
        }
        let snapped = adjustment.snap(target);
        // Never the other way, which snapping onto a grid the present value
        // is off can do.
        if (snapped - now) * one.by > 0.0 {
            wanted.insert(one.key.clone(), snapped);
        }
    }
    let text = with_values(original, sheet, &wanted);
    let changes = compare(Some(sheet), original, &text).changes;
    (!changes.is_empty()).then_some(Suggestion {
        text,
        changes,
        at_the_end,
    })
}

/// `original` with the settings in `keys` as `other` has them: the way to take
/// one thing out of somebody else's setup and leave the rest of it there.
///
/// `None` where nothing would change. A setting this car's sheet does not
/// list — a gear, a tyre compound — is not taken: there is nothing to say
/// whether the car can be set to it.
pub fn take(
    original: &str,
    other: &str,
    sheet: &[Adjustment],
    keys: &[String],
) -> Option<Suggestion> {
    let theirs = read_values(other);
    let mut wanted = BTreeMap::new();
    for key in keys {
        if let Some(adjustment) = sheet.iter().find(|a| a.key == *key)
            && let Some(read) = theirs.get(key)
            && let Some(form) = adjustment.form_of(*read)
        {
            wanted.insert(key.clone(), adjustment.as_value(*read, form));
        }
    }
    let text = with_values(original, sheet, &wanted);
    let changes = compare(Some(sheet), original, &text).changes;
    (!changes.is_empty()).then_some(Suggestion {
        text,
        changes,
        at_the_end: Vec::new(),
    })
}

/// Save `text` as a new setup for `track`, and say where it went.
///
/// **Never over a file that exists**, even one that appears between looking
/// and writing: the game saves into the same folder.
pub fn save_new(
    car_dir: &Path,
    track_folder: &str,
    name: &str,
    text: &str,
) -> std::io::Result<PathBuf> {
    for _ in 0..16 {
        let path = new_path(car_dir, track_folder, name);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut file = match std::fs::File::create_new(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        if let Err(e) = file
            .write_all(text.as_bytes())
            .and_then(|()| file.sync_all())
        {
            drop(file);
            // Half a setup would load as a car set to nothing. It is ours:
            // `create_new` made it a moment ago.
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        return Ok(path);
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// A folder of saved setups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelf {
    /// The circuit's folder, `generic` or `downloaded`.
    pub folder: String,
    pub setups: Vec<SavedSetup>,
}

/// Saved setups by circuit: this one first, then the most recently used, and
/// the ones for no circuit in particular last.
pub fn shelves(saved: Vec<SavedSetup>, track: &str) -> Vec<Shelf> {
    let mut shelves: Vec<Shelf> = Vec::new();
    for setup in saved {
        match shelves.iter_mut().find(|s| s.folder == setup.folder) {
            Some(shelf) => shelf.setups.push(setup),
            None => shelves.push(Shelf {
                folder: setup.folder.clone(),
                setups: vec![setup],
            }),
        }
    }
    shelves.sort_by_key(|shelf| {
        let order = match shelf.folder.as_str() {
            here if here.eq_ignore_ascii_case(track) => 0,
            "generic" => 2,
            "downloaded" => 3,
            _ => 1,
        };
        let newest = shelf.setups.iter().map(|s| s.modified).max().unwrap_or(0);
        (order, std::cmp::Reverse(newest))
    });
    shelves
}

#[cfg(test)]
mod tests;
