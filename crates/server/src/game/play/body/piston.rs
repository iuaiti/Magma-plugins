use calcite_math::JavaFloat;
use super::moving::MoveCause;
use super::physique::Physique;
use super::{Body, Place};
use crate::physics::length_squared;

const NEGLIGIBLE: f64 = 1.0e-7;
const LIMIT: f64 = 0.51;
const LEFTOVER: f32 = 1.0e-5;

#[derive(Clone, Default)]
pub(super) struct PistonDeltas {
    deltas: [f64; 3],
    game_time: i64,
}

impl Body {
    pub fn move_by_piston(&mut self, place: &Place, physique: &Physique, delta: [f64; 3], game_time: i64) {
        if physique.no_physics {
            self.move_as(place, physique, delta, MoveCause::Piston);
            return;
        }
        let limited = self.limit_piston_movement(delta, game_time);
        if limited != [0.0; 3] {
            self.move_as(place, physique, limited, MoveCause::Piston);
        }
    }

    fn limit_piston_movement(&mut self, delta: [f64; 3], game_time: i64) -> [f64; 3] {
        if length_squared(delta) <= NEGLIGIBLE {
            return delta;
        }
        if game_time != self.piston.game_time {
            self.piston = PistonDeltas { deltas: [0.0; 3], game_time };
        }
        let Some(axis) = (0..3).find(|&axis| delta[axis] != 0.0) else {
            return [0.0; 3];
        };
        let total = (delta[axis] + self.piston.deltas[axis]).java_clamp(-LIMIT, LIMIT);
        let amount = total - self.piston.deltas[axis];
        self.piston.deltas[axis] = total;
        let mut limited = [0.0; 3];
        if amount.abs() > f64::from(LEFTOVER) {
            limited[axis] = amount;
        }
        limited
    }
}
