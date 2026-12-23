use crate::AppState;
use ac_core::i18n::{Translate, tr_fmt};
use ac_core::setup_manager::CarSetup;
use ratatui::{prelude::*, widgets::*};

/// Narrowest area this tab can lay out. Below it the status corner, the hint
/// line and the two columns all overlap, and the arithmetic that positions
/// them starts subtracting past zero.
const MIN_WIDTH: u16 = 24;
/// The block borders take two rows and the hint line a third.
const MIN_HEIGHT: u16 = 4;

pub fn render(f: &mut Frame<'_>, area: Rect, app: &AppState) {
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        return;
    }

    let theme = &app.ui_state.theme;
    let lang = &app.config.language;

    let main_block = Block::default()
        .title("SETUP".tr_lang(lang).to_string())
        .borders(Borders::ALL)
        .border_style(Style::default().fg(app.ui_state.get_color(&theme.border)));

    let inner = main_block.inner(area);
    f.render_widget(main_block, area);

    let fetch_state = app
        .setup_manager
        .fetch_state
        .lock()
        .map(|s| s.clone())
        .unwrap_or(ac_core::setup_manager::FetchState::Idle);

    match fetch_state {
        ac_core::setup_manager::FetchState::Loading | ac_core::setup_manager::FetchState::Idle => {
            let tick = *app
                .setup_manager
                .loading_tick
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
            let frame = frames[tick % frames.len()];
            let spinner_text = format!(" {} Loading... ", frame);
            let spinner = Paragraph::new(spinner_text)
                .style(
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                )
                .alignment(Alignment::Right);

            let spinner_area = Rect {
                x: area.x + area.width.saturating_sub(15),
                y: area.y,
                width: 14,
                height: 1,
            };
            f.render_widget(spinner, spinner_area);
        }
        ac_core::setup_manager::FetchState::Failed { .. } => {
            let err_text = " ⚠ Cloud Error ".to_string();
            let err_widget = Paragraph::new(err_text)
                .style(Style::default().fg(Color::Red))
                .alignment(Alignment::Right);
            let err_area = Rect {
                x: area.x + area.width.saturating_sub(20),
                y: area.y,
                width: 19,
                height: 1,
            };
            f.render_widget(err_widget, err_area);
        }
        ac_core::setup_manager::FetchState::Ready => {}
    }

    let is_browser = *app
        .setup_manager
        .browser_active
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let current_car = app
        .setup_manager
        .current_car
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();

    // The key hint is drawn by `ui::widgets::render_tab_hints` on the status
    // row now, from the bindings themselves. The version that lived here was
    // hand-typed, and it promised `'D' - Download` on the list screen, where D
    // reached no handler at all.
    //
    // The arrows and PgUp/PgDn are not in it: they are the same on every list
    // in the application and are not rebindable.
    let hint_text = if is_browser {
        "BROWSER: Arrows to navigate | ENTER to select | PgUp/PgDn to scroll"
    } else {
        "Arrows to pick a setup | PgUp/PgDn to scroll the details"
    }
    .tr(*lang == ac_core::config::Language::Russian);

    let hint_area = Rect {
        x: area.x + 2,
        y: area.y + area.height.saturating_sub(1),
        width: area.width.saturating_sub(4),
        height: 1,
    };
    f.render_widget(
        Paragraph::new(hint_text).style(Style::default().fg(Color::Yellow)),
        hint_area,
    );

    let content_area = Rect {
        x: inner.x,
        y: inner.y,
        width: inner.width,
        height: inner.height.saturating_sub(1),
    };

    // The browser is the Setup Cloud, which is this project's own service and
    // has setups for a game whether or not that game keeps its own on disk.
    // The local half is the one that cannot exist without them.
    if !is_browser
        && app
            .capabilities()
            .is_some_and(|capabilities| !capabilities.setups)
        && !app.setup_manager.only_reads()
    {
        f.render_widget(
            Paragraph::new("This game does not keep setups this program can read.".tr_lang(lang))
                .style(Style::default().fg(Color::DarkGray))
                .alignment(Alignment::Center),
            content_area,
        );
        return;
    }

    if is_browser {
        render_browser_mode(f, content_area, app);
    } else {
        let layout = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
            .split(content_area);
        let setups = app.setup_manager.get_setups();
        let best_setup_idx = app.setup_manager.get_best_match_index();
        let list_title = format!("{} ({})", "AVAILABLE SETUPS".tr_lang(lang), current_car);

        render_setup_list_classic(f, layout[0], app, &setups, best_setup_idx, &list_title);

        let selected = app.ui_state.setup_list_state.selected().unwrap_or(0);
        if let Some(setup) = setups.get(selected).filter(|setup| setup.words.is_some()) {
            let reference = app
                .setup_manager
                .reference_for(selected)
                .and_then(|index| setups.get(index));
            render_in_words(f, layout[1], app, setup, reference);
            return;
        }

        if let Some(selected_idx) = app.ui_state.setup_list_state.selected() {
            if selected_idx < setups.len() {
                let selected_setup = &setups[selected_idx];
                let reference_setup = if let Some(best_idx) = best_setup_idx {
                    if best_idx != selected_idx {
                        setups.get(best_idx)
                    } else {
                        None
                    }
                } else {
                    None
                };

                let right_layout = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Max(7), Constraint::Min(0)])
                    .split(layout[1]);
                render_header_block(f, right_layout[0], app, selected_setup, reference_setup);
                render_comparison_table(f, right_layout[1], app, selected_setup, reference_setup);
            }
        } else if !setups.is_empty() {
            let selected_setup = &setups[0];
            let right_layout = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Max(7), Constraint::Min(0)])
                .split(layout[1]);
            render_header_block(f, right_layout[0], app, selected_setup, None);
            render_comparison_table(f, right_layout[1], app, selected_setup, None);
        } else {
            let no_data = Paragraph::new("No setup files found".tr_lang(lang).to_string())
                .style(Style::default().fg(Color::DarkGray))
                .alignment(Alignment::Center)
                .block(Block::default().borders(Borders::LEFT));
            f.render_widget(no_data, layout[1]);
        }
    }
}

