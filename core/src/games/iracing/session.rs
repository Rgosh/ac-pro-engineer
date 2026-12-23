//! The session text: YAML the sim writes when something about it changes.
//!
//! Read by line rather than with a YAML parser. It is a dozen keys out of tens
//! of kilobytes, drivers' names go into it unquoted — a colon or a stray quote
//! in one is a document a strict parser refuses whole — and the encoding is
//! Latin-1.

use super::variables::header;
use crate::games::page::i32_at;
use crate::games::reading::{Name, SessionKind};

/// The text out of the page, up to its terminator.
pub fn text_of(page: &[u8]) -> String {
    let at = usize::try_from(i32_at(page, header::SESSION_OFFSET)).unwrap_or_default();
    let length = usize::try_from(i32_at(page, header::SESSION_LENGTH)).unwrap_or_default();
    page.get(at..at.saturating_add(length))
        .unwrap_or_default()
        .iter()
        .take_while(|&&byte| byte != 0)
        .map(|&byte| byte as char)
        .collect()
}

/// The most entries kept: the sim has sixty-four places, and a text torn half
/// way must not size a list.
const MOST_ENTRIES: usize = 64;

/// One line of the entry list.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Entry {
    /// Its place in every `CarIdx` variable.
    pub car: usize,
    pub name: Name,
    pub number: Name,
    pub class: Name,
    pub pace_car: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct SessionInfo {
    pub track: String,
    pub track_config: String,
    pub track_length_m: f32,
    pub driver: String,
    pub car: String,
    pub car_class: String,
    pub redline: f32,
    pub tank_litres: f32,
    /// By `SessionNum`.
    kinds: Vec<(i32, SessionKind)>,
    /// Everybody in the session, the driver's own entry included.
    pub entries: Vec<Entry>,
    /// Which entry is the driver's.
    pub driver_car: Option<usize>,
    /// Where each sector starts, 0..1.
    pub sector_starts: Vec<f32>,
}

/// `  - Key: value` as its key, its value, and whether it opens a list item.
fn split(line: &str) -> Option<(&str, &str, bool)> {
    let line = line.trim();
    let entry = line.strip_prefix("- ");
    let (key, value) = entry.unwrap_or(line).split_once(':')?;
    Some((key.trim(), value.trim().trim_matches('"'), entry.is_some()))
}

/// The number a value begins with: `3.602 km` is 3.602.
fn number(value: &str) -> f32 {
    value
        .split_whitespace()
        .next()
        .and_then(|first| first.parse().ok())
        .unwrap_or_default()
}

fn kind_of(session_type: &str) -> SessionKind {
    match session_type {
        "Race" => SessionKind::Race,
        "Practice" | "Offline Testing" | "Warmup" => SessionKind::Practice,
        // "Lone Qualify", "Open Qualify".
        other if other.contains("Qualify") => SessionKind::Qualifying,
        _ => SessionKind::Unknown,
    }
}

impl SessionInfo {
    pub fn parse(text: &str) -> Self {
        let mut info = Self::default();
        // Every driver in the session is listed, and the player's place among
        // them is said before the list.
        let mut player = None;
        let mut driver = None;
        let mut fuel_share = 1.0;
        for (key, value, _) in text.lines().filter_map(split) {
            if let Some(entry) = info.entries.last_mut() {
                match key {
                    "UserName" => entry.name = Name::new(value),
                    "CarNumber" => entry.number = Name::new(value),
                    "CarClassShortName" => entry.class = Name::new(value),
                    "CarIsPaceCar" => entry.pace_car = value == "1",
                    _ => {}
                }
            }
            match key {
                "TrackDisplayName" => info.track = value.to_string(),
                "TrackConfigName" if value != "null" => info.track_config = value.to_string(),
                "TrackLength" => info.track_length_m = number(value) * 1000.0,
                "DriverCarIdx" => {
                    player = Some(value.to_string());
                    info.driver_car = value.parse().ok();
                }
                "DriverCarRedLine" => info.redline = number(value),
                "DriverCarFuelMaxLtr" => info.tank_litres = number(value),
                "DriverCarMaxFuelPct" => fuel_share = number(value),
                "CarIdx" => {
                    driver = Some(value.to_string());
                    if let Ok(car) = value.parse()
                        && info.entries.len() < MOST_ENTRIES
                    {
                        info.entries.push(Entry {
                            car,
                            ..Entry::default()
                        });
                    }
                }
                "UserName" if driver == player => info.driver = value.to_string(),
                "CarScreenName" if driver == player => info.car = value.to_string(),
                "CarClassShortName" if driver == player => info.car_class = value.to_string(),
                "SessionNum" => info
                    .kinds
                    .push((number(value) as i32, SessionKind::Unknown)),
                "SessionType" => {
                    if let Some(last) = info.kinds.last_mut() {
                        last.1 = kind_of(value);
                    }
                }
                "SectorStartPct" => info.sector_starts.push(number(value)),
                _ => {}
            }
        }
        if fuel_share > 0.0 {
            info.tank_litres *= fuel_share;
        }
        info
    }

