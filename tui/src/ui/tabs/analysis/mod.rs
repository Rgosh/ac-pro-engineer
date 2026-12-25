use crate::AppState;
use crate::ui::file_menu::FileMenu;
use ac_core::i18n::{Translate, tr_fmt};
use ratatui::{prelude::*, widgets::*};
use std::cell::RefCell;

pub mod braking;
pub mod corners;
pub mod dynamics;
pub mod engine;
pub mod graphs;
pub mod overview;
pub mod progress;
pub mod traction;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnalysisSubTab {
    Overview,
    Corners,
    Braking,
    Graphs,
    Dynamics,
    Engine,
    Traction,
    /// The driver's journal: every session kept, not only this one.
    Progress,
}

pub fn safe_truncate(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

/// How many ticks a status message stays up. At the default 16 ms update rate
/// that is roughly three seconds — long enough to read, short enough that the
/// next message is obviously new.
const STATUS_TICKS: u16 = 200;

/// Cached delta-versus-best series, keyed by the pair of laps it was computed
/// from.
///
/// `delta_over_time` interpolates the reference at every one of this lap's
/// points — a binary search each, over traces of up to 7200 points. Cheaper
/// than the resampling it replaced and still not worth doing sixty times a
/// second to arrive at the same answer: the laps are finished and their traces
/// cannot change.
#[derive(Default)]
pub struct DeltaCache {
    key: Option<(i32, i32)>,
    series: Vec<(f64, f64)>,
}

impl DeltaCache {
    /// Return the series for this pair of laps, computing it only if the pair
    /// has changed since last time.
    pub fn get_or_compute<F>(&mut self, lap: i32, reference: i32, compute: F) -> &[(f64, f64)]
    where
        F: FnOnce() -> Vec<(f64, f64)>,
    {
        if self.key != Some((lap, reference)) {
            self.series = compute();
            self.key = Some((lap, reference));
        }
        &self.series
    }

    /// Drop the cached series. Called when the lap list changes underneath it,
    /// since lap numbers are reused across sessions.
    pub fn clear(&mut self) {
        self.key = None;
        self.series.clear();
    }
}

/// The corner decomposition for a pair of laps, kept until the pair changes.
///
/// Detecting corners walks both traces and `decompose` interpolates a time for
/// every section boundary in each. That is cheap once and absurd sixty times a
/// second for an answer that cannot change — the laps are finished.
#[derive(Default)]
pub struct CornerCache {
    /// Both laps' numbers *and* times: a lap number alone is reused across
    /// sessions and between a driven lap and one loaded from a file, so it is
    /// not enough on its own to say two laps are the same two laps.
    key: Option<(i32, i32, i32, i32)>,
    decomposition: ac_core::corners::Decomposition,
    /// The braking verdicts for the same pair, from the same walk.
    ///
    /// `braking::look` reads the decomposition that was just built, so keeping
    /// it here costs one extra pass over the corners and saves the BRAKING
    /// sub-tab detecting and decomposing all over again for the same answer.
    braking: ac_core::braking::Report,
    /// Where the car was across the road against the reference, for the
    /// same pair — `None` when either lap carries no positions.
    line: Option<ac_core::line::LineComparison>,
}

impl CornerCache {
    /// Walk both laps, once, if this is not the pair already walked.
    fn refresh(
        &mut self,
        lap: &ac_core::analyzer::LapData,
        reference: &ac_core::analyzer::LapData,
    ) {
        let key = (
            lap.lap_number,
            lap.lap_time_ms,
            reference.lap_number,
            reference.lap_time_ms,
        );
        if self.key == Some(key) {
            return;
        }
        let mine = ac_core::corners::detect(&lap.telemetry_trace);
        let theirs = ac_core::corners::detect(&reference.telemetry_trace);
        self.decomposition = ac_core::corners::decompose(
            &lap.telemetry_trace,
            &reference.telemetry_trace,
            &mine,
            &theirs,
        );
        self.braking = ac_core::braking::look(
            &self.decomposition,
            &lap.telemetry_trace,
            &reference.telemetry_trace,
            lap.track_length_m,
        );
        self.line = ac_core::line::compare(lap, reference);
        self.key = Some(key);
    }

    pub fn get_or_compute(
        &mut self,
        lap: &ac_core::analyzer::LapData,
        reference: &ac_core::analyzer::LapData,
    ) -> ac_core::corners::Decomposition {
        self.refresh(lap, reference);
        self.decomposition.clone()
    }

    /// What the brake pedal did wrong, for the same pair of laps.
    pub fn braking(
        &mut self,
        lap: &ac_core::analyzer::LapData,
        reference: &ac_core::analyzer::LapData,
    ) -> ac_core::braking::Report {
        self.refresh(lap, reference);
        self.braking.clone()
    }

    /// The line through the reference's corner with this apex, if measured.
    pub fn line_at(
        &mut self,
        lap: &ac_core::analyzer::LapData,
        reference: &ac_core::analyzer::LapData,
        apex: f32,
    ) -> Option<ac_core::line::CornerLine> {
        self.refresh(lap, reference);
        self.line.as_ref().and_then(|line| {
            line.corners
                .iter()
                .find(|corner| (corner.apex - apex).abs() < 1e-4)
                .cloned()
        })
    }

    pub fn clear(&mut self) {
        self.line = None;
        self.key = None;
        self.decomposition = ac_core::corners::Decomposition::default();
        self.braking = ac_core::braking::Report::default();
    }
}

pub struct AnalysisState {
    pub current_tab: AnalysisSubTab,
    pub delta_cache: RefCell<DeltaCache>,
    pub corner_cache: RefCell<CornerCache>,
    /// Show only the corners that cost more than a tenth, on the Corners
    /// sub-tab. Off by default: a driver looking for the first time wants to
    /// see the whole lap before they trust the filter to hide most of it.
    pub corners_filter: bool,
    pub status_message: Option<String>,
    pub status_timer: u16,
    pub load_menu: RefCell<FileMenu>,
    pub loaded_file_name: Option<String>,
    pub compare_mode: bool,
    pub selected_lap_index: usize,
    /// What the PROGRESS sub-tab has read of the journal.
    pub progress: RefCell<progress::ProgressView>,
}

impl Default for AnalysisState {
    fn default() -> Self {
        Self::new()
    }
}

impl AnalysisState {
    pub fn new() -> Self {
        Self {
            current_tab: AnalysisSubTab::Overview,
            delta_cache: RefCell::new(DeltaCache::default()),
            corner_cache: RefCell::new(CornerCache::default()),
            corners_filter: false,
            status_message: None,
            status_timer: 0,
            load_menu: RefCell::new(FileMenu::new()),
            loaded_file_name: None,
            compare_mode: false,
            selected_lap_index: 0,
            progress: RefCell::default(),
        }
    }

    pub fn next_tab(&mut self) {
        if self.load_menu.borrow().active {
            return;
        }
        self.current_tab = match self.current_tab {
            AnalysisSubTab::Overview => AnalysisSubTab::Corners,
            AnalysisSubTab::Corners => AnalysisSubTab::Braking,
            AnalysisSubTab::Braking => AnalysisSubTab::Graphs,
            AnalysisSubTab::Graphs => AnalysisSubTab::Dynamics,
            AnalysisSubTab::Dynamics => AnalysisSubTab::Engine,
            AnalysisSubTab::Engine => AnalysisSubTab::Traction,
            AnalysisSubTab::Traction => AnalysisSubTab::Progress,
            AnalysisSubTab::Progress => AnalysisSubTab::Overview,
        };
        self.on_opened();
    }

    pub fn prev_tab(&mut self) {
        if self.load_menu.borrow().active {
            return;
        }
        self.current_tab = match self.current_tab {
            AnalysisSubTab::Overview => AnalysisSubTab::Progress,
            AnalysisSubTab::Corners => AnalysisSubTab::Overview,
            AnalysisSubTab::Braking => AnalysisSubTab::Corners,
            AnalysisSubTab::Graphs => AnalysisSubTab::Braking,
            AnalysisSubTab::Dynamics => AnalysisSubTab::Graphs,
            AnalysisSubTab::Engine => AnalysisSubTab::Dynamics,
            AnalysisSubTab::Traction => AnalysisSubTab::Engine,
            AnalysisSubTab::Progress => AnalysisSubTab::Traction,
        };
        self.on_opened();
    }

    /// Read the journal again on the way in: the window may have written a
    /// page since the last look.
    fn on_opened(&mut self) {
        if self.current_tab == AnalysisSubTab::Progress {
            self.progress.borrow_mut().read_again();
        }
    }

    pub fn set_status(&mut self, msg: String) {
        self.status_message = Some(msg);
        self.status_timer = STATUS_TICKS;
    }

    /// Age the current status message by one tick, clearing it when it
    /// expires.
    ///
    /// `status_timer` was set and never read by anything, so "Exported CSV:
    /// ..." and "Comparison Mode: ON" stayed pinned to the footer for the rest
    /// of the session — including after the user moved to another tab and
    /// back, which made stale messages look like fresh ones.
    pub fn tick_status(&mut self) {
        if self.status_timer > 0 {
            self.status_timer -= 1;
            if self.status_timer == 0 {
                self.status_message = None;
            }
        }
    }

    /// Show every corner, or only the ones that cost real time.
    pub fn toggle_corners_filter(&mut self, is_ru: bool) {
        self.corners_filter = !self.corners_filter;
        self.set_status(if self.corners_filter {
            tr_fmt(
                "Corners: losses over {0}s only",
                is_ru,
                &[&format!("{:.2}", corners::LOSS_THRESHOLD_S)],
            )
        } else {
            "Corners: showing every corner".tr(is_ru).to_string()
        });
    }

    pub fn toggle_compare(&mut self) {
        if self.loaded_file_name.is_some() {
            self.compare_mode = !self.compare_mode;
            let status = if self.compare_mode { "ON" } else { "OFF" };
            self.set_status(format!("Comparison Mode: {}", status));
        } else {
            self.set_status("Load a file first to compare".to_string());
        }
    }

    pub fn save_lap_data(&mut self, lap: &ac_core::analyzer::LapData) {
        // **The store owns all of this now**: where the folder is, a name that
        // cannot collide with another lap's, and a write that a power loss
        // cannot leave half-finished. What was here instead was a relative
        // path, `fs::write`, and a name made of the car, the track and the lap
        // time — under which the same time driven twice replaced the first one
        // without a word.
        match ac_core::laps::LapStore::new().save(lap) {
            Ok(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                self.set_status(format!("Saved: {}", name));
            }
            Err(message) => self.set_status(format!("Error saving: {}", message)),
        }
    }

    pub fn toggle_load_menu(&mut self) {
        self.load_menu.borrow_mut().toggle();
    }

    pub fn menu_up(&mut self, _total_laps: usize) {
        if self.load_menu.borrow().active {
            self.load_menu.borrow_mut().previous();
        } else if self.selected_lap_index > 0 {
            self.selected_lap_index -= 1;
        }
    }

    pub fn menu_down(&mut self, total_laps: usize) {
        if self.load_menu.borrow().active {
            self.load_menu.borrow_mut().next();
        } else if total_laps > 0 && self.selected_lap_index + 1 < total_laps {
            self.selected_lap_index += 1;
        }
    }

    pub fn load_selected_file(&mut self, analyzer: &mut ac_core::analyzer::Analyzer) {
        let selected_file = self.load_menu.borrow().get_selected();

        if let Some(filename) = selected_file {
            // The size guard, the parse and `from_file` all live in the store,
            // because the window needs the same three and had its own copy of
            // two of them.
            let res: Result<(), String> =
                ac_core::laps::LapStore::new().load(&filename).map(|lap| {
                    analyzer.reference_lap = Some(lap.clone());
                    analyzer.laps.push(lap);
                });

            match res {
                Ok(()) => {
                    // A loaded lap joins the list and can carry a lap number
                    // already in it, so anything keyed on that number is stale.
                    self.delta_cache.borrow_mut().clear();
                    self.corner_cache.borrow_mut().clear();
                    self.loaded_file_name = Some(filename.clone());
                    self.compare_mode = true;
                    self.set_status(format!("Loaded: {}", filename));
                    self.load_menu.borrow_mut().active = false;
                }
                Err(err_msg) => self.set_status(err_msg),
            }
        }
    }
}

pub fn render(f: &mut Frame<'_>, area: Rect, app: &AppState) {
    let theme = &app.ui_state.theme;
    let lang = &app.config.language;
    let is_ru = *lang == ac_core::config::Language::Russian;

    let has_data = !app.analyzer.laps.is_empty();

    if !has_data {
        let block = Block::default()
            .title("ANALYSIS".tr_lang(lang).to_string())
            .borders(Borders::ALL)
            .border_style(Style::default().fg(app.ui_state.get_color(&theme.border)));

        // **The journal needs no laps today** — it is what somebody opens this
        // for when they are not driving. So the strip is here too, or there
        // would be no telling that it can be reached.
        let inner = block.inner(area);
        f.render_widget(block, area);
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(2), Constraint::Min(0)])
            .split(inner);
        render_subtabs_header(f, rows[0], app);
        let area = rows[1];

        let msg = "No data. Press 'L' to load or drive a lap.".tr(is_ru);
        let text = Paragraph::new(msg)
            .style(Style::default().fg(Color::DarkGray))
            .alignment(Alignment::Center);
        if app.ui_state.analysis.current_tab == AnalysisSubTab::Progress {
            progress::render(f, area, app);
        } else {
            f.render_widget(text, area);
        }
    } else {
        let main_layout = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(25), Constraint::Percentage(75)])
            .split(area);

        // The laps, and under them how many of them were close to the best —
        // the question a list of times answers only for somebody who does the
        // arithmetic while driving.
        let left = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(5),
                Constraint::Length(6),
                Constraint::Length(6),
            ])
            .split(main_layout[0]);
        render_laps_list(f, left[0], app);
        render_consistency(f, left[1], app);
        render_best_corners(f, left[2], app);

        let right_layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(1),
            ])
            .split(main_layout[1]);

        render_subtabs_header(f, right_layout[0], app);

        let selected_idx = app
            .ui_state
            .analysis
            .selected_lap_index
            .min(app.analyzer.laps.len().saturating_sub(1));

        if let Some(selected_lap) = app.analyzer.laps.get(selected_idx) {
            let reference = if app.ui_state.analysis.compare_mode {
                app.analyzer.reference_lap.as_ref()
            } else {
                app.analyzer
                    .best_lap_index
                    .and_then(|i| app.analyzer.laps.get(i))
            };

            match app.ui_state.analysis.current_tab {
                AnalysisSubTab::Overview => {
                    overview::render(f, right_layout[1], app, selected_lap, reference)
                }
                AnalysisSubTab::Corners => {
                    corners::render(f, right_layout[1], app, selected_lap, reference)
                }
                AnalysisSubTab::Braking => {
                    braking::render(f, right_layout[1], app, selected_lap, reference)
                }
                AnalysisSubTab::Graphs => {
                    graphs::render(f, right_layout[1], app, selected_lap, reference)
                }
                AnalysisSubTab::Dynamics => dynamics::render(f, right_layout[1], app, selected_lap),
                AnalysisSubTab::Engine => engine::render(f, right_layout[1], app, selected_lap),
                AnalysisSubTab::Traction => traction::render(f, right_layout[1], app, selected_lap),
                AnalysisSubTab::Progress => progress::render(f, right_layout[1], app),
            }
        }

        let footer_layout = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(right_layout[2]);

        if let Some(msg) = &app.ui_state.analysis.status_message {
            let status_p = Paragraph::new(format!("INFO: {}", msg))
                .style(
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                )
                .alignment(Alignment::Left);
            f.render_widget(status_p, footer_layout[0]);
        }

        // S / L / C used to be spelled out here, and E -- which exports the
        // CSV and has worked for as long as the other three -- was missing.
        // The key names come from `ui::widgets::render_tab_hints` on the
        // status row now, from the bindings themselves; what is left here is
        // the navigation, which is the same on every list and not rebindable.
        let hint_text = "←/→ Tabs   ↑/↓ Laps".tr(is_ru).to_string();
        let hint_p = Paragraph::new(hint_text)
            .style(Style::default().fg(Color::DarkGray))
            .alignment(Alignment::Right);

        f.render_widget(hint_p, footer_layout[1]);
    }

    if app.ui_state.analysis.load_menu.borrow().active {
        let mut menu = app.ui_state.analysis.load_menu.borrow_mut();
        crate::ui::file_menu::render(f, area, &mut menu, is_ru);
    }
}

