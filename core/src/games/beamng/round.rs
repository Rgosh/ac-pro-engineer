//! Where the car is round the lap, which BeamNG.drive does not say.
//!
//! The game times a lap from gate to gate and knows nothing between them. So
//! the first whole lap is written down as the road, and from the next one on
//! the place is the nearest point of it — **not the metres driven**, which a
//! wider line makes one per cent longer and which would put the same corner
//! at another place each lap.
//!
//! Until a lap has been driven there is no place, and it reads nought.

/// How far apart the points of the road are.
const STEP_M: f32 = 3.0;
/// Further than this between two looks and the car was put somewhere.
const JUMP_M: f32 = 40.0;
/// A lap that ends this far from where it began was no lap round.
const CLOSES_M: f32 = 60.0;
/// Further than this from the road is another road.
const BESIDE_M: f32 = 40.0;
const SHORTEST_M: f32 = 200.0;
/// How far along the road the car is looked for, each way, before the whole
/// of it is: a circuit passes close to itself.
const NEARBY: usize = 40;
/// Thirty kilometres of points; a drive about the island is not a lap.
const MOST: usize = 10_000;

type Point = [f32; 3];

fn apart(a: Point, b: Point) -> f32 {
    let [x, y, z] = std::array::from_fn(|i| a[i] - b[i]);
    (x * x + y * y + z * z).sqrt()
}

/// Points in the order they were driven, and how far along each one is.
#[derive(Default)]
struct Road {
    points: Vec<(Point, f32)>,
}

impl Road {
    fn length(&self) -> f32 {
        self.points.last().map_or(0.0, |it| it.1)
    }

    fn add(&mut self, point: Point) {
        match self.points.last() {
            None => self.points.push((point, 0.0)),
            Some(&(last, along)) => {
                let step = apart(last, point);
                if step >= STEP_M && self.points.len() < MOST {
                    self.points.push((point, along + step));
                }
            }
        }
    }

    /// The nearest place on stretch `i`: how far off it and how far along.
    fn on(&self, i: usize, point: Point) -> Option<(f32, f32)> {
        let (&(a, from), &(b, to)) = (self.points.get(i)?, self.points.get(i + 1)?);
        let way: Point = std::array::from_fn(|k| b[k] - a[k]);
        let off: Point = std::array::from_fn(|k| point[k] - a[k]);
        let square: f32 = way.iter().map(|k| k * k).sum();
        let share = (way.iter().zip(off).map(|(w, o)| w * o).sum::<f32>() / square.max(1e-6))
            .clamp(0.0, 1.0);
        let here: Point = std::array::from_fn(|k| a[k] + way[k] * share);
        Some((apart(here, point), from + (to - from) * share))
    }

