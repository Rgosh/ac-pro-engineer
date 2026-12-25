//! Reading what Assetto Corsa knows about the circuit that is loaded.
//!
//! **Every one of these files ships with the game and sits on the driver's own
//! disk.** Nothing is downloaded and nothing is bundled: a track this program
//! has never heard of, installed from a forum yesterday, carries the same files
//! in the same places, which is the whole reason to read them rather than to
//! keep a database. It also means none of Kunos's artwork is redistributed —
//! it is read from the copy the driver already owns.
//!
//! What is here, and how each was confirmed — by decoding the real files of a
//! real installation, not from memory:
//!
//! | File | What it gives |
//! |---|---|
//! | `map.png` | the rendered outline, exactly as the game draws it |
//! | `data/map.ini` | the offsets and scale that put world coordinates on it |
//! | `data/sections.ini` | the names the corners actually have, and their bounds |
//! | `data/drs_zones.ini` | where the wing may be opened |
//! | `ai/fast_lane.ai` | the line the AI drives, as x/y/z and metres |
//!
//! **What is deliberately not here: the width of the road.** `fast_lane.ai`
//! carries it, in a block after the line whose layout this has not confirmed —
//! and a guessed layout draws a road edge in the wrong place, which is worse
//! than drawing none. It stays out until it is decoded against real files the
//! same way the rest was.

use crate::plain_name::plain_name;
use crate::track::{Alignment, DrsZone, LinePoint, Section, TrackData};
use std::path::{Path, PathBuf};
use tracing::debug;

/// The header of an `.ai` line: version, how many points, and two fields the
/// game leaves at zero on every file checked.
const AI_HEADER_BYTES: usize = 16;
/// One point of the line: three coordinates, the distance along it, and an
/// index. Twenty bytes, confirmed against a 4 470-point file whose distances
/// rise smoothly from zero.
const AI_POINT_BYTES: usize = 20;
/// The only version seen in the wild. A different one is refused rather than
/// read as if it were this one.
const AI_VERSION: i32 = 7;

/// Everything the game holds about one track layout.
///
/// `track` is what the game reports as the track's name and `config` is the
/// layout within it, which is empty on a circuit with only one. Returns an
/// empty [`TrackData`] rather than an error when nothing is found: a track
/// with no files is a normal state, and it is the state every mod used to be
/// in before its author added them.
///
/// **Neither name is trusted.** On a watcher's machine both came out of a
/// datagram, so one that is not a folder's name is a track with no files.
pub fn read(install: &Path, track: &str, config: &str) -> TrackData {
    let Some(track) = plain_name(super::lobby::without_the_marker(track)) else {
        debug!("{track:?} is not the name of a track folder");
        return TrackData::default();
    };
    let root = install.join("content").join("tracks").join(track);
    if !root.is_dir() {
        debug!("no track folder at {}", root.display());
        return TrackData::default();
    }

    // A layout keeps its own `data` and `map.png` in a subfolder, and falls
    // back to the track's own when it has none of its own.
    let layout = plain_name(config).map(|config| root.join(config));
    let find = |relative: &str| -> Option<PathBuf> {
        layout
            .as_ref()
            .map(|dir| dir.join(relative))
            .filter(|path| path.is_file())
            .or_else(|| Some(root.join(relative)).filter(|path| path.is_file()))
    };

    TrackData {
        source: root.display().to_string(),
        outline: find("map.png"),
        alignment: find("data/map.ini").and_then(|path| alignment(&path)),
        sections: find("data/sections.ini")
            .map(|path| sections(&path))
            .unwrap_or_default(),
        drs: find("data/drs_zones.ini")
            .map(|path| drs(&path))
            .unwrap_or_default(),
        ai_line: find("ai/fast_lane.ai")
            .map(|path| ai_line(&path))
            .unwrap_or_default(),
    }
}

