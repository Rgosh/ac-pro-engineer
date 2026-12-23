//! A setup in the words of the game that saved it.
//!
//! [`CarSetup`](crate::setup_manager::CarSetup) is Assetto Corsa's shape: a
//! number per adjustment, and what a number means is known for that game. rFactor
//! 2 and Le Mans Ultimate save something better and less uniform — beside every
//! number, the text their own garage shows for it: `-2.5 deg`, `P4`,
//! `1 (soft)`, `N/A`. Which of those is a figure and which a name changes from
//! car to car, so they are kept as they were written and compared as such.
//!
//! Only what is certain is also put in `CarSetup`'s numbers, by the game's own
//! folder. See `games/rfactor2/setups.rs` for the file itself.

use std::collections::HashMap;

/// One adjustment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingWords {
    /// Which part of the car, as the file heads it: `FRONTLEFT`.
    pub section: String,
    /// The file's own name for it: `CamberSetting`.
    pub key: String,
    /// The position in the car's list of values, where there is one.
    pub index: Option<i64>,
    /// What the garage shows for that position. The bare value for a line that
    /// carries no text of its own.
    pub words: String,
    /// Saved as untouched: the car's default.
    pub at_default: bool,
}

impl SettingWords {
    /// The name without the word every name ends in.
    pub fn name(&self) -> &str {
        match self.key.strip_suffix("Setting") {
            Some(name) if !name.is_empty() => name,
            _ => &self.key,
        }
    }

    /// Whether the car has this adjustment at all. A file lists every one the
    /// game knows and says `N/A` beside those this car was built without.
    pub fn applies(&self) -> bool {
        !["", "n/a", "non-adjustable"].contains(&self.words.to_ascii_lowercase().as_str())
    }
}

/// One adjustment that two setups have differently. `None` where a file does
/// not list it, which is not a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordsDiff {
    pub section: String,
    pub name: String,
    pub current: Option<String>,
    pub reference: Option<String>,
}

/// Everything one file says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetupWords {
    /// The car the setup was saved for, as the game names it.
    pub car: String,
    /// In the file's order, unknown ones among them.
    pub settings: Vec<SettingWords>,
    /// The lines that are not adjustments — the vehicle's file, the versions
    /// of its upgrades, anything nobody here has seen — as they were written.
    pub other: Vec<String>,
}

impl SetupWords {
    pub fn get(&self, section: &str, key: &str) -> Option<&SettingWords> {
        self.settings
            .iter()
            .find(|line| line.section == section && line.key == key)
    }

    /// The adjustments this car has.
    pub fn applying(&self) -> impl Iterator<Item = &SettingWords> {
        self.settings.iter().filter(|line| line.applies())
    }

    /// What is set differently here and in `reference`, in this file's order
    /// and then what only the other one lists.
    pub fn differences(&self, reference: &SetupWords) -> Vec<WordsDiff> {
        fn places(of: &SetupWords) -> HashMap<(&str, &str), &SettingWords> {
            let mut places = HashMap::new();
            for line in &of.settings {
                places
                    .entry((line.section.as_str(), line.key.as_str()))
                    .or_insert(line);
            }
            places
        }
        // The position goes with the text only where the text alone would
        // read as no difference.
        fn said(line: &SettingWords, with_index: bool) -> String {
            match line.index {
                Some(index) if with_index => format!("{} [{index}]", line.words),
                _ => line.words.clone(),
            }
        }

        let (here, there) = (places(self), places(reference));
        let mut diffs = Vec::new();
        for (at, line) in self.settings.iter().enumerate() {
            let place = (line.section.as_str(), line.key.as_str());
            // A second line of one name is not a second adjustment.
            if !here
                .get(&place)
                .is_some_and(|first| std::ptr::eq(*first, &self.settings[at]))
            {
                continue;
            }
            let other = there.get(&place).copied();
            if !line.applies() && !other.is_some_and(SettingWords::applies) {
                continue;
            }
            let same_words = other.is_some_and(|other| other.words == line.words);
            if same_words && other.is_some_and(|other| other.index == line.index) {
                continue;
            }
            diffs.push(WordsDiff {
                section: line.section.clone(),
                name: line.name().to_string(),
                current: Some(said(line, same_words)),
                reference: other.map(|other| said(other, same_words)),
            });
        }
        for line in reference.applying() {
            let place = (line.section.as_str(), line.key.as_str());
            if !here.contains_key(&place)
                && there
                    .get(&place)
                    .is_some_and(|first| std::ptr::eq(*first, line))
            {
                diffs.push(WordsDiff {
                    section: line.section.clone(),
                    name: line.name().to_string(),
                    current: None,
                    reference: Some(line.words.clone()),
                });
            }
        }
        diffs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(lines: &[(&str, &str, i64, &str)]) -> SetupWords {
        SetupWords {
            settings: lines
                .iter()
                .map(|(section, key, index, words)| SettingWords {
                    section: section.to_string(),
                    key: key.to_string(),
                    index: Some(*index),
                    words: words.to_string(),
                    at_default: false,
                })
                .collect(),
            ..SetupWords::default()
        }
    }

    #[test]
    fn what_differs_is_said_in_the_games_words() {
        let mine = words(&[
            ("FRONTLEFT", "CamberSetting", 40, "-1.0 deg"),
            ("FRONTRIGHT", "CamberSetting", 40, "-1.0 deg"),
            ("GENERAL", "Pitstop1Setting", 50, "N/A"),
            ("SUSPENSION", "RearAntiSwaySetting", 0, "Detached"),
            ("ENGINE", "OnlyMineSetting", 1, "Race"),
            ("DRIVELINE", "RoundedSetting", 3, "10%"),
        ]);
        let theirs = words(&[
            ("FRONTLEFT", "CamberSetting", 38, "-1.2 deg"),
            ("FRONTRIGHT", "CamberSetting", 40, "-1.0 deg"),
            // Another position of something the car has not got.
            ("GENERAL", "Pitstop1Setting", 98, "Non-adjustable"),
            ("SUSPENSION", "RearAntiSwaySetting", 2, "P2"),
            ("DRIVELINE", "RoundedSetting", 4, "10%"),
            ("CONTROLS", "OnlyTheirsSetting", 0, "9"),
            ("CONTROLS", "NobodysSetting", 0, "N/A"),
        ]);
        let told: Vec<_> = mine
            .differences(&theirs)
            .into_iter()
            .map(|d| (d.name, d.current, d.reference))
            .collect();
        let said = |text: &str| Some(text.to_string());
        assert_eq!(
            told,
            vec![
                ("Camber".to_string(), said("-1.0 deg"), said("-1.2 deg")),
                ("RearAntiSway".to_string(), said("Detached"), said("P2")),
                ("OnlyMine".to_string(), said("Race"), None),
                ("Rounded".to_string(), said("10% [3]"), said("10% [4]")),
                ("OnlyTheirs".to_string(), None, said("9")),
            ]
        );
        assert!(mine.differences(&mine).is_empty());
    }
}
