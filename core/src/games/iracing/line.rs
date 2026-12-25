//! The moment of the line, and of each sector, between two rows.
//!
//! The sim counts a lap the tick the line is crossed and says its time up to
//! a second later. A program that closes the lap at the line then wrote the
//! time of the lap **before** beside it: the best lap of a day was announced
//! one lap late, and a slow one went into the records as the quick one before
//! it.
//!
//! So the time is measured here and stands until the sim has said its own. On
//! the six timed laps of a real recording the two were within 0.3 ms.
//!
//! The first lap of a race is the exception: the sim counts it from the
//! lights, five seconds before the line on one recording, and its own running
//! clock is what tells. That clock runs up to two ticks ahead, so there the
//! time is good to a hundredth until the sim says it.

use super::session::SessionInfo;
use super::variables::Row;
use crate::games::Reading;
use crate::games::reading::Status;

/// Past this between two rows nobody was looking.
const LONGEST_HOLE_S: f64 = 0.5;
/// Past this share of a lap between two rows the car was put somewhere.
const LONGEST_JUMP: f64 = 0.05;
/// How long the sim is waited for.
const WAIT_S: f64 = 5.0;
const SHORTEST_LAP_S: f64 = 10.0;
/// How far the sim's running clock may be from the line's and still be of the
/// same lap, and how far ahead it runs.
const ANOTHER_START_S: f64 = 0.2;
const CLOCK_AHEAD_S: f64 = 0.027;

#[derive(Clone, Copy)]
struct Before {
    time_s: f64,
    position: f64,
    session: i32,
    last_lap_ms: i32,
}

/// A lap's time until the sim gives it.
#[derive(Clone, Copy)]
struct Waiting {
    ms: i32,
    /// What the sim called the last lap at the line: once it says anything
    /// else, it has spoken.
    was_ms: i32,
    since_s: f64,
}

#[derive(Default)]
pub struct Line {
    before: Option<Before>,
    lap_began: Option<f64>,
    sector_began: Option<f64>,
    last_sector_ms: i32,
    waiting: Option<Waiting>,
}

impl Line {
    /// Put the time of the lap and of the sector just ended on a reading.
    pub fn settle(&mut self, row: &Row<'_>, info: &SessionInfo, reading: &mut Reading) {
        let Some(time_s) = row.get("SessionTime") else {
            return;
        };
        if reading.session.status != Status::Live {
            *self = Self::default();
            return;
        }
        let now = Before {
            time_s,
            position: row.get("LapDistPct").unwrap_or_default().clamp(0.0, 1.0),
            session: row.int("SessionNum"),
            last_lap_ms: reading.session.last_lap_ms,
        };
        if let Some(before) = self.before {
            let passed = now.time_s - before.time_s;
            let forwards = now.position - before.position;
            let round = forwards + 1.0;
            if now.session != before.session || !(0.0..=LONGEST_HOLE_S).contains(&passed) {
                *self = Self::default();
            } else if (0.0..=LONGEST_JUMP).contains(&round) {
                self.lap_ended(before, now, round, row);
            } else if forwards.abs() > LONGEST_JUMP {
                *self = Self::default();
            } else {
                self.sector_ended(before, now, forwards, info);
            }
        }
        self.before = Some(now);

        if self.waiting.is_some_and(|it| {
            now.last_lap_ms != it.was_ms || !(0.0..=WAIT_S).contains(&(now.time_s - it.since_s))
        }) {
            self.waiting = None;
        }
        if let Some(waiting) = self.waiting {
            reading.session.last_lap_ms = waiting.ms;
        }
        if reading.capabilities.sectors {
            reading.session.last_sector_ms = self.last_sector_ms;
        }
    }

    fn lap_ended(&mut self, before: Before, now: Before, round: f64, row: &Row<'_>) {
        let line_s = between(before, now, round, 1.0 - before.position);
        let ms = |from: f64| ((line_s - from) * 1000.0).round() as i32;
        self.waiting = self
            .lap_began
            .map(|began| line_s - began)
            .filter(|lap_s| *lap_s > SHORTEST_LAP_S)
            .map(|measured_s| {
                let clock_s = row.get("LapCurrentLapTime").unwrap_or_default() - CLOCK_AHEAD_S;
                let lap_s = match clock_s - measured_s > ANOTHER_START_S {
                    true => clock_s,
                    false => measured_s,
                };
                Waiting {
                    ms: (lap_s * 1000.0).round() as i32,
                    was_ms: before.last_lap_ms,
                    since_s: now.time_s,
                }
            });
        self.last_sector_ms = self.sector_began.map_or(0, ms);
        self.lap_began = Some(line_s);
        self.sector_began = Some(line_s);
    }

