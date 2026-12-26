//! The engineer on the team radio: what to say, and when.
//!
//! **Decided here, once, for every front end.** The terminal and RG Pro
//! Engineer only hand this a [`Moment`] each tick and play what comes back;
//! neither chooses a line or a moment of its own, so two engineers never say
//! different things about the same lap — the same rule the advice follows.
//!
//! What it decides, in order:
//!
//! 1. **What is worth saying.** A finding of the engineer's that has a line in
//!    [`lines::LINES`], or an event: the radio check, a personal best (of
//!    the session, or of every session kept), how far a lap was off the best,
//!    three steady laps, fuel every few laps, the start of a drift — and in a
//!    race, the laps or minutes left, a place gained or lost, and the calls
//!    of the race plan the driver chose to follow. One line
//!    about pace a lap, the best news of them. And the coach's one thing
//!    for the next lap, when it is a braking point with a distance to it. A finding is said once and then
//!    not again for [`REPEAT_AFTER`], unless it gets worse.
//! 2. **What first.** Urgent before anything (a locking rear, fuel gone),
//!    then the engineer's own order — most severe first, which is the order
//!    the advice already arrives in.
//! 3. **When.** Never under braking or with the car loaded in a corner: a line
//!    waits for [`CALM_FOR`] of straight road. An urgent line only waits for
//!    the brakes to come off. One line at a time, and a line that waited
//!    longer than [`STALE_AFTER`] is dropped rather than said late.
//!
//! **The spotter does not queue.** "Car left" is about this second and the next
//! one, under braking most of all, so it goes over the top of whatever is being
//! said, waits for no straight, and is dropped after [`SPOTTER_STALE`] rather
//! than said late. A newer call replaces one still waiting. While anybody is
//! alongside the engineer keeps the calm lines to himself. See
//! [`crate::spotter`], which decides what is called.
//!
//! What it never does: think about the car. Every verdict is the engineer's;
//! the radio only picks which of them to say aloud and when.

pub mod lines;
pub mod pack;
pub mod voice;

use std::collections::HashMap;

use crate::engineer::{Recommendation, Severity};
use crate::i18n::Translate;
use crate::rivals::{Picture, Rivals};
use crate::spotter::{Spotted, Spotter};
use lines::{Event, Line, Style};

/// Straight road needed before a calm line is said, in milliseconds.
pub const CALM_FOR: u64 = 900;
/// How long the same finding stays unsaid after it was said, in milliseconds.
pub const REPEAT_AFTER: u64 = 4 * 60 * 1000;
/// A line that could not be said for this long is dropped, in milliseconds.
pub const STALE_AFTER: u64 = 45 * 1000;
/// A call about who is alongside is dropped after this, in milliseconds.
pub const SPOTTER_STALE: u64 = 1_500;
/// And one about a faster class behind, which is news for a little longer.
pub const FASTER_STALE: u64 = 4_000;
/// The gap between two lines, so the radio is a voice and not a stream.
pub const BETWEEN: u64 = 6 * 1000;
/// How long the subtitle stays up after the line ends, in milliseconds.
pub const SUBTITLE_AFTER: u64 = 2500;
/// Fuel is reported every this many laps, and every lap under five.
pub const FUEL_EVERY: i32 = 5;
/// What the radio adds around a clip, in milliseconds — see
/// [`voice::on_the_radio`] — and a player's start-up besides.
const RADIO_AROUND_MS: u64 = 400;
/// "Steady", in milliseconds: three tenths, what the line says.
pub const CLOSE_MS: i32 = 300;
/// The slowest lap the radio still says the gap for — beyond it the gap is
/// a mistake, not pace, and the driver knows.
pub const OFF_SAID_UP_TO_MS: i32 = 1500;
/// Between two clips of one line in a [`Call::key`]: "coach.corner.7" and
/// "coach.later.14" are one sentence, and one clip for every corner at every
/// distance would be a pack of thousands.
pub const AND_THEN: char = '+';
/// Laps left in a race that are said: the last five, ten and fifteen.
const LAPS_SAID: [i32; 6] = [15, 10, 5, 4, 3, 2];
/// Minutes left in a race to a clock that are said.
const MINUTES_SAID: [i32; 6] = [15, 10, 5, 3, 2, 1];
/// A place has to hold this long before it is said, so a pass and a pass
/// back in one corner are not two lines.
const PLACE_HELD_MS: u64 = 4_000;
/// And places are said no more often than this.
const PLACE_EVERY_MS: u64 = 20_000;

/// What the car and the engineer are doing this tick. Filled in by the front
/// end from what it already holds; nothing in it is computed for the radio.
#[derive(Debug, Clone, Copy, Default)]
pub struct Moment<'a> {
    /// A monotonic clock in milliseconds. Any origin; only differences count.
    pub now_ms: u64,
    /// A car on track this tick.
    pub connected: bool,
    pub speed_kmh: f32,
    /// 0..1.
    pub brake: f32,
    /// Sideways load in g, either sign.
    pub lateral_g: f32,
    pub lap_count: i32,
    pub last_lap_ms: i32,
    pub best_lap_ms: i32,
    /// This driver's own best in this car here before this session, from
    /// the records the program keeps. 0 when they have none.
    pub record_ms: i32,
    /// A race, rather than practice or qualifying — laps left and places are
    /// only said in one.
    pub race: bool,
    /// Laps in a lap-limited race, 0 when it runs to a clock.
    pub total_laps: i32,
    /// Time left in the session, in milliseconds; 0 when the game says none.
    pub time_left_ms: f32,
    /// The driver's place, 0 when the game does not say.
    pub position: i32,
    /// Laps of fuel left, when the engineer knows.
    pub fuel_laps: Option<f32>,
    /// The engineer reads the driving as a drift (see [`crate::drift`]).
    pub drifting: bool,
    /// What the race plan has to say, while there is something — see
    /// [`crate::race_plan::live`]. Held from tick to tick; said once.
    pub plan: Option<crate::race_plan::live::Call>,
    /// The coach's one thing for this lap, while there is one.
    pub coach: Option<&'a crate::coach::Focus>,
    /// What the spotter has to say this tick.
    pub spotted: Option<Spotted>,
    /// Somebody is alongside.
    pub alongside: bool,
    /// The screen is in Russian.
    pub russian: bool,
    /// The engineer's findings, most severe first, in the screen's language.
    pub advice: &'a [Recommendation],
}

/// A line to say now.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// The clip in the voice pack.
    pub key: String,
    pub style: Style,
    /// What is said, in the voice's English.
    pub said: String,
    /// What the subtitle shows: the line in the screen's language where there
    /// is a translation, and the finding's measurement under it.
    pub subtitle: Subtitle,
    /// Another line is still being spoken. The subtitle changes at once; a
    /// voice cannot, and a clip queued behind that line would say "car left"
    /// seconds after he has gone.
    pub over_another: bool,
}

