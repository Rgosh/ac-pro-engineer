//! The circuits this driver has been round, kept for the next time.
//!
//! Assetto Corsa and rFactor 2 keep the line of a track where this program
//! can read it. No other game does, so there the map was drawn from the lap
//! just driven, and forgotten when the window closed: every evening began with
//! an empty page. What the car did is a survey of the road, with its height,
//! and it is the same road tomorrow.
//!
//! **Only what the game's own files do not say.** [`recall`] is asked where
//! there are none. And only a whole, clean lap: [`line_of`] refuses one that
//! goes through the pits, jumps, or does not come back to where it began.

use crate::games::reading::{COORD_X, COORD_Y, COORD_Z, Session};
use crate::track::{LinePoint, TrackData};
use std::path::{Path, PathBuf};

/// What [`TrackData::source`] says of a line that was driven.
pub const DRIVEN: &str = "driven";

/// A point every so many metres: a hairpin keeps its shape, and the
/// Nordschleife is four thousand of them.
const EVERY_M: f32 = 5.0;
/// Further than any car goes between two looks at it: 400 km/h, and half a
/// second of the game standing still.
const JUMP_M: f32 = 60.0;
/// How far the end of a lap may be from its start and still be the same place.
const MEETS_M: f32 = 120.0;
/// The shortest circuit there is.
const SHORTEST_M: f32 = 300.0;
/// Two layouts under one name differ by more than this, and two laps of one
/// layout by less.
const SAME_ROAD: f32 = 0.02;

/// The road, out of one lap's log, or `None` where the lap is no survey of it.
pub fn line_of(lap: &[Session]) -> Option<Vec<LinePoint>> {
    let mut line: Vec<LinePoint> = Vec::new();
    let mut before: Option<[f32; 3]> = None;
    let mut metres = 0.0;
    for now in lap {
        let at = now.car_position_m;
        // Exactly the origin is a game that has not said yet.
        if at == [0.0; 3] || at.iter().any(|axis| !axis.is_finite()) {
            continue;
        }
        if now.in_pit_lane {
            return None;
        }
        if let Some(before) = before {
            let step = (at[COORD_X] - before[COORD_X]).hypot(at[COORD_Z] - before[COORD_Z]);
            if step > JUMP_M {
                return None;
            }
            metres += step;
        }
        before = Some(at);
        if line
            .last()
            .is_none_or(|last| metres - last.metres >= EVERY_M)
        {
            line.push(LinePoint {
                x: at[COORD_X],
                y: at[COORD_Y],
                z: at[COORD_Z],
                metres,
            });
        }
    }
    let (first, last) = (line.first()?, line.last()?);
    let closes = (first.x - last.x).hypot(first.z - last.z) <= MEETS_M;
    (closes && metres >= SHORTEST_M).then_some(line)
}

/// What the program keeps of a circuit that was driven.
pub fn driven(line: Vec<LinePoint>) -> TrackData {
    TrackData {
        source: DRIVEN.to_string(),
        ai_line: line,
        ..TrackData::default()
    }
}

/// Keep a circuit, unless it is kept already. Whether it was written.
pub fn remember(game: &str, track: &str, layout: &str, line: &[LinePoint]) -> bool {
    remember_in(&folder(), game, track, layout, line)
}

/// A circuit from an earlier drive, or nothing.
pub fn recall(game: &str, track: &str, layout: &str) -> TrackData {
    recall_in(&folder(), game, track, layout)
}

fn folder() -> PathBuf {
    crate::config::app_dir().join("circuits")
}

fn remember_in(at: &Path, game: &str, track: &str, layout: &str, line: &[LinePoint]) -> bool {
    let Some(file) = file_of(at, game, track, layout) else {
        return false;
    };
    let length = |line: &[LinePoint]| line.last().map_or(0.0, |last| last.metres);
    let (kept, now) = (
        length(&recall_in(at, game, track, layout).ai_line),
        length(line),
    );
    // Another length is another layout the game gives the same name.
    if now <= 0.0 || (kept > 0.0 && (now / kept - 1.0).abs() < SAME_ROAD) {
        return false;
    }
    let Ok(said) = serde_json::to_vec(&driven(line.to_vec())) else {
        return false;
    };
    match crate::atomic_file::write_atomic(&file, &said) {
        Ok(()) => true,
        Err(why) => {
            tracing::warn!("a circuit could not be kept: {why}");
            false
        }
    }
}

