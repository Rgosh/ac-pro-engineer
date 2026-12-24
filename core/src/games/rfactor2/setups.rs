//! rFactor 2's setup files, which are Le Mans Ultimate's too: `.svm`.
//!
//! One text file per setup, under
//! `<install>/UserData/player/Settings/<circuit>/`. **Read, never written**:
//! a value is a position in a list that lives inside the car's archive, so a
//! file made here could name a position the car has not got.
//!
//! ```text
//! VehicleClassSetting="BMW_M4_LMGT3 GT3 WEC2025"
//! //Note: settings commented out if using the default
//!
//! [FRONTLEFT]
//! CamberSetting=40//-1.00 deg
//! //PressureSetting=0//136 kPa
//! ```
//!
//! # Where this comes from
//!
//! There was no `.svm` on this computer when it was written, so the format is
//! from files other people published, read on 23 December 2026: one of rFactor
//! 2's in `CTDP/rfDynHUD` and three of Le Mans Ultimate's in
//! `seralaci/Le-Mans-Ultimate-Setups`, on GitHub. From those:
//!
//! * a position, `//`, and what the garage shows for it;
//! * a line starting with `//` inside a section is a setting left at the car's
//!   default — the file says so itself — and its value is that default;
//! * `RearBrakeSetting` is the front's share first, `52.0:48.0`;
//! * `FuelSetting` is litres in rFactor 2 (`60L (8laps)`) and **a bare ratio in
//!   Le Mans Ultimate** (`0.84`), whose litres are another line. The ratio is
//!   shown and not turned into anything.
//!
//! The folder is from simracingsetup.com's instructions for Le Mans Ultimate
//! and, for rFactor 2, from the empty one in the copy installed here. Unconfirmed
//! until either game has saved one: the encoding of a name that is not English,
//! and the units a driver who chose imperial gets.

use super::track::{INSTALL_DIR, likeness};
use crate::setup_manager::CarSetup;
use crate::setup_words::{SettingWords, SetupWords};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Real ones are seven kilobytes and two hundred lines.
const FILE_CAP: u64 = 256 << 10;
const LINES_CAP: usize = 2_000;
const TEXT_CAP: usize = 400;
const FILES_CAP: usize = 1_000;

/// The setups folder of a game installed under this name.
pub fn root_of(install_dir: &str) -> Option<PathBuf> {
    crate::steam::install_dir(install_dir)
        .map(|install| install.join("UserData").join("player").join("Settings"))
}

/// rFactor 2's. The configured folder is Assetto Corsa's documents and says
/// nothing about this game.
pub fn setups_root(_configured_docs: Option<&Path>) -> Option<PathBuf> {
    root_of(INSTALL_DIR)
}

pub fn scan_folders(car: &str, track: &str, _configured_docs: &Path) -> Vec<CarSetup> {
    root_of(INSTALL_DIR)
        .map(|root| scan(&root, car, track))
        .unwrap_or_default()
}

/// Every setup under `root`, the likeliest first.
///
/// **All circuits and all cars**, because neither name in a file is the one the
/// game publishes while driving: the folder is `Spa` and the track is `Circuit
/// de Spa-Francorchamps`. The names decide the order and nothing is left out
/// for them — a list that hid a driver's setup over a spelling would say they
/// have none.
pub fn scan(root: &Path, car: &str, track: &str) -> Vec<CarSetup> {
    let named = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    // The file type a folder lists is not followed through a link.
    let inside = |folder: &Path, wanted: fn(&std::fs::FileType) -> bool| {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| wanted(&kind)))
            .map(|entry| entry.path())
            .collect();
        paths.sort();
        paths
    };

    let mut circuits = inside(root, |kind| kind.is_dir());
    circuits.sort_by_key(|folder| std::cmp::Reverse(likeness(&named(folder), track)));

    let mut found = Vec::new();
    for circuit in circuits {
        let source = named(&circuit);
        let near = likeness(&source, track);
        for path in inside(&circuit, |kind| kind.is_file()) {
            if found.len() >= FILES_CAP {
                break;
            }
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("svm"))
                && let Some(words) = read(&path)
            {
                let its_car = likeness(&words.car, car);
                let setup = CarSetup {
                    name: path
                        .file_stem()
                        .map(|stem| stem.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    path,
                    source: source.clone(),
                    author: "Local".to_string(),
                    car_id: words.car.clone(),
                    ..setup_of(words)
                };
                found.push((near, its_car, setup));
            }
        }
    }
    found.sort_by_key(|(near, its_car, _)| std::cmp::Reverse((*near, *its_car)));
    found.into_iter().map(|(_, _, setup)| setup).collect()
}

