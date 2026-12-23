use std::fmt::Display;
use std::fmt::Formatter;
use zerocopy::TryFromBytes;

/// Compile-time guarantee that these structs still match the Assetto Corsa
/// shared-memory ABI. A mismatch is a build error, not a test failure.
///
/// These are the sizes of AC's `SPageFilePhysics` / `SPageFileGraphic` /
/// `SPageFileStatic`, verified against a live `acpmf_*` mapping from AC 1.16.4
/// (shared-memory version 1.7). Note that ACC's graphics page is a different,
/// much larger struct — see the comment on [`AcGraphics`].
const _: () = {
    assert!(
        size_of::<AcGraphics>() == 360,
        "AcGraphics no longer matches AC's SPageFileGraphic"
    );
    assert!(
        size_of::<AcPhysics>() == 596,
        "AcPhysics no longer matches AC's SPageFilePhysics"
    );
    assert!(
        size_of::<AcStatic>() == 688,
        "AcStatic no longer matches AC's SPageFileStatic"
    );
};

/// The graphics-page offsets that were read off a live mapping, pinned
/// individually.
///
/// The size assertion above only catches a change that alters the total; it
/// says nothing about a field inserted and another removed, which is exactly
/// the shape of the ACC mix-up. These are the offsets a capture actually
/// confirmed, so a reordering above any of them is a build error instead of a
/// silent misread. Everything past 296 is deliberately absent — see the note
/// on the tail fields of [`AcGraphics`].
const _: () = {
    use std::mem::offset_of;

    assert!(offset_of!(AcGraphics, current_time) == 12);
    assert!(offset_of!(AcGraphics, i_current_time) == 140);
    assert!(offset_of!(AcGraphics, distance_traveled) == 156);
    assert!(offset_of!(AcGraphics, tyre_compound) == 176);
    assert!(offset_of!(AcGraphics, normalized_car_position) == 248);
    assert!(offset_of!(AcGraphics, car_coordinates) == 252);
    assert!(offset_of!(AcGraphics, surface_grip) == 280);
    assert!(offset_of!(AcGraphics, wind_speed) == 288);
    assert!(offset_of!(AcGraphics, is_setup_menu_visible) == 296);
};

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, TryFromBytes)]
pub struct AcPhysics {
    pub packet_id: i32,
    pub gas: f32,
    pub brake: f32,
    pub fuel: f32,
    pub gear: i32,
    pub rpms: i32,
    pub steer_angle: f32,
    pub speed_kmh: f32,

    pub velocity: [f32; 3],
    pub acc_g: [f32; 3],

    pub wheel_slip: [f32; 4],
    pub wheel_load: [f32; 4],
    pub wheels_pressure: [f32; 4],
    pub wheel_angular_speed: [f32; 4],
    pub tyre_wear: [f32; 4],
    pub tyre_dirty_level: [f32; 4],
    pub tyre_core_temp: [f32; 4],
    pub camber_rad: [f32; 4],
    pub suspension_travel: [f32; 4],
    pub drs: f32,
    pub tc: f32,
    pub heading: f32,
    pub pitch: f32,
    pub roll: f32,
    pub cg_height: f32,
    pub car_damage: [f32; 5],
    pub number_of_tyres_out: i32,
    pub pit_limiter_on: i32,
    pub abs: f32,
    pub kers_charge: f32,
    pub kers_input: f32,
    pub auto_shifter_on: i32,
    pub ride_height: [f32; 2],
    pub turbo_boost: f32,
    pub ballast: f32,
    pub air_density: f32,
    pub air_temp: f32,
    pub road_temp: f32,
    pub local_angular_vel: [f32; 3],
    pub final_ff: f32,
    pub performance_meter: f32,
    pub engine_brake: i32,
    pub ers_recovery_level: i32,
    pub ers_power_level: i32,
    pub ers_heat_charging: i32,
    pub ers_is_charging: i32,
    pub kers_current_kj: f32,
    pub drs_available: i32,
    pub drs_enabled: i32,
    pub brake_temp: [f32; 4],
    pub clutch: f32,
    pub tyre_temp_i: [f32; 4],
    pub tyre_temp_m: [f32; 4],
    pub tyre_temp_o: [f32; 4],
    pub is_ai_controlled: i32,
    pub tyre_contact_point: [[f32; 3]; 4],
    pub tyre_contact_normal: [[f32; 3]; 4],
    pub tyre_contact_heading: [[f32; 3]; 4],
    pub brake_bias: f32,
    pub local_velocity: [f32; 3],

    pub abs_level: i32,
    pub tc_level: i32,
    pub tc_in_action: f32,
    pub abs_in_action: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, TryFromBytes)]