fn render_subtabs_header(f: &mut Frame<'_>, area: Rect, app: &AppState) {
    let theme = &app.ui_state.theme;
    let is_ru = app.config.language == ac_core::config::Language::Russian;

    let titles: Vec<&str> = [
        "OVERVIEW",
        "CORNERS",
        "BRAKING",
        "TELEMETRY",
        "DYNAMICS",
        "ENGINE",
        "TRACTION",
        ac_core::journal::words::TITLE,
    ]
    .iter()
    .map(|title| title.tr(is_ru))
    .collect();

    let selected_idx = match app.ui_state.analysis.current_tab {
        AnalysisSubTab::Overview => 0,
        AnalysisSubTab::Corners => 1,
        AnalysisSubTab::Braking => 2,
        AnalysisSubTab::Graphs => 3,
        AnalysisSubTab::Dynamics => 4,
        AnalysisSubTab::Engine => 5,
        AnalysisSubTab::Traction => 6,
        AnalysisSubTab::Progress => 7,
    };

    // A space either side of each title, and a divider between: without room
    // for all of it the last tab fell off the edge, so the spaces go first.
    let wide: usize = titles.iter().map(|title| title.chars().count() + 3).sum();
    let gap = if wide > area.width as usize + 1 {
        ""
    } else {
        " "
    };

    let tabs = Tabs::new(titles)
        .padding(gap, gap)
        .select(selected_idx)
        .block(
            Block::default()
                .borders(Borders::BOTTOM)
                .border_style(Style::default().fg(app.ui_state.get_color(&theme.border))),
        )
        .style(Style::default().fg(app.ui_state.get_color(&theme.text)))
        .highlight_style(
            Style::default()
                .fg(app.ui_state.get_color(&theme.highlight))
                .add_modifier(Modifier::BOLD),
        )
        .divider("│");

    if let Some(fname) = &app.ui_state.analysis.loaded_file_name {
        let compare_txt = if app.ui_state.analysis.compare_mode {
            "[COMPARE]"
        } else {
            "[VIEW]"
        };
        let info = format!("{} {}", compare_txt, fname);
        let info_widget = Paragraph::new(info)
            .alignment(Alignment::Right)
            .style(Style::default().fg(Color::Cyan));
        f.render_widget(info_widget, area);
    }

    f.render_widget(tabs, area);
}

