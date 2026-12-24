//! PROGRESS: the driver's journal, as much of it as a terminal has room for.
//!
//! The plan first, because it is what somebody does something with; then
//! whether they are getting quicker, and the corners behind it. The chart, the
//! list of sessions, deleting and exporting are the window's. Every word and
//! every figure is `ac_core::journal`'s, so the two cannot disagree.

use crate::AppState;
use ac_core::i18n::{Translate, tr_fmt};
use ac_core::journal::plan::{self, Plan};
use ac_core::journal::progress::{Habit, Progress, Trend};
use ac_core::journal::store::{Journal, Store};
use ac_core::journal::{Place, words};
use ratatui::{prelude::*, widgets::*};
use std::sync::mpsc::{Receiver, channel};

/// What was read of the journal, and what was worked out from it.
///
/// **Read on a thread of its own.** It is hundreds of small files, and this
/// program draws and reads the game on one.
#[derive(Default)]
pub struct ProgressView {
    journal: Option<Journal>,
    coming: Option<Receiver<Journal>>,
    /// Set until a read has been started for it.
    stale: bool,
    shown: Option<Shown>,
}

struct Shown {
    place: Place,
    ru: bool,
    progress: Progress,
    habits: Vec<Habit>,
    plan: Plan,
}

impl ProgressView {
    /// A page was written, or the tab was opened: look at the disk again.
    pub fn read_again(&mut self) {
        self.stale = true;
    }

    /// Take what has arrived, and ask when there is reason to.
    fn catch_up(&mut self, store: &Store) {
        if let Some(journal) = self
            .coming
            .as_ref()
            .and_then(|coming| coming.try_recv().ok())
        {
            self.journal = Some(journal);
            self.shown = None;
            self.coming = None;
        }
        if self.coming.is_none() && (self.stale || self.journal.is_none()) {
            self.stale = false;
            let (send, receive) = channel();
            let store = store.clone();
            std::thread::spawn(move || {
                // Nobody waiting any more is the program closing.
                let _ = send.send(store.read());
            });
            self.coming = Some(receive);
        }
    }

    /// Work out the place on the screen, when it or the pages are new.
    fn work_out(&mut self, driving: Option<Place>, ru: bool) {
        let Some(journal) = &self.journal else { return };
        let places = journal.places();
        let place = driving
            .filter(|place| places.iter().any(|(there, _)| there == place))
            .or_else(|| places.first().map(|(place, _)| place.clone()));
        let Some(place) = place else { return };
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.place == place && shown.ru == ru)
        {
            return;
        }
        let (progress, habits, plan) = plan::read(journal, &place, ru);
        self.shown = Some(Shown {
            place,
            ru,
            progress,
            habits,
            plan,
        });
    }
}

pub fn render(f: &mut Frame<'_>, area: Rect, app: &AppState) {
    let ru = app.config.language == ac_core::config::Language::Russian;
    let mut view = app.ui_state.analysis.progress.borrow_mut();
    view.catch_up(app.journal.store());
    let driving = app.reading.as_ref().map(|reading| Place {
        game: app.game.id.to_string(),
        car: reading.fixed.car_model.clone(),
        circuit: reading.fixed.track.clone(),
        layout: reading.fixed.track_config.clone(),
    });
    view.work_out(driving, ru);

    let theme = &app.ui_state.theme;
    let colours = Colours {
        text: app.ui_state.get_color(&theme.text),
        highlight: app.ui_state.get_color(&theme.highlight),
    };
    let lines = lines(&view, app.config.keep_journal, ru, colours);
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), area);
}

#[derive(Clone, Copy)]
struct Colours {
    text: Color,
    highlight: Color,
}

