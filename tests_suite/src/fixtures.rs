use ac_core::games::{Capabilities, Car, Reading, Session, Status};
use ac_core::session_info::SessionInfo;
use ac_tui::AppState;

pub struct TelemetrySampleFixture {
    pub car: Car,
    pub state: Session,
    pub session: SessionInfo,
}

pub struct TelemetrySessionFixture {
    pub samples: Vec<TelemetrySampleFixture>,
}

impl TelemetrySessionFixture {
    /// Generates a realistic 3-lap telemetry session (Lap 0: Outlap, Lap 1: Fast Lap 1:45.000, Lap 2: Cool Lap)
    pub fn generate_3_lap_session() -> Self {
        let mut samples = Vec::new();

        let lap_time_sec = 105.0; // 1:45.000
        let steps_per_lap = 210; // 0.5s per step
        let dt = lap_time_sec / steps_per_lap as f32;

        let mut total_time = 0.0f32;

        // `lap` doubles as the completed-lap count: it is incremented only
        // between iterations, so inside the body it is always the number of
        // laps finished so far.
        for lap in 0..3 {
            let base_speed = match lap {
                0 => 120.0, // Outlap
                1 => 180.0, // Push lap
                _ => 110.0, // Cool lap
            };

            for step in 0..steps_per_lap {
                total_time += dt;
                let progress = step as f32 / steps_per_lap as f32;

                let speed_kmh = base_speed + (progress * std::f32::consts::TAU).sin() * 40.0;
                // Dynamic tyre state
                let wear_factor = 1.0 - (total_time / 1000.0) * 0.05;

                let steer = (progress * std::f32::consts::TAU * 4.0).sin() * 0.3;
                // A lap is corners, and the engineer only judges camber on
                // frames where the tyre is loaded sideways. With acc_g left at
                // zero this fixture drove three laps of Monza in a straight
                // line, and the camber advice it asserted on came from an
                // outer edge that was never written at all — 88 °C inside
                // against a default 0 °C outside, an 88-degree spread no tyre
                // has ever run.
                let lat_g = steer * (speed_kmh / 120.0) * 3.0;
                let inner = 88.0 + lap as f32 * 2.0;

                let car = Car {
                    speed_kmh,
                    rpm: (5000.0 + (speed_kmh / 220.0) * 3500.0) as i32,
                    throttle: if step % 20 < 15 { 0.9 } else { 0.0 },
                    brake: if step % 20 >= 15 { 0.7 } else { 0.0 },
                    steer_angle: steer,
                    acc_g: [lat_g, 1.0, 0.0],
                    tyre_wear: [wear_factor; 4],
                    tyre_pressure_psi: [
                        27.2 + (lap as f32 * 0.3),
                        27.5 + (lap as f32 * 0.3),
                        26.8,
                        26.9,
                    ],
                    // The outer edge runs hotter than the inner: a car that
                    // wants more negative camber, which is what the engineer
                    // should say about it.
                    tyre_temp_inner_c: [inner; 4],
                    tyre_temp_middle_c: [inner + 1.5; 4],
                    tyre_temp_outer_c: [inner + 4.0; 4],
                    camber_rad: [
                        (-1.5f32).to_radians(),
                        (-1.5f32).to_radians(),
                        (-2.2f32).to_radians(),
                        (-2.2f32).to_radians(),
                    ],
                    // Fuel consumption
                    fuel_litres: (50.0 - total_time * 0.02).max(1.0),
                    ..Default::default()
                };

                let state = Session {
                    status: Status::Replay,
                    completed_laps: lap,
                    track_position: progress,
                    current_lap_ms: (progress * lap_time_sec * 1000.0) as i32,
                    last_lap_ms: if lap > 0 {
                        (lap_time_sec * 1000.0) as i32
                    } else {
                        0
                    },
                    best_lap_ms: if lap > 1 {
                        (lap_time_sec * 1000.0) as i32
                    } else {
                        0
                    },
                    session_time_left_ms: (1800.0 - total_time) * 1000.0,
                    fuel_per_lap: 2.1,
                    car_position_m: [
                        400.0 * (progress * std::f32::consts::TAU).cos(),
                        0.0,
                        250.0 * (progress * std::f32::consts::TAU).sin(),
                    ],
                    ..Default::default()
                };

                let session = SessionInfo {
                    car_name: "ks_ferrari_488_gt3".to_string(),
                    track_name: "monza".to_string(),
                    max_rpm: 8500,
                    ..Default::default()
                };

                samples.push(TelemetrySampleFixture {
                    car,
                    state,
                    session,
                });
            }
        }

        Self { samples }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_multi_lap_full_pipeline_integration() {
        let fixture = TelemetrySessionFixture::generate_3_lap_session();
        assert_eq!(fixture.samples.len(), 630);

        let mut app = AppState::new();
        // The driver's own race is not a fixture.
        app.race_file = None;
        app.config.auto_save = false;
        // These laps are made up and go in as a game's own, so without this
        // they would be a session in the journal of whoever runs the tests.
        app.config.keep_journal = false;

        // Process all 630 telemetry samples through the full application pipeline
        for sample in &fixture.samples {
            app.session_info = sample.session.clone();
            app.process_tick_logic(Reading {
                car: sample.car,
                session: sample.state,
                // The fixture is three laps of Assetto Corsa, which measures
                // all four. Left at the default it would be a game that
                // publishes nothing, and the engineer would rightly say so.
                capabilities: Capabilities::all(),
                ..Default::default()
            });
        }

        // 1. Verify telemetry history buffers aggregated correctly
        assert_eq!(app.car_history.len(), app.config.history_size);

        // 2. Verify SessionInfo updated correctly from stream
        assert_eq!(app.session_info.car_name, "ks_ferrari_488_gt3");
        assert_eq!(app.session_info.track_name, "monza");
        assert_eq!(app.session_info.max_rpm, 8500);

        // 3. Verify Analyzer recorded laps correctly
        assert!(app.analyzer.laps.len() >= 2);

        // 4. Verify Engineer engine generated advice for session
        // — after more of the same driving: 630 samples are ten seconds, and it
        // asks for half a minute of bends before it says a word about them.
        for sample in fixture.samples.iter().cycle().take(630 * 8) {
            app.engineer
                .update(&sample.car, &sample.state, &sample.session);
        }
        let last_sample = fixture.samples.last().expect("the fixture is not empty");
        let recs = app
            .engineer
            .analyze_live(&last_sample.car, &last_sample.state, None);
        assert!(!recs.is_empty());
    }
}