/// What the overlay shows while the engineer speaks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Subtitle {
    pub text: String,
    /// The measurement behind it — "FL overheating: 112 °C" — so a driver who
    /// hears "tyres are overheating" can see which one, and by how much.
    pub detail: String,
    pub style: Option<Style>,
    pub critical: bool,
}

#[derive(Debug, Clone)]
struct Waiting {
    call: Call,
    /// The line, and how severe the finding was when it was queued — written
    /// into [`Radio::said`] when it is *said*, not when it is queued, so a
    /// line dropped for waiting too long can be queued again.
    id: &'static str,
    level: u8,
    since: u64,
    urgent: bool,
}

/// The radio's memory between ticks.
#[derive(Debug, Default)]
pub struct Radio {
    /// When each line (by clip name, without a value) was last said, and at
    /// what severity.
    said: HashMap<&'static str, (u64, u8)>,
    queue: Vec<Waiting>,
    calm_since: Option<u64>,
    speaking_until: u64,
    last_spoke: Option<u64>,
    subtitle: Option<(Subtitle, u64)>,
    /// The spotter's call, until it is said or too old, and when that is.
    spotting: Option<(Call, u64)>,
    /// Until when the spotter's last call is being said.
    spotting_until: u64,
    checked: bool,
    best_ms: i32,
    /// The record this session has to beat, lowered by every lap that does.
    record_ms: i32,
    /// The last three lap times, newest last, for "steady".
    recent: Vec<i32>,
    /// Minutes left as last seen, rounded up; 0 before the first look.
    minutes_left: i32,
    /// The place now and since when; the place last said; when it was said.
    place: (i32, u64),
    place_said: i32,
    place_called: Option<u64>,
    lap_seen: i32,
    was_drifting: bool,
    /// The last call of the race plan passed on.
    planned: Option<crate::race_plan::live::Call>,
    /// The corner and the metres the coach's last braking point was said with.
    coached: Option<(usize, u32)>,
    russian: bool,
    /// How long each clip lasts, from the voice pack, for when the subtitle
    /// comes down. Without a pack a line is timed by its words.
    lengths: HashMap<String, f32>,
}

impl Radio {
    pub fn new() -> Self {
        Self::default()
    }

    /// Tell the radio how long each clip lasts.
    pub fn with_lengths(mut self, lengths: HashMap<String, f32>) -> Self {
        self.lengths = lengths;
        self
    }

    /// One tick. Returns a line to start saying now, if there is one.
    pub fn tick(&mut self, m: &Moment<'_>) -> Option<Call> {
        if !m.connected {
            self.calm_since = None;
            self.spotting = None;
            return None;
        }
        self.russian = m.russian;
        self.notice_events(m);
        self.notice_the_plan(m);
        self.notice_the_coach(m);
        self.notice_advice(m);

        let calm = m.brake < 0.05 && m.lateral_g.abs() < 0.6;
        let off_brakes = m.brake < 0.05;
        self.calm_since = match (calm, self.calm_since) {
            (true, Some(t)) => Some(t),
            (true, None) => Some(m.now_ms),
            (false, _) => None,
        };
        let calm_for = self.calm_since.map_or(0, |t| m.now_ms.saturating_sub(t));
        // Slow or stopped — the pits, a grid, a spin — is as good as straight.
        let parked = m.speed_kmh < 30.0;

        self.queue
            .retain(|w| m.now_ms.saturating_sub(w.since) < STALE_AFTER);
        if let Some(call) = self.spot(m, off_brakes) {
            return Some(call);
        }
        if m.now_ms < self.speaking_until {
            return None;
        }
        let rested = self
            .last_spoke
            .is_none_or(|t| m.now_ms.saturating_sub(t) >= BETWEEN);
        let pick = self.queue.iter().position(|w| {
            if w.urgent {
                off_brakes
            } else {
                rested && !m.alongside && (parked || calm_for >= CALM_FOR)
            }
        })?;
        let waiting = self.queue.remove(pick);
        self.said.insert(waiting.id, (m.now_ms, waiting.level));
        self.say(&waiting.call, m.now_ms);
        Some(waiting.call)
    }

    /// The channel is this line's until it has been said. Returns when.
    fn say(&mut self, call: &Call, now: u64) -> u64 {
        let seconds = call
            .key
            .split(AND_THEN)
            .map(|clip| self.lengths.get(clip).copied())
            .sum::<Option<f32>>()
            .unwrap_or_else(|| estimated_seconds(&call.said));
        // The clip, and the radio around it: the lead-in, the button's click
        // either side, and the time a player takes to start.
        let ends = now + (seconds * 1000.0) as u64 + RADIO_AROUND_MS;
        self.speaking_until = ends;
        self.last_spoke = Some(ends);
        self.subtitle = Some((call.subtitle.clone(), ends + SUBTITLE_AFTER));
        ends
    }

    /// The spotter's call, if there is one and this is the moment.
    ///
    /// Who is alongside goes now, whatever is being said and whatever the
    /// driver's feet are doing; only the spotter's own last two words are let
    /// finish. A faster class behind can wait for the brakes to come off.
    fn spot(&mut self, m: &Moment<'_>, off_brakes: bool) -> Option<Call> {
        if let Some(spotted) = m.spotted
            && let Some((call, stale)) = spotters_call(spotted, m.russian)
        {
            self.spotting = Some((call, m.now_ms + stale));
        }
        let (_, until) = self.spotting.as_ref()?;
        if m.now_ms > *until {
            self.spotting = None;
            return None;
        }
        let speaking = m.now_ms < self.speaking_until;
        let faster = self
            .spotting
            .as_ref()
            .is_some_and(|(call, _)| call.key == FASTER_KEY);
        let ready = match faster {
            true => off_brakes && !speaking && !m.alongside,
            false => m.now_ms >= self.spotting_until,
        };
        if !ready {
            return None;
        }
        let (mut call, _) = self.spotting.take()?;
        call.over_another = speaking;
        self.spotting_until = self.say(&call, m.now_ms);
        Some(call)
    }

    /// What to show while a line is said, and a moment after.
    pub fn subtitle(&self, now_ms: u64) -> Option<&Subtitle> {
        self.subtitle
            .as_ref()
            .filter(|(_, until)| now_ms < *until)
            .map(|(s, _)| s)
    }

