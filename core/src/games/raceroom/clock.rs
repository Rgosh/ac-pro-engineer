//! The time of a lap that no longer counts.
//!
//! The game stops saying it: from the moment the lap is spoilt the page has −1
//! for the running time and for the sectors, while the game's own screen counts
//! on. The lap's whole time comes back at the line, 2:48.060 on both for one
//! cut on the first lap of a race, 25 December 2026. In between, the time is
//! kept here, by the game's own seconds.

use super::layout::{self as at, player};
use crate::games::page::{f32_at, f64_at, i32_at, ms_of};
use crate::games::reading::Session;

/// Rolling behind the leader, or waiting for the lights: the lap's clock starts
/// with the green light and not before.
pub fn before_the_green(p: &[u8]) -> bool {
    matches!(i32_at(p, at::PHASE), 1..=4)
}

#[derive(Default)]
pub struct LapClock {
    /// Which lap of which session this is all about.
    lap: Option<(i32, i32)>,
    /// When its clock was at nought, by the game's seconds.
    began: Option<f64>,
    now: f64,
    sector: i32,
    /// When the first two sectors ended, from the start of the lap.
    ends: [Option<f64>; 2],
}

impl LapClock {
    /// Put the running time and the last sector's on a session that lost them.
    pub fn keep(&mut self, p: &[u8], session: &mut Session) {
        let now = f64_at(p, player::SECONDS);
        let lap = (i32_at(p, at::SESSION), session.completed_laps);
        let running = matches!(i32_at(p, at::PHASE), 5 | 6) && i32_at(p, at::IN_GARAGE) != 1;
        if self.lap != Some(lap) || now < self.now || !running {
            // A lap cut near its end spoils the next one too, and that one has
            // no time on the page from its first metre.
            let over_the_line = self.lap == Some((lap.0, lap.1 - 1))
                && running
                && (0.0..0.5).contains(&(now - self.now))
                && session.track_position < 0.05;
            *self = Self {
                lap: Some(lap),
                began: over_the_line.then(|| now - past_the_line(p)),
                sector: session.current_sector,
                ..Self::default()
            };
        }
        self.now = now;

        let said = f64::from(f32_at(p, at::CURRENT_LAP));
        if said >= 0.0 {
            self.began = Some(now - said);
        }
        let before = std::mem::replace(&mut self.sector, session.current_sector);
        let Some(began) = self.began.filter(|_| running) else {
            return;
        };
        let since = now - began;
        if session.current_sector == before + 1
            && let Some(end) = self.ends.get_mut(before as usize)
        {
            *end = Some(since);
        }

        if said < 0.0 {
            session.current_lap_ms = ms_of(since);
        }
        if session.last_sector_ms <= 0 {
            session.last_sector_ms = match (session.current_sector, self.ends) {
                (1, [Some(first), _]) => ms_of(first),
                (2, [Some(first), Some(second)]) => ms_of(second - first),
                _ => 0,
            };
        }
    }
}

