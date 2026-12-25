//! Every best lap, with what is known about how it came to be.
//!
//! Three places hold a piece of it and none holds all of it: the records file
//! has the time and the day, the journal ([`crate::journal`]) the sessions it
//! came out of, and the folders of saved laps the sessions driven before there
//! was a journal. [`join`] puts them together by car, circuit and layout.
//!
//! **What nobody wrote down stays empty.** A record from an old version has a
//! time and a date and nothing else, and that is what is said about it: a
//! count of laps that was never kept is not nought. A reference that is worked
//! out from the car is marked as one ([`Origin::Estimate`]) and never called a
//! record, and the built-in table is not somebody's lap either.

use crate::i18n::Translate;
use crate::journal::store::Journal;
use crate::journal::{Conditions, Place, Session};
use crate::records::{MIN_PLAUSIBLE_LAP_MS, RecordManager, TrackRecord};
use chrono::Datelike;

/// A session that is known from its folder of laps and not from the journal.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Folder {
    /// `2026-12-23 21:14`.
    pub when: String,
    pub car: String,
    pub circuit: String,
    pub laps: usize,
    pub best_ms: Option<i32>,
}

/// One evening of a [`Best`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Visit {
    /// `2026-12-23 21:14`, where it was driven.
    pub when: String,
    pub laps: usize,
    pub best_ms: Option<i32>,
    pub conditions: Conditions,
}

/// Where the time a lap is measured against comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The table this program comes with.
    Table,
    /// Worked out from the car and the length of the circuit. Nobody drove it.
    Estimate,
}

/// The best lap of one car at one circuit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Best {
    /// The game is empty where nothing says which it was.
    pub place: Place,
    pub time_ms: i32,
    /// `2026-12-23`, with the time of day where the session is known.
    pub when: String,
    /// Every lap driven here. `None` where no session was kept.
    pub laps: Option<usize>,
    /// Newest first.
    pub visits: Vec<Visit>,
    /// Every time the best came down, oldest first, and this one last.
    pub steps: Vec<(String, i32)>,
    /// The best of each sector over all of those sessions.
    pub sectors: [Option<i32>; 3],
    pub against: Option<(i32, Origin)>,
}

impl Best {
    /// The lap the best sectors would make, where all three are known.
    pub fn ideal_ms(&self) -> Option<i32> {
        let [Some(first), Some(second), Some(third)] = self.sectors else {
            return None;
        };
        // Sectors of a session that was not this one's game version can add
        // up to more than the lap itself, which is no ideal.
        Some(first + second + third).filter(|sum| *sum > 0 && *sum <= self.time_ms)
    }

    /// The conditions the best was set in: of the session it is from.
    pub fn conditions(&self) -> Conditions {
        self.visits
            .iter()
            .find(|visit| visit.best_ms == Some(self.time_ms))
            .map(|visit| visit.conditions)
            .unwrap_or_default()
    }

    /// Measure it against the table, or against an estimate where the length
    /// of the circuit is known.
    pub fn measured(mut self, records: &RecordManager, length_m: f32) -> Self {
        let Place {
            car,
            circuit,
            layout,
            ..
        } = &self.place;
        self.against = records.against(car, circuit, layout, length_m);
        self
    }
}

/// The day of `when` as somebody says it: today, yesterday, `12 Dec`, and with
/// the year where it was another one. What is not a date is left as it is.
pub fn day(when: &str, today: &str, ru: bool) -> String {
    let date = |text: &str| {
        let text = text.get(..10)?;
        chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()
    };
    let Some(then) = date(when) else {
        return when.to_string();
    };
    let ago = date(today).map(|today| (today - then).num_days());
    match ago {
        Some(0) => return "Today".tr(ru).to_string(),
        Some(1) => return "Yesterday".tr(ru).to_string(),
        _ => {}
    }
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS[then.month0() as usize].tr(ru);
    match date(today).is_some_and(|today| today.year() == then.year()) {
        true => format!("{} {month}", then.day()),
        false => format!("{} {month} {}", then.day(), then.year()),
    }
}

