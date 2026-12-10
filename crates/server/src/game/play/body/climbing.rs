use calcite_math::JavaFloat;
use super::physique::{Grip, Physique};
use super::{Body, Place, X, Y, Z};
use crate::world::interaction::facing;

const CAN_GLIDE_THROUGH: &str = "minecraft:can_glide_through";
const LADDER: &str = "minecraft:ladder";
const SCAFFOLDING: &str = "minecraft:scaffolding";
const CLIMB_LIMIT: f32 = 0.15;

impl Body {
    pub fn on_climbable(&self, place: &Place, physique: &Physique) -> bool {
        self.gripping(place, physique.grip())
    }

    pub fn gripping(&self, place: &Place, grip: Grip) -> bool {
        if let Some(climbing) = grip.climbing {
            return climbing;
        }
        if grip.flying || grip.spectator {
            return false;
        }
        let [x, y, z] = self.block_position();
        let state = place.block([x, y, z]);
        if grip.fall_flying && state.is_in_tag(CAN_GLIDE_THROUGH) {
            return false;
        }
        let climbable = state.is_climbable() || state.is_open_trapdoor() && {
            let below = place.block([x, y - 1, z]);
            below.block().name() == LADDER && facing(below) == facing(state)
        };
        if climbable {
            self.last_climbable.set(Some([x, y, z]));
        }
        climbable
    }

    pub fn last_climbable(&self) -> Option<[i32; 3]> {
        self.last_climbable.get()
    }

    pub fn swap_last_climbable(&self, climbed: Option<[i32; 3]>) -> Option<[i32; 3]> {
        self.last_climbable.replace(climbed)
    }

    pub(super) fn climbs_in_air(&self, place: &Place, physique: &Physique) -> bool {
        self.on_climbable(place, physique) || physique.was_in_powder_snow && physique.collider.is_some_and(|collider| collider.walks_on_powder_snow)
    }

    pub(super) fn handle_on_climbable(&mut self, place: &Place, physique: &Physique, delta: [f64; 3]) -> [f64; 3] {
        if !self.on_climbable(place, physique) {
            return delta;
        }
        self.reset_fall();
        let limit = f64::from(CLIMB_LIMIT);
        let mut y = delta[Y].max(-limit);
        let in_scaffolding = place.block(self.block_position()).block().name() == SCAFFOLDING;
        if y < 0.0 && !in_scaffolding && physique.ladder_grip {
            y = 0.0;
        }
        [delta[X].java_clamp(-limit, limit), y, delta[Z].java_clamp(-limit, limit)]
    }
}
