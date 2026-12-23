//! The race plan on the STRATEGY tab, in as few lines as it can be said.
//!
//! The words and the numbers are `ac_core::race_plan`'s, the same ones RG Pro
//! Engineer draws. The driver types the race there or into `race_plan.json`;
//! a form does not fit in a tab that has to stay readable at a glance.

use crate::AppState;
use ac_core::race_plan::live::Board;
use ac_core::race_plan::{Plan, Plans, say};
use ratatui::{prelude::*, widgets::*};

pub fn render(f: &mut Frame<'_>, area: Rect, app: &AppState) {
    let theme = &app.ui_state.theme;
    let ru = app.config.language == ac_core::config::Language::Russian;
    let block = Block::default()
        .title(say::word("RACE PLAN", ru))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(app.ui_state.get_color(&theme.border)))
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let Some(board) = app.race_plan.board() else {
        return;
    };
    let lines = match &board.outcome {
        Ok(plans) => lines(board, plans, inner.width as usize, ru),
        Err(cannot) => vec![
            Line::from(Span::styled(
                cannot.say(ru),
                Style::default().fg(Color::Yellow),
            )),
            Line::from(Span::styled(
                say::word(
                    "Type the race into RG Pro Engineer's STRATEGY, or into race_plan.json.",
                    ru,
                ),
                Style::default().fg(Color::DarkGray),
            )),
        ],
    };
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}

/// Most urgent first: a short panel cuts the end off, and the end is how sure
/// it is rather than what to do.
fn lines(board: &Board, plans: &Plans, width: usize, ru: bool) -> Vec<Line<'static>> {
    let quiet = Style::default().fg(Color::DarkGray);
    let mut lines = Vec::new();
    let followed = plans.followed(board.facts.typed.follow);

    if let Some(live) = &board.live {
        lines.push(Line::from(Span::styled(
            live.verdict.say(ru),
            Style::default()
                .fg(match live.verdict.broken() {
                    true => Color::Red,
                    false => Color::Green,
                })
                .add_modifier(Modifier::BOLD),
        )));
    }
    if let Some(plan) = followed {
        let next = board
            .live
            .as_ref()
            .and_then(|live| live.next)
            .or_else(|| plan.stops.first().copied());
        match next {
            Some(stop) => {
                lines.push(Line::from(Span::styled(
                    stop.say(ru),
                    Style::default().fg(Color::White),
                )));
                lines.push(Line::from(Span::styled(stop.say_window(ru), quiet)));
            }
            None => lines.push(Line::from(
                say::word("No stop: one tank and one set of tyres reach the flag.", ru).to_string(),
            )),
        }
        lines.push(timeline(plan, width));
    }
    for plan in &plans.plans {
        let mine = board.facts.typed.follow == Some(plan.kind);
        lines.push(Line::from(vec![
            Span::styled(
                format!(
                    "{} {:<22}",
                    if mine { "▶" } else { "·" },
                    plan.kind.name(ru)
                ),
                Style::default().fg(if mine { Color::Cyan } else { Color::Gray }),
            ),
            Span::styled(
                format!(
                    "{}: {}  {}: {}  {}",
                    say::word("Stops", ru),
                    plan.stops.len(),
                    say::word("Laps", ru),
                    plan.laps - plan.from_lap,
                    say::clock(plan.total_s)
                ),
                Style::default().fg(Color::White),
            ),
        ]));
    }
    if let Some(live) = &board.live {
        if let Some(saving) = &live.saving {
            lines.push(Line::from(saving.say(ru)));
        }
        if let Some(cost) = &live.stop_now {
            lines.push(Line::from(cost.say(ru)));
        }
    }
    lines.push(Line::from(Span::styled(plans.confidence.say(ru), quiet)));
    lines
}

/// Stints as bars, a stop between them, the window a lighter shade.
fn timeline(plan: &Plan, width: usize) -> Line<'static> {
    let race = plan.laps.saturating_sub(plan.from_lap).max(1);
    let cells = width.clamp(10, 200);
    // A stop is made at the end of its lap, so it is the last cell of it:
    // one cell, however long the lap is drawn.
    let end_of = |lap: u32| {
        let done = lap.saturating_sub(plan.from_lap).min(race) as usize;
        (done * cells).div_ceil(race as usize).saturating_sub(1)
    };
    let mut spans: Vec<Span<'static>> = Vec::with_capacity(cells);
    for cell in 0..cells {
        let stop = plan.stops.iter().any(|stop| end_of(stop.lap) == cell);
        let open = plan.stops.iter().any(|stop| {
            (end_of(stop.window.earliest)..=end_of(stop.window.latest)).contains(&cell)
        });
        spans.push(match (stop, open) {
            (true, _) => Span::styled("┃", Style::default().fg(Color::White)),
            (false, true) => Span::styled("▒", Style::default().fg(Color::Yellow)),
            (false, false) => Span::styled("█", Style::default().fg(Color::Blue)),
        });
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_core::race_plan::{Kind, Typed};
    use ratatui::backend::TestBackend;

    fn drawn(app: &AppState, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a terminal");
        terminal.draw(|f| render(f, f.size(), app)).expect("drawn");
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    /// Typed by hand with no game at all: a plan is worth having before the
    /// race, and a reason why there is none is worth as much.
    #[test]
    fn the_plan_is_drawn_or_the_reason_there_is_none() {
        let mut app = AppState::new();
        app.config.language = ac_core::config::Language::English;
        app.plan_the_race();
        assert!(drawn(&app, 80, 12).contains("Cannot plan because"));

        app.race_typed = Typed {
            race_laps: Some(40),
            tank_l: Some(60.0),
            fuel_per_lap_l: Some(2.5),
            lap_time_s: Some(100.0),
            follow: Some(Kind::Fastest),
            ..Typed::default()
        };
        app.plan_the_race();
        let screen = drawn(&app, 100, 16);
        for word in ["FASTEST", "SAFEST", "Window: laps", "▒", "is assumed"] {
            assert!(screen.contains(word), "{word} is not in {screen}");
        }
        assert_eq!(screen.matches('┃').count(), 1, "one stop, one mark");
        app.config.language = ac_core::config::Language::Russian;
        assert_ne!(drawn(&app, 100, 16), screen);
        for (width, height) in [(1, 1), (3, 3), (12, 4), (300, 60)] {
            let _ = drawn(&app, width, height);
        }
    }
}
