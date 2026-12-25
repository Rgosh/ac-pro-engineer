use super::*;
use crate::games::assetto_corsa::setup_sheet::read_sheet;

const SHEET: &str = "\
[PRESSURE_LF]
SHOW_CLICKS=0
MIN=15
MAX=40
STEP=1
[PRESSURE_RF]
SHOW_CLICKS=0
MIN=15
MAX=40
STEP=1
[PRESSURE_LR]
SHOW_CLICKS=0
MIN=15
MAX=40
STEP=1
[PRESSURE_RR]
SHOW_CLICKS=0
MIN=15
MAX=40
STEP=1
[CAMBER_LF]
SHOW_CLICKS=0
MIN=-5
MAX=-0.5
STEP=1
[CAMBER_RF]
SHOW_CLICKS=0
MIN=-5
MAX=-0.5
STEP=1
[ARB_FRONT]
SHOW_CLICKS=2
MIN=19000
MAX=154000
STEP=9000
[WING_2]
NAME=Rear wing
SHOW_CLICKS=0
MIN=0
MAX=14
STEP=1
";

const A: &str = "\
[PRESSURE_LF]\nVALUE=27\n[PRESSURE_RF]\nVALUE=27\n[PRESSURE_LR]\nVALUE=26\n[PRESSURE_RR]\nVALUE=26\n\
[CAMBER_LF]\nVALUE=-30\n[CAMBER_RF]\nVALUE=-30\n[ARB_FRONT]\nVALUE=4\n[WING_2]\nVALUE=5\n\
[INTERNAL_GEAR_2]\nVALUE=1\n[MYSTERY]\nVALUE=3\n[FUEL]\nVALUE=30\n";

fn with(changes: &[(&str, &str)]) -> String {
    let mut out = A.to_string();
    for (from, to) in changes {
        assert!(out.contains(from), "{from}");
        out = out.replacen(from, to, 1);
    }
    out
}

fn lines(c: &Comparison) -> Vec<String> {
    c.changes
        .iter()
        .map(|l| {
            format!("{:?} {} {} -> {} {}", l.place, l.name, l.from, l.to, l.unit)
                .trim()
                .to_string()
        })
        .collect()
}

#[test]
fn a_setup_is_no_different_from_itself() {
    let c = compare(Some(&read_sheet(SHEET)), A, A);
    assert!(c.changes.is_empty());
    assert_eq!((c.same, c.only_one_says), (11, 0));
}

#[test]
fn an_axle_that_agrees_is_one_line_and_one_that_does_not_is_two() {
    let sheet = read_sheet(SHEET);
    let b = with(&[
        ("[PRESSURE_LF]\nVALUE=27", "[PRESSURE_LF]\nVALUE=25"),
        ("[PRESSURE_RF]\nVALUE=27", "[PRESSURE_RF]\nVALUE=25"),
        ("[PRESSURE_LR]\nVALUE=26", "[PRESSURE_LR]\nVALUE=25"),
        ("[CAMBER_LF]\nVALUE=-30", "[CAMBER_LF]\nVALUE=-35"),
        ("[CAMBER_RF]\nVALUE=-30", "[CAMBER_RF]\nVALUE=-35"),
        ("[ARB_FRONT]\nVALUE=4", "[ARB_FRONT]\nVALUE=5"),
        ("[WING_2]\nVALUE=5", "[WING_2]\nVALUE=7"),
        ("[INTERNAL_GEAR_2]\nVALUE=1", "[INTERNAL_GEAR_2]\nVALUE=2"),
        ("[MYSTERY]\nVALUE=3", "[MYSTERY]\nVALUE=4"),
    ]);
    let c = compare(Some(&sheet), A, &b);
    assert_eq!(
        lines(&c),
        [
            "Front Cold pressure 27 -> 25 psi",
            "RearLeft Cold pressure 26 -> 25 psi",
            "Car Rear wing 5 -> 7",
            "Front Anti-roll bar 4 -> 5 clicks",
            "Front Camber -3.0 -> -3.5 °",
            "Car Gear 1 1 -> 2",
            "Car MYSTERY 3 -> 4",
        ]
    );
    assert_eq!(c.changes[0].keys, ["PRESSURE_LF", "PRESSURE_RF"]);
    assert_eq!(c.changes[0].up, Some(false));
    let bar = c.changes[3]
        .travel
        .as_ref()
        .expect("the sheet has its range");
    assert_eq!(
        (bar.low.as_str(), bar.high.as_str(), bar.presses),
        ("0", "15", 15)
    );
    assert!((bar.from - 4.0 / 15.0).abs() < 1e-6 && (bar.to - 5.0 / 15.0).abs() < 1e-6);
    let camber = c.changes[4].travel.as_ref().expect("a range");
    assert_eq!(
        (camber.low.as_str(), camber.high.as_str()),
        ("-5.0", "-0.5")
    );
    assert_eq!(camber.presses, 45);
    assert_eq!(c.changes[5].travel, None, "a gear has no range to stand in");
}

