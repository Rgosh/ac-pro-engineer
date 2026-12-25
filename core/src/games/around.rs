//! The other cars: what a game says about everybody who is not the driver.
//!
//! **Every field is optional, because no two games publish the same ones.**
//! rFactor 2 gives a name, a class, a place and lap times; Competizione gives
//! an id and a point in space and nothing else. A place of zero or a lap of
//! zero here would be the "not measured" that this project keeps mistaking
//! for a measurement, so what a page does not carry is `None`.
//!
//! What the numbers *mean* — who is ahead, by how much, who is alongside — is
//! [`rivals`](crate::rivals) and [`spotter`](crate::spotter). A reader only
//! copies.
//!
//! **None of it leaves the machine.** A shared session carries the driver's
//! own car; the names in here are other people's, and a full grid would be
//! ten times the datagram. See [`Reading::around`](super::Reading::around).

use super::reading::Name;

/// The most cars kept from one reading: the largest page any reader has.
pub const MOST_OTHERS: usize = 128;

/// One car that is not the driver's.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct OtherCar {
    /// The game's own number for the car, the same from one reading to the
    /// next for as long as the car is there. Not a race number. Below nought
    /// where the game has none: it is a key then, and nobody is told it.
    pub id: i32,
    /// The driver, or empty where the game does not say.
    pub name: Name,
    /// What is painted on the door, where the game says it.
    pub number: Name,
    /// The class as the game names it.
    pub class: Name,
    pub place: Option<i32>,
    pub class_place: Option<i32>,
    /// Where it is round the lap, 0..1 — the driver's
    /// [`Session::track_position`](super::Session::track_position).
    pub track_position: Option<f32>,
    /// World position in metres, in the axes of
    /// [`Session::car_position_m`](super::Session::car_position_m).
    pub position_m: Option<[f32; 3]>,
    pub speed_kmh: Option<f32>,
    pub laps: Option<i32>,
    pub last_lap_ms: Option<i32>,
    pub best_lap_ms: Option<i32>,
    pub in_pit_lane: Option<bool>,
}

/// Which way the driver's car points, as two unit vectors in world axes.
///
/// In the axes of [`Session::car_position_m`](super::Session::car_position_m),
/// where left of `forward` is `[forward.z, _, -forward.x]`.
///
/// **Both, and never one worked out from the other**, because the games
/// themselves do not agree: rFactor 2's own world is Competizione's in a
/// mirror. A reader fills this only from something on the page that says which
/// side is which, and one that comes out on the wrong side is a reader that
/// did not turn its world — which is how the mirror was found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facing {
    pub forward: [f32; 3],
    pub left: [f32; 3],
}

impl Facing {
    /// Of two directions of any length, or `None` where either is no
    /// direction or the two are not square to each other — which is a page
    /// nobody has filled yet.
    pub fn new(forward: [f32; 3], left: [f32; 3]) -> Option<Self> {
        let (forward, left) = (unit(forward)?, unit(left)?);
        (dot(forward, left).abs() < 0.3).then_some(Self { forward, left })
    }

    /// `there` as seen from `here`: metres forwards, to the left, and up.
    pub fn seen_from(&self, here: [f32; 3], there: [f32; 3]) -> [f32; 3] {
        let away = std::array::from_fn(|axis| there[axis] - here[axis]);
        [dot(away, self.forward), dot(away, self.left), away[1]]
    }
}

pub(crate) fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn unit(v: [f32; 3]) -> Option<[f32; 3]> {
    let length = dot(v, v).sqrt();
    (length.is_finite() && length > 1e-3).then(|| v.map(|part| part / length))
}

/// Who is alongside the driver.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Beside {
    pub left: bool,
    pub right: bool,
}

/// Everybody else on one reading.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Around {
    /// At most [`MOST_OTHERS`], and never the driver's own car.
    pub cars: Vec<OtherCar>,
    /// `None` where the game does not say, or where which side is left has
    /// not been settled for it. The spotter is silent without it.
    pub facing: Option<Facing>,
    /// The game's own answer to who is alongside, where it has one.
    pub beside: Option<Beside>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_of_no_length_is_no_facing() {
        assert!(Facing::new([0.0; 3], [1.0, 0.0, 0.0]).is_none());
        assert!(Facing::new([0.0, 0.0, f32::NAN], [1.0, 0.0, 0.0]).is_none());
        assert!(Facing::new([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]).is_none());
        assert!(Facing::new([0.0, 0.0, 5.0], [2.0, 0.0, 0.0]).is_some());
    }

    #[test]
    fn a_car_is_seen_from_the_seat() {
        let facing = Facing::new([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]).expect("square");
        let seen = facing.seen_from([10.0, 5.0, 10.0], [7.0, 6.0, 8.0]);
        assert_eq!(seen, [2.0, 3.0, 1.0]);
    }
}
