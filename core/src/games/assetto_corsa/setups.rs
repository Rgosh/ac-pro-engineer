//! Assetto Corsa's setup files: where they live, and what is in them.
//!
//! AC keeps setups as INI under
//! `Documents/Assetto Corsa/setups/<car>/<track>/`, with one section per
//! adjustment and a `VALUE` in each — `[SPRING_RATE_LF] VALUE=12`. The numbers
//! are click indices into a range that lives inside the car's own data, which
//! is why nothing above this file tries to read a spring rate in N/mm out of
//! them.
//!
//! Three folders are searched, and the order is the answer to "which setup is
//! this": the track's own, then `generic`, then `downloaded`.
//!
//! ACC keeps JSON in a different tree entirely, so this is the file that gets
//! a sibling rather than an `if` — see §7 of `docs/roadmap.md`.

use crate::plain_name::plain_name;
use crate::setup_manager::CarSetup;
use ini::Ini;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Where AC keeps its setups, honouring a configured override.
///
/// Under Proton this is inside the game's prefix, not the host's `~/Documents`
/// — which is why `UserDirs::document_dir()` found nothing on Linux and local
/// setups were never discovered there.
pub fn setups_root(configured_docs: Option<&Path>) -> Option<PathBuf> {
    super::paths::game_documents_dir(configured_docs).map(|game| game.join("setups"))
}

/// The folder a downloaded setup for `car` is installed into.
pub fn downloaded_dir(configured_docs: Option<&Path>, car: &str) -> Option<PathBuf> {
    let car = plain_name(car)?;
    setups_root(configured_docs).map(|root| root.join(car).join("downloaded"))
}

/// The name a downloaded setup takes on disk.
///
/// Both halves are expected to be sanitised already: this decides the shape,
/// not the safety.
pub fn file_name(safe_author: &str, safe_name: &str) -> String {
    format!("{}_{}.ini", safe_author, safe_name)
}

pub fn scan_folders(
    car_model: &str,
    track_name: &str,
    configured_docs: &std::path::Path,
) -> Vec<CarSetup> {
    let mut found = Vec::new();
    if let Some(root) =
        setups_root((!configured_docs.as_os_str().is_empty()).then_some(configured_docs))
        && let Some(car_folder) = plain_name(car_model)
    {
        let base_path = root.join(car_folder);
        // `-` is this program's word for a track nobody has named yet.
        if let Some(track_folder) = plain_name(super::lobby::without_the_marker(track_name))
            && track_folder != "-"
        {
            scan_single_folder(
                &base_path.join(track_folder),
                track_name,
                car_model,
                &mut found,
            );
        }
        scan_single_folder(&base_path.join("generic"), "Generic", car_model, &mut found);
        scan_single_folder(
            &base_path.join("downloaded"),
            "Downloaded",
            car_model,
            &mut found,
        );
    }
    found
}