#[test]
fn the_same_change_on_every_wheel_is_one_line() {
    let from = "[SPRING_RATE_LF]\nVALUE=90\n[SPRING_RATE_RF]\nVALUE=90\n[SPRING_RATE_LR]\nVALUE=90\n[SPRING_RATE_RR]\nVALUE=90\n";
    let c = compare(None, from, &from.replace("90", "95"));
    assert_eq!(lines(&c), ["AllFour Springs 90 -> 95"]);
}

#[test]
fn a_setting_one_file_leaves_out_is_counted_and_not_compared() {
    let c = compare(None, A, "[PRESSURE_LF]\nVALUE=27\n[ABS]\nVALUE=2\n");
    assert!(c.changes.is_empty(), "{:?}", c.changes);
    assert_eq!((c.same, c.only_one_says), (1, 11));
}

#[test]
fn without_the_car_s_sheet_two_setups_are_still_read() {
    let b = with(&[
        ("[PRESSURE_LF]\nVALUE=27", "[PRESSURE_LF]\nVALUE=25"),
        ("[CAMBER_LF]\nVALUE=-30", "[CAMBER_LF]\nVALUE=-35"),
    ]);
    assert_eq!(
        lines(&compare(None, A, &b)),
        [
            "FrontLeft Cold pressure 27 -> 25 psi",
            "FrontLeft Camber -3.0 -> -3.5 °"
        ]
    );
}

fn lower(key: &str, by: f64) -> Advice {
    Advice {
        key: key.into(),
        by,
        said: String::new(),
    }
}

#[test]
fn the_engineer_s_change_goes_in_and_nothing_else_moves() {
    let sheet = read_sheet(SHEET);
    let advice = [
        lower("PRESSURE_LF", -1.9),
        lower("PRESSURE_RF", -1.9),
        lower("NOT_ON_THE_CAR", 3.0),
    ];
    let s = suggest(A, &sheet, &advice).expect("a change");
    assert_eq!(s.changes.len(), 1);
    assert_eq!(s.changes[0].to, "25");
    assert!(s.at_the_end.is_empty());
    let c = compare(Some(&sheet), A, &s.text);
    assert_eq!((c.changes.len(), c.same, c.only_one_says), (1, 9, 0));
}

#[test]
fn a_change_too_small_for_a_step_is_no_change() {
    let sheet = read_sheet(SHEET);
    assert_eq!(suggest(A, &sheet, &[lower("PRESSURE_LF", -0.3)]), None);
}

#[test]
fn a_change_past_the_end_of_the_travel_says_so() {
    let sheet = read_sheet(SHEET);
    let s = suggest(A, &sheet, &[lower("PRESSURE_LF", -20.0)]).expect("a change");
    assert_eq!(s.changes[0].to, "15");
    assert_eq!(s.at_the_end, ["PRESSURE_LF"]);
    let low = A.replace("VALUE=27", "VALUE=15");
    assert_eq!(suggest(&low, &sheet, &[lower("PRESSURE_LF", -2.0)]), None);
}