    fn notice_events(&mut self, m: &Moment<'_>) {
        if !self.checked {
            self.checked = true;
            self.event(Event::RadioCheck, None, m.now_ms, String::new());
        }
        // The record as it stood before the lap that is closing now: read on
        // every tick without a new lap, so a front end that writes this lap
        // into the records on the same tick cannot make it its own record.
        if m.lap_count <= self.lap_seen && m.record_ms > 0 {
            self.record_ms = match self.record_ms {
                0 => m.record_ms,
                mine => mine.min(m.record_ms),
            };
        }
        if m.lap_count > self.lap_seen {
            let first = self.lap_seen == 0 && self.best_ms == 0;
            self.lap_seen = m.lap_count;
            let lap = m.last_lap_ms;
            if lap > 0 {
                self.pace(m, lap, first);
            }
            if m.race && m.total_laps > 0 {
                let left = m.total_laps - m.lap_count;
                if left == 1 {
                    self.event(Event::LastLap, None, m.now_ms, String::new());
                } else if LAPS_SAID.contains(&left) {
                    self.event(Event::LapsToGo, Some(left as u32), m.now_ms, String::new());
                }
            }
            if let Some(laps) = m.fuel_laps {
                let whole = laps.floor() as i32;
                if whole >= 2 && (whole < 5 || m.lap_count % FUEL_EVERY == 0) {
                    let (low, high) = lines::for_event(Event::FuelLaps)
                        .and_then(|l| l.values)
                        .unwrap_or((2, 40));
                    let n = (whole as u32).clamp(low, high);
                    self.event(Event::FuelLaps, Some(n), m.now_ms, format!("{laps:.1}"));
                }
            }
        }
        self.notice_the_race(m);
        if m.drifting && !self.was_drifting {
            self.event(Event::Drifting, None, m.now_ms, String::new());
        }
        self.was_drifting = m.drifting;
    }

    /// A call of the race plan's, once each. The plan decides that there is
    /// one; here only whether it has been passed on already.
    fn notice_the_plan(&mut self, m: &Moment<'_>) {
        use crate::race_plan::live::Call as Plan;
        let Some(call) = m.plan else {
            // Not forgotten: the same call a moment later is not a new one.
            return;
        };
        if self.planned.is_some_and(|last| last.same_as(&call)) {
            return;
        }
        self.planned = Some(call);
        let event = match call {
            Plan::Box { .. } => Event::PlanBox,
            Plan::WindowOpen { .. } => Event::PlanWindow,
            Plan::SaveFuel { .. } => Event::PlanSave,
        };
        self.event(event, None, m.now_ms, call.detail(m.russian));
    }

    /// The coach's braking point, once for each corner and distance.
    ///
    /// Only that one of the coach's instructions: it is a number to try at a
    /// place, and it can be taken in without looking. The rest stay on the
    /// screen, which the driver reads in the pits. A corner or a distance the
    /// voice has no clip for stays there too.
    fn notice_the_coach(&mut self, m: &Moment<'_>) {
        let Some(focus) = m.coach else {
            return;
        };
        let Some(metres) = focus.later_m.map(|by| by.round().max(0.0) as u32) else {
            return;
        };
        let this = (focus.corner, metres);
        if self.coached == Some(this) {
            return;
        }
        let (Some(at), Some(later)) = (
            lines::for_event(Event::AtCorner),
            lines::for_event(Event::BrakeLater),
        ) else {
            return;
        };
        let corner = focus.corner as u32;
        let has = |line: &Line, n: u32| line.values.is_some_and(|(a, b)| (a..=b).contains(&n));
        if !has(at, corner) || !has(later, metres) {
            return;
        }
        self.coached = Some(this);
        // Last lap's corner, still waiting for a straight, is old news.
        self.queue.retain(|w| w.id != later.id);
        self.enqueue(later, Some(metres), m.now_ms, focus.because.clone(), 0);
        if let Some(waiting) = self.queue.iter_mut().find(|w| w.id == later.id) {
            let call = &mut waiting.call;
            call.key = format!(
                "{}{AND_THEN}{}",
                lines::clip_key(at, Some(corner)),
                call.key
            );
            call.said = format!("{} {}", lines::spoken(at, Some(corner)), call.said);
            // The coach's own sentence, in the screen's language.
            call.subtitle.text = focus.instruction.clone();
        }
    }

    /// Minutes left in a race to a clock, and a place that has changed.
    fn notice_the_race(&mut self, m: &Moment<'_>) {
        if !m.race {
            return;
        }
        if m.total_laps == 0 && m.time_left_ms > 0.0 {
            // Rounded up, so "ten minutes" is said as the clock passes 10:00.
            let minutes = (m.time_left_ms / 60_000.0).ceil() as i32;
            let crossed = self.minutes_left > 0 && minutes < self.minutes_left;
            if crossed && minutes == 1 {
                self.event(Event::LastMinute, None, m.now_ms, String::new());
            } else if crossed && MINUTES_SAID.contains(&minutes) {
                self.event(
                    Event::MinutesToGo,
                    Some(minutes as u32),
                    m.now_ms,
                    String::new(),
                );
            }
            self.minutes_left = minutes;
        }
        if m.position > 0 {
            if m.position != self.place.0 {
                self.place = (m.position, m.now_ms);
            }
            let (place, since) = self.place;
            // The grid is where the race starts, not news.
            if self.place_said == 0 {
                self.place_said = place;
            }
            let held = m.now_ms.saturating_sub(since) >= PLACE_HELD_MS;
            let rested = self
                .place_called
                .is_none_or(|at| m.now_ms.saturating_sub(at) >= PLACE_EVERY_MS);
            let said_up_to = lines::for_event(Event::Position)
                .and_then(|line| line.values)
                .map_or(0, |(_, high)| high as i32);
            if place != self.place_said && held && rested && place <= said_up_to {
                let detail = match place < self.place_said {
                    true => format!("up from P{}", self.place_said),
                    false => format!("down from P{}", self.place_said),
                };
                self.place_said = place;
                self.place_called = Some(m.now_ms);
                self.event(Event::Position, Some(place as u32), m.now_ms, detail);
            }
        }
    }

    /// One line about the lap that just closed, the best news of them: a
    /// record over every session, a best of this one, three steady laps, a
    /// lap close to the best. Two at once would be the radio talking over
    /// its own good news.
    fn pace(&mut self, m: &Moment<'_>, lap: i32, first: bool) {
        let session_best = self.best_ms;
        self.recent.push(lap);
        if self.recent.len() > 3 {
            self.recent.remove(0);
        }
        let record = self.record_ms;
        if record > 0 && lap < record {
            self.record_ms = lap;
            if lap < session_best || session_best == 0 {
                self.best_ms = lap;
            }
            let detail = format!(
                "{} — {} under your record",
                lap_time(lap),
                gap(record - lap)
            );
            self.event(Event::BestEver, None, m.now_ms, detail);
            return;
        }
        if session_best == 0 || lap < session_best {
            self.best_ms = lap;
            // The first timed lap is a best by definition and says nothing; a
            // best is news when it beats one.
            if session_best > 0 && !first {
                self.event(Event::PersonalBest, None, m.now_ms, lap_time(lap));
            }
            return;
        }
        let spread = self.recent.iter().max().zip(self.recent.iter().min());
        if self.recent.len() == 3
            && let Some((slowest, fastest)) = spread
            && slowest - fastest <= CLOSE_MS
        {
            let detail = format!("{} to {}", lap_time(*fastest), lap_time(*slowest));
            self.event(Event::Steady, None, m.now_ms, detail);
            return;
        }
        // **The gap, every lap**, the way an engineer gives it: "zero point
        // four off your best". Rounded to the tenth the clip says.
        let off = lap - session_best;
        if (1..=OFF_SAID_UP_TO_MS).contains(&off) {
            let tenths = ((off + 50) / 100).clamp(1, 15) as u32;
            let detail = format!("{} — {} off", lap_time(lap), gap(off));
            self.event(Event::OffBest, Some(tenths), m.now_ms, detail);
        }
    }