/// The layouts of a track that a car can be sent round: the folders in it that
/// carry a line of their own. Empty for a track that is one circuit.
///
/// Disk work, and the track's name is not trusted: see [`read`].
pub fn layouts(install: &Path, track: &str) -> Vec<String> {
    let Some(track) = plain_name(super::lobby::without_the_marker(track)) else {
        return Vec::new();
    };
    let root = install.join("content").join("tracks").join(track);
    let Ok(inside) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut found: Vec<String> = inside
        .flatten()
        .filter(|entry| entry.path().join("ai/fast_lane.ai").is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    found.sort();
    found
}

/// The simplest possible INI reader: sections and `KEY=VALUE`.
///
/// These files are written by the game's own tools and have no quoting, no
/// continuations and no comments beyond `;`. Pulling in an INI crate for four
/// files of this shape would be a dependency to audit for no gain.
fn ini(path: &Path) -> Vec<(String, Vec<(String, String)>)> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push((name.trim().to_string(), Vec::new()));
        } else if let Some((key, value)) = line.split_once('=')
            && let Some((_, entries)) = out.last_mut()
        {
            entries.push((key.trim().to_uppercase(), value.trim().to_string()));
        }
    }
    out
}

fn number(entries: &[(String, String)], key: &str) -> Option<f32> {
    entries
        .iter()
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| value.parse().ok())
}

fn alignment(path: &Path) -> Option<Alignment> {
    let file = ini(path);
    let (_, entries) = file.iter().find(|(name, _)| name == "PARAMETERS")?;
    Some(Alignment {
        width: number(entries, "WIDTH")?,
        height: number(entries, "HEIGHT")?,
        margin: number(entries, "MARGIN").unwrap_or(0.0),
        scale_factor: number(entries, "SCALE_FACTOR").unwrap_or(1.0),
        x_offset: number(entries, "X_OFFSET")?,
        z_offset: number(entries, "Z_OFFSET")?,
    })
}

fn sections(path: &Path) -> Vec<Section> {
    ini(path)
        .iter()
        .filter(|(name, _)| name.starts_with("SECTION"))
        .filter_map(|(_, entries)| {
            let name = entries
                .iter()
                .find(|(key, _)| key == "TEXT")
                .map(|(_, value)| value.clone())?;
            Some(Section {
                name,
                from: number(entries, "IN")?,
                to: number(entries, "OUT")?,
            })
        })
        .collect()
}

fn drs(path: &Path) -> Vec<DrsZone> {
    ini(path)
        .iter()
        .filter(|(name, _)| name.starts_with("ZONE"))
        .filter_map(|(_, entries)| {
            Some(DrsZone {
                detection: number(entries, "DETECTION")?,
                start: number(entries, "START")?,
                end: number(entries, "END")?,
            })
        })
        .collect()
}

/// The AI line, out of the front of `fast_lane.ai`.
///
/// Refuses anything whose header does not describe the file it is in — a
/// truncated download and a format that changed both land here, and reading
/// either as if it were a line produces a shape that is not the track.
fn ai_line(path: &Path) -> Vec<LinePoint> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    if bytes.len() < AI_HEADER_BYTES {
        return Vec::new();
    }
    let word =
        |at: usize| i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    if word(0) != AI_VERSION {
        debug!(
            "{} is version {}, not {AI_VERSION}",
            path.display(),
            word(0)
        );
        return Vec::new();
    }
    let count = word(4).max(0) as usize;
    if count == 0 || bytes.len() < AI_HEADER_BYTES + count * AI_POINT_BYTES {
        debug!(
            "{} claims {count} points and is too short for them",
            path.display()
        );
        return Vec::new();
    }

    let float =
        |at: usize| f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    (0..count)
        .map(|index| {
            let at = AI_HEADER_BYTES + index * AI_POINT_BYTES;
            LinePoint {
                x: float(at),
                y: float(at + 4),
                z: float(at + 8),
                metres: float(at + 12),
            }
        })
        .collect()
}