    fn sector_ended(&mut self, before: Before, now: Before, forwards: f64, info: &SessionInfo) {
        let passed = info
            .sector_starts
            .iter()
            .skip(1)
            .map(|&start| f64::from(start))
            .find(|&start| before.position < start && now.position >= start);
        if let Some(start) = passed {
            let at_s = between(before, now, forwards, start - before.position);
            self.last_sector_ms = self
                .sector_began
                .map_or(0, |began| ((at_s - began) * 1000.0).round() as i32);
            self.sector_began = Some(at_s);
        }
    }
}

/// When a point `to_point` further round was passed, of `moved` in all.
fn between(before: Before, now: Before, moved: f64, to_point: f64) -> f64 {
    let share = if moved > 0.0 { to_point / moved } else { 1.0 };
    before.time_s + (now.time_s - before.time_s) * share.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::super::reading::{reading_of, tests::page_with};
    use super::super::variables::Table;
    use super::*;

    const FLOAT: i32 = 4;

    /// A lap of forty seconds at a steady pace from `began`, looked at ten
    /// times a second from a twentieth before `from`. The sim says a lap's
    /// time 0.6 s after the line; `clock` is its own running one at the line.
    fn drive(from: f64, to: f64, clock: f64) -> Vec<(f64, Reading)> {
        let info = SessionInfo::parse(
            "SplitTimeInfo:\n Sectors:\n - SectorNum: 0\n   SectorStartPct: 0.0\n - SectorNum: 1\n   \
             SectorStartPct: 0.25\n - SectorNum: 2\n   SectorStartPct: 0.75\n",
        );
        let mut line = Line::default();
        let mut found = Vec::new();
        for n in 0..((to - from) * 10.0) as usize {
            let t = from + 0.05 + n as f64 / 10.0;
            let laps = (t / 40.0).floor();
            let into = t - laps * 40.0;
            let told = if into >= 0.6 { laps } else { laps - 1.0 };
            let page = page_with(&[
                ("IsOnTrack", 1, 1.0),
                ("SessionTime", FLOAT, t as f32),
                ("LapDistPct", FLOAT, (into / 40.0) as f32),
                ("LapCompleted", 2, laps as f32),
                // Lap n is told as 40 s and n hundredths.
                ("LapLastLapTime", FLOAT, (40.0 + told / 100.0) as f32),
                ("LapCurrentLapTime", FLOAT, (clock + into) as f32),
            ]);
            let table = Table::read(&page);
            let row = table.latest(&page).expect("a row");
            let mut reading = reading_of(&row, &info);
            line.settle(&row, &info, &mut reading);
            found.push((t, reading));
        }
        found
    }

    fn at(drive: &[(f64, Reading)], t: f64) -> &Reading {
        &drive
            .iter()
            .find(|(time, _)| *time >= t)
            .expect("a moment of it")
            .1
    }

    #[test]
    fn the_lap_that_ended_has_its_own_time_at_the_line() {
        let drive = drive(30.0, 100.0, 40.0);
        // The first line: no lap was seen whole, and the sim's word stands.
        assert_eq!(at(&drive, 40.0).session.last_lap_ms, 40_000);
        assert_eq!(at(&drive, 79.9).session.last_lap_ms, 40_010);
        // The second: forty seconds as measured, and not the 40.01 before it.
        let here = at(&drive, 80.0).session;
        assert_eq!(here.completed_laps, 2);
        assert!(
            (here.last_lap_ms - 40_000).abs() <= 2,
            "{}",
            here.last_lap_ms
        );
        assert!((at(&drive, 80.5).session.last_lap_ms - 40_000).abs() <= 2);
        assert_eq!(at(&drive, 80.7).session.last_lap_ms, 40_020, "the sim's");
    }

    #[test]
    fn a_lap_the_sim_counts_from_the_lights_is_told_by_its_clock() {
        // Five seconds more on the sim's clock than from line to line.
        let drive = drive(30.0, 81.0, 45.0);
        let said = at(&drive, 80.0).session.last_lap_ms;
        assert!((45_000..45_060).contains(&said), "{said}");
    }

    #[test]
    fn the_sectors_are_timed_between_their_starts() {
        let drive = drive(30.0, 100.0, 40.0);
        assert!(drive[0].1.capabilities.sectors);
        for (t, want) in [(45.0, 0), (50.1, 10_000), (70.1, 20_000), (80.1, 10_000)] {
            let said = at(&drive, t).session.last_sector_ms;
            assert!((said - want).abs() <= 2, "at {t}: {said}, not {want}");
        }
    }
}