pub struct StringU16_33([u16; 33]);

impl Default for StringU16_33 {
    fn default() -> Self {
        Self([0u16; 33])
    }
}

impl Display for StringU16_33 {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let name = read_ac_string(&self.0);
        write!(f, "{}", name)
    }
}

impl From<&str> for StringU16_33 {
    fn from(value: &str) -> Self {
        let mut arr = [0u16; 33];
        for (i, c) in value.encode_utf16().enumerate() {
            if i < 32 {
                arr[i] = c;
            }
        }
        Self(arr)
    }
}

impl From<[u16; 33]> for StringU16_33 {
    fn from(value: [u16; 33]) -> Self {
        Self(value)
    }
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, TryFromBytes)]
pub struct AcGraphics {
    pub packet_id: i32,
    pub status: i32,
    pub session: i32,
    pub current_time: [u16; 15],
    pub last_time: [u16; 15],
    pub best_time: [u16; 15],
    pub split: [u16; 15],
    pub completed_laps: i32,
    pub position: i32,
    pub i_current_time: i32,
    pub i_last_time: i32,
    pub i_best_time: i32,
    pub session_time_left: f32,
    pub distance_traveled: f32,
    pub is_in_pit: i32,
    pub current_sector_index: i32,
    pub last_sector_time: i32,
    pub number_of_laps: i32,
    pub tyre_compound: StringU16_33,
    pub replay_time_multiplier: f32,
    pub normalized_car_position: f32,
    /// World position of the *player's* car, `[x, y, z]`, in metres.
    ///
    /// AC publishes only the player's car here. ACC is the title with
    /// `activeCars` + `carCoordinates[60][3]` + `carID[60]` + `playerCarID` in
    /// this position; those fields do not exist in AC's page, and assuming they
    /// did shifted every subsequent field 964 bytes past where AC writes it.
    pub car_coordinates: [f32; 3],
    pub penalty_time: f32,
    pub flag: i32,
    // No `penalty` field here: that is ACC's `AC_PENALTY_TYPE penalty`. In AC,
    // `idealLineOn` follows `flag` directly — confirmed by `surfaceGrip`
    // landing on offset 280 in a live mapping, which it only does without it.
    pub ideal_line_on: i32,
    pub is_in_pit_lane: i32,
    pub surface_grip: f32,
    pub mandatory_pit_done: i32,
    pub wind_speed: f32,
    pub wind_direction: f32,
    pub is_setup_menu_visible: i32,

    // ── Unverified below this line. ──
    //
    // The capture these offsets were read from is zero from 300 to the end of
    // the page, so it pins nothing here. It does prove AC writes *past* 296 —
    // a fresh mapping is zero-filled and offset 296 read -1 — which is why
    // `is_setup_menu_visible` above is trusted and these are not. The order
    // below is still ACC's, i.e. the same assumption that put
    // `car_coordinates` in the wrong place to begin with.
    //
    // `fuel_x_lap` is the one to be careful with: `engineer.rs` gates fuel
    // strategy on `fuel_x_lap > 0.0`, so a wrong offset here trades a
    // permanently dead feature for one that runs on a wrong number, which is
    // the worse failure. Settling it needs a capture from lap 2 or later —
    // AC leaves fuelXLap at 0.0 until it has a completed lap to measure, so
    // the lap-1 capture used here could not have distinguished the two cases.
    pub main_display_index: i32,
    pub secondary_display_index: i32,
    pub tc: i32,
    pub tccut: i32,
    pub engine_map: i32,
    pub abs: i32,
    pub fuel_x_lap: f32,
    pub rain_lights: i32,
    pub flashing_lights: i32,
    pub lights_stage: i32,
    pub exhaust_temperature: f32,
    pub wiper_lv: i32,
    pub driver_stint_total_time_left: i32,
    pub driver_stint_time_left: i32,
    pub rain_tyres: i32,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, TryFromBytes)]