/// What the game calls a circuit, or the layout of one: `ui_track.json` stands
/// beside the picture of it, in a folder of its own for every layout.
pub fn read_circuit_name(install: &Path, circuit: &str, layout: &str) -> Option<String> {
    let ui = install
        .join("content")
        .join("tracks")
        .join(plain_name(circuit)?)
        .join("ui");
    let ui = match layout {
        "" => ui,
        layout => ui.join(plain_name(layout)?),
    };
    let raw = std::fs::read_to_string(ui.join("ui_track.json")).ok()?;
    // As careless about newlines inside a string as the cars' files are.
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let value: serde_json::Value = serde_json::from_str(&cleaned).ok()?;
    let name = value.get("name")?.as_str()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// What the game knows about one car.
///
/// `ui/ui_car.json` ships beside every car in the game, including any mod:
/// the name a person would use, the brand, the class the author filed it
/// under, the headline specifications, and the engine's torque and power
/// against revs.
///
/// **The file is not always valid JSON.** Several of the cars that ship with
/// the game have raw newlines inside string values, which no parser accepts —
/// so control characters are replaced before parsing rather than the car being
/// reported as absent. That is a real property of the data and not a shortcut.
pub fn read_car(install: &Path, car: &str) -> crate::track::CarData {
    let Some(car) = plain_name(car) else {
        return crate::track::CarData::default();
    };
    let root = install.join("content").join("cars").join(car);
    // The shape is read whether or not the metadata is: a car may ship a model
    // and no `ui_car.json`, and its outline is worth having on its own.
    crate::track::CarData {
        shape: kn5::car_shape(&root),
        ..read_car_card(install, car)
    }
}

/// [`read_car`] without the outline: `ui_car.json` alone.
///
/// **For anything that wants the words and the curves and not the model** —
/// a library panel opening on a car. The outline is the car's whole KN5
/// read, megabytes for a modern car; the card is one small file.
pub fn read_car_card(install: &Path, car: &str) -> crate::track::CarData {
    let Some(car) = plain_name(car) else {
        return crate::track::CarData::default();
    };
    let ui = install.join("content").join("cars").join(car).join("ui");
    let Ok(raw) = std::fs::read_to_string(ui.join("ui_car.json")) else {
        return crate::track::CarData::default();
    };
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() && c != '\n' { ' ' } else { c })
        .map(|c| if c == '\n' { ' ' } else { c })
        .collect();
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&cleaned) else {
        debug!("{} is not readable as JSON", ui.display());
        return crate::track::CarData::default();
    };

    let text = |key: &str| {
        value
            .get(key)
            .and_then(|found| found.as_str())
            .unwrap_or_default()
            .to_string()
    };
    // Both curves are arrays of two-element arrays of *strings*, which is how
    // the game writes them.
    let curve = |key: &str| -> Vec<(f32, f32)> {
        value
            .get(key)
            .and_then(|found| found.as_array())
            .map(|points| {
                points
                    .iter()
                    .filter_map(|pair| {
                        let pair = pair.as_array()?;
                        let read = |at: usize| -> Option<f32> {
                            let entry = pair.get(at)?;
                            entry
                                .as_str()
                                .and_then(|text| text.trim().parse().ok())
                                .or_else(|| entry.as_f64().map(|number| number as f32))
                        };
                        Some((read(0)?, read(1)?))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };

    crate::track::CarData {
        name: text("name"),
        brand: text("brand"),
        class: text("class"),
        tags: value
            .get("tags")
            .and_then(|found| found.as_array())
            .map(|tags| {
                tags.iter()
                    .filter_map(|tag| tag.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        specs: value
            .get("specs")
            .and_then(|found| found.as_object())
            .map(|specs| {
                specs
                    .iter()
                    .filter_map(|(key, entry)| {
                        // **Not every specification is a string.** The Z4 GT3
                        // writes its fuel range as a bare number, and reading
                        // only strings dropped it without a word — a
                        // specification silently missing is worse than an ugly
                        // one, because nobody goes looking for it.
                        let text = match entry {
                            serde_json::Value::String(text) => text.clone(),
                            serde_json::Value::Number(number) => number.to_string(),
                            serde_json::Value::Bool(flag) => flag.to_string(),
                            _ => return None,
                        };
                        Some((key.clone(), text))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        torque: curve("torqueCurve"),
        power: curve("powerCurve"),
        badge: Some(ui.join("badge.png")).filter(|path| path.is_file()),
        shape: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parser, against a file written here rather than against a real
    /// install — so it runs on a machine with no game on it.
    #[test]
    fn the_sections_of_a_track_are_read_with_their_names() {
        let dir = std::env::temp_dir().join("acpe-track-sections");
        let data = dir.join("content/tracks/spa/data");
        std::fs::create_dir_all(&data).expect("a temporary track folder");
        std::fs::write(
            data.join("sections.ini"),
            "[SECTION_0]\nIN=0.038\nOUT=0.068\nTEXT=La Source\n\n\
             [SECTION_1]\nIN=0.137\nOUT=0.154\nTEXT=Eau Rouge\n",
        )
        .expect("the file must be writable");

        let track = read(&dir, "spa", "");
        assert_eq!(track.sections.len(), 2);
        assert_eq!(track.name_at(0.05), Some("La Source"));
        assert_eq!(track.name_at(0.14), Some("Eau Rouge"));
        assert_eq!(track.name_at(0.5), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A layout is a folder with a line in it, and no other folder is.
    #[test]
    fn the_layouts_are_the_folders_a_car_can_drive() {
        let dir = std::env::temp_dir().join(format!("acpe-layouts-{}", std::process::id()));
        let track = dir.join("content/tracks/nordschleife");
        for folder in ["touristen/ai", "endurance/ai", "ui/endurance", "skins"] {
            std::fs::create_dir_all(track.join(folder)).expect("a temporary folder");
        }
        for layout in ["touristen", "endurance"] {
            let line = track.join(layout).join("ai/fast_lane.ai");
            std::fs::write(line, b"").expect("the file must be writable");
        }
        let found = [
            layouts(&dir, "nordschleife"),
            layouts(&dir, "../tracks/nordschleife"),
            layouts(&dir, "monza"),
        ];
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(found[0], ["endurance", "touristen"]);
        assert!(found[1].is_empty() && found[2].is_empty());
    }

    /// A track nobody has surveyed is a normal state and not an error.
    #[test]
    fn a_track_that_is_not_installed_reads_as_nothing() {
        let nothing = read(Path::new("/nonexistent"), "no_such_track", "");
        assert!(nothing.is_empty());
    }

    /// An `.ai` file whose header does not match its length is refused rather
    /// than read as a shape that is not the track.
    #[test]
    fn a_truncated_line_is_refused() {
        let dir = std::env::temp_dir().join("acpe-track-ai");
        let ai = dir.join("content/tracks/spa/ai");
        std::fs::create_dir_all(&ai).expect("a temporary track folder");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&7i32.to_le_bytes());
        bytes.extend_from_slice(&4_470i32.to_le_bytes());
        bytes.extend_from_slice(&0i32.to_le_bytes());
        bytes.extend_from_slice(&0i32.to_le_bytes());
        // and then nothing, where four thousand points should be
        std::fs::write(ai.join("fast_lane.ai"), &bytes).expect("the file must be writable");

        assert!(read(&dir, "spa", "").ai_line.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// **The file is not always valid JSON**, and several cars that ship with
    /// the game are the reason: raw newlines inside a string value, which no
    /// parser accepts. Reporting those cars as absent would be wrong, so the
    /// control characters are replaced — and this is the test that says so.
    #[test]
    fn a_car_whose_description_has_a_raw_newline_is_still_read() {
        let dir = std::env::temp_dir().join("acpe-car-newline");
        let ui = dir.join("content/cars/ks_test/ui");
        std::fs::create_dir_all(&ui).expect("a temporary car folder");
        std::fs::write(
            ui.join("ui_car.json"),
            "{\"name\": \"Test Car\", \"brand\": \"Brand\",\n \
             \"description\": \"one\nline break inside a string\",\n \
             \"specs\": {\"bhp\": \"130bhp\", \"range\": 182},\n \
             \"torqueCurve\": [[\"0\", \"50\"], [\"5000\", \"152\"]],\n \
             \"powerCurve\": [[\"0\", \"0\"], [\"5000\", \"130\"]]}",
        )
        .expect("the file must be writable");

        let car = read_car(&dir, "ks_test");
        assert_eq!(car.name, "Test Car");
        // Both shapes a specification comes in: the Z4 GT3 writes its range
        // as a bare number and every other field as a string.
        assert_eq!(
            car.specs,
            vec![
                ("bhp".to_string(), "130bhp".to_string()),
                ("range".to_string(), "182".to_string()),
            ]
        );
        assert_eq!(car.torque_peak(), Some((5_000.0, 152.0)));
        assert_eq!(car.power_peak(), Some((5_000.0, 130.0)));
        assert_eq!(car.power_curve(), [(0.0, 0.0), (5_000.0, 130.0)]);
        // A car that ships only its torque: 152 Nm at five thousand is 107 bhp.
        let only_torque = crate::track::CarData {
            power: Vec::new(),
            ..car
        };
        let worked_out = only_torque.power_curve();
        assert_eq!(worked_out.len(), 2);
        assert!((worked_out[1].1 - 106.7).abs() < 0.1, "{worked_out:?}");
        assert!(crate::track::CarData::default().power_curve().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A car with no `ui` folder is a normal state — a mod may ship none.
    #[test]
    fn a_circuit_is_called_what_the_game_calls_it() {
        let install = std::env::temp_dir().join(format!("ac-circuit-name-{}", std::process::id()));
        let ui = install.join("content/tracks/ks_nordschleife/ui/endurance");
        std::fs::create_dir_all(&ui).expect("a scratch folder");
        std::fs::write(
            ui.join("ui_track.json"),
            "{\"name\": \"N\u{fc}rburgring 24h\", \"description\": \"long\nand green\"}",
        )
        .expect("written");
        let name = |circuit, layout| read_circuit_name(&install, circuit, layout);
        assert_eq!(
            name("ks_nordschleife", "endurance").as_deref(),
            Some("N\u{fc}rburgring 24h")
        );
        assert_eq!(name("ks_nordschleife", ""), None);
        assert_eq!(name("ks_nordschleife", "../endurance"), None);
        assert_eq!(name("..", ""), None);
        let _ = std::fs::remove_dir_all(&install);
    }

    #[test]
    fn a_car_with_no_metadata_reads_as_nothing() {
        assert!(read_car(Path::new("/nonexistent"), "nobody").is_empty());
    }

    /// **A name off the network opens nothing outside the install.** The
    /// folder outside holds real files, so a name that got there would show.
    #[test]
    fn a_name_that_climbs_out_of_the_install_reads_nothing() {
        let dir = std::env::temp_dir().join(format!("acpe-track-climb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let install = dir.join("game");
        for at in [
            "game/content/tracks/spa",
            "game/content/cars/gt3",
            "outside",
        ] {
            for (file, said) in [
                ("data/sections.ini", "[SECTION_0]\nIN=0\nOUT=1\nTEXT=Here\n"),
                (
                    "gp/data/sections.ini",
                    "[SECTION_0]\nIN=0\nOUT=1\nTEXT=GP\n",
                ),
                ("ui/ui_car.json", "{\"name\": \"Car\"}"),
            ] {
                let file = dir.join(at).join(file);
                std::fs::create_dir_all(file.parent().expect("a folder")).expect("a fixture");
                std::fs::write(file, said).expect("a fixture");
            }
        }
        let outside = dir.join("outside").display().to_string();

        for name in [outside.as_str(), "../../../outside", "../cars/gt3", "."] {
            assert!(
                read(&install, name, "").is_empty(),
                "{name} was read as a track"
            );
            assert!(
                read_car(&install, name).is_empty(),
                "{name} was read as a car"
            );
            assert!(read_car_card(&install, name).is_empty());
        }
        // A layout falls back to the track's own files, as an unknown one does.
        for layout in [outside.as_str(), "../../../../outside/gp", "../spa/gp"] {
            assert_eq!(read(&install, "spa", layout).name_at(0.5), Some("Here"));
        }

        assert_eq!(read(&install, "spa", "gp").name_at(0.5), Some("GP"));
        // What a server that needs the patch calls the same circuit.
        assert_eq!(
            read(&install, "csp/2651/../H/../spa", "gp").name_at(0.5),
            Some("GP")
        );
        assert_eq!(read_car(&install, "gt3").name, "Car");
        std::fs::remove_dir_all(&dir).ok();
    }
}
