// Pro Engineer — telemetry and race engineering for Assetto Corsa.
// Copyright (c) 2026 Rgosh and contributors.
//
// This program is free software under the GNU Affero General Public License,
// version 3, with the additional terms in NOTICE. It comes with NO WARRANTY.
// LICENSE has the text; LICENSING.md says what it means, including how to ask
// for a closed-source exception. Versions up to v0.3.6 were MIT and stay MIT.

pub mod games;

// Both `ac_paths` and `ac_structs` used to be re-exported here so that moving
// them into `games/` changed no call sites. Neither is now: what a game keeps
// where is that game's business, and the places that legitimately speak
// Assetto Corsa — its own folder, the overlay that installs a mod into it, the
// fake-telemetry simulator and the layout tests — say so by importing it under
// its own name.
pub mod advice_order;
pub mod analyzer;
pub mod atomic_file;
pub mod bests;
pub mod braking;
pub mod broadcast;
pub mod case;
pub mod checksum;
pub mod circuits;
pub mod coach;
pub mod confidence;
pub mod config;
pub mod consistency;
pub mod content_manager;
pub mod corner_names;
pub mod corners;
pub mod crash_logger;
pub mod debrief;
/// Drifting: the angle, the score, and what to work on.
pub mod drift;
pub mod driver_vs_car;
pub mod engineer;
/// The handbook both front ends draw. The words live here; the styling does
/// not — see the module note.
pub mod first_hour;
pub mod followup;
/// The force a wheel was sent over a lap, and how much of it was cut.
pub mod force;
pub mod glossary;
pub mod grip;
pub mod guide;
pub mod i18n;
pub mod incidents;
/// The driver's journal: sessions that outlive the program, what the weeks of
/// them say, and the training plan drawn from it.
pub mod journal;
/// Where a saved lap lives. One folder, found the same way from any
/// working directory, because two front ends looking in `./saved_laps`
/// are two front ends that cannot see each other's laps.
pub mod lan;
pub mod laps;
pub mod library;
/// The racing line against the reference, in metres across the road.
pub mod line;
pub mod memory;
/// A session as a MoTeC log i2 opens, beside the CSV of one lap.
pub mod motec;
pub mod net;
pub mod overlay;
pub mod plain_name;
pub mod process;
/// The whole race: stops, fuel, pit windows, and whether the plan still holds.
pub mod race_plan;
pub mod radio;
pub mod readiness;
pub mod records;
pub mod rejoin;
pub mod repeatability;
pub mod ring_buffer;
/// The gaps to the cars around, and whether they are closing.
pub mod rivals;
pub mod session_info;
pub mod session_report;
pub mod setup_advice;
pub mod setup_compare;
pub mod setup_manager;
pub mod setup_words;
pub mod shifts;
pub mod slips;
/// Who is alongside, and on which side.
pub mod spotter;
pub mod steady;
pub mod steam;
pub mod steam_profile;
pub mod stint;
/// Speed runs through traffic, scored the way those servers score them.
pub mod street;
pub mod track;
/// Whether this process is a test, which must not speak or be seen.
pub mod under_test;
pub mod updater;
/// The four wheels now: every number against its norm, and one answer.
pub mod wheels;

pub use ring_buffer::RingBuffer;