    fn nearest(
        &self,
        point: Point,
        among: impl Iterator<Item = usize>,
    ) -> Option<(f32, f32, usize)> {
        among
            .filter_map(|i| self.on(i, point).map(|(off, along)| (off, along, i)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

#[derive(Default)]
pub struct Round {
    map: String,
    lap: i32,
    /// The road, once a lap has shown it.
    road: Road,
    /// The lap being driven, and whether it was seen from its start.
    driven: Road,
    whole: bool,
    last: Option<Point>,
    at: usize,
    /// How many looks of this lap found no road under the car.
    lost: usize,
    travelled_m: f32,
}

impl Round {
    /// The car is at `point` on lap `lap`, counted from one; nought is no lap.
    /// Gives the place round it, 0..1.
    pub fn follow(&mut self, map: &str, lap: i32, point: Point) -> f32 {
        if map != self.map {
            *self = Self {
                map: map.to_string(),
                ..Self::default()
            };
        }
        let step = self
            .last
            .replace(point)
            .map_or(0.0, |last| apart(last, point));
        if step > JUMP_M {
            self.driven = Road::default();
            self.whole = false;
        } else {
            self.travelled_m += step;
        }
        if lap != self.lap {
            if lap == self.lap + 1 && self.whole {
                self.driven.add(point);
                self.learn();
            }
            // The first lap begins where the car stood when it was counted.
            self.whole = lap > 0 && step <= JUMP_M;
            self.driven = Road::default();
            self.lap = lap;
            self.at = 0;
            self.lost = 0;
        }
        if lap <= 0 {
            return 0.0;
        }
        self.driven.add(point);
        let place = self.place(point);
        if place.is_none() {
            self.lost += 1;
        }
        place.unwrap_or_default()
    }

    /// Metres round, nought until it is known.
    pub fn length_m(&self) -> f32 {
        self.road.length()
    }

    pub fn travelled_m(&self) -> f32 {
        self.travelled_m
    }

    fn learn(&mut self) {
        // A road already known stays: a place is only worth comparing with a
        // place on the same one. Unless this was another circuit of the map.
        if !self.road.points.is_empty() && self.lost * 5 < self.driven.points.len() {
            return;
        }
        let (Some(first), Some(last)) = (self.driven.points.first(), self.driven.points.last())
        else {
            return;
        };
        if self.driven.length() >= SHORTEST_M && apart(first.0, last.0) <= CLOSES_M {
            self.road = std::mem::take(&mut self.driven);
        }
    }

    fn place(&mut self, point: Point) -> Option<f32> {
        let length = self.road.length();
        if length <= 0.0 {
            return None;
        }
        let stretches = self.road.points.len() - 1;
        let near = self.at.saturating_sub(NEARBY)..(self.at + NEARBY).min(stretches);
        let beside = |it: &(f32, f32, usize)| it.0 <= BESIDE_M;
        let (_, along, i) = self
            .road
            .nearest(point, near)
            .filter(beside)
            .or_else(|| self.road.nearest(point, 0..stretches).filter(beside))?;
        self.at = i;
        // The count and the place cross the line within a tenth of a second
        // of each other, and not together. The count decides.
        let half = self.driven.length() > length * 0.5;
        let share = along / length;
        Some(match half {
            true if share < 0.1 => 0.9999,
            false if share > 0.9 => 0.0,
            _ => share.min(0.9999),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ring of 300 m, `share` of the way round and `out` metres wide of it.
    fn ring(share: f32, out: f32) -> Point {
        let angle = share * std::f32::consts::TAU;
        let radius = 300.0 / std::f32::consts::TAU + out;
        [radius * angle.cos(), 5.0, radius * angle.sin()]
    }

    fn lap(round: &mut Round, number: i32, out: f32) -> Vec<f32> {
        (0..100)
            .map(|i| round.follow("a", number, ring(i as f32 / 100.0, out)))
            .collect()
    }

    #[test]
    fn the_second_lap_has_places_and_a_wide_line_does_not_move_them() {
        let mut round = Round::default();
        round.follow("a", 0, ring(0.99, 0.0));
        assert!(lap(&mut round, 1, 0.0).iter().all(|&at| at == 0.0));
        let wide = lap(&mut round, 2, 5.0);
        assert!(
            (round.length_m() - 300.0).abs() < 6.0,
            "{}",
            round.length_m()
        );
        for (i, at) in wide.iter().enumerate() {
            assert!((at - i as f32 / 100.0).abs() < 0.02, "{i}: {at}");
        }
    }

    #[test]
    fn the_count_decides_which_side_of_the_line_it_is() {
        let mut round = Round::default();
        lap(&mut round, 1, 0.0);
        lap(&mut round, 2, 0.0);
        assert!(
            round.follow("a", 2, ring(0.005, 0.0)) > 0.99,
            "not counted yet"
        );
        assert!(round.follow("a", 3, ring(0.01, 0.0)) < 0.05);
        assert_eq!(round.follow("a", 4, ring(0.985, 0.0)), 0.0, "counted early");
    }

    #[test]
    fn a_car_put_back_on_the_road_teaches_nothing() {
        let mut round = Round::default();
        for i in 0..100 {
            let share = if i < 50 { 0.0 } else { 0.5 };
            round.follow("a", 1, ring(share + i as f32 / 1000.0, 0.0));
        }
        round.follow("a", 2, ring(0.0, 0.0));
        assert_eq!(round.length_m(), 0.0);
    }

    /// Two circuits on one map: a lap mostly off the known road is the new one.
    #[test]
    fn another_circuit_of_the_map_is_learnt() {
        let mut round = Round::default();
        lap(&mut round, 1, 0.0);
        // The third begins with the move across and is not a whole one.
        for (number, out) in [(2, 0.0), (3, 60.0), (4, 60.0), (5, 60.0)] {
            lap(&mut round, number, out);
        }
        assert!(round.length_m() > 500.0, "{}", round.length_m());
    }

    #[test]
    fn another_map_is_another_road() {
        let mut round = Round::default();
        lap(&mut round, 1, 0.0);
        round.follow("a", 2, ring(0.0, 0.0));
        assert!(round.length_m() > 0.0);
        assert_eq!(round.follow("b", 2, ring(0.3, 0.0)), 0.0);
        assert_eq!(round.length_m(), 0.0);
    }
}