    fn event(&mut self, event: Event, value: Option<u32>, now: u64, detail: String) {
        let Some(line) = lines::for_event(event) else {
            return;
        };
        // An event that repeats by nature — fuel each lap — is not held back
        // by the cooldown; one that is news once is. **A best is news every
        // time**: two bests three minutes apart are two things worth hearing,
        // and the cooldown silenced the second.
        let news = matches!(
            event,
            Event::PersonalBest | Event::BestEver | Event::PlanBox
        );
        if value.is_none() && !news && self.recently(line, now, 0) {
            return;
        }
        if self.queue.iter().any(|w| w.id == line.id) {
            return;
        }
        self.enqueue(line, value, now, detail, 0);
    }

    fn notice_advice(&mut self, m: &Moment<'_>) {
        for advice in m.advice {
            let category = english(&advice.category);
            let component = english(&advice.component);
            let cause = advice
                .chain
                .as_ref()
                .map(|c| english(&c.cause))
                .unwrap_or_default();
            let Some(line) = lines::find(&category, &component, &cause) else {
                continue;
            };
            let level = severity_level(&advice.severity);
            if self.recently(line, m.now_ms, level) {
                continue;
            }
            if self.queue.iter().any(|w| w.id == line.id) {
                continue;
            }
            let detail = match advice.chain.as_ref() {
                Some(chain) if !chain.effect.is_empty() => {
                    format!("{} — {}", advice.message, chain.effect)
                }
                _ => advice.message.clone(),
            };
            self.enqueue(line, None, m.now_ms, detail, level);
        }
    }

    /// Said within [`REPEAT_AFTER`], and not worse now than it was then.
    fn recently(&self, line: &Line, now: u64, level: u8) -> bool {
        self.said
            .get(line.id)
            .is_some_and(|(at, was)| now.saturating_sub(*at) < REPEAT_AFTER && level <= *was)
    }

    fn enqueue(
        &mut self,
        line: &'static Line,
        value: Option<u32>,
        now: u64,
        detail: String,
        level: u8,
    ) {
        let critical = level >= 2;
        let urgent = line.style == Style::Urgent;
        let call = Call {
            key: lines::clip_key(line, value),
            style: line.style,
            over_another: false,
            said: lines::spoken(line, value),
            subtitle: Subtitle {
                // A line with a number in it is not in the dictionary, and
                // falls back to what is said.
                text: match value {
                    None => crate::i18n::translate(line.said, self.russian).to_string(),
                    Some(_) => lines::spoken(line, value),
                },
                detail,
                style: Some(line.style),
                critical: critical || urgent,
            },
        };
        let waiting = Waiting {
            call,
            id: line.id,
            level,
            since: now,
            urgent,
        };
        // Urgent to the front; the rest keep the engineer's order.
        if urgent {
            let at = self
                .queue
                .iter()
                .position(|w| !w.urgent)
                .unwrap_or(self.queue.len());
            self.queue.insert(at, waiting);
        } else {
            self.queue.push(waiting);
        }
        // A radio that has fallen this far behind is not catching up.
        self.queue.truncate(6);
    }
}

const FASTER_KEY: &str = "spot.faster";

/// The line for what the spotter saw, and how long it stays true.
fn spotters_call(spotted: Spotted, russian: bool) -> Option<(Call, u64)> {
    let (event, detail, stale) = match spotted {
        Spotted::CarLeft => (Event::CarLeft, String::new(), SPOTTER_STALE),
        Spotted::CarRight => (Event::CarRight, String::new(), SPOTTER_STALE),
        Spotted::BothSides => (Event::BothSides, String::new(), SPOTTER_STALE),
        Spotted::ClearLeft => (Event::ClearLeft, String::new(), SPOTTER_STALE),
        Spotted::ClearRight => (Event::ClearRight, String::new(), SPOTTER_STALE),
        Spotted::Clear => (Event::Clear, String::new(), SPOTTER_STALE),
        Spotted::FasterClass { class, gap_s } => (
            Event::FasterClass,
            format!("{class} \u{b7} {gap_s:.1} {}", "s|gap".tr(russian)),
            FASTER_STALE,
        ),
    };
    let line = lines::for_event(event)?;
    let call = Call {
        key: line.id.to_string(),
        style: line.style,
        over_another: false,
        said: line.said.to_string(),
        subtitle: Subtitle {
            text: line.said.tr(russian).to_string(),
            detail,
            style: Some(line.style),
            critical: line.style == Style::Urgent,
        },
    };
    Some((call, stale))
}

/// The radio as a front end holds it: what to say, the voice that says it,
/// and the clock. **One call a tick and nothing else** — the terminal and the
/// window each own one and do the same two things with it, which is what
/// keeps them saying the same thing.
pub struct Station {
    radio: Radio,
    player: Option<voice::Player>,
    sound: Option<voice::Sound>,
    started: std::time::Instant,
    /// Where the car is — car, circuit, layout — and this driver's own best
    /// there, read from the records once each time the place changes.
    here: Option<([String; 3], i32)>,
    plan: Option<crate::race_plan::live::Call>,
    coach: Option<crate::coach::Focus>,
    /// See [`Self::hold_clock`].
    held_ms: Option<u64>,
    rivals: Rivals,
    spotter: Spotter,
    /// What the spotter saw on the last look, until it is on the radio.
    spotted: Option<Spotted>,
}

impl Default for Station {
    fn default() -> Self {
        Self::new()
    }
}

impl Station {
    pub fn new() -> Self {
        let lengths = pack::Pack::embedded(pack::Voice::Male)
            .map(|p| p.lengths())
            .unwrap_or_default();
        Self {
            radio: Radio::new().with_lengths(lengths),
            player: None,
            sound: None,
            started: std::time::Instant::now(),
            here: None,
            plan: None,
            coach: None,
            held_ms: None,
            rivals: Rivals::default(),
            spotter: Spotter::default(),
            spotted: None,
        }
    }