pub struct AcStatic {
    pub sm_version: [u16; 15],
    pub ac_version: [u16; 15],
    pub number_of_sessions: i32,
    pub num_cars: i32,
    pub car_model: StringU16_33,
    pub track: StringU16_33,
    pub player_name: StringU16_33,
    pub player_surname: StringU16_33,
    pub player_nick: StringU16_33,
    pub sector_count: i32,
    pub max_torque: f32,
    pub max_power: f32,
    pub max_rpm: i32,
    pub max_fuel: f32,
    pub suspension_max_travel: [f32; 4],
    pub tyre_radius: [f32; 4],
    pub max_turbo_boost: f32,
    pub deprecated_1: f32,
    pub deprecated_2: f32,
    pub penalties_enabled: i32,
    pub aid_fuel_rate: f32,
    pub aid_tire_rate: f32,
    pub aid_mechanical_damage: f32,
    pub allow_tyre_blankets: i32,
    pub aid_stability: f32,
    pub aid_auto_clutch: i32,
    pub aid_auto_blip: i32,
    pub has_drs: i32,
    pub has_ers: i32,
    pub has_kers: i32,
    pub kers_max_j: f32,
    pub engine_brake_settings_count: i32,
    pub ers_power_controller_count: i32,
    pub track_spline_length: f32,
    pub track_configuration: StringU16_33,
    pub ers_max_j: f32,
    pub is_timed_race: i32,
    pub has_extra_lap: i32,
    pub car_skin: StringU16_33,
    pub reversed_grid_positions: i32,
    pub pit_window_start: i32,
    pub pit_window_end: i32,
    pub is_online: i32,
}

pub fn read_ac_string(src: &[u16]) -> String {
    let len = src.iter().position(|&c| c == 0).unwrap_or(src.len());
    String::from_utf16_lossy(&src[..len])
}

impl AcPhysics {
    pub fn get_tyre_load_ratio(&self, wheel_index: usize) -> f32 {
        if wheel_index < 4 {
            let total = self.wheel_load.iter().sum::<f32>();
            if total > 1.0 {
                self.wheel_load[wheel_index] / total
            } else {
                0.0
            }
        } else {
            0.0
        }
    }

    pub fn get_avg_tyre_temp(&self, wheel_index: usize) -> f32 {
        if wheel_index < 4 {
            (self.tyre_temp_i[wheel_index]
                + self.tyre_temp_m[wheel_index]
                + self.tyre_temp_o[wheel_index])
                / 3.0
        } else {
            0.0
        }
    }
}

impl crate::memory::Versioned for AcPhysics {
    fn packet_id(&self) -> i32 {
        self.packet_id
    }
}

impl crate::memory::Versioned for AcGraphics {
    fn packet_id(&self) -> i32 {
        self.packet_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Versioned;

    /// Thirty-two characters and the zero the game ends a name with.
    #[test]
    fn a_name_too_long_for_its_field_is_cut_and_still_ends() {
        let long = "abcdefghijklmnopqrstuvwxyz0123456789";
        let name = StringU16_33::from(long);
        assert_eq!(name.to_string(), &long[..32]);
        assert_eq!(name.0[32], 0);
        assert_eq!(StringU16_33::from("Spa").to_string(), "Spa");
        assert_eq!(StringU16_33::default().to_string(), "");
    }

    #[test]
    fn a_name_ends_at_its_first_zero_or_at_the_field() {
        let mut units = [u16::from(b'x'); 33];
        assert_eq!(StringU16_33::from(units).to_string(), "x".repeat(33));
        units[2] = 0;
        assert_eq!(StringU16_33::from(units).to_string(), "xx");
        assert_eq!(read_ac_string(&[]), "");
    }

    /// The counter the torn-read check compares, off both pages.
    #[test]
    fn the_pages_say_which_write_they_are() {
        let physics = AcPhysics {
            packet_id: 41,
            ..Default::default()
        };
        let graphics = AcGraphics {
            packet_id: 42,
            ..Default::default()
        };
        assert_eq!(Versioned::packet_id(&physics), 41);
        assert_eq!(Versioned::packet_id(&graphics), 42);
    }

    #[test]
    fn a_wheels_load_is_its_share_of_the_car() {
        let mut p = AcPhysics {
            wheel_load: [4000.0, 3000.0, 2000.0, 1000.0],
            ..Default::default()
        };
        let shares = [0, 1, 2, 3].map(|wheel| p.get_tyre_load_ratio(wheel));
        assert_eq!(shares, [0.4, 0.3, 0.2, 0.1]);
        assert_eq!(p.get_tyre_load_ratio(4), 0.0, "there is no fifth wheel");
        // In the air, or not published: no share rather than a quarter each.
        p.wheel_load = [0.25; 4];
        assert_eq!(p.get_tyre_load_ratio(0), 0.0);
    }

    #[test]
    fn a_tyres_temperature_is_the_middle_of_its_tread() {
        let p = AcPhysics {
            tyre_temp_i: [90.0, 60.0, 30.0, 0.0],
            tyre_temp_m: [84.0, 63.0, 30.0, 3.0],
            tyre_temp_o: [72.0, 69.0, 33.0, 0.0],
            ..Default::default()
        };
        let averages = [0, 1, 2, 3, 4].map(|wheel| p.get_avg_tyre_temp(wheel));
        assert_eq!(averages, [82.0, 64.0, 31.0, 1.0, 0.0]);
    }
}