/// The consistency trainer: the run in progress, the session's longest, and
/// how many laps were within the window of the best.
///
/// Worked out here rather than kept, because it is a walk over a few dozen lap
/// times and the laps are already in hand; see `ac_core::consistency` for what
/// counts as a hit and why.
fn render_consistency(f: &mut Frame<'_>, area: Rect, app: &AppState) {
    let theme = &app.ui_state.theme;
    let is_ru = app.config.language == ac_core::config::Language::Russian;
    let block = Block::default()
        .title(ac_core::consistency::Consistency::title(is_ru).to_string())
        .borders(Borders::ALL)
        .border_style(Style::default().fg(app.ui_state.get_color(&theme.border)));

    let Some(counted) = ac_core::consistency::measure(&app.analyzer.laps) else {
        f.render_widget(
            Paragraph::new("a valid lap first".tr(is_ru))
                .style(Style::default().fg(Color::DarkGray))
                .block(block),
            area,
        );
        return;
    };

    let streak_colour = if counted.new_longest() {
        Color::Green
    } else if counted.streak > 0 {
        app.ui_state.get_color(&theme.text)
    } else {
        Color::DarkGray
    };
    let lines = vec![
        Line::from(vec![
            Span::styled(
                format!("{} ", counted.streak),
                Style::default()
                    .fg(streak_colour)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                tr_fmt("in a row · ±{0}", is_ru, &[&counted.window(is_ru)]),
                Style::default().fg(Color::Gray),
            ),
        ]),
        Line::from(Span::styled(
            tr_fmt(
                "longest {0} · {1}% of laps",
                is_ru,
                &[
                    &counted.longest.to_string(),
                    &counted.hit_rate().to_string(),
                ],
            ),
            Style::default().fg(Color::Gray),
        )),
        Line::from(Span::styled(
            counted.spread(is_ru).unwrap_or_default(),
            Style::default().fg(Color::DarkGray),
        )),
    ];
    f.render_widget(Paragraph::new(lines).block(block), area);
}