    /// What the race plan calls for now, from
    /// [`Planner::call`](crate::race_plan::live::Planner::call). Set before
    /// [`Station::tick`], every tick or when it changes.
    pub fn set_plan(&mut self, call: Option<crate::race_plan::live::Call>) {
        self.plan = call;
    }

    /// The coach's one thing for this lap. Set before [`Station::tick`], every
    /// tick or when it changes.
    pub fn set_coach(&mut self, focus: Option<&crate::coach::Focus>) {
        if self.coach.as_ref() != focus {
            self.coach = focus.cloned();
        }
    }

    /// Look at the cars around, before [`Self::tick`] on the same reading.
    ///
    /// Here because the gaps, the spotter and what is said about either have
    /// to be of one moment and by one clock.
    pub fn look(&mut self, reading: &crate::games::Reading) {
        let now = self.now_ms();
        let gaps = self.rivals.update(now, reading);
        // A call a tick had no use for is of a moment that has gone.
        self.spotted = self.spotter.update(now, reading, gaps);
    }

    /// The gaps to the cars around, as of the last look.
    pub fn gaps(&self) -> &Picture {
        self.rivals.picture()
    }

    /// Who is alongside, as last called.
    pub fn alongside(&self) -> crate::games::Beside {
        self.spotter.alongside()
    }

    /// It is this moment, in milliseconds, until told otherwise: for a session
    /// that is not going by at the speed of the wall's clock. Every gap is in
    /// seconds, and has to be in that session's. Nothing is spoken from here
    /// on — nobody can talk along to twenty minutes in ten seconds.
    pub fn hold_clock(&mut self, now_ms: u64) {
        self.held_ms = Some(now_ms);
    }

    fn now_ms(&self) -> u64 {
        self.held_ms
            .unwrap_or_else(|| self.started.elapsed().as_millis() as u64)
    }

    /// This driver's own best where the car is now. The records are read
    /// once per car and circuit — a file, never once a tick.
    fn record_here(&mut self, fixed: &crate::games::Fixed) -> i32 {
        let same = self.here.as_ref().is_some_and(|(place, _)| {
            place[0] == fixed.car_model && place[1] == fixed.track && place[2] == fixed.track_config
        });
        if !same {
            let best = match fixed.car_model.is_empty() || fixed.track.is_empty() {
                true => None,
                false => crate::records::RecordManager::new().own_best(
                    &fixed.car_model,
                    &fixed.track,
                    &fixed.track_config,
                ),
            };
            self.here = Some((
                [
                    fixed.car_model.clone(),
                    fixed.track.clone(),
                    fixed.track_config.clone(),
                ],
                best.unwrap_or(0),
            ));
        }
        self.here.as_ref().map_or(0, |(_, best)| *best)
    }

    /// One tick, from what the front end already holds.
    pub fn tick(
        &mut self,
        config: &crate::config::RadioConfig,
        fixed: &crate::games::Fixed,
        car: &crate::games::Car,
        session: &crate::games::Session,
        engineer: &crate::engineer::Engineer,
        advice: &[Recommendation],
    ) {
        let spotted = self.spotted.take();
        if !config.voice_on && !config.subtitles {
            return;
        }
        let beside = self.spotter.alongside();
        let fuel = engineer.stats.fuel_laps_remaining;
        let record_ms = self.record_here(fixed);
        let moment = Moment {
            now_ms: self.now_ms(),
            connected: true,
            speed_kmh: car.speed_kmh,
            brake: car.brake,
            lateral_g: car.acc_g[0],
            lap_count: session.completed_laps,
            last_lap_ms: session.last_lap_ms,
            best_lap_ms: session.best_lap_ms,
            record_ms,
            race: session.kind == crate::games::SessionKind::Race,
            total_laps: session.total_laps,
            time_left_ms: session.session_time_left_ms,
            position: session.position,
            fuel_laps: (fuel > 0.0).then_some(fuel),
            drifting: engineer.drifting(session),
            plan: self.plan,
            coach: self.coach.as_ref(),
            spotted: spotted.filter(|_| config.spotter),
            alongside: config.spotter && (beside.left || beside.right),
            russian: engineer.is_ru(),
            advice,
        };
        let Some(call) = self.radio.tick(&moment) else {
            return;
        };
        if !config.voice_on || call.over_another || self.held_ms.is_some() {
            return;
        }
        let sound = config.sound();
        // **The lengths of the voice that speaks.** Taken from the male pack
        // once, so a female line could still be playing when the radio
        // thought it had ended.
        if self.sound.is_none_or(|was| was.voice != sound.voice) {
            self.radio.lengths = pack::Pack::embedded(sound.voice)
                .map(|p| p.lengths())
                .unwrap_or_default();
        }
        match (&self.player, self.sound) {
            (Some(player), Some(was)) if was != sound => player.set(sound),
            (Some(_), _) => {}
            (None, _) => self.player = voice::Player::start(sound).ok(),
        }
        self.sound = Some(sound);
        if let Some(player) = &self.player {
            player.say(&call.key);
        }
    }

    /// No car this tick: the radio waits for the straight it will need.
    pub fn idle(&mut self) {
        let moment = Moment {
            now_ms: self.now_ms(),
            ..Moment::default()
        };
        let _ = self.radio.tick(&moment);
    }

    /// What to show now, if the driver wants subtitles.
    pub fn subtitle(&self, config: &crate::config::RadioConfig) -> Option<&Subtitle> {
        config
            .subtitles
            .then(|| self.radio.subtitle(self.now_ms()))
            .flatten()
    }
}

fn severity_level(severity: &Severity) -> u8 {
    match severity {
        Severity::Info => 0,
        Severity::Warning => 1,
        Severity::Critical => 2,
    }
}

/// The English of a word the screen may show in Russian.
fn english(text: &str) -> String {
    crate::i18n::english_of(text).unwrap_or(text).to_string()
}

/// How long a line takes to say when the pack does not know: about two and a
/// half words a second on the radio.
pub fn estimated_seconds(said: &str) -> f32 {
    (said.split_whitespace().count() as f32 / 2.6).max(1.0)
}

/// A gap between two laps as the subtitle shows it: "0.214 s".
fn gap(ms: i32) -> String {
    format!("{:.3} s", ms.max(0) as f32 / 1000.0)
}

