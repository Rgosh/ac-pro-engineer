//! What RaceRoom's numbers are called.
//!
//! The page names a car and its class by number alone. The names are in a file
//! the game carries, `r3e-data.json`, which its makers point to for exactly
//! this. It is read from the driver's own copy of the game and not shipped
//! here: it changes with every car they add.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What Steam calls the game's folder.
pub const INSTALL_DIR: &str = "raceroom racing experience";

/// Many times what the file is.
const MOST_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Default, PartialEq)]
pub struct Names {
    cars: HashMap<i32, String>,
    classes: HashMap<i32, String>,
}

impl Names {
    /// Out of the copy of the game on this machine; none where there is none.
    pub fn of_this_machine() -> Self {
        crate::steam::install_dir(INSTALL_DIR)
            .and_then(|game| Self::read(&file_in(&game)))
            .unwrap_or_default()
    }

    fn read(file: &Path) -> Option<Self> {
        if std::fs::metadata(file).ok()?.len() > MOST_BYTES {
            return None;
        }
        Self::parse(&std::fs::read_to_string(file).ok()?)
    }

    fn parse(text: &str) -> Option<Self> {
        // The file begins with a byte-order mark in some of their releases.
        let whole: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        let table = |key: &str| -> HashMap<i32, String> {
            whole[key]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(id, one)| {
                    let name = one["Name"].as_str()?.trim();
                    (!name.is_empty()).then(|| Some((id.parse().ok()?, name.to_string())))?
                })
                .collect()
        };
        let (mut cars, classes) = (table("cars"), table("classes"));
        // A car raced in several championships is listed once for each, tuned
        // for it, and under the same name: a DTM Mercedes of 1995 and one of
        // 2005 among them. Laps are kept by name, so the class tells them
        // apart, and the number where the class is not named either.
        let mut times: HashMap<String, usize> = HashMap::new();
        for name in cars.values() {
            *times.entry(name.clone()).or_default() += 1;
        }
        for (id, name) in &mut cars {
            if times[name.as_str()] < 2 {
                continue;
            }
            let class = whole["cars"][id.to_string()]["Class"]
                .as_i64()
                .and_then(|class| classes.get(&i32::try_from(class).ok()?));
            *name = match class {
                Some(class) => format!("{name} ({class})"),
                None => format!("{name} ({id})"),
            };
        }
        Some(Self { cars, classes })
    }

    /// The car, or its number where nothing here knows it: a car without a
    /// name is one whose laps are not kept.
    pub fn car(&self, id: i32) -> String {
        match self.cars.get(&id) {
            Some(name) => name.clone(),
            None if id > 0 => format!("RaceRoom {id}"),
            None => String::new(),
        }
    }

    pub fn class(&self, id: i32) -> &str {
        self.classes.get(&id).map_or("", String::as_str)
    }
}

fn file_in(game: &Path) -> PathBuf {
    ["Game", "GameData", "General", "r3e-data.json"]
        .iter()
        .fold(game.to_path_buf(), |at, part| at.join(part))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The shape of the file, with nothing of theirs in it.
    pub fn some() -> Names {
        Names::parse(
            "\u{feff}{\"cars\":{\"7\":{\"Id\":7,\"Name\":\"A Car\",\"Class\":3},\
             \"8\":{\"Id\":8,\"Name\":\" \"},\"x\":{\"Name\":\"No number\"}},\
             \"classes\":{\"3\":{\"Id\":3,\"Name\":\"GTR 3\",\"Cars\":[]}},\"tracks\":{}}",
        )
        .expect("it parses")
    }

    #[test]
    fn a_number_is_called_what_the_game_calls_it() {
        let names = some();
        assert_eq!((names.car(7).as_str(), names.class(3)), ("A Car", "GTR 3"));
    }

    #[test]
    fn a_car_nobody_named_still_has_its_number() {
        let names = some();
        assert_eq!(
            [8, 9, -1].map(|id| names.car(id)),
            ["RaceRoom 8", "RaceRoom 9", ""]
        );
        assert_eq!(names.class(99), "");
        assert_eq!(Names::default().car(7), "RaceRoom 7");
    }

    #[test]
    fn two_cars_of_one_name_are_told_apart_by_their_class() {
        let names = Names::parse(
            "{\"cars\":{\"1\":{\"Name\":\"C-Klasse\",\"Class\":10},\
             \"2\":{\"Name\":\"C-Klasse\",\"Class\":11},\
             \"3\":{\"Name\":\"C-Klasse\",\"Class\":99},\
             \"4\":{\"Name\":\"Alone\",\"Class\":10}},\
             \"classes\":{\"10\":{\"Name\":\"DTM 1995\"},\"11\":{\"Name\":\"DTM 2005\"}}}",
        )
        .expect("it parses");
        assert_eq!(
            [1, 2, 3, 4].map(|id| names.car(id)),
            [
                "C-Klasse (DTM 1995)",
                "C-Klasse (DTM 2005)",
                "C-Klasse (3)",
                "Alone"
            ]
        );
    }

    #[test]
    fn a_file_of_something_else_is_no_names_and_no_panic() {
        assert_eq!(Names::parse("not json"), None);
        assert_eq!(Names::parse("[1, 2]"), Some(Names::default()));
        assert_eq!(Names::read(Path::new("/nowhere/r3e-data.json")), None);
    }
}