/// The lap of the driver's own best corners: what the session's quickest
/// time through every corner adds up to, how much that is under the best lap,
/// and the corners that wander most from lap to lap. Kept by the analyser
/// when a lap finishes — see `ac_core::repeatability`.
fn render_best_corners(f: &mut Frame<'_>, area: Rect, app: &AppState) {
    let theme = &app.ui_state.theme;
    let is_ru = app.config.language == ac_core::config::Language::Russian;
    let block = Block::default()
        .title("YOUR BEST CORNERS".tr(is_ru).to_string())
        .borders(Borders::ALL)
        .border_style(Style::default().fg(app.ui_state.get_color(&theme.border)));

    let Some(measured) = app
        .analyzer
        .repeatability()
        .filter(|measured| measured.own_best_lap_ms > 0)
    else {
        f.render_widget(
            Paragraph::new("three clean laps first".tr(is_ru))
                .style(Style::default().fg(Color::DarkGray))
                .block(block),
            area,
        );
        return;
    };

    let gain = measured.to_find_ms();
    let mut lines = vec![
        Line::from(Span::styled(
            ac_core::consistency::lap_time(measured.own_best_lap_ms),
            Style::default()
                .fg(app.ui_state.get_color(&theme.text))
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            tr_fmt(
                "{0} quicker than your best",
                is_ru,
                &[&format!("{:.3} s", gain as f32 / 1000.0)],
            ),
            Style::default().fg(if gain >= 20 {
                Color::Green
            } else {
                Color::DarkGray
            }),
        )),
    ];
    let practise: Vec<String> = measured
        .worst()
        .iter()
        .take(3)
        .map(|section| {
            format!(
                "T{} ±{:.2}",
                section.number,
                section.spread_ms as f32 / 1000.0
            )
        })
        .collect();
    if !practise.is_empty() {
        lines.push(Line::from(Span::styled(
            tr_fmt("practise {0}", is_ru, &[&practise.join(" · ")]),
            Style::default().fg(Color::Yellow),
        )));
    }
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn render_laps_list(f: &mut Frame<'_>, area: Rect, app: &AppState) {
    let theme = &app.ui_state.theme;
    let lang = &app.config.language;

    let block = Block::default()
        .title("Laps History".tr_lang(lang).to_string())
        .borders(Borders::ALL)
        .border_style(Style::default().fg(app.ui_state.get_color(&theme.border)));

    let items: Vec<ListItem<'_>> = app
        .analyzer
        .laps
        .iter()
        .enumerate()
        .map(|(i, lap)| {
            let is_best = Some(i) == app.analyzer.best_lap_index && !lap.from_file;
            let min = lap.lap_time_ms / 60000;
            let sec = (lap.lap_time_ms % 60000) / 1000;
            let ms = lap.lap_time_ms % 1000;
            let time_str = format!("{}:{:02}.{:03}", min, sec, ms);

            let mut style = Style::default().fg(app.ui_state.get_color(&theme.text));
            let content;

            if lap.from_file {
                style = style.fg(Color::Cyan);

                let car_short = if !lap.car_model.is_empty() {
                    safe_truncate(&lap.car_model, 10)
                } else {
                    "File"
                };
                content = format!("💾 {} | {}", car_short, time_str);
            } else if is_best {
                style = style.fg(Color::Green).add_modifier(Modifier::BOLD);
                content = format!("★ L{} | {}", lap.lap_number + 1, time_str);
            } else if !lap.valid {
                style = style.fg(Color::Red);
                content = format!("L{} (X) | {}", lap.lap_number + 1, time_str);
            } else {
                content = format!("🏁 L{} | {}", lap.lap_number + 1, time_str);
            }

            ListItem::new(content).style(style)
        })
        .collect();

    let list = List::new(items).block(block).highlight_style(
        Style::default()
            .bg(app.ui_state.get_color(&theme.highlight))
            .fg(Color::Black),
    );
    let mut state = ListState::default();
    if !app.analyzer.laps.is_empty() {
        let sel = app
            .ui_state
            .analysis
            .selected_lap_index
            .min(app.analyzer.laps.len() - 1);
        state.select(Some(sel));
    }
    f.render_stateful_widget(list, area, &mut state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_safe_truncate_multibyte_utf8() {
        let ru_str = "Привет, мир!"; // 12 characters, >12 bytes
        assert_eq!(safe_truncate(ru_str, 6), "Привет");
        assert_eq!(safe_truncate(ru_str, 20), "Привет, мир!");

        let ascii_str = "ks_ferrari_sf70h";
        assert_eq!(safe_truncate(ascii_str, 10), "ks_ferrari");
    }

    #[test]
    fn test_analysis_lap_selection_navigation() {
        let mut state = AnalysisState::new();
        assert_eq!(state.selected_lap_index, 0);

        // Down with 5 laps
        state.menu_down(5);
        assert_eq!(state.selected_lap_index, 1);
        state.menu_down(5);
        assert_eq!(state.selected_lap_index, 2);

        // Up
        state.menu_up(5);
        assert_eq!(state.selected_lap_index, 1);

        // Up at top bounds check
        state.menu_up(5);
        assert_eq!(state.selected_lap_index, 0);
        state.menu_up(5);
        assert_eq!(state.selected_lap_index, 0);

        // Down to bottom bounds check
        state.selected_lap_index = 4;
        state.menu_down(5);
        assert_eq!(state.selected_lap_index, 4);
    }

    #[test]
    fn status_message_expires() {
        let mut state = AnalysisState::new();
        state.set_status("Exported CSV: lap3.csv".to_string());
        assert!(state.status_message.is_some());

        for _ in 0..STATUS_TICKS - 1 {
            state.tick_status();
        }
        assert!(
            state.status_message.is_some(),
            "still up one tick before expiry"
        );

        state.tick_status();
        assert!(state.status_message.is_none(), "cleared on the last tick");

        // And stays cleared rather than underflowing the counter.
        state.tick_status();
        assert_eq!(state.status_timer, 0);
    }

    #[test]
    fn delta_cache_computes_once_per_lap_pair() {
        let mut cache = DeltaCache::default();
        let mut computations = 0;

        for _ in 0..60 {
            let series = cache.get_or_compute(3, 1, || {
                computations += 1;
                vec![(0.0, 0.1), (1.0, 0.2)]
            });
            assert_eq!(series.len(), 2);
        }
        assert_eq!(computations, 1, "sixty frames, one computation");

        // A different reference lap is a different series.
        cache.get_or_compute(3, 2, || {
            computations += 1;
            vec![(0.0, 0.5)]
        });
        assert_eq!(computations, 2);

        // ...and going back recomputes, since only the last pair is held.
        cache.get_or_compute(3, 1, || {
            computations += 1;
            vec![(0.0, 0.1), (1.0, 0.2)]
        });
        assert_eq!(computations, 3);
    }

    #[test]
    fn delta_cache_clear_forces_recompute() {
        let mut cache = DeltaCache::default();
        let mut computations = 0;
        let compute = |cache: &mut DeltaCache, n: &mut i32| {
            cache.get_or_compute(1, 2, || {
                *n += 1;
                vec![(0.0, 0.0)]
            });
        };

        compute(&mut cache, &mut computations);
        compute(&mut cache, &mut computations);
        assert_eq!(computations, 1);

        cache.clear();
        compute(&mut cache, &mut computations);
        assert_eq!(computations, 2, "a cleared cache recomputes");
    }
}