/// `None` for a file that cannot be read, is far too long, or has no setting.
fn read(path: &Path) -> Option<SetupWords> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(FILE_CAP + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > FILE_CAP {
        return None;
    }
    Some(parse(&text_of(&bytes))).filter(|words| !words.settings.is_empty())
}

/// The text, whichever way it was saved: with a mark at the front, UTF-8, or
/// one byte a letter, which is what a Windows program writes on its own.
///
/// The last is read as Western European. A Russian driver's notes would come
/// out as the wrong letters and every setting still right.
fn text_of(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], order: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| order(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_string(),
            Err(_) => bytes.iter().map(|&byte| char::from(byte)).collect(),
        },
    }
}

/// Short enough to draw, and with nothing in it a terminal would obey.
fn plain(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(TEXT_CAP)
        .collect()
}

fn unquoted(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('"')
        .map_or(text, |rest| rest.strip_suffix('"').unwrap_or(rest))
}

pub fn parse(text: &str) -> SetupWords {
    let mut words = SetupWords::default();
    let mut section = String::new();
    for raw in text.lines().take(LINES_CAP) {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = plain(name);
            continue;
        }
        if section.is_empty() {
            match line.strip_prefix("VehicleClassSetting=") {
                Some(car) => words.car = plain(unquoted(car)),
                None => words.other.push(plain(line)),
            }
            continue;
        }
        match setting(&section, line) {
            Some(setting) => words.settings.push(setting),
            None => words.other.push(plain(line)),
        }
    }
    words
}