fn recall_in(at: &Path, game: &str, track: &str, layout: &str) -> TrackData {
    file_of(at, game, track, layout)
        .and_then(|file| std::fs::read(file).ok())
        .and_then(|said| serde_json::from_slice(&said).ok())
        .unwrap_or_default()
}

/// One file a layout, under a name any disk takes.
fn file_of(at: &Path, game: &str, track: &str, layout: &str) -> Option<PathBuf> {
    let plain = |said: &str| -> String {
        let letters = said.trim().to_lowercase();
        letters
            .chars()
            .map(|one| if one.is_alphanumeric() { one } else { '_' })
            .take(80)
            .collect()
    };
    let (game, track, layout) = (plain(game), plain(track), plain(layout));
    if game.is_empty() || track.is_empty() {
        return None;
    }
    let name = match layout.is_empty() {
        true => format!("{track}.json"),
        false => format!("{track}-{layout}.json"),
    };
    Some(at.join(game).join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round circuit of `radius` metres, its far side ten metres up.
    fn round(radius: f32) -> Vec<Session> {
        (0..2000)
            .map(|step| {
                let turn = step as f32 / 2000.0 * std::f32::consts::TAU;
                Session {
                    car_position_m: [
                        500.0 + radius * turn.cos(),
                        5.0 - 5.0 * turn.cos(),
                        radius * turn.sin(),
                    ],
                    ..Session::default()
                }
            })
            .collect()
    }

    #[test]
    fn a_whole_lap_is_the_road_with_its_height() {
        let line = line_of(&round(500.0)).expect("a circuit");
        let length = line.last().map_or(0.0, |last| last.metres);
        assert!((length - 3141.6).abs() < 10.0, "{length}");
        assert!((500..=640).contains(&line.len()), "{}", line.len());
        let high = line.iter().map(|one| one.y).fold(f32::MIN, f32::max);
        assert!((high - 10.0).abs() < 0.1, "{high}");
        assert!(line.windows(2).all(|two| two[0].metres < two[1].metres));
    }

    #[test]
    fn a_lap_that_is_no_survey_is_refused() {
        let half = &round(500.0)[..1000];
        assert!(line_of(half).is_none(), "it does not come back");
        let mut pits = round(500.0);
        pits[1900].in_pit_lane = true;
        assert!(line_of(&pits).is_none(), "through the pits");
        let mut thrown = round(500.0);
        thrown[700].car_position_m[0] += 400.0;
        assert!(line_of(&thrown).is_none(), "put back on the road");
        assert!(line_of(&[Session::default(); 300]).is_none(), "no position");
        assert!(line_of(&[]).is_none());
    }

    #[test]
    fn a_circuit_is_there_the_next_evening() {
        let at = std::env::temp_dir().join(format!("pe-circuits-{}", std::process::id()));
        let line = line_of(&round(500.0)).expect("a circuit");
        let track = "Autodromo / Monza: \"GP\"";
        assert!(recall_in(&at, "lmu", track, "").is_empty());
        assert!(remember_in(&at, "lmu", track, "", &line));
        let kept = recall_in(&at, "lmu", track, "");
        assert_eq!(
            (kept.ai_line.len(), kept.source.as_str()),
            (line.len(), DRIVEN)
        );
        assert!(recall_in(&at, "acc", track, "").is_empty(), "another game");
        assert!(recall_in(&at, "lmu", track, "short").is_empty());

        // The same road again is not written; another one under its name is.
        let wider = line_of(&round(503.0)).expect("a circuit");
        assert!(!remember_in(&at, "lmu", track, "", &wider));
        let other = line_of(&round(400.0)).expect("a circuit");
        assert!(remember_in(&at, "lmu", track, "", &other));
        assert!(!remember_in(&at, "lmu", " ", "", &line), "no name");
        let _ = std::fs::remove_dir_all(&at);
    }
}