fn render_browser_mode(f: &mut Frame<'_>, area: Rect, app: &AppState) {
    let layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Percentage(25),
            Constraint::Percentage(50),
        ])
        .split(area);

    let focus_col = *app
        .setup_manager
        .browser_focus_col
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let theme = &app.ui_state.theme;

    let manifest = app.setup_manager.get_manifest();

    if manifest.is_empty() {
        f.render_widget(
            Paragraph::new("Loading...")
                .style(Style::default().fg(Color::Yellow))
                .alignment(Alignment::Center)
                .block(Block::default().borders(Borders::ALL)),
            area,
        );
        return;
    }

    let car_idx = *app
        .setup_manager
        .browser_car_idx
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let car_items: Vec<ListItem<'_>> = manifest
        .iter()
        .map(|m| ListItem::new(format!("{} ({})", m.id, m.count)))
        .collect();
    let car_block = Block::default()
        .title(" 1. CARS ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if focus_col == 0 {
            Color::Yellow
        } else {
            Color::Gray
        }));
    let mut car_state = ListState::default();
    car_state.select(Some(car_idx));
    f.render_stateful_widget(
        List::new(car_items).block(car_block).highlight_style(
            Style::default()
                .bg(app.ui_state.get_color(&theme.highlight))
                .fg(Color::Black),
        ),
        layout[0],
        &mut car_state,
    );

    let setups = app.setup_manager.get_browser_setups();

    let setup_idx = *app
        .setup_manager
        .browser_setup_idx
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let target_car = app.setup_manager.get_browser_target_car();

    let setup_items: Vec<ListItem<'_>> = setups
        .iter()
        .map(|s| {
            let is_installed = app.setup_manager.is_installed(s, &target_car);
            let icon = if is_installed { "✓" } else { " " };
            let color = if is_installed {
                Color::Green
            } else {
                Color::White
            };
            let author_str = if !s.author.is_empty() {
                format!(" @{}", s.author)
            } else {
                "".to_string()
            };

            ListItem::new(Line::from(vec![
                Span::styled(
                    format!("{} ", icon),
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("{}{}", s.name, author_str),
                    Style::default().fg(color),
                ),
            ]))
        })
        .collect();

    let setup_block = Block::default()
        .title(" 2. SETUPS ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if focus_col == 1 {
            Color::Yellow
        } else {
            Color::Gray
        }));
    let mut setup_state = ListState::default();
    setup_state.select(Some(setup_idx));
    f.render_stateful_widget(
        List::new(setup_items).block(setup_block).highlight_style(
            Style::default()
                .bg(app.ui_state.get_color(&theme.highlight))
                .fg(Color::Black),
        ),
        layout[1],
        &mut setup_state,
    );

    if !setups.is_empty() && setup_idx < setups.len() {
        let setup = &setups[setup_idx];
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Max(7), Constraint::Min(0)])
            .split(layout[2]);
        render_header_block(f, chunks[0], app, setup, None);
        render_comparison_table(f, chunks[1], app, setup, None);
    } else {
        let block = Block::default().borders(Borders::ALL).title(" DETAILS ");
        f.render_widget(
            Paragraph::new("Select a car and setup...").block(block),
            layout[2],
        );
    }
}

