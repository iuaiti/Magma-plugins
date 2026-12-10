use std::sync::LazyLock;

use calcite_data::{BlockState, BounceRule, GameEvent, tags};

use super::physique::Physique;
use super::steps::Footstep;
use super::{Body, Motion, Place, X, Y, Z};

const BLOCK_REGISTRY: &str = "minecraft:block";
const SUPPRESSES_BOUNCE: &str = "minecraft:suppresses_bounce";
const NON_LIVING_BOUNCE: f32 = 0.8;
const BOUNCE_EVENT: &str = "minecraft:bounce";
const BLOCK_CENTER: f64 = 0.5;
static SHELF_MUSHROOM_BOUNCE: LazyLock<u32> = LazyLock::new(|| {
    calcite_data::registry("minecraft:sound_event")
        .and_then(|events| events.id_of("minecraft:block.shelf_mushroom.bounce"))
        .expect("vanilla has the shelf mushroom bounce") as u32
});

pub fn bounce_sound(pos: [i32; 3]) -> Footstep {
    Footstep { sound: (*SHELF_MUSHROOM_BOUNCE).into(), volume: 1.0, pitch: 1.0, position: pos.map(|axis| f64::from(axis) + BLOCK_CENTER) }
}

pub struct Collisions {
    pub x: bool,
    pub z: bool,
    pub movement: [f64; 3],
    pub effect_state: BlockState,
}

impl Body {
    pub(super) fn restitute(&mut self, place: &Place, physique: &Physique, collisions: &Collisions) {
        let suppressing = physique.shift_key_down;
        let mut restitution = if suppressing { 0.0 } else { physique.bounciness };
        let current = self.delta;
        let mut after = current;
        if collisions.x {
            after[X] = -current[X] * restitution;
        }
        if collisions.z {
            after[Z] = -current[Z] * restitution;
        }
        let mut bounced = restitution > 0.0 && (collisions.x || collisions.z);
        if self.vertical_collision {
            let gravity = self.effective_gravity(physique);
            if self.vertical_collision_below {
                let bounces = -current[Y] > gravity && !suppressing && !suppresses_bounce(collisions.effect_state);
                restitution = if bounces { restitution.max(block_bounciness(collisions.effect_state, physique.living)) } else { 0.0 };
            }
            let (compensation, drag) = if restitution > 0.0 {
                let portion = collisions.movement[Y] / current[Y];
                bounced = true;
                (portion * gravity, lerp(portion, 1.0, f64::from(physique.air_drag())))
            } else {
                (0.0, 1.0)
            };
            after[Y] = (compensation - current[Y]) * drag * restitution;
        }
        if bounced {
            if collisions.effect_state.block().bounce_rule() == BounceRule::ShelfMushroom {
                self.motions.push(Motion::Bounced(self.on_pos_below(place, physique.movement_offset)));
            }
            self.motions.push(Motion::Vibrated { event: GameEvent::named(BOUNCE_EVENT), position: self.position, affected: None });
            self.sync_position = true;
        }
        self.delta = after;
    }
}

fn block_bounciness(state: BlockState, living: bool) -> f64 {
    let bounciness = state.block().bounce_restitution();
    f64::from(if living { bounciness } else { bounciness * NON_LIVING_BOUNCE })
}

fn suppresses_bounce(state: BlockState) -> bool {
    tags()
        .get(BLOCK_REGISTRY, SUPPRESSES_BOUNCE)
        .is_some_and(|blocks| blocks.contains(&u32::from(state.block().id())))
}

fn lerp(delta: f64, start: f64, end: f64) -> f64 {
    start + delta * (end - start)
}
