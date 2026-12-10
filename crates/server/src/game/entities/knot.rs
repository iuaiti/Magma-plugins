use calcite_data::{entity_type_id, entity_types};

use super::entity::{Behavior, Entity};
use super::tick::Effect;
use super::{ENTITY_DIE, game_event};
use crate::game::play::body::Footstep;
use crate::game::sounds::{NEUTRAL, sound_id};
use crate::physics::Dimensions;
use crate::world::World;

pub const LEASH_KNOT: &str = "minecraft:leash_knot";
const OFFSET: [f64; 3] = [0.5, 0.375, 0.5];
const CHECK_INTERVAL: i32 = 100;
const BELOW_WORLD: i32 = 64;
const FENCES: &str = "minecraft:fences";
const UNTIED_SOUND: &str = "minecraft:item.lead.untied";
const TIED_SOUND: &str = "minecraft:item.lead.tied";

pub struct KnotState {
    pub pos: [i32; 3],
    ticks_since_check: i32,
}

impl KnotState {
    pub fn new() -> KnotState {
        KnotState { pos: [0; 3], ticks_since_check: 0 }
    }
}

pub fn knot_kind() -> usize {
    entity_type_id(LEASH_KNOT).expect("vanilla has leash knots")
}

pub fn size() -> Dimensions {
    let definition = &entity_types()[knot_kind()];
    Dimensions { width: definition.width, height: definition.height, eye_height: definition.eye_height }
}

pub fn position(pos: [i32; 3]) -> [f64; 3] {
    [0, 1, 2].map(|axis| f64::from(pos[axis]) + OFFSET[axis])
}

pub fn knot_pos(entity: &Entity) -> Option<[i32; 3]> {
    match &entity.behavior {
        Behavior::Knot(knot) => Some(knot.pos),
        _ => None,
    }
}

pub fn place(entity: &mut Entity, pos: [i32; 3]) {
    if let Behavior::Knot(knot) = &mut entity.behavior {
        knot.pos = pos;
    }
    entity.body.position = position(pos);
    entity.body.needs_sync = true;
}

pub fn tick(entity: &mut Entity, world: &World, level: usize) -> Vec<Effect> {
    let min_y = world.levels[level].dimension_type.min_y;
    if entity.body.position[1] < f64::from(min_y - BELOW_WORLD) {
        return vec![Effect::Discard];
    }
    let Behavior::Knot(knot) = &mut entity.behavior else {
        return Vec::new();
    };
    let checking = knot.ticks_since_check >= CHECK_INTERVAL;
    knot.ticks_since_check += 1;
    if !checking {
        return Vec::new();
    }
    knot.ticks_since_check = 0;
    let pos = knot.pos;
    if entity.removed || world.block_state(level, pos).is_in_tag(FENCES) {
        return Vec::new();
    }
    let mut effects = vec![Effect::Discard];
    effects.extend(untied(entity));
    effects
}

pub fn push(entity: &mut Entity, impulse: [f64; 3]) -> Vec<Effect> {
    if entity.removed || impulse.iter().map(|axis| axis * axis).sum::<f64>() <= 0.0 {
        return Vec::new();
    }
    entity.removed = true;
    let mut effects = vec![Effect::Discard, game_event(entity, ENTITY_DIE)];
    effects.extend(untied(entity));
    effects
}

pub fn untied(entity: &Entity) -> Option<Effect> {
    sound(entity, UNTIED_SOUND)
}

pub fn tied(entity: &Entity) -> Option<Effect> {
    sound(entity, TIED_SOUND)
}

fn sound(entity: &Entity, name: &str) -> Option<Effect> {
    if entity.silent() {
        return None;
    }
    let step = Footstep { sound: sound_id(name).into(), volume: 1.0, pitch: 1.0, position: entity.body.position };
    Some(Effect::Sound(step, NEUTRAL))
}