/// Every best there is, the circuit driven last first and its cars from the
/// quickest. `game_of` names the game a car belongs to, for a record that no
/// session says it of.
pub fn join(
    records: &RecordManager,
    journal: &Journal,
    folders: &[Folder],
    game_of: impl Fn(&str) -> Option<String>,
) -> Vec<Best> {
    let mut found: Vec<Best> = journal
        .places()
        .into_iter()
        .map(|(place, _)| from_sessions(&journal.at(&place), place))
        .collect();

    for folder in folders {
        // A folder says neither the game nor the layout. It belongs to the one
        // place with this car and circuit; to one of two would be a guess.
        let mut there = found
            .iter_mut()
            .filter(|best| best.place.car == folder.car && best.place.circuit == folder.circuit);
        match (there.next(), there.next()) {
            (Some(best), None) => best.add(folder),
            (Some(_), Some(_)) => {}
            (None, _) => {
                let place = Place {
                    game: game_of(&folder.car).unwrap_or_default(),
                    car: folder.car.clone(),
                    circuit: folder.circuit.clone(),
                    layout: String::new(),
                };
                let mut best = Best {
                    place,
                    ..Best::default()
                };
                best.add(folder);
                found.push(best);
            }
        }
    }

    for record in records.records.values() {
        if record.time_ms < MIN_PLAUSIBLE_LAP_MS {
            continue;
        }
        let same = |best: &Best| {
            best.place.car == record.car_id && best.place.circuit == record.track_name
        };
        let exact = found
            .iter()
            .position(|best| same(best) && best.place.layout == record.track_config)
            // Kept before layouts were: the sessions say more than the record.
            .or_else(|| {
                let mut alike = found.iter().enumerate().filter(|(_, best)| same(best));
                let only = alike.next().filter(|_| alike.next().is_none())?;
                only.1.place.layout.is_empty().then_some(only.0)
            });
        match exact {
            Some(at) => {
                let best = &mut found[at];
                if best.place.layout.is_empty() {
                    best.place.layout.clone_from(&record.track_config);
                }
                best.take(record);
            }
            None => found.push(Best {
                place: Place {
                    game: game_of(&record.car_id).unwrap_or_default(),
                    car: record.car_id.clone(),
                    circuit: record.track_name.clone(),
                    layout: record.track_config.clone(),
                },
                time_ms: record.time_ms,
                when: record.date.clone(),
                steps: vec![(record.date.clone(), record.time_ms)],
                ..Best::default()
            }),
        }
    }

    found.retain(|best| best.time_ms > 0);
    in_order(&mut found);
    found
}

fn in_order(found: &mut [Best]) {
    let circuit = |best: &Best| (best.place.circuit.clone(), best.place.layout.clone());
    let mut newest = std::collections::HashMap::new();
    for best in found.iter() {
        let last = best.visits.first().map_or(&best.when, |visit| &visit.when);
        let held: &mut String = newest.entry(circuit(best)).or_default();
        if last > held {
            held.clone_from(last);
        }
    }
    found.sort_by(|a, b| {
        newest[&circuit(b)]
            .cmp(&newest[&circuit(a)])
            .then_with(|| circuit(a).cmp(&circuit(b)))
            .then(a.time_ms.cmp(&b.time_ms))
            .then_with(|| a.place.car.cmp(&b.place.car))
    });
}

/// The best of the sessions of one place, oldest first as the journal gives
/// them.
fn from_sessions(sessions: &[&Session], place: Place) -> Best {
    let mut best = Best {
        place,
        laps: Some(sessions.iter().map(|session| session.laps).sum()),
        ..Best::default()
    };
    for session in sessions {
        best.visits.insert(
            0,
            Visit {
                when: session.started.date_time(),
                laps: session.laps,
                best_ms: session.best_ms,
                conditions: session.conditions,
            },
        );
        for (kept, driven) in best.sectors.iter_mut().zip(session.best_sectors) {
            *kept = match (*kept, driven) {
                (Some(kept), Some(driven)) => Some(kept.min(driven)),
                (kept, driven) => kept.or(driven),
            };
        }
    }
    best.count();
    best
}

impl Best {
    /// A session from before the journal. One that the journal may have too is
    /// left out: the same laps counted twice are laps nobody drove.
    fn add(&mut self, folder: &Folder) {
        let in_the_journal = self.sectors.iter().any(Option::is_some)
            || self
                .visits
                .iter()
                .any(|visit| visit.conditions != Conditions::default());
        let oldest = self.visits.last().map(|visit| visit.when.as_str());
        if in_the_journal && oldest.is_some_and(|oldest| folder.when.as_str() >= oldest) {
            return;
        }
        let at = self
            .visits
            .partition_point(|visit| visit.when > folder.when);
        self.visits.insert(
            at,
            Visit {
                when: folder.when.clone(),
                laps: folder.laps,
                best_ms: folder.best_ms.filter(|ms| *ms >= MIN_PLAUSIBLE_LAP_MS),
                conditions: Conditions::default(),
            },
        );
        self.laps = Some(self.laps.unwrap_or(0) + folder.laps);
        self.count();
    }