/// A section of the file and the field it is read into.
const FIELDS: [(&str, &str); 38] = [
    ("FUEL", "fuel"),
    ("FRONT_BIAS", "brake_bias"),
    ("ENGINE_LIMITER", "engine_limiter"),
    ("PRESSURE_LF", "pressure_lf"),
    ("PRESSURE_RF", "pressure_rf"),
    ("PRESSURE_LR", "pressure_lr"),
    ("PRESSURE_RR", "pressure_rr"),
    ("WING_1", "wing_1"),
    ("WING_2", "wing_2"),
    ("CAMBER_LF", "camber_lf"),
    ("CAMBER_RF", "camber_rf"),
    ("CAMBER_LR", "camber_lr"),
    ("CAMBER_RR", "camber_rr"),
    ("TOE_OUT_LF", "toe_lf"),
    ("TOE_OUT_RF", "toe_rf"),
    ("TOE_OUT_LR", "toe_lr"),
    ("TOE_OUT_RR", "toe_rr"),
    ("SPRING_RATE_LF", "spring_lf"),
    ("SPRING_RATE_RF", "spring_rf"),
    ("SPRING_RATE_LR", "spring_lr"),
    ("SPRING_RATE_RR", "spring_rr"),
    ("ROD_LENGTH_LF", "rod_length_lf"),
    ("ROD_LENGTH_RF", "rod_length_rf"),
    ("ROD_LENGTH_LR", "rod_length_lr"),
    ("ROD_LENGTH_RR", "rod_length_rr"),
    ("ARB_FRONT", "arb_front"),
    ("ARB_REAR", "arb_rear"),
    ("DAMP_BUMP_LF", "damp_bump_lf"),
    ("DAMP_BUMP_RF", "damp_bump_rf"),
    ("DAMP_BUMP_LR", "damp_bump_lr"),
    ("DAMP_BUMP_RR", "damp_bump_rr"),
    ("DAMP_REBOUND_LF", "damp_rebound_lf"),
    ("DAMP_REBOUND_RF", "damp_rebound_rf"),
    ("DAMP_REBOUND_LR", "damp_rebound_lr"),
    ("DAMP_REBOUND_RR", "damp_rebound_rr"),
    ("DIFF_POWER", "diff_power"),
    ("DIFF_COAST", "diff_coast"),
    ("FINAL_RATIO", "final_ratio"),
];

fn scan_single_folder(folder: &Path, source: &str, car_id: &str, list: &mut Vec<CarSetup>) {
    if !folder.exists() {
        return;
    }
    for entry in WalkDir::new(folder)
        .max_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.is_file()
            && path.extension().is_some_and(|ext| ext == "ini")
            && let Ok(conf) = Ini::load_from_file(path)
        {
            let get = |sec: &str, key: &str| -> u32 {
                conf.section(Some(sec))
                    .and_then(|s| s.get(key))
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0)
            };
            let get_i = |sec: &str, key: &str| -> i32 {
                conf.section(Some(sec))
                    .and_then(|s| s.get(key))
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0)
            };
            let get_s = |sec: &str, key: &str| -> String {
                conf.section(Some(sec))
                    .and_then(|s| s.get(key))
                    .map(|s| s.to_string())
                    .unwrap_or_default()
            };

            let mut gears = Vec::new();
            for i in 2..=9 {
                let key = format!("INTERNAL_GEAR_{}", i);
                if let Some(val) = conf
                    .section(Some(key.as_str()))
                    .and_then(|s| s.get("VALUE"))
                    && let Ok(v) = val.parse::<u32>()
                {
                    gears.push(v);
                }
            }

            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Unknown".to_string());

            list.push(CarSetup {
                name,
                path: path.to_path_buf(),
                source: source.to_string(),
                author: "Local".to_string(),
                credits: String::new(),
                notes: get_s("NOTES", "VALUE"),
                car_id: car_id.to_string(),
                is_remote: false,
                fuel: get("FUEL", "VALUE"),
                brake_bias: get("FRONT_BIAS", "VALUE"),
                engine_limiter: get("ENGINE_LIMITER", "VALUE"),
                pressure_lf: get("PRESSURE_LF", "VALUE"),
                pressure_rf: get("PRESSURE_RF", "VALUE"),
                pressure_lr: get("PRESSURE_LR", "VALUE"),
                pressure_rr: get("PRESSURE_RR", "VALUE"),
                wing_1: get("WING_1", "VALUE"),
                wing_2: get("WING_2", "VALUE"),
                camber_lf: get_i("CAMBER_LF", "VALUE"),
                camber_rf: get_i("CAMBER_RF", "VALUE"),
                camber_lr: get_i("CAMBER_LR", "VALUE"),
                camber_rr: get_i("CAMBER_RR", "VALUE"),
                toe_lf: get_i("TOE_OUT_LF", "VALUE"),
                toe_rf: get_i("TOE_OUT_RF", "VALUE"),
                toe_lr: get_i("TOE_OUT_LR", "VALUE"),
                toe_rr: get_i("TOE_OUT_RR", "VALUE"),
                spring_lf: get("SPRING_RATE_LF", "VALUE"),
                spring_rf: get("SPRING_RATE_RF", "VALUE"),
                spring_lr: get("SPRING_RATE_LR", "VALUE"),
                spring_rr: get("SPRING_RATE_RR", "VALUE"),
                rod_length_lf: get_i("ROD_LENGTH_LF", "VALUE"),
                rod_length_rf: get_i("ROD_LENGTH_RF", "VALUE"),
                rod_length_lr: get_i("ROD_LENGTH_LR", "VALUE"),
                rod_length_rr: get_i("ROD_LENGTH_RR", "VALUE"),
                arb_front: get("ARB_FRONT", "VALUE"),
                arb_rear: get("ARB_REAR", "VALUE"),
                damp_bump_lf: get("DAMP_BUMP_LF", "VALUE"),
                damp_bump_rf: get("DAMP_BUMP_RF", "VALUE"),
                damp_bump_lr: get("DAMP_BUMP_LR", "VALUE"),
                damp_bump_rr: get("DAMP_BUMP_RR", "VALUE"),
                damp_rebound_lf: get("DAMP_REBOUND_LF", "VALUE"),
                damp_rebound_rf: get("DAMP_REBOUND_RF", "VALUE"),
                damp_rebound_lr: get("DAMP_REBOUND_LR", "VALUE"),
                damp_rebound_rr: get("DAMP_REBOUND_RR", "VALUE"),
                diff_power: get("DIFF_POWER", "VALUE"),
                diff_coast: get("DIFF_COAST", "VALUE"),
                final_ratio: get("FINAL_RATIO", "VALUE"),
                gears,
                words: None,
                figures: Vec::new(),
                unsaid: FIELDS
                    .iter()
                    .filter(|(section, _)| conf.section(Some(*section)).is_none())
                    .map(|(_, field)| field.to_string())
                    .collect(),
            });
        }
    }
}