/// The whole tab, as lines. Apart from the frame so it can be tested without
/// one.
fn lines(view: &ProgressView, wanted: bool, ru: bool, colours: Colours) -> Vec<Line<'static>> {
    let dim = Style::default().fg(Color::DarkGray);
    let text = Style::default().fg(colours.text);
    let title = Style::default()
        .fg(colours.highlight)
        .add_modifier(Modifier::BOLD);
    let mut out: Vec<Line<'static>> = Vec::new();
    if !wanted {
        out.push(Line::styled(
            words::SWITCHED_OFF.tr(ru),
            Style::default().fg(Color::Yellow),
        ));
    }
    let Some(journal) = &view.journal else {
        out.push(Line::styled(words::READING.tr(ru), dim));
        return out;
    };
    let Some(shown) = view.shown.as_ref().filter(|_| !journal.entries.is_empty()) else {
        out.push(Line::styled(words::EMPTY.tr(ru), title));
        out.push(Line::styled(words::EMPTY_WHY.tr(ru), text));
        out.push(Line::styled(words::LOCAL_ONLY.tr(ru), dim));
        return out;
    };

    out.push(Line::styled(
        format!(
            "{} — {}",
            shown.place.circuit_name(),
            shown.place.car_name()
        ),
        text.add_modifier(Modifier::BOLD),
    ));
    out.push(Line::default());

    out.push(Line::styled(words::PLAN.tr(ru), title));
    if let Some(instead) = &shown.plan.instead {
        out.push(Line::styled(instead.clone(), text));
    }
    for (at, task) in shown.plan.tasks.iter().enumerate() {
        out.push(Line::styled(
            format!("{}. {}", at + 1, task.what),
            text.add_modifier(Modifier::BOLD),
        ));
        let worth = tr_fmt(
            words::A_LAP,
            ru,
            &[&format!("{:.2} s", task.worth_ms as f32 / 1000.0)],
        );
        out.push(Line::styled(
            format!("{} · {worth} · {}", task.place, task.why),
            text,
        ));
        out.push(Line::styled(
            format!("{}: {}", words::CHECK.tr(ru), task.check),
            dim,
        ));
    }
    out.push(Line::default());

    out.push(Line::styled(words::TREND.tr(ru), title));
    let pace = match shown.progress.pace {
        Trend::Better { .. } => Style::default().fg(Color::Green),
        Trend::Worse { .. } => Style::default().fg(Color::Yellow),
        _ => text,
    };
    out.push(Line::styled(shown.progress.pace.pace(ru), pace));
    out.extend(
        shown
            .progress
            .steadiness_line(ru)
            .map(|line| Line::styled(line, text)),
    );
    for mended in shown.progress.put_right(ru) {
        out.push(Line::styled(mended, Style::default().fg(Color::Green)));
    }
    if !shown.habits.is_empty() {
        out.push(Line::default());
        out.push(Line::styled(words::HABITS.tr(ru), title));
        for habit in &shown.habits {
            out.push(Line::styled(habit.said(ru), text));
        }
    }
    out.push(Line::default());
    if journal.damaged > 0 {
        out.push(Line::styled(
            tr_fmt(words::DAMAGED, ru, &[&journal.damaged.to_string()]),
            Style::default().fg(Color::Yellow),
        ));
    }
    out.push(Line::styled(words::LOCAL_ONLY.tr(ru), dim));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_core::journal::Session;

    fn said(journal: Journal, wanted: bool, ru: bool) -> String {
        let mut view = ProgressView {
            journal: Some(journal),
            ..Default::default()
        };
        view.work_out(None, ru);
        let colours = Colours {
            text: Color::White,
            highlight: Color::Cyan,
        };
        lines(&view, wanted, ru, colours)
            .iter()
            .map(|line| format!("{line}\n"))
            .collect()
    }

    fn session(circuit: &str) -> Session {
        Session {
            game: "acc".into(),
            car: "a_car".into(),
            circuit: circuit.into(),
            laps: 5,
            racing_laps: 5,
            best_ms: Some(90_000),
            typical_ms: Some(90_300),
            ..Default::default()
        }
    }

    /// The tab explains itself with nothing in it, and says where it is kept
    /// either way.
    #[test]
    fn an_empty_journal_says_what_will_be_here() {
        for ru in [false, true] {
            let empty = said(Journal::default(), true, ru);
            assert!(empty.contains(words::EMPTY_WHY.tr(ru)), "{empty}");
            assert!(empty.contains(words::LOCAL_ONLY.tr(ru)), "{empty}");
            assert!(!empty.contains(words::SWITCHED_OFF.tr(ru)), "{empty}");
            let off = said(Journal::default(), false, ru);
            assert!(off.contains(words::SWITCHED_OFF.tr(ru)), "{off}");
        }
    }

    /// One session is shown for what it is: a session, and not a trend.
    #[test]
    fn the_newest_place_is_shown_and_one_session_is_not_a_trend() {
        let shown = said(
            Journal::of(vec![session("old"), session("new")]),
            true,
            false,
        );
        assert!(shown.contains("new — a car"), "{shown}");
        assert!(shown.contains("1 of the 4 sessions"), "{shown}");
        assert!(shown.contains(words::PLAN), "{shown}");
        assert!(shown.contains(words::LOCAL_ONLY), "{shown}");
    }
}