    /// The best and the way to it, from the sessions.
    fn count(&mut self) {
        self.steps.clear();
        for visit in self.visits.iter().rev() {
            let Some(ms) = visit.best_ms else {
                continue;
            };
            if self.steps.last().is_none_or(|(_, best)| ms < *best) {
                self.steps.push((visit.when.clone(), ms));
            }
        }
        if let Some((when, ms)) = self.steps.last() {
            self.time_ms = *ms;
            self.when.clone_from(when);
        }
    }

    /// The record is the best even where no session kept has it.
    fn take(&mut self, record: &TrackRecord) {
        if self.time_ms > 0 && self.time_ms <= record.time_ms {
            return;
        }
        self.time_ms = record.time_ms;
        self.when.clone_from(&record.date);
        // In its place by date: a record can be older than every session kept,
        // and then nothing driven since has been a step.
        self.steps
            .retain(|(when, _)| when.as_str() < record.date.as_str());
        self.steps.push((record.date.clone(), record.time_ms));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::Stamp;

    fn records(kept: &[(&str, &str, &str, i32, &str)]) -> RecordManager {
        let folder = std::env::temp_dir().join(format!("ac-no-bests-{}", std::process::id()));
        let mut manager = RecordManager::with_data_dir(folder);
        manager.records.clear();
        for (car, circuit, layout, ms, date) in kept {
            manager.records.insert(
                format!("{car}|{circuit}|{layout}"),
                TrackRecord {
                    car_id: car.to_string(),
                    track_name: circuit.to_string(),
                    track_config: layout.to_string(),
                    time_ms: *ms,
                    driver_name: "Me".to_string(),
                    date: date.to_string(),
                    source: String::new(),
                },
            );
        }
        manager
    }

    /// The hour is what tells them apart: day 0 is 2026-01-01.
    fn session(day: i64, layout: &str, laps: usize, best_ms: i32) -> Session {
        Session {
            game: "assetto_corsa".to_string(),
            car: "bmw_z4_gt3".to_string(),
            circuit: "spa".to_string(),
            layout: layout.to_string(),
            started: Stamp {
                unix: 1_767_268_800 + day * 86_400,
                offset_min: 0,
            },
            laps,
            best_ms: Some(best_ms),
            best_sectors: [
                Some(40_000 + best_ms % 1000),
                Some(50_000),
                Some(best_ms - 91_500),
            ],
            conditions: Conditions {
                air_c: Some(20.0 + day as f32),
                ..Conditions::default()
            },
            ..Session::default()
        }
    }

    fn folder(when: &str, laps: usize, best_ms: i32) -> Folder {
        Folder {
            when: when.to_string(),
            car: "bmw_z4_gt3".to_string(),
            circuit: "spa".to_string(),
            laps,
            best_ms: Some(best_ms),
        }
    }

    fn nobody(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn a_record_and_its_sessions_are_one_row() {
        let journal = Journal::of(vec![
            session(0, "", 10, 141_000),
            session(1, "", 12, 142_000),
            session(2, "", 8, 139_400),
        ]);
        let kept = records(&[("bmw_z4_gt3", "spa", "", 139_400, "2026-01-03")]);
        let found = join(&kept, &journal, &[], nobody);
        assert_eq!(found.len(), 1);
        let best = &found[0];
        assert_eq!((best.time_ms, best.laps), (139_400, Some(30)));
        assert_eq!(best.when, "2026-01-03 12:00", "the session knows the hour");
        let steps: Vec<i32> = best.steps.iter().map(|(_, ms)| *ms).collect();
        assert_eq!(steps, [141_000, 139_400], "the slower evening is no step");
        assert_eq!(best.visits[0].laps, 8, "newest first");
        assert_eq!(best.conditions().air_c, Some(22.0));
        assert_eq!(best.sectors[0], Some(40_000));
        assert_eq!(best.ideal_ms(), Some(40_000 + 50_000 + 47_900));
    }

    /// **An old record says what it has.** Nothing about laps, sectors or the
    /// day's weather, and none of it a nought.
    #[test]
    fn a_record_with_no_sessions_leaves_the_rest_empty() {
        let kept = records(&[("ks_abarth_500", "vallelunga", "club", 119_640, "2025-11-02")]);
        let game = |car: &str| car.starts_with("ks_").then(|| "assetto_corsa".to_string());
        let found = join(&kept, &Journal::default(), &[], game);
        let best = &found[0];
        assert_eq!(best.place.game, "assetto_corsa");
        assert_eq!(best.laps, None);
        assert_eq!(best.ideal_ms(), None);
        assert_eq!(best.conditions(), Conditions::default());
        assert_eq!(best.steps.len(), 1);
        assert!(best.visits.is_empty());
    }

    /// Two layouts are two circuits to a stopwatch.
    #[test]
    fn layouts_are_not_mixed() {
        let journal = Journal::of(vec![
            session(0, "gp", 5, 141_000),
            session(1, "short", 5, 101_000),
        ]);
        let kept = records(&[("bmw_z4_gt3", "spa", "gp", 140_000, "2025-12-01")]);
        let found = join(
            &kept,
            &journal,
            &[folder("2025-06-01 20:00", 9, 99_000)],
            nobody,
        );
        let of = |layout: &str| found.iter().find(|best| best.place.layout == layout);
        let gp = of("gp").expect("the layout with the record");
        assert_eq!(gp.time_ms, 140_000);
        assert_eq!(gp.steps, [("2025-12-01".to_string(), 140_000)]);
        assert_eq!(of("short").map(|best| best.time_ms), Some(101_000));
        assert_eq!(found.len(), 2, "a folder that could be either is neither");
    }

    /// The same evening is in the journal and in a folder of laps.
    #[test]
    fn an_evening_is_not_counted_twice() {
        let journal = Journal::of(vec![session(3, "", 10, 140_000)]);
        let folders = [
            folder("2026-01-04 12:05", 10, 140_000),
            folder("2025-12-20 20:00", 7, 143_000),
        ];
        let found = join(&records(&[]), &journal, &folders, nobody);
        assert_eq!(found[0].laps, Some(17));
        assert_eq!(found[0].visits.len(), 2);
        assert_eq!(found[0].steps.len(), 2);
    }

    #[test]
    fn folders_alone_make_a_best() {
        let folders = [
            folder("2025-12-20 20:00", 7, 143_000),
            folder("2025-12-22 20:00", 4, 141_000),
            folder("2025-12-23 20:00", 0, 0),
        ];
        let found = join(&records(&[]), &Journal::default(), &folders, nobody);
        assert_eq!((found[0].time_ms, found[0].laps), (141_000, Some(11)));
        assert_eq!(found[0].visits[0].best_ms, None);
    }

    /// The circuit driven last comes first, its cars together and the
    /// quickest of them first.
    #[test]
    fn circuits_stay_together() {
        let kept = records(&[
            ("a", "monza", "", 110_000, "2026-01-02"),
            ("b", "monza", "", 108_000, "2025-01-02"),
            ("a", "imola", "", 100_000, "2026-01-01"),
        ]);
        let found = join(&kept, &Journal::default(), &[], nobody);
        let order: Vec<_> = found
            .iter()
            .map(|best| (best.place.circuit.as_str(), best.place.car.as_str()))
            .collect();
        assert_eq!(order, [("monza", "b"), ("monza", "a"), ("imola", "a")]);
    }

    #[test]
    fn a_day_is_said_the_way_people_say_it() {
        let said = |when: &str| day(when, "2026-12-24", false);
        assert_eq!(said("2026-12-24 21:14"), "Today");
        assert_eq!(said("2026-12-23"), "Yesterday");
        assert_eq!(said("2026-12-03 10:00"), "3 Dec");
        assert_eq!(said("2025-12-24"), "24 Dec 2025");
        assert_eq!(said("12/24/2026"), "12/24/2026", "not ours to read");
        assert_eq!(said(""), "");
        assert_eq!(
            said("\u{434}\u{435}\u{43a}\u{430}\u{431}\u{440}\u{44c}"),
            "\u{434}\u{435}\u{43a}\u{430}\u{431}\u{440}\u{44c}"
        );
    }

    /// The table is a table, an estimate says it is one, and without a length
    /// there is neither.
    #[test]
    fn what_it_is_measured_against_says_where_it_is_from() {
        let mut kept = records(&[]);
        kept.static_db.insert("known|spa|".to_string(), 137_200);
        let of = |car: &str, length: f32| {
            let place = Place {
                car: car.to_string(),
                circuit: "spa".to_string(),
                ..Place::default()
            };
            Best {
                place,
                ..Best::default()
            }
            .measured(&kept, length)
            .against
        };
        assert_eq!(of("known", 0.0), Some((137_200, Origin::Table)));
        assert_eq!(of("some_gt3", 0.0), None);
        let guess = of("some_gt3", 7_004.0).expect("a length is enough");
        assert_eq!(guess.1, Origin::Estimate);
        assert!((100_000..200_000).contains(&guess.0), "{guess:?}");
    }
}