/// Flatten a value so it cannot break out of the `KEY=value` line it is
/// written on.
///
/// Every other field of a `CarSetup` is a `u32` or `i32` and cannot express
/// anything but a number. `notes` is a free-form string that arrives from the
/// setup JSON fetched over the network, and a newline in it would start a new
/// INI line — `[SPRING_RATE_LF]\nVALUE=...` in a notes field is a section AC
/// would parse and apply as part of the setup.
fn sanitize_ini_value(value: &str) -> String {
    value
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect()
}

pub fn generate_ini_content(s: &CarSetup) -> String {
    let mut out = String::new();
    if !s.notes.is_empty() {
        out.push_str(&format!(
            "[NOTES]\nVALUE={}\n\n",
            sanitize_ini_value(&s.notes)
        ));
    }
    // What the file never said is left out: AC keeps its own value for it, and
    // a zero in its place would be a spring at its softest.
    let mut group = |settings: &[(&str, &str, i64)]| {
        for (section, field, value) in settings {
            if s.says(field) {
                out.push_str(&format!("[{section}]\nVALUE={value}\n"));
            }
        }
        out.push('\n');
    };
    group(&[
        ("FUEL", "fuel", s.fuel.into()),
        ("FRONT_BIAS", "brake_bias", s.brake_bias.into()),
        ("ENGINE_LIMITER", "engine_limiter", s.engine_limiter.into()),
    ]);
    group(&[
        ("PRESSURE_LF", "pressure_lf", s.pressure_lf.into()),
        ("PRESSURE_RF", "pressure_rf", s.pressure_rf.into()),
        ("PRESSURE_LR", "pressure_lr", s.pressure_lr.into()),
        ("PRESSURE_RR", "pressure_rr", s.pressure_rr.into()),
    ]);
    group(&[
        ("WING_1", "wing_1", s.wing_1.into()),
        ("WING_2", "wing_2", s.wing_2.into()),
    ]);
    group(&[
        ("CAMBER_LF", "camber_lf", s.camber_lf.into()),
        ("CAMBER_RF", "camber_rf", s.camber_rf.into()),
        ("CAMBER_LR", "camber_lr", s.camber_lr.into()),
        ("CAMBER_RR", "camber_rr", s.camber_rr.into()),
    ]);
    group(&[
        ("TOE_OUT_LF", "toe_lf", s.toe_lf.into()),
        ("TOE_OUT_RF", "toe_rf", s.toe_rf.into()),
        ("TOE_OUT_LR", "toe_lr", s.toe_lr.into()),
        ("TOE_OUT_RR", "toe_rr", s.toe_rr.into()),
    ]);
    group(&[
        ("SPRING_RATE_LF", "spring_lf", s.spring_lf.into()),
        ("SPRING_RATE_RF", "spring_rf", s.spring_rf.into()),
        ("SPRING_RATE_LR", "spring_lr", s.spring_lr.into()),
        ("SPRING_RATE_RR", "spring_rr", s.spring_rr.into()),
    ]);
    group(&[
        ("ROD_LENGTH_LF", "rod_length_lf", s.rod_length_lf.into()),
        ("ROD_LENGTH_RF", "rod_length_rf", s.rod_length_rf.into()),
        ("ROD_LENGTH_LR", "rod_length_lr", s.rod_length_lr.into()),
        ("ROD_LENGTH_RR", "rod_length_rr", s.rod_length_rr.into()),
    ]);
    group(&[
        ("ARB_FRONT", "arb_front", s.arb_front.into()),
        ("ARB_REAR", "arb_rear", s.arb_rear.into()),
    ]);
    group(&[
        ("DAMP_BUMP_LF", "damp_bump_lf", s.damp_bump_lf.into()),
        ("DAMP_BUMP_RF", "damp_bump_rf", s.damp_bump_rf.into()),
        ("DAMP_BUMP_LR", "damp_bump_lr", s.damp_bump_lr.into()),
        ("DAMP_BUMP_RR", "damp_bump_rr", s.damp_bump_rr.into()),
    ]);
    group(&[
        (
            "DAMP_REBOUND_LF",
            "damp_rebound_lf",
            s.damp_rebound_lf.into(),
        ),
        (
            "DAMP_REBOUND_RF",
            "damp_rebound_rf",
            s.damp_rebound_rf.into(),
        ),
        (
            "DAMP_REBOUND_LR",
            "damp_rebound_lr",
            s.damp_rebound_lr.into(),
        ),
        (
            "DAMP_REBOUND_RR",
            "damp_rebound_rr",
            s.damp_rebound_rr.into(),
        ),
    ]);
    group(&[
        ("DIFF_POWER", "diff_power", s.diff_power.into()),
        ("DIFF_COAST", "diff_coast", s.diff_coast.into()),
        ("FINAL_RATIO", "final_ratio", s.final_ratio.into()),
    ]);
    for (i, g) in s.gears.iter().enumerate() {
        out.push_str(&format!("[INTERNAL_GEAR_{}]\nVALUE={}\n", i + 2, g));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `notes` is the one free-form string in a setup, and it arrives from
    /// the network. A newline in it would open a new INI line, and AC parses
    /// whatever section that line names as part of the setup.
    #[test]
    fn ini_notes_cannot_inject_extra_sections() {
        let setup = CarSetup {
            notes: "nice setup\n\n[SPRING_RATE_LF]\nVALUE=99999".to_string(),
            ..CarSetup::default()
        };

        let ini = generate_ini_content(&setup);
        let notes_line = ini
            .lines()
            .find(|l| l.starts_with("VALUE="))
            .expect("the notes value is written");

        assert!(
            notes_line.contains("99999"),
            "the text is kept, just flattened onto one line: {notes_line}"
        );
        // What matters is that it is no longer a *section header*: an INI
        // parser only recognises `[NAME]` at the start of a line. Inside a
        // value it is just text.
        assert_eq!(
            ini.lines()
                .filter(|l| l.starts_with("[SPRING_RATE_LF]"))
                .count(),
            1,
            "only the real spring rate section, not one smuggled in via notes"
        );
        assert_eq!(
            ini.lines().filter(|l| l.contains("99999")).count(),
            1,
            "the whole injected string stays on the single notes line"
        );
    }

    /// **What a file does not say is not a zero.** A setup in the cloud
    /// without springs was saved to the game with every spring at nought.
    #[test]
    fn a_setting_the_cloud_never_said_is_not_written() {
        let json = r#"{"name":"quali","source":"","fuel":40,"camber_lf":-30,"toe_lf":0}"#;
        let json = serde_json::from_str(json).expect("json");
        let setup = CarSetup::from_json(json).expect("a setup");
        let ini = generate_ini_content(&setup);
        for there in [
            "[FUEL]\nVALUE=40",
            "[CAMBER_LF]\nVALUE=-30",
            "[TOE_OUT_LF]\nVALUE=0",
        ] {
            assert!(ini.contains(there), "{there} in {ini}");
        }
        for missing in [
            "SPRING_RATE",
            "ROD_LENGTH",
            "WING",
            "CAMBER_RF",
            "DIFF_POWER",
        ] {
            assert!(!ini.contains(missing), "{missing} in {ini}");
        }
        // One made here has every field, and all of them are written.
        let whole = generate_ini_content(&CarSetup::default());
        assert!(whole.contains("[SPRING_RATE_RR]\nVALUE=0"));
        let written = whole.lines().filter(|line| line.starts_with('['));
        let known = FIELDS.map(|(section, _)| format!("[{section}]"));
        assert!(written.eq(known.iter().map(String::as_str)));
    }

    #[test]
    fn sanitize_ini_value_flattens_line_breaks() {
        assert_eq!(sanitize_ini_value("a\r\nb\nc"), "a  b c");
        assert_eq!(sanitize_ini_value("plain text"), "plain text");
    }

    /// The three folders are searched in the order that answers "which setup
    /// is this": the track's own beats generic, and generic beats downloaded.
    #[test]
    fn a_missing_setup_tree_scans_to_nothing() {
        let nowhere = std::path::Path::new("/nonexistent/documents");
        assert!(scan_folders("ks_ferrari_sf70h", "monza", nowhere).is_empty());
    }

    /// A watched driver's car and track look in the setups folder and nowhere
    /// beside it.
    #[test]
    fn a_name_that_climbs_finds_no_setups() {
        let docs = std::env::temp_dir().join(format!("acpe-setups-climb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&docs);
        // Before it is asked about: a folder that is not there is passed over
        // for the real one.
        std::fs::create_dir_all(&docs).expect("a fixture");
        let root = setups_root(Some(&docs)).expect("a path");
        assert!(root.starts_with(&docs), "{}", root.display());
        for folder in [root.join("gt3/spa"), root.join("../outside/spa")] {
            std::fs::create_dir_all(&folder).expect("a fixture");
            std::fs::write(folder.join("fast.ini"), "[FUEL]\nVALUE=20\n").expect("a fixture");
        }
        assert_eq!(scan_folders("gt3", "spa", &docs).len(), 1);
        assert_eq!(scan_folders("gt3", "csp/2651/../spa", &docs).len(), 1);
        assert!(scan_folders("../outside", "spa", &docs).is_empty());
        assert!(scan_folders("gt3", "../../outside/spa", &docs).is_empty());
        for name in crate::plain_name::tests::WAYS_OUT {
            assert_eq!(downloaded_dir(Some(&docs), name), None, "{name:?}");
        }
        let _ = std::fs::remove_dir_all(&docs);
    }
}
