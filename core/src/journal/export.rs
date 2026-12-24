//! The journal as Markdown and as CSV.
//!
//! Markdown is one car at one circuit, to read or to show somebody. CSV is
//! every session there is, one row each, to do sums on — so its headings are
//! fixed and in English, and a missing figure is an empty cell and never a
//! nought.

use super::progress::Speed;
use super::store::Journal;
use super::{Place, plan, words};
use crate::coach::seconds;
use crate::consistency::lap_time;
use crate::i18n::{Translate, tr_fmt};
use std::path::{Path, PathBuf};

/// Text that cannot end a table cell or start a heading of its own.
fn cell(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('<', "&lt;")
}

/// One place's progress as a page of Markdown.
pub fn markdown(journal: &Journal, place: &Place, ru: bool) -> String {
    let (progress, habits, plan) = plan::read(journal, place, ru);
    let time = |ms: Option<i32>| ms.map_or("—".to_string(), lap_time);
    let mut out = format!(
        "# {} — {}\n\n{} · {}\n",
        words::TITLE.tr(ru),
        cell(&place.circuit_name()),
        cell(&place.car_name()),
        cell(&game_name(&place.game)),
    );
    let heading = |out: &mut String, text: &str| {
        out.push_str(&format!("\n## {}\n\n", text.tr(ru)));
    };

    heading(&mut out, words::PLAN);
    for task in &plan.tasks {
        out.push_str(&format!(
            "- **{}**\n  - {}: {}\n  - {}: {}\n  - {}: {}\n  - {}: {}\n",
            cell(&task.what),
            words::WHERE.tr(ru),
            task.place,
            words::WHY.tr(ru),
            task.why,
            words::WORTH.tr(ru),
            tr_fmt(words::A_LAP, ru, &[&seconds(task.worth_ms, ru)]),
            words::CHECK.tr(ru),
            task.check,
        ));
    }
    if let Some(instead) = &plan.instead {
        out.push_str(&format!("{instead}\n"));
    }

    heading(&mut out, words::TREND);
    out.push_str(&format!(
        "- {}\n{}\n{}\n",
        progress.pace.pace(ru),
        progress
            .steadiness_line(ru)
            .map_or(String::new(), |line| format!("- {line}\n")),
        words::CAVEAT.tr(ru)
    ));

    heading(&mut out, words::WEAK_CORNERS);
    if progress.weak.is_empty() {
        out.push_str(&format!("{}\n", progress.no_weak_corners(ru)));
    }
    for corner in &progress.weak {
        out.push_str(&format!(
            "- {} — {}: {}\n",
            corner.name(ru),
            corner.how_often(ru),
            corner.why(ru)
        ));
    }

    let mended = progress.put_right(ru);
    if !mended.is_empty() {
        heading(&mut out, words::PUT_RIGHT);
        for one in mended {
            out.push_str(&format!("- {}\n", cell(&one)));
        }
    }
    if !habits.is_empty() {
        heading(&mut out, words::HABITS);
        for habit in &habits {
            out.push_str(&format!("- {}\n", habit.said(ru)));
        }
    }

    heading(&mut out, words::SESSIONS);
    out.push_str(&format!(
        "| {} | {} | {} | {} | {} |\n|---|---|---|---|---|\n",
        words::WHEN.tr(ru),
        words::LAPS.tr(ru),
        words::BEST.tr(ru),
        words::TYPICAL.tr(ru),
        words::SPREAD.tr(ru),
    ));
    for session in journal.at(place).iter().rev() {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            session.started.date_time(),
            session.laps,
            time(session.best_ms),
            time(session.typical_ms),
            session
                .spread_ms
                .map_or("—".to_string(), |ms| seconds(ms, ru)),
        ));
    }
    out.push_str(&format!("\n{}\n", words::LOCAL_ONLY.tr(ru)));
    out
}

fn game_name(id: &str) -> String {
    crate::games::registry::by_id(id)
        .map(|game| game.name.to_string())
        .unwrap_or_else(|| id.to_string())
}

/// One field of a CSV, quoted when it has to be.
///
/// **A name that starts like a formula is not one.** A car called `=…` came
/// from a mod's folder, and a spreadsheet would run it; the apostrophe is how
/// every one of them is told that it is text.
fn field(text: &str) -> String {
    let text = if text.starts_with(['=', '+', '-', '@']) {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if text.contains([',', '"', '\n', '\r', ';']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// Every session, oldest first, a row each.
pub fn csv(journal: &Journal) -> String {
    let mut out = String::from(
        "started,game,car,circuit,layout,laps,racing_laps,best_ms,typical_ms,spread_ms,\
         sector1_ms,sector2_ms,sector3_ms,air_c,road_c,grip_percent,fuel_per_lap,\
         worst_corner,worst_corner_at_percent,worst_corner_lost_ms,worst_corner_speed,worst_corner_cause\n",
    );
    let whole = |value: Option<i32>| value.map(|v| v.to_string()).unwrap_or_default();
    let part = |value: Option<f32>| value.map(|v| format!("{v:.2}")).unwrap_or_default();
    for entry in journal.entries.iter().rev() {
        let session = &entry.session;
        let worst = session
            .corners
            .iter()
            .max_by_key(|corner| corner.lost_ms)
            .filter(|corner| corner.lost_ms > 0);
        let row = [
            session.started.date_time(),
            field(&session.game),
            field(&session.car),
            field(&session.circuit),
            field(&session.layout),
            session.laps.to_string(),
            session.racing_laps.to_string(),
            whole(session.best_ms),
            whole(session.typical_ms),
            whole(session.spread_ms),
            whole(session.best_sectors[0]),
            whole(session.best_sectors[1]),
            whole(session.best_sectors[2]),
            part(session.conditions.air_c),
            part(session.conditions.road_c),
            part(session.conditions.grip),
            part(session.fuel_per_lap),
            worst.map(|c| format!("T{}", c.number)).unwrap_or_default(),
            worst
                .map(|c| format!("{:.1}", c.apex * 100.0))
                .unwrap_or_default(),
            worst.map(|c| c.lost_ms.to_string()).unwrap_or_default(),
            worst
                .filter(|c| c.min_speed > 0.0)
                .map(|c| {
                    match Speed::of(c.min_speed) {
                        Speed::Slow => "slow",
                        Speed::Medium => "medium",
                        Speed::Fast => "fast",
                    }
                    .to_string()
                })
                .unwrap_or_default(),
            worst
                .and_then(|c| c.cause)
                .map(|cause| cause.what.named(false).to_string())
                .unwrap_or_default(),
        ];
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

/// Write an export under a dated name beside the session reports, and say
/// where. Two in one second are two files.
pub fn save(folder: &Path, text: &str, extension: &str) -> std::io::Result<PathBuf> {
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let mut path = folder.join(format!("progress_{stamp}.{extension}"));
    let mut nth = 2;
    while path.exists() {
        path = folder.join(format!("progress_{stamp}_{nth}.{extension}"));
        nth += 1;
    }
    crate::atomic_file::write_atomic(&path, text.as_bytes())?;
    Ok(path)
}