fn setting(section: &str, line: &str) -> Option<SettingWords> {
    let (at_default, line) = match line.strip_prefix("//") {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    // Text in quotes may have anything in it, two slashes included.
    let parts = (!value.trim_start().starts_with('"'))
        .then(|| value.split_once("//"))
        .flatten()
        .and_then(|(index, said)| Some((index.trim().parse().ok()?, said)));
    let (index, said) = match parts {
        Some((index, said)) => (Some(index), said),
        // `//Key=5` is a remark; only a line with its text is a default.
        None if at_default => return None,
        None => (None, unquoted(value)),
    };
    Some(SettingWords {
        section: section.to_string(),
        key: key.to_string(),
        index,
        words: plain(said),
        at_default,
    })
}

/// The figure in front of one of these units, and `None` for any other text:
/// `N/A` is not a zero and `P4` is not four of anything.
fn figure(words: &str, unit: &str) -> Option<f32> {
    let end = words
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
        .unwrap_or(words.len());
    let (number, rest) = words.split_at(end);
    let its_unit = rest.trim_start().split([' ', '(']).next()?;
    let value: f32 = number.parse().ok()?;
    (its_unit.eq_ignore_ascii_case(unit) && value.is_finite() && value.abs() < 100_000.0)
        .then_some(value)
}

/// The front's share out of `52.0:48.0`.
fn front_share(words: &str) -> Option<f32> {
    let (front, rear) = words.split_once(':')?;
    let (front, rear): (f32, f32) = (front.trim().parse().ok()?, rear.trim().parse().ok()?);
    ((front + rear - 100.0).abs() < 0.2 && (0.0..=100.0).contains(&front)).then_some(front)
}

/// The settings that mean the same thing in every car, under the names a
/// comparison of Assetto Corsa's uses and in its units.
pub fn certain(words: &SetupWords) -> Vec<(&'static str, f32)> {
    const CORNERS: [(&str, &str, &str); 4] = [
        ("FRONTLEFT", "Camber FL", "Pressure FL"),
        ("FRONTRIGHT", "Camber FR", "Pressure FR"),
        ("REARLEFT", "Camber RL", "Pressure RL"),
        ("REARRIGHT", "Camber RR", "Pressure RR"),
    ];
    const PSI_PER_KPA: f32 = 0.145_037_74;

    let said = |section: &str, key: &str| words.get(section, key).map(|line| line.words.as_str());
    let mut known = Vec::new();
    let mut note = |name, value: Option<f32>| known.extend(value.map(|value| (name, value)));

    note(
        "Fuel (L)",
        said("GENERAL", "FuelSetting").and_then(|w| figure(w, "L")),
    );
    note(
        "Brake Bias (%)",
        said("CONTROLS", "RearBrakeSetting").and_then(front_share),
    );
    for (section, camber, pressure) in CORNERS {
        note(
            camber,
            said(section, "CamberSetting").and_then(|w| figure(w, "deg")),
        );
        note(
            pressure,
            said(section, "PressureSetting").and_then(|w| {
                figure(w, "kPa")
                    .map(|kpa| kpa * PSI_PER_KPA)
                    .or_else(|| figure(w, "psi"))
            }),
        );
    }
    known
}

fn setup_of(words: SetupWords) -> CarSetup {
    let mut setup = CarSetup {
        notes: words
            .get("GENERAL", "Notes")
            .map(|line| line.words.clone())
            .unwrap_or_default(),
        ..CarSetup::default()
    };
    // Whole numbers, because that is what the shape holds; the comparison goes
    // by `figures` and the screen by the words.
    let figures = certain(&words);
    for (name, value) in &figures {
        let (whole, tenths) = (value.max(0.0).round() as u32, (value * 10.0).round() as i32);
        match *name {
            "Fuel (L)" => setup.fuel = whole,
            "Brake Bias (%)" => setup.brake_bias = whole,
            "Camber FL" => setup.camber_lf = tenths,
            "Camber FR" => setup.camber_rf = tenths,
            "Camber RL" => setup.camber_lr = tenths,
            "Camber RR" => setup.camber_rr = tenths,
            "Pressure FL" => setup.pressure_lf = whole,
            "Pressure FR" => setup.pressure_rf = whole,
            "Pressure RL" => setup.pressure_lr = whole,
            "Pressure RR" => setup.pressure_rr = whole,
            _ => {}
        }
    }
    setup.figures = figures;
    setup.words = Some(Arc::new(words));
    setup
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped like the published ones and cut down; the values are made up.
    const RF2: &str = "VehicleClassSetting=\"C6_2009\"\r\n\
        UpgradeSetting=(1737069,0)\r\n\
        //VEH=GAMEDATA\\VEHICLES\\C6.VEH\r\n\
        //Note: settings commented out if using the default\r\n\
        \r\n\
        [GENERAL]\r\n\
        Notes=\"Race // 19,000 rpm = safe\"\r\n\
        Symmetric=1\r\n\
        //FuelSetting=54//60L (8laps)\r\n\
        Pitstop1Setting=46//N/A\r\n\
        [CONTROLS]\r\n\
        RearBrakeSetting=90//52.0:48.0\r\n\
        SomethingNewSetting=3//Never seen (odd)\r\n\
        //a remark\r\n\
        [FRONTLEFT]\r\n\
        CamberSetting=20//-3.5 deg\r\n\
        PressureSetting=28//138 kPa\r\n\
        SpringSetting=3//4\r\n\
        [REARRIGHT]\r\n\
        CamberSetting=40//0.00 deg\r\n\
        PressureSetting=1//N/A\r\n\
        [BASIC]\r\n\
        Downforce=0.500000\r\n";

    #[test]
    fn a_file_is_read_whole() {
        let words = parse(RF2);
        assert_eq!(words.car, "C6_2009");
        let line = |section, key| words.get(section, key).expect("read");
        assert_eq!(line("GENERAL", "Notes").words, "Race // 19,000 rpm = safe");
        assert_eq!(line("CONTROLS", "RearBrakeSetting").index, Some(90));
        // Unknown to this program, and kept.
        assert_eq!(
            line("CONTROLS", "SomethingNewSetting").words,
            "Never seen (odd)"
        );
        // Commented out is the default, with its value.
        let fuel = line("GENERAL", "FuelSetting");
        assert!(fuel.at_default && fuel.words == "60L (8laps)" && fuel.index == Some(54));
        assert!(!line("FRONTLEFT", "CamberSetting").at_default);
        assert_eq!(line("BASIC", "Downforce").words, "0.500000");
        assert!(!line("GENERAL", "Pitstop1Setting").applies());
        assert_eq!(
            words.other,
            [
                "UpgradeSetting=(1737069,0)",
                "//VEH=GAMEDATA\\VEHICLES\\C6.VEH",
                "//Note: settings commented out if using the default",
                "//a remark",
            ]
        );
        assert_eq!(
            parse(&RF2.replace("\r\n", "\n")),
            words,
            "either line ending is the same setup"
        );
    }

    #[test]
    fn only_what_is_certain_becomes_a_number() {
        let setup = setup_of(parse(RF2));
        assert_eq!((setup.fuel, setup.brake_bias), (60, 52));
        assert_eq!((setup.camber_lf, setup.pressure_lf), (-35, 20));
        assert_eq!(setup.notes, "Race // 19,000 rpm = safe");
        let names: Vec<_> = setup.figures.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            [
                "Fuel (L)",
                "Brake Bias (%)",
                "Camber FL",
                "Pressure FL",
                "Camber RR"
            ],
            "a spring that says 4 is not 4 of anything, and N/A is not a zero"
        );
        // Le Mans Ultimate's fuel is a ratio, and not a litre.
        let lmu = parse("[GENERAL]\nFuelSetting=83//0.84\nFuelCapacitySetting=0//42.0L (11 laps)");
        assert!(certain(&lmu).is_empty());

        for text in [
            "",
            "-",
            "deg",
            "1e9 deg",
            "999999999 deg",
            "2 degrees",
            "--2 deg",
        ] {
            assert_eq!(figure(text, "deg"), None, "{text:?}");
        }
        for text in ["", ":", "50:", "90:90", "NaN:NaN", "-5:105", "1:2:97"] {
            assert_eq!(front_share(text), None, "{text:?}");
        }
    }

    /// Two setups through the comparison every front end already draws: what
    /// both state, and nothing about what one of them does not.
    #[test]
    fn the_old_comparison_works_and_invents_nothing() {
        let mine = setup_of(parse(RF2));
        let theirs = setup_of(parse(
            &RF2.replace("-3.5 deg", "-3.0 deg")
                .replace("//FuelSetting=54//60L (8laps)\r\n", ""),
        ));
        let diffs = mine.generate_diff(&theirs);
        assert_eq!(diffs.len(), 1, "{diffs:?}");
        assert_eq!(diffs[0].name, "Camber FL");
        assert!((diffs[0].diff + 0.5).abs() < 0.001);
        assert!(CarSetup::default().generate_diff(&mine).is_empty());

        // Never claimed to be the one in the car, however well it fits.
        assert_eq!(mine.match_score(60.0, 0.52, &[5.0; 4]), 0);
    }

    #[test]
    fn a_letter_is_read_whichever_way_it_was_saved() {
        let text = "[GENERAL]\r\nNotes=\"Nürburg\"\r\n";
        let utf16 = |order: fn(u16) -> [u8; 2], mark: [u8; 2]| {
            let mut bytes = mark.to_vec();
            bytes.extend(text.encode_utf16().flat_map(order));
            bytes
        };
        let one_byte: Vec<u8> = text.chars().map(|c| c as u32 as u8).collect();
        let mut marked = vec![0xEF, 0xBB, 0xBF];
        marked.extend(text.as_bytes());
        for bytes in [
            text.as_bytes().to_vec(),
            marked,
            one_byte,
            utf16(u16::to_le_bytes, [0xFF, 0xFE]),
            utf16(u16::to_be_bytes, [0xFE, 0xFF]),
        ] {
            let words = parse(&text_of(&bytes));
            assert_eq!(
                words.get("GENERAL", "Notes").map(|l| l.words.as_str()),
                Some("Nürburg"),
                "{bytes:?}"
            );
        }
    }

    /// Cut anywhere, with anything in it: no panic, and nothing endless.
    #[test]
    fn a_broken_file_is_a_short_one() {
        let bytes = RF2.as_bytes();
        for end in 0..bytes.len() {
            parse(&text_of(&bytes[..end]));
            let mut spoiled = bytes.to_vec();
            spoiled[end] = 0xFF;
            setup_of(parse(&text_of(&spoiled)));
        }
        let long = format!("[A]\nB=1//{}\n", "x".repeat(100_000));
        assert_eq!(parse(&long).settings[0].words.len(), TEXT_CAP);
        let many = format!("[A]\n{}", "B=1//2\n".repeat(50_000));
        assert!(parse(&many).settings.len() < LINES_CAP);
        assert!(
            !parse("[A]\nB=1//\u{1b}[2J").settings[0]
                .words
                .contains('\u{1b}')
        );
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("acpe-svm-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            Self(root)
        }

        fn save(&self, at: &str, text: &str) {
            let path = self.0.join(at);
            std::fs::create_dir_all(path.parent().expect("in a folder")).expect("a fixture");
            std::fs::write(path, text).expect("a fixture");
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_circuit_being_driven_comes_first_and_none_is_left_out() {
        let folder = Folder::new("scan");
        folder.save("Settings/Fuji/fast.svm", RF2);
        folder.save(
            "Settings/Spa/another.svm",
            &RF2.replace("C6_2009", "Oreca_07"),
        );
        folder.save("Settings/Spa/quali.SVM", RF2);
        folder.save("Settings/Spa/notes.txt", RF2);
        folder.save("Settings/Spa/empty.svm", "");
        folder.save("Settings/Spa/huge.svm", &RF2.repeat(1_000));
        folder.save("Settings/loose.svm", RF2);
        folder.save("outside.svm", RF2);
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            folder.0.join("outside.svm"),
            folder.0.join("Settings/Spa/link.svm"),
        )
        .expect("a fixture");

        let root = folder.0.join("Settings");
        let found: Vec<_> = scan(&root, "Oreca #22", "Circuit de Spa-Francorchamps")
            .into_iter()
            .map(|setup| (setup.source, setup.name, setup.car_id))
            .collect();
        let entry = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(
            found,
            [
                entry("Spa", "another", "Oreca_07"),
                entry("Spa", "quali", "C6_2009"),
                entry("Fuji", "fast", "C6_2009"),
            ]
        );
        assert_eq!(scan(&root, "", "").len(), 3, "before anything is known");
        assert!(scan(&root.join("nowhere"), "c", "t").is_empty());
    }
}