    pub fn kind(&self, session: i32) -> SessionKind {
        self.kinds
            .iter()
            .find(|(number, _)| *number == session)
            .map_or(SessionKind::Unknown, |(_, kind)| *kind)
    }

    /// Which sector this far round the lap is in, from zero.
    pub fn sector_at(&self, lap_fraction: f32) -> i32 {
        let passed = self
            .sector_starts
            .iter()
            .filter(|&&start| start <= lap_fraction)
            .count();
        passed.saturating_sub(1) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped like the sim's own, cut down to what is read and what is beside
    /// it. The names are made up.
    pub const TEXT: &str = r#"---
WeekendInfo:
 TrackName: spa 2024 up
 TrackLength: 6.93 km
 TrackDisplayName: Circuit de Spa-Francorchamps
 TrackConfigName: Grand Prix Pits
SessionInfo:
 Sessions:
 - SessionNum: 0
   SessionLaps: unlimited
   SessionType: Practice
 - SessionNum: 1
   SessionType: Lone Qualify
 - SessionNum: 2
   SessionType: Race
DriverInfo:
 DriverCarIdx: 12
 DriverCarFuelMaxLtr: 104.000
 DriverCarMaxFuelPct: 0.500
 DriverCarRedLine: 7400.000
 Drivers:
 - CarIdx: 3
   UserName: Some: One "Else
   CarScreenName: Another Car
   CarClassShortName: LMP2
 - CarIdx: 12
   UserName: The Driver
   CarScreenName: A GT3
   CarClassShortName: GT3 Class
SplitTimeInfo:
 Sectors:
 - SectorNum: 0
   SectorStartPct: 0.000000
 - SectorNum: 1
   SectorStartPct: 0.330000
 - SectorNum: 2
   SectorStartPct: 0.700000
...
"#;

    #[test]
    fn the_player_is_found_among_the_drivers() {
        let info = SessionInfo::parse(TEXT);
        assert_eq!(info.driver, "The Driver");
        assert_eq!(info.car, "A GT3");
        assert_eq!(info.car_class, "GT3 Class");
        assert_eq!(info.track, "Circuit de Spa-Francorchamps");
        assert_eq!(info.track_length_m, 6930.0);
        assert_eq!(info.tank_litres, 52.0, "the series allows half the tank");
    }

    #[test]
    fn everybody_on_the_entry_list_is_kept() {
        let entries = SessionInfo::parse(TEXT).entries;
        assert_eq!(entries.len(), 2);
        assert_eq!((entries[0].car, entries[1].car), (3, 12));
        assert_eq!(entries[0].name.as_str(), "Some: One \"Else");
        assert_eq!(entries[0].class.as_str(), "LMP2");
        let many = "- CarIdx: 1\n".repeat(5_000);
        assert_eq!(SessionInfo::parse(&many).entries.len(), MOST_ENTRIES);
    }

    #[test]
    fn a_session_is_known_by_its_number() {
        let info = SessionInfo::parse(TEXT);
        assert_eq!(info.kind(0), SessionKind::Practice);
        assert_eq!(info.kind(1), SessionKind::Qualifying);
        assert_eq!(info.kind(2), SessionKind::Race);
        assert_eq!(info.kind(9), SessionKind::Unknown);
    }

    #[test]
    fn sectors_come_from_where_they_start() {
        let info = SessionInfo::parse(TEXT);
        assert_eq!([0.0, 0.5, 0.99].map(|at| info.sector_at(at)), [0, 1, 2]);
        assert_eq!(SessionInfo::default().sector_at(0.5), 0);
    }
}