fn render_setup_list_classic(
    f: &mut Frame<'_>,
    area: Rect,
    app: &AppState,
    setups: &[CarSetup],
    best_idx: Option<usize>,
    title: &str,
) {
    let theme = &app.ui_state.theme;
    let block = Block::default()
        .title(title)
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(app.ui_state.get_color(&theme.border)));
    let items: Vec<ListItem<'_>> = setups
        .iter()
        .enumerate()
        .map(|(i, setup)| {
            let is_best = Some(i) == best_idx;
            let (icon, color, name_style) = if setup.is_remote {
                ("☁", Color::Cyan, Style::default().fg(Color::Cyan))
            } else if is_best {
                (
                    "★",
                    Color::Green,
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                )
            } else {
                (
                    "•",
                    app.ui_state.get_color(&theme.text),
                    Style::default().fg(app.ui_state.get_color(&theme.text)),
                )
            };
            let author_suffix = if !setup.author.is_empty()
                && setup.author != "Local"
                && setup.author != "Server"
            {
                format!(" @{}", setup.author)
            } else {
                "".to_string()
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{} ", icon), Style::default().fg(color)),
                Span::styled(setup.name.to_string(), name_style),
                Span::styled(
                    match &setup.words {
                        Some(words) => format!(" ({} · {})", setup.source, words.car),
                        None => format!(" ({}){}", setup.source, author_suffix),
                    },
                    Style::default().fg(Color::DarkGray),
                ),
            ]))
        })
        .collect();
    let mut state = app.ui_state.setup_list_state.clone();
    f.render_stateful_widget(
        List::new(items).block(block).highlight_style(
            Style::default()
                .bg(app.ui_state.get_color(&theme.highlight))
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD),
        ),
        area,
        &mut state,
    );
}