/// How long ago the car went over the line.
fn past_the_line(p: &[u8]) -> f64 {
    let gone = f32_at(p, at::LAP_FRACTION) * f32_at(p, at::LAYOUT_LENGTH);
    match f32_at(p, at::SPEED).abs() {
        speed if speed > 1.0 && gone > 0.0 => f64::from(gone / speed).min(0.5),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::super::names::tests::some;
    use super::super::reading::{reading_of, tests::a_page};
    use super::*;

    fn put(page: &mut [u8], offset: usize, value: f32) {
        page[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn put_i32(page: &mut [u8], offset: usize, value: i32) {
        page[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// A drive at 40 m/s round four kilometres: a hundred seconds a lap.
    struct Drive(Vec<u8>, LapClock);

    impl Drive {
        fn new() -> Self {
            let mut p = a_page();
            put_i32(&mut p, at::PHASE, 5);
            put(&mut p, at::SPEED, 40.0);
            for sectors in [at::LAST_SECTORS, at::CURRENT_SECTORS] {
                (0..3).for_each(|n| put(&mut p, sectors + n * 4, -1.0));
            }
            Self(p, LapClock::default())
        }

        /// `since` seconds into lap `lap`, and what the page says of its time.
        fn at(&mut self, lap: i32, since: f32, said: f32) -> Session {
            let p = &mut self.0;
            let seconds = 1_000.0 + f64::from(lap) * 100.0 + f64::from(since);
            p[player::SECONDS..player::SECONDS + 8].copy_from_slice(&seconds.to_le_bytes());
            put_i32(p, at::COMPLETED_LAPS, lap);
            put(p, at::LAP_FRACTION, since / 100.0);
            let sector = [30.0, 70.0].iter().filter(|&&end| since >= end).count();
            put_i32(p, at::TRACK_SECTOR, [1, 2, 0][sector]);
            put(p, at::CURRENT_LAP, said);
            let mut session = reading_of(p, &some()).expect("a car").session;
            self.1.keep(p, &mut session);
            session
        }
    }

    #[test]
    fn a_spoilt_lap_is_timed_on_and_so_are_its_sectors() {
        let mut drive = Drive::new();
        assert_eq!(drive.at(2, 10.0, 10.0).current_lap_ms, 10_000);
        assert_eq!(drive.at(2, 12.5, -1.0).current_lap_ms, 12_500);
        assert_eq!(drive.at(2, 29.9, -1.0).last_sector_ms, 0);
        let second = drive.at(2, 30.0, -1.0);
        assert!((second.last_sector_ms - 30_000).abs() <= 2, "{second:?}");
        let third = drive.at(2, 70.0, -1.0);
        assert!((third.last_sector_ms - 40_000).abs() <= 2, "{third:?}");
        assert_eq!(third.current_lap_ms, 70_000);
        // The next lap is not timed by the start of this one, and nobody saw
        // its own.
        assert_eq!(drive.at(3, 1.0, -1.0).current_lap_ms, 0);
        assert_eq!(drive.at(3, 2.0, 2.0).current_lap_ms, 2_000);
    }

    #[test]
    fn a_lap_spoilt_by_the_one_before_is_timed_from_the_line() {
        let mut drive = Drive::new();
        drive.at(1, 99.95, -1.0);
        let begun = drive.at(2, 0.05, -1.0);
        assert!((begun.current_lap_ms - 50).abs() <= 2, "{begun:?}");
        let later = drive.at(2, 12.0, -1.0);
        assert!((later.current_lap_ms - 12_000).abs() <= 2, "{later:?}");
    }

    #[test]
    fn a_lap_whose_start_nobody_saw_has_no_time() {
        let mut drive = Drive::new();
        let out_lap = drive.at(0, 35.0, -1.0);
        assert_eq!((out_lap.current_lap_ms, out_lap.last_sector_ms), (0, 0));

        // Nor one begun again from the garage, or before the lights.
        assert_eq!(drive.at(0, 36.0, 36.0).current_lap_ms, 36_000);
        put_i32(&mut drive.0, at::IN_GARAGE, 1);
        assert_eq!(drive.at(0, 37.0, -1.0).current_lap_ms, 0);
        put_i32(&mut drive.0, at::IN_GARAGE, 0);
        assert_eq!(drive.at(0, 38.0, -1.0).current_lap_ms, 0);
        assert_eq!(drive.at(0, 39.0, 39.0).current_lap_ms, 39_000);
        put_i32(&mut drive.0, at::PHASE, 3);
        assert_eq!(drive.at(0, 40.0, -1.0).current_lap_ms, 0);
    }

    #[test]
    fn what_the_game_says_is_left_alone() {
        let mut drive = Drive::new();
        put(&mut drive.0, at::CURRENT_SECTORS, 31.5);
        drive.at(2, 29.0, 29.0);
        let session = drive.at(2, 31.0, 31.0);
        assert_eq!(
            (session.current_lap_ms, session.last_sector_ms),
            (31_000, 31_500)
        );
    }
}