#[test]
fn saving_never_touches_the_setup_it_came_from() {
    let dir = std::env::temp_dir().join(format!("acpe-setup-new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let first = save_new(&dir, "spa", "quali", "one").expect("saved");
    let second = save_new(&dir, "spa", "quali", "two").expect("saved");
    assert_ne!(first, second);
    assert_eq!(std::fs::read_to_string(&first).expect("there"), "one");
    assert_eq!(std::fs::read_to_string(&second).expect("there"), "two");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn this_circuit_s_setups_come_first_and_the_unplaced_last() {
    let one = |folder: &str, modified| SavedSetup {
        path: PathBuf::new(),
        name: "a".into(),
        folder: folder.into(),
        modified,
    };
    let shelves = shelves(
        vec![
            one("downloaded", 9),
            one("generic", 8),
            one("monza", 3),
            one("imola", 5),
            one("Spa", 1),
            one("monza", 2),
        ],
        "spa",
    );
    let folders: Vec<&str> = shelves.iter().map(|s| s.folder.as_str()).collect();
    assert_eq!(folders, ["Spa", "imola", "monza", "generic", "downloaded"]);
    assert_eq!(shelves[2].setups.len(), 2);
}

#[test]
fn words_from_the_game_are_compared_as_words() {
    use crate::setup_words::SettingWords;
    let car = |left: &str, right: &str, wing: &str| SetupWords {
        settings: [
            ("REARWING", "RWSetting", wing),
            ("FRONTLEFT", "CamberSetting", left),
            ("FRONTRIGHT", "CamberSetting", right),
        ]
        .map(|(section, key, words)| SettingWords {
            section: section.into(),
            key: key.into(),
            words: words.into(),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    };
    let c = compare_words(
        &car("-2.5 deg", "-2.5 deg", "P4"),
        &car("-3.0 deg", "-3.0 deg", "P4"),
    );
    assert_eq!(lines(&c), ["Front Camber -2.5 deg -> -3.0 deg"]);
    assert_eq!((c.same, c.only_one_says), (1, 0));
}

#[test]
fn one_setup_is_listed_the_way_two_are_compared() {
    let sheet = read_sheet(SHEET);
    let all = contents(Some(&sheet), A);
    assert!(
        all.iter()
            .all(|line| line.from == line.to && line.up.is_none())
    );
    let stated: usize = all.iter().map(|line| line.keys.len()).sum();
    assert_eq!(stated, compare(Some(&sheet), A, A).same);
    let groups: Vec<Group> = all.iter().map(|line| line.group).collect();
    assert!(groups.is_sorted());
    let bar = all.iter().find(|line| line.keys == ["ARB_FRONT"]);
    assert!(bar.is_some_and(|line| line.travel.is_some()));
}

#[test]
fn a_setting_every_game_has_is_called_the_same() {
    for (_, _, key) in WORDED {
        assert!(KNOWN.iter().any(|known| known.key == *key), "{key}");
    }
    let mut lines = Vec::new();
    for (section, name) in [
        ("SUSPENSION", "RearAntiSway"),
        ("DRIVELINE", "Gear3"),
        ("FRONTLEFT", "SpringRubber"),
    ] {
        worded(&mut lines, section, name.into(), "P1".into(), "P2".into());
    }
    let named: Vec<_> = lines
        .iter()
        .map(|l| (l.title(false), l.place, l.means.is_some()))
        .collect();
    assert_eq!(
        named,
        [
            ("Anti-roll bar".to_string(), Place::Rear, true),
            ("Gear 3".to_string(), Place::Car, true),
            ("SpringRubber".to_string(), Place::FrontLeft, false),
        ]
    );
}

#[test]
fn a_setup_in_words_is_listed_by_axle() {
    use crate::setup_words::SettingWords;
    let one = |section: &str, words: &str| SettingWords {
        section: section.into(),
        key: "CamberSetting".into(),
        words: words.into(),
        ..Default::default()
    };
    let setup = SetupWords {
        settings: vec![
            one("FRONTLEFT", "-2.5 deg"),
            one("FRONTRIGHT", "-2.5 deg"),
            one("REARLEFT", "-1.5 deg"),
            one("REARRIGHT", "-1.6 deg"),
        ],
        ..Default::default()
    };
    let places: Vec<Place> = contents_words(&setup).iter().map(|l| l.place).collect();
    assert_eq!(places, [Place::Front, Place::RearLeft, Place::RearRight]);
}

#[test]
fn every_word_on_the_screen_has_its_russian() {
    let groups = [
        Group::Tyres,
        Group::Brakes,
        Group::Wings,
        Group::Suspension,
        Group::Alignment,
        Group::Dampers,
        Group::Drivetrain,
        Group::Electronics,
        Group::Fuel,
        Group::Other,
    ];
    let places = [
        Place::AllFour,
        Place::Front,
        Place::Rear,
        Place::FrontLeft,
        Place::FrontRight,
        Place::RearLeft,
        Place::RearRight,
    ];
    let mut missing: Vec<&str> = Vec::new();
    missing.extend(
        groups
            .iter()
            .filter(|g| g.title(true) == g.title(false))
            .map(|g| g.title(false)),
    );
    missing.extend(
        places
            .iter()
            .filter(|p| p.title(true) == p.title(false))
            .map(|p| p.title(false)),
    );
    missing.extend(["clicks", "L"].iter().filter(|u| u.tr(true) == **u));
    let gear = compare(
        None,
        "[INTERNAL_GEAR_3]\nVALUE=1\n",
        "[INTERNAL_GEAR_3]\nVALUE=2\n",
    );
    let gear = &gear.changes[0];
    assert!(gear.title(true).ends_with(" 2"));
    assert_ne!(gear.title(true), gear.title(false));
    for known in KNOWN {
        // The three letters are the same letters in Russian.
        for word in [known.name, known.means] {
            if word != "ABS" && word.tr(true) == word {
                missing.push(word);
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn one_setting_is_taken_and_the_rest_of_it_left() {
    let sheet = read_sheet(SHEET);
    let other = with(&[
        ("[ARB_FRONT]\nVALUE=4", "[ARB_FRONT]\nVALUE=6"),
        ("[WING_2]\nVALUE=5", "[WING_2]\nVALUE=9"),
        ("[INTERNAL_GEAR_2]\nVALUE=1", "[INTERNAL_GEAR_2]\nVALUE=2"),
    ]);
    let keys = ["ARB_FRONT".to_string(), "INTERNAL_GEAR_2".to_string()];
    let taken = take(A, &other, &sheet, &keys).expect("the bar");
    assert_eq!(taken.text, A.replace("VALUE=4", "VALUE=6"));
    assert_eq!(taken.changes.len(), 1);
    assert_eq!(take(A, &other, &sheet, &keys[1..]), None);
    assert_eq!(take(A, A, &sheet, &keys), None);
}

#[test]
fn a_car_s_own_word_for_its_wing_is_one_the_dictionary_has() {
    for name in [
        "Front splitter",
        "Front Splitter",
        "Front spoiler",
        "front",
        "rear",
        "Rear Wing angle",
    ] {
        let name = wing(name.into());
        assert_ne!(name.as_str().tr(true), name, "{name}");
    }
    assert_eq!(wing("DRS flap".into()), "DRS flap");
}

/// A setup out of the cloud, for a car that is not here: a number nobody could
/// take for a place in a list has its unit, and any other has none.
#[test]
fn without_a_sheet_only_a_number_that_can_be_nothing_else_has_a_unit() {
    let units = |text| -> Vec<&'static str> {
        let lines = contents(None, text);
        lines.into_iter().map(|line| line.unit).collect()
    };
    let all = units(
        "[PRESSURE_LF]\nVALUE=27\n[FRONT_BIAS]\nVALUE=62\n[FUEL]\nVALUE=40\n\
         [SPRING_RATE_LF]\nVALUE=4\n",
    );
    for unit in ["psi", "%", "L", ""] {
        assert!(all.contains(&unit), "{unit} in {all:?}");
    }
    let few = units("[PRESSURE_LF]\nVALUE=8\n[FRONT_BIAS]\nVALUE=5\n");
    assert_eq!(few, ["", ""]);
}