fn render_header_block(
    f: &mut Frame<'_>,
    area: Rect,
    app: &AppState,
    selected: &CarSetup,
    best: Option<&CarSetup>,
) {
    let lang = &app.config.language;
    let is_ru = *lang == ac_core::config::Language::Russian;

    let status = app.setup_manager.get_status_message();
    let has_status = !status.is_empty();
    let status_line = if has_status {
        let color = if status.contains("Err") {
            Color::Red
        } else {
            Color::Green
        };
        Line::from(Span::styled(
            status.as_str().tr(is_ru).to_string(),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ))
    } else {
        Line::from("")
    };

    let is_browser = *app
        .setup_manager
        .browser_active
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let target_car = if is_browser {
        app.setup_manager.get_browser_target_car()
    } else {
        app.setup_manager
            .current_car
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    };
    let is_installed = app.setup_manager.is_installed(selected, &target_car);

    if selected.is_remote {
        let download_text = if app.setup_manager.only_reads() {
            READS_ONLY.tr(is_ru)
        } else if is_installed {
            "✓ INSTALLED (D to overwrite)".tr(is_ru)
        } else {
            "Press 'D' to DOWNLOAD".tr(is_ru)
        };
        let dl_color = if is_installed {
            Color::Green
        } else {
            Color::Yellow
        };

        let mut lines = vec![
            Line::from(vec![
                Span::styled(
                    "REMOTE SETUP".tr_lang(lang).to_string(),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(": {}", selected.name)),
            ]),
            Line::from(vec![
                Span::raw("Author: "),
                Span::styled(&selected.author, Style::default().fg(Color::White)),
            ]),
        ];

        if !selected.notes.is_empty() {
            lines.push(Line::from(vec![
                Span::styled("Note: ", Style::default().fg(Color::Yellow)),
                Span::styled(
                    &selected.notes,
                    Style::default()
                        .fg(Color::Gray)
                        .add_modifier(Modifier::ITALIC),
                ),
            ]));
        }

        if !selected.credits.is_empty() {
            lines.push(Line::from(vec![
                Span::styled("Credits: ".tr(is_ru), Style::default().fg(Color::DarkGray)),
                Span::styled(
                    &selected.credits,
                    Style::default()
                        .fg(Color::DarkGray)
                        .add_modifier(Modifier::ITALIC),
                ),
            ]));
        }

        lines.extend(vec![
            Line::from(vec![Span::styled(
                download_text,
                Style::default().fg(dl_color).add_modifier(Modifier::BOLD),
            )]),
            status_line,
        ]);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan));
        f.render_widget(
            Paragraph::new(lines)
                .block(block)
                .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let (block_color, title, mut lines) = if let Some(best_setup) = best {
        let mut advice_lines = vec![Line::from(vec![
            Span::styled(
                "⚠ ADVICE: ".tr(is_ru),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(tr_fmt(
                "Recommended: '{0}'. Differences:",
                is_ru,
                &[&best_setup.name],
            )),
        ])];

        if !selected.notes.is_empty() {
            advice_lines.push(Line::from(vec![
                Span::styled("Note: ", Style::default().fg(Color::Yellow)),
                Span::styled(&selected.notes, Style::default().fg(Color::Gray)),
            ]));
        }

        if !best_setup.credits.is_empty() {
            advice_lines.push(Line::from(vec![
                Span::styled("Credits: ", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    &best_setup.credits,
                    Style::default()
                        .fg(Color::DarkGray)
                        .add_modifier(Modifier::ITALIC),
                ),
            ]));
        }

        let diffs = app.engineer.compare_setups_advice(selected, best_setup);
        for diff in diffs {
            advice_lines.push(Line::from(vec![
                Span::raw(" • "),
                Span::styled(diff, Style::default().fg(Color::White)),
            ]));
        }
        (Color::Yellow, "SETUP ANALYSIS".tr(is_ru), advice_lines)
    } else {
        let mut verdict_lines = vec![Line::from(vec![Span::styled(
            "✓ EXCELLENT CHOICE".tr(is_ru),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        )])];

        if !selected.notes.is_empty() {
            verdict_lines.push(Line::from(vec![
                Span::styled("Note: ", Style::default().fg(Color::Yellow)),
                Span::styled(&selected.notes, Style::default().fg(Color::Gray)),
            ]));
        }

        verdict_lines.push(Line::from("This setup is a good match.".tr(is_ru)));

        if !selected.credits.is_empty() {
            verdict_lines.push(Line::from(vec![
                Span::styled("Credits: ", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    &selected.credits,
                    Style::default()
                        .fg(Color::DarkGray)
                        .add_modifier(Modifier::ITALIC),
                ),
            ]));
        }

        (Color::Green, "ENGINEER VERDICT".tr(is_ru), verdict_lines)
    };

    if has_status {
        lines.push(Line::from(""));
        lines.push(status_line);
    }

    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(block_color));
    f.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

/// Said where an install would be offered, in a game this only reads.
const READS_ONLY: &str = "This program only reads this game's setups. It never writes one.";

/// A setup in the game's own words — rFactor 2's — and beside it another of
/// the same car, where there is one.
///
/// **None of the numbers of a `CarSetup` are drawn here**: most of them are
/// zeros nobody set. And nothing is recommended, because which of the files
/// suits the car is not something they say.
fn render_in_words(
    f: &mut Frame<'_>,
    area: Rect,
    app: &AppState,
    selected: &CarSetup,
    reference: Option<&CarSetup>,
) {
    let Some(words) = selected.words.as_ref() else {
        return;
    };
    let theme = &app.ui_state.theme;
    let is_ru = app.config.language == ac_core::config::Language::Russian;
    let other = reference.and_then(|r| r.words.as_ref().map(|words| (r, words)));
    let diffs = other.map(|(_, theirs)| words.differences(theirs));

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Max(7), Constraint::Min(0)])
        .split(area);

    let mut lines = vec![
        Line::from(READS_ONLY.tr(is_ru)),
        Line::from(tr_fmt("Saved for: {0}", is_ru, &[&words.car])),
    ];
    if let (Some((reference, _)), Some(diffs)) = (other, diffs.as_ref()) {
        lines.push(Line::from(tr_fmt(
            "Compared with '{0}' ({1})",
            is_ru,
            &[&reference.name, &reference.source],
        )));
        lines.push(Line::from(tr_fmt(
            "Settings that differ: {0}",
            is_ru,
            &[&diffs.len().to_string()],
        )));
    }
    if !selected.notes.is_empty() {
        lines.push(Line::from(Span::styled(
            selected.notes.clone(),
            Style::default().fg(Color::Gray),
        )));
    }
    f.render_widget(
        Paragraph::new(lines)
            .block(
                Block::default()
                    .title(selected.name.as_str())
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(app.ui_state.get_color(&theme.border))),
            )
            .wrap(Wrap { trim: true }),
        layout[0],
    );

    // What differs, when there is something to differ from; the whole setup
    // otherwise.
    let missing = || "not in the file".tr(is_ru).to_string();
    let (header, rows): (Vec<&str>, Vec<Row<'_>>) = match diffs.filter(|diffs| !diffs.is_empty()) {
        Some(diffs) => (
            vec![
                "Parameter".tr(is_ru),
                "Current".tr(is_ru),
                "Reference".tr(is_ru),
            ],
            diffs
                .into_iter()
                .map(|diff| {
                    Row::new(vec![
                        format!("{} {}", diff.section, diff.name),
                        diff.current.unwrap_or_else(missing),
                        diff.reference.unwrap_or_else(missing),
                    ])
                })
                .collect(),
        ),
        None => (
            vec!["Parameter".tr(is_ru), "Current".tr(is_ru)],
            words
                .applying()
                .map(|line| {
                    Row::new(vec![
                        format!("{} {}", line.section, line.name()),
                        line.words.clone(),
                    ])
                })
                .collect(),
        ),
    };
    let scroll = *app
        .setup_manager
        .details_scroll
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let start = scroll.min(rows.len().saturating_sub(1));
    let widths = [
        Constraint::Percentage(44),
        Constraint::Percentage(28),
        Constraint::Percentage(28),
    ];
    f.render_widget(
        Table::new(rows.into_iter().skip(start), widths)
            .header(
                Row::new(header)
                    .style(
                        Style::default()
                            .fg(app.ui_state.get_color(&theme.accent))
                            .add_modifier(Modifier::BOLD),
                    )
                    .bottom_margin(1),
            )
            .block(Block::default().padding(Padding::new(1, 0, 0, 0))),
        layout[1],
    );
}