fn lap_time(ms: i32) -> String {
    let ms = ms.max(0);
    format!("{}:{:02}.{:03}", ms / 60_000, (ms / 1000) % 60, ms % 1000)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::engineer::Chain;

    fn finding(category: &str, component: &str, cause: &str, severity: Severity) -> Recommendation {
        Recommendation {
            component: component.to_string(),
            category: category.to_string(),
            severity,
            message: format!("{component} {category}"),
            action: String::new(),
            parameters: Vec::new(),
            confidence: 0.9,
            chain: Some(Chain {
                cause: cause.to_string(),
                effect: "112 °C".to_string(),
                confirm: String::new(),
                evidence: Default::default(),
            }),
        }
    }

    fn moment(now_ms: u64, advice: &[Recommendation]) -> Moment<'_> {
        Moment {
            now_ms,
            connected: true,
            speed_kmh: 200.0,
            advice,
            ..Default::default()
        }
    }

    /// Run the radio over a stretch of road and collect what it said.
    fn drive(
        radio: &mut Radio,
        from: u64,
        to: u64,
        advice: &[Recommendation],
        brake: f32,
    ) -> Vec<Call> {
        let mut said = Vec::new();
        let mut t = from;
        while t <= to {
            let mut m = moment(t, advice);
            m.brake = brake;
            if let Some(call) = radio.tick(&m) {
                said.push(call);
            }
            t += 50;
        }
        said
    }

    /// Drive a sequence of laps — each a minute of straight road ending on
    /// the lap line — and collect what was said, with a stored record.
    fn laps(record_ms: i32, times: &[i32]) -> Vec<Call> {
        let mut radio = Radio::new();
        let mut said = Vec::new();
        let mut t = 0;
        let mut last = 0;
        for (done, time) in std::iter::once(0).chain(times.iter().copied()).enumerate() {
            if done > 0 {
                last = time;
            }
            for _ in 0..1_200 {
                let mut m = moment(t, &[]);
                m.lap_count = done as i32;
                m.last_lap_ms = last;
                m.record_ms = record_ms;
                said.extend(radio.tick(&m));
                t += 50;
            }
        }
        said
    }

    fn keys(said: &[Call]) -> Vec<&str> {
        said.iter()
            .map(|c| c.key.as_str())
            .filter(|k| *k != "radio.check")
            .collect()
    }

    fn later(corner: usize, metres: Option<f32>) -> crate::coach::Focus {
        crate::coach::Focus {
            corner,
            lost_ms: 240,
            phase: None,
            later_m: metres,
            instruction: format!("Brake later into T{corner}"),
            because: "T7 cost 0.24 s".to_string(),
            check: String::new(),
            progress: crate::coach::Progress::New,
        }
    }

    /// What is said over a minute with one thing to work on.
    fn coached(radio: &mut Radio, from: u64, focus: &crate::coach::Focus) -> Vec<Call> {
        let mut said = Vec::new();
        for tick in 0..1_200 {
            let mut m = moment(from + tick * 50, &[]);
            m.coach = Some(focus);
            said.extend(radio.tick(&m).filter(|c| c.key != "radio.check"));
        }
        said
    }

    #[test]
    fn a_braking_point_is_said_with_its_corner_and_its_metres() {
        let mut radio = Radio::new();
        let said = coached(&mut radio, 0, &later(7, Some(14.2)));
        assert_eq!(keys(&said), ["coach.corner.7+coach.later.14"], "once");
        let call = said.first().unwrap();
        assert_eq!(
            call.said,
            "You're early into turn seven. Brake fourteen metres later."
        );
        assert_eq!(call.subtitle.text, "Brake later into T7");
        assert_eq!(call.subtitle.detail, "T7 cost 0.24 s");
        // The next lap it is nine metres: that is a new thing to say.
        let said = coached(&mut radio, 90_000, &later(7, Some(9.0)));
        assert_eq!(keys(&said), ["coach.corner.7+coach.later.9"]);
    }

    #[test]
    fn a_thing_with_no_distance_or_no_clip_stays_on_the_screen() {
        for focus in [
            later(7, None),
            later(7, Some(1.0)),
            later(7, Some(90.0)),
            later(73, Some(14.0)),
        ] {
            let said = coached(&mut Radio::new(), 0, &focus);
            assert!(keys(&said).is_empty(), "{said:?}");
        }
    }

    #[test]
    fn a_line_of_two_clips_lasts_as_long_as_both() {
        let lengths = [("a", 1.0), ("b", 2.0)].map(|(k, s)| (k.to_string(), s));
        let mut radio = Radio::new().with_lengths(HashMap::from(lengths));
        let call = Call {
            key: "a+b".to_string(),
            style: Style::Calm,
            said: String::new(),
            subtitle: Subtitle::default(),
            over_another: false,
        };
        assert_eq!(radio.say(&call, 0), 3_000 + RADIO_AROUND_MS);
    }

    #[test]
    fn a_lap_under_the_stored_record_is_a_record_not_just_a_best() {
        let said = laps(100_000, &[101_000, 99_500]);
        assert_eq!(keys(&said), ["lap.ever"], "{said:?}");
        let ever = said.iter().find(|c| c.key == "lap.ever").unwrap();
        assert!(
            ever.subtitle.detail.contains("0.500 s under"),
            "{:?}",
            ever.subtitle
        );
    }

    #[test]
    fn the_first_lap_can_be_a_record_when_there_is_one_to_beat() {
        assert_eq!(keys(&laps(100_000, &[99_000])), ["lap.ever"]);
        // With nothing stored, a first lap is only a first lap.
        assert!(keys(&laps(0, &[99_000])).is_empty());
    }

    #[test]
    fn two_bests_minutes_apart_are_both_said() {
        let said = laps(0, &[102_000, 101_000, 100_000]);
        assert_eq!(keys(&said), ["best.lap", "best.lap"], "{said:?}");
    }

    #[test]
    fn the_gap_to_the_best_is_said_in_tenths_and_a_mistake_is_not() {
        assert_eq!(keys(&laps(0, &[100_000, 100_250])), ["lap.off.0.3"]);
        assert_eq!(keys(&laps(0, &[100_000, 101_440])), ["lap.off.1.4"]);
        assert!(keys(&laps(0, &[100_000, 104_000])).is_empty());
        let off = laps(0, &[100_000, 100_250]);
        assert_eq!(off.last().unwrap().said, "Zero point three off your best.");
    }

    #[test]
    fn three_steady_laps_say_so_instead_of_the_gap() {
        let said = laps(0, &[100_000, 100_200, 100_100]);
        assert_eq!(keys(&said), ["lap.off.0.2", "lap.steady"], "{said:?}");
    }

    /// A race of `total` laps, driven lap by lap, at a constant pace.
    fn race(total: i32) -> Vec<Call> {
        let mut radio = Radio::new();
        let mut said = Vec::new();
        let mut t = 0;
        for done in 0..total {
            for _ in 0..1_200 {
                let mut m = moment(t, &[]);
                m.race = true;
                m.total_laps = total;
                m.lap_count = done;
                m.last_lap_ms = if done > 0 { 100_000 } else { 0 };
                said.extend(radio.tick(&m));
                t += 50;
            }
        }
        said
    }

    #[test]
    fn the_laps_left_are_counted_down_and_the_last_is_its_own_line() {
        let said = race(12);
        let about_the_race: Vec<&str> = keys(&said)
            .into_iter()
            .filter(|key| key.starts_with("race."))
            .collect();
        assert_eq!(
            about_the_race,
            [
                "race.laps.10",
                "race.laps.5",
                "race.laps.4",
                "race.laps.3",
                "race.laps.2",
                "race.last"
            ],
            "{said:?}"
        );
    }

    #[test]
    fn minutes_are_said_as_the_clock_passes_them() {
        let mut radio = Radio::new();
        let mut said = Vec::new();
        let mut t = 0;
        let mut left = 12.0 * 60_000.0;
        while left > 0.0 {
            let mut m = moment(t, &[]);
            m.race = true;
            m.time_left_ms = left;
            said.extend(radio.tick(&m));
            t += 50;
            left -= 50.0;
        }
        assert_eq!(
            keys(&said),
            [
                "race.minutes.10",
                "race.minutes.5",
                "race.minutes.3",
                "race.minutes.2",
                "race.minute"
            ],
            "{said:?}"
        );
    }

    #[test]
    fn a_place_is_said_once_it_holds_and_the_grid_is_not() {
        let mut radio = Radio::new();
        let mut said = Vec::new();
        // P5 off the grid, a pass and a pass back inside a second, then P4
        // for good.
        let places = [(5, 0u64), (4, 30_000), (5, 30_800), (4, 40_000)];
        let mut t = 0;
        while t < 80_000 {
            let place = places.iter().rev().find(|(_, from)| t >= *from).unwrap().0;
            let mut m = moment(t, &[]);
            m.race = true;
            m.position = place;
            said.extend(radio.tick(&m));
            t += 50;
        }
        assert_eq!(keys(&said), ["race.position.4"], "{said:?}");
        let call = said.iter().find(|c| c.key == "race.position.4").unwrap();
        assert_eq!(call.subtitle.detail, "up from P5");
    }

    #[test]
    fn nothing_about_the_race_outside_one() {
        let mut radio = Radio::new();
        let mut said = Vec::new();
        for (i, t) in (0..60_000).step_by(50).enumerate() {
            let mut m = moment(t, &[]);
            m.total_laps = 10;
            m.time_left_ms = 300_000.0 - i as f32 * 50.0;
            m.position = if t > 10_000 { 2 } else { 3 };
            said.extend(radio.tick(&m));
        }
        assert!(keys(&said).is_empty(), "{said:?}");
    }

    /// The plan holds its call for as long as it is true, and the radio says
    /// it once — in the screen's language, with the litres under it. A second
    /// stop is news; the window moving by a lap is not.
    #[test]
    fn a_call_of_the_race_plan_is_said_once() {
        use crate::race_plan::live::Call as Plan;
        let mut radio = Radio::new();
        let mut said = Vec::new();
        let boxed = |lap| Plan::Box {
            lap,
            add_l: 61.0,
            tyres: true,
        };
        let open = |latest| Plan::WindowOpen { lap: 20, latest };
        let calls = [
            (0, None),
            (20_000, Some(open(24))),
            (60_000, Some(open(23))),
            (100_000, None),
            (110_000, Some(boxed(20))),
            (180_000, None),
            (200_000, Some(boxed(31))),
        ];
        for t in (0..260_000).step_by(50) {
            let mut m = moment(t, &[]);
            m.russian = true;
            m.plan = calls.iter().rev().find(|(from, _)| t >= *from).unwrap().1;
            said.extend(radio.tick(&m));
        }
        assert_eq!(
            keys(&said),
            ["plan.window", "plan.box", "plan.box"],
            "{said:?}"
        );
        let call = said.iter().rfind(|call| call.key == "plan.box").unwrap();
        assert_eq!(call.style, Style::Urgent);
        assert!(call.subtitle.detail.contains("61.0"), "{:?}", call.subtitle);
        assert_ne!(call.subtitle.text, call.said, "the subtitle is translated");
    }

    #[test]
    fn the_radio_checks_in_once() {
        let mut radio = Radio::new();
        let said = drive(&mut radio, 0, 30_000, &[], 0.0);
        assert_eq!(said.iter().filter(|c| c.key == "radio.check").count(), 1);
    }

    #[test]
    fn nothing_is_said_under_braking() {
        let mut radio = Radio::new();
        let hot = [finding(
            "Overheat",
            "Tyres",
            "the tyre is being given more energy",
            Severity::Warning,
        )];
        let said = drive(&mut radio, 0, 60_000, &hot, 0.8);
        assert!(said.is_empty(), "spoke under braking: {said:?}");
        // The brakes come off: the radio check and the line, on the straight.
        let said = drive(&mut radio, 60_000, 80_000, &hot, 0.0);
        assert!(said.iter().any(|c| c.key == "tyres.hot"), "{said:?}");
    }

    #[test]
    fn a_finding_is_said_once_until_it_gets_worse() {
        let mut radio = Radio::new();
        let warm = [finding(
            "Overheat",
            "Tyres",
            "the tyre is being given more energy",
            Severity::Warning,
        )];
        let said = drive(&mut radio, 0, 120_000, &warm, 0.0);
        assert_eq!(said.iter().filter(|c| c.key == "tyres.hot").count(), 1);
        let worse = [finding(
            "Overheat",
            "Tyres",
            "the tyre is being given more energy",
            Severity::Critical,
        )];
        let said = drive(&mut radio, 120_000, 140_000, &worse, 0.0);
        assert_eq!(
            said.iter().filter(|c| c.key == "tyres.hot").count(),
            1,
            "worse is news"
        );
    }

    #[test]
    fn urgent_goes_first_and_does_not_wait_for_a_straight() {
        let mut radio = Radio::new();
        let both = [
            finding(
                "Overheat",
                "Tyres",
                "the tyre is being given more energy",
                Severity::Warning,
            ),
            finding(
                "Bias",
                "Brakes",
                "too much of the braking is landing on the rear axle",
                Severity::Critical,
            ),
        ];
        // Loaded in a corner, off the brakes: only the urgent line can go.
        let mut said = Vec::new();
        for t in (0..20_000).step_by(50) {
            let mut m = moment(t, &both);
            m.lateral_g = 1.5;
            said.extend(radio.tick(&m));
        }
        assert_eq!(
            said.first().map(|c| c.key.as_str()),
            Some("bias.rear"),
            "{said:?}"
        );
        assert!(
            said.iter().all(|c| c.key != "tyres.hot"),
            "a calm line in a corner"
        );
    }

    #[test]
    fn the_subtitle_carries_the_measurement() {
        let mut radio = Radio::new();
        let hot = [finding(
            "Overheat",
            "Tyres",
            "the tyre is being given more energy",
            Severity::Warning,
        )];
        let said = drive(&mut radio, 0, 30_000, &hot, 0.0);
        let call = said.iter().find(|c| c.key == "tyres.hot").unwrap();
        assert!(
            call.subtitle.detail.contains("112 °C"),
            "{:?}",
            call.subtitle
        );
        assert!(call.subtitle.text.starts_with("Tyres are overheating"));
    }

    #[test]
    fn a_best_lap_is_news_only_when_it_beats_one() {
        let mut radio = Radio::new();
        let mut said = Vec::new();
        for (lap, time) in [(1, 92_000), (2, 91_500), (3, 93_000)] {
            for t in 0..400 {
                let mut m = moment(lap as u64 * 100_000 + t * 50, &[]);
                m.lap_count = lap;
                m.last_lap_ms = time;
                said.extend(radio.tick(&m));
            }
        }
        assert_eq!(
            said.iter().filter(|c| c.key == "best.lap").count(),
            1,
            "{said:?}"
        );
    }

    #[test]
    fn fuel_is_said_with_its_number() {
        let mut radio = Radio::new();
        let mut said = Vec::new();
        for t in 0..400 {
            let mut m = moment(t * 50, &[]);
            m.lap_count = 5;
            m.fuel_laps = Some(11.6);
            said.extend(radio.tick(&m));
        }
        let fuel = said
            .iter()
            .find(|c| c.key.starts_with("fuel.laps"))
            .unwrap();
        assert_eq!(fuel.key, "fuel.laps.11");
        assert_eq!(fuel.said, "You've got fuel for eleven more laps.");
    }

    #[test]
    fn a_russian_screen_gets_the_same_line() {
        let mut radio = Radio::new();
        let category = "Overheat".tr(true).to_string();
        let component = "Tyres".tr(true).to_string();
        let cause = "the tyre is being given more energy than it can shed"
            .tr(true)
            .to_string();
        let hot = [finding(&category, &component, &cause, Severity::Warning)];
        let said = drive(&mut radio, 0, 30_000, &hot, 0.0);
        assert!(said.iter().any(|c| c.key == "tyres.hot"), "{said:?}");
    }

    fn spotted(now_ms: u64, what: Spotted) -> Moment<'static> {
        Moment {
            spotted: Some(what),
            alongside: true,
            ..moment(now_ms, &[])
        }
    }

    /// Over the top of a longer line, under braking: now, and not after it.
    #[test]
    fn a_car_alongside_goes_over_whatever_is_being_said() {
        let mut radio = Radio::new();
        let slow = drive(&mut radio, 0, 60_000, &[], 0.0);
        assert!(!slow.is_empty(), "the radio check at least");
        let hot = [finding(
            "Overheat",
            "Tyres",
            "the tyre is being given more energy",
            Severity::Critical,
        )];
        let mut now = 60_000;
        let first = loop {
            now += 50;
            assert!(now < 120_000, "the finding is said in the end");
            if let Some(call) = radio.tick(&moment(now, &hot)) {
                break call;
            }
        };
        assert!(!first.over_another);
        let mut m = spotted(now + 50, Spotted::CarLeft);
        m.brake = 0.9;
        let call = radio.tick(&m).expect("at once");
        assert_eq!(call.key, "spot.left");
        assert!(call.over_another, "the voice has to know it would be late");
        let shown = radio.subtitle(now + 60).expect("on screen");
        assert_eq!(shown.text, "Car left.");
        assert!(shown.critical);
    }

    /// Two calls in a row: the first is finished, then the newest, and one
    /// that has waited too long is not said at all.
    #[test]
    fn the_spotter_says_the_newest_and_never_an_old_one() {
        let mut radio = Radio::new();
        assert!(radio.tick(&spotted(0, Spotted::CarLeft)).is_some());
        assert!(radio.tick(&spotted(100, Spotted::BothSides)).is_none());
        assert!(radio.tick(&spotted(200, Spotted::ClearLeft)).is_none());
        let mut said = Vec::new();
        for now in (220..5_000).step_by(20) {
            said.extend(radio.tick(&Moment {
                alongside: true,
                ..moment(now, &[])
            }));
        }
        assert_eq!(keys(&said), ["spot.clear.left"]);

        let mut radio = Radio::new();
        radio.tick(&spotted(0, Spotted::CarLeft));
        radio.tick(&spotted(20, Spotted::Clear));
        let late = radio.tick(&moment(20 + SPOTTER_STALE + 1, &[]));
        assert!(late.is_none_or(|call| call.key != "spot.clear"));
    }

    /// The engineer keeps a calm line to himself while a car is alongside,
    /// and a faster class behind waits for the brakes.
    #[test]
    fn calm_talk_waits_for_a_clear_road() {
        let mut radio = Radio::new();
        for now in (0..8_000).step_by(50) {
            let said = radio.tick(&Moment {
                alongside: true,
                ..moment(now, &[])
            });
            assert_eq!(said, None, "at {now}");
        }
        assert!(!drive(&mut radio, 8_000, 10_000, &[], 0.0).is_empty());

        let mut radio = Radio::new();
        let faster = Spotted::FasterClass {
            class: crate::games::reading::Name::new("LMP2"),
            gap_s: 2.13,
        };
        let mut m = spotted(0, faster);
        m.alongside = false;
        m.brake = 0.8;
        m.russian = true;
        assert_eq!(radio.tick(&m), None);
        let mut said = Vec::new();
        for now in (50..3_000).step_by(50) {
            said.extend(radio.tick(&moment(now, &[])));
        }
        let call = said.iter().find(|call| call.key == "spot.faster");
        let subtitle = &call.expect("once off the brakes").subtitle;
        assert_ne!(subtitle.text, "Faster class behind.", "it is in Russian");
        assert!(subtitle.detail.starts_with("LMP2 \u{b7} 2.1 "));
    }

    /// The whole way through: a car on the page, a subtitle on the screen —
    /// and none with the spotter turned off.
    #[test]
    fn a_car_on_the_page_is_a_subtitle_on_the_screen() {
        use crate::config::RadioConfig;
        use crate::engineer::Engineer;
        use crate::games::{Around, Beside};
        let engineer = Engineer::new(&crate::config::AppConfig::default());
        for on in [true, false] {
            let config = RadioConfig {
                voice_on: false,
                spotter: on,
                ..RadioConfig::default()
            };
            let mut reading = crate::games::Reading::default();
            reading.session.status = crate::games::Status::Live;
            reading.car.speed_kmh = 150.0;
            reading.around = Some(Around {
                beside: Some(Beside {
                    left: true,
                    right: false,
                }),
                ..Around::default()
            });
            let mut station = Station::new();
            let mut shown = None;
            for tick in 0..20 {
                station.hold_clock(tick * 20);
                station.look(&reading);
                station.tick(
                    &config,
                    &reading.fixed,
                    &reading.car,
                    &reading.session,
                    &engineer,
                    &[],
                );
                shown = shown.or(station.subtitle(&config).map(|s| s.text.clone()));
            }
            assert_eq!(shown.as_deref() == Some("Car left."), on, "{shown:?}");
        }
    }
}