fn render_comparison_table(
    f: &mut Frame<'_>,
    area: Rect,
    app: &AppState,
    selected: &CarSetup,
    reference: Option<&CarSetup>,
) {
    let theme = &app.ui_state.theme;
    let is_ru = app.config.language == ac_core::config::Language::Russian;

    let scroll_offset = *app
        .setup_manager
        .details_scroll
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    if let Some(target) = reference {
        let diffs = selected.generate_diff(target);

        let header = Row::new(vec![
            "Parameter".tr(is_ru),
            "Current".tr(is_ru),
            "Reference".tr(is_ru),
            "Diff".tr(is_ru),
        ])
        .style(
            Style::default()
                .fg(app.ui_state.get_color(&theme.accent))
                .add_modifier(Modifier::BOLD),
        )
        .bottom_margin(1);

        if diffs.is_empty() {
            let p = Paragraph::new("Setups are completely identical!".tr(is_ru))
                .alignment(Alignment::Center)
                .style(Style::default().fg(Color::Green));
            f.render_widget(p, area);
            return;
        }

        let mut diff_rows = vec![];
        for d in diffs {
            let diff_str = if d.diff > 0.0 {
                format!("+{:.1}", d.diff)
            } else {
                format!("{:.1}", d.diff)
            };
            let color = if d.diff > 0.0 {
                Color::Red
            } else {
                Color::Green
            };

            diff_rows.push(Row::new(vec![
                Cell::from(d.name),
                Cell::from(format!("{:.1}", d.current)),
                Cell::from(format!("{:.1}", d.reference)),
                Cell::from(diff_str).style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
            ]));
        }

        let total_rows = diff_rows.len();
        let start = if scroll_offset >= total_rows {
            total_rows.saturating_sub(1)
        } else {
            scroll_offset
        };
        let visible_rows = diff_rows.into_iter().skip(start).collect::<Vec<Row<'_>>>();

        let table = Table::new(
            visible_rows,
            [
                Constraint::Percentage(40),
                Constraint::Percentage(20),
                Constraint::Percentage(20),
                Constraint::Percentage(20),
            ],
        )
        .header(header)
        .block(Block::default().padding(Padding::new(1, 0, 0, 0)));
        f.render_widget(table, area);
    } else {
        let p = Paragraph::new("Select a setup to see differences.".tr(is_ru))
            .alignment(Alignment::Center)
            .style(Style::default().fg(Color::DarkGray));
        f.render_widget(p, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_core::games::{Capabilities, Reading};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn screen(capabilities: Option<Capabilities>) -> String {
        drawn(AppState::new(), capabilities)
    }

    fn drawn(mut app: AppState, capabilities: Option<Capabilities>) -> String {
        app.reading = capabilities.map(|capabilities| Reading {
            capabilities,
            ..Default::default()
        });

        let mut terminal =
            Terminal::new(TestBackend::new(120, 30)).expect("a terminal to draw into");
        terminal
            .draw(|f| render(f, f.size(), &app))
            .expect("the setup tab draws");

        let buffer = terminal.backend().buffer().clone();
        let mut text = String::new();
        for y in 0..30 {
            for x in 0..120 {
                text.push_str(buffer.get(x, y).symbol());
            }
            text.push('\n');
        }
        text
    }

    /// An empty setup list on a game that has no setups to read is indistinguishable
    /// from a game whose folder happens to be empty, and the driver goes looking
    /// for the folder.
    #[test]
    fn a_game_without_setups_says_so_rather_than_showing_an_empty_list() {
        let drawn = screen(Some(Capabilities {
            setups: false,
            ..Capabilities::all()
        }));
        assert!(drawn.contains("does not keep setups"), "{drawn}");
        assert!(!drawn.contains("AVAILABLE SETUPS"), "{drawn}");
    }

    /// The control: a game that does keep them gets the list, empty or not.
    #[test]
    fn a_game_with_setups_gets_the_list() {
        for capabilities in [Some(Capabilities::all()), None] {
            let drawn = screen(capabilities);
            assert!(drawn.contains("AVAILABLE SETUPS"), "{drawn}");
            assert!(!drawn.contains("does not keep setups"), "{drawn}");
        }
    }

    /// rFactor 2's files: listed in their own words, with nothing offered that
    /// would write one and none of the zeros of a shape they do not fill.
    #[test]
    fn a_game_whose_setups_are_only_read_lists_them_and_says_so() {
        use ac_core::setup_manager::SetupManager;
        let game = ac_core::games::registry::by_id("rfactor2").expect("in the table");
        let saved = |name: &str, front: &str| {
            let words = ac_core::games::rfactor2::setups::parse(&format!(
                "VehicleClassSetting=\"C6\"\n[FRONTLEFT]\nCamberSetting=1//{front}\n\
                 SpringSetting=0//P4\nPackerSetting=0//N/A\n"
            ));
            CarSetup {
                name: name.to_string(),
                source: "Monza".to_string(),
                words: Some(std::sync::Arc::new(words)),
                ..CarSetup::default()
            }
        };
        let show = |setups: Vec<CarSetup>, russian: bool| {
            let mut app = AppState::new();
            app.config.language = match russian {
                true => ac_core::config::Language::Russian,
                false => ac_core::config::Language::English,
            };
            app.setup_manager =
                SetupManager::new(game.backend().and_then(|backend| backend.setups.as_ref()));
            *app.setup_manager.setups.lock().expect("the list") = setups;
            let backend = game.backend().expect("playable");
            drawn(app, Some(backend.capabilities))
        };

        let alone = show(vec![saved("quali", "-2.5 deg")], false);
        for said in [
            "quali",
            "C6",
            "only reads",
            "FRONTLEFT Camber",
            "-2.5 deg",
            "P4",
        ] {
            assert!(alone.contains(said), "{said}: {alone}");
        }
        for not_said in ["N/A", "EXCELLENT", "DOWNLOAD", "does not keep"] {
            assert!(!alone.contains(not_said), "{not_said}: {alone}");
        }

        let two = vec![saved("quali", "-2.5 deg"), saved("race", "-3.0 deg")];
        let both = show(two.clone(), false);
        for said in ["Compared with 'race'", "differ: 1", "-2.5 deg", "-3.0 deg"] {
            assert!(both.contains(said), "{said}: {both}");
        }
        assert!(!both.contains("P4"), "the same in both: {both}");
        let translated = READS_ONLY.tr(true);
        assert_ne!(translated, READS_ONLY);
        assert!(show(two, true).contains(&translated[..translated.len() / 2]));
    }
}
