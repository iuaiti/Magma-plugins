use calcite_data::entity_data_ids::EYE_OF_ENDER_DATA_ITEM_STACK;
use calcite_items::ItemStack;
use calcite_nbt::Tag;
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::data::{SynchedData, default_stack};
use crate::game::value_input::Input;
use super::entity::{Behavior, Entity};
use super::item::encoded;
use super::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::sounds::sound_id;
use crate::world::World;

pub const EYE_OF_ENDER: &str = "minecraft:eye_of_ender";
const ENDER_EYE: &str = "minecraft:ender_eye";
const DEATH_SOUND: &str = "minecraft:entity.ender_eye.death";
const NEUTRAL: i32 = 6;
const BROKEN_EVENT: i32 = 2003;
const LIFETIME: i32 = 80;
const TOO_FAR_DISTANCE: f64 = 12.0;
const TOO_FAR_HEIGHT: f64 = 8.0;
const SURVIVAL_BOUND: i32 = 5;
const SPEED_LERP: f64 = 0.0025;
const NEAR_SLOWDOWN: f64 = 0.8;
const CLIMB_LERP: f64 = 0.015;

pub struct EyeState {
    pub item: ItemStack,
    pub target: Option<[f64; 3]>,
    pub life: i32,
    pub survive_after_death: bool,
}

impl EyeState {
    pub fn new() -> EyeState {
        EyeState { item: default_eye(), target: None, life: 0, survive_after_death: false }
    }
}

fn default_eye() -> ItemStack {
    default_stack(ENDER_EYE).expect("vanilla has ender eyes")
}

fn eye_mut(entity: &mut Entity) -> Option<&mut EyeState> {
    match &mut entity.behavior {
        Behavior::Eye(eye) => Some(eye),
        _ => None,
    }
}

pub fn set_item(eye: &mut EyeState, data: &mut SynchedData, source: &ItemStack) {
    let mut stack = if source.is_empty() { default_eye() } else { source.clone() };
    stack.count = 1;
    data.set(EYE_OF_ENDER_DATA_ITEM_STACK, EntityValue::Item(encoded(&stack)));
    eye.item = stack;
}

pub fn hold(entity: &mut Entity, source: &ItemStack) {
    let Entity { behavior, data, .. } = entity;
    if let Behavior::Eye(eye) = behavior {
        set_item(eye, data, source);
    }
}

pub fn signal_to(entity: &mut Entity, target: [f64; 3]) {
    let position = entity.body.position;
    let [dx, dz] = [target[0] - position[0], target[2] - position[2]];
    let horizontal = (dx * dx + dz * dz).sqrt();
    let aimed = if horizontal > TOO_FAR_DISTANCE {
        [position[0] + dx / horizontal * TOO_FAR_DISTANCE, position[1] + TOO_FAR_HEIGHT, position[2] + dz / horizontal * TOO_FAR_DISTANCE]
    } else {
        target
    };
    let survives = entity.random.next_int_bounded(SURVIVAL_BOUND) > 0;
    if let Some(eye) = eye_mut(entity) {
        eye.target = Some(aimed);
        eye.life = 0;
        eye.survive_after_death = survives;
    }
}

fn steered([dx, dy, dz]: [f64; 3], position: [f64; 3], target: [f64; 3]) -> [f64; 3] {
    let horizontal = [target[0] - position[0], target[2] - position[2]];
    let length = (horizontal[0] * horizontal[0] + horizontal[1] * horizontal[1]).sqrt();
    let old_speed = (dx * dx + dz * dz).sqrt();
    let mut speed = old_speed + SPEED_LERP * (length - old_speed);
    let mut climb = dy;
    if length < 1.0 {
        speed *= NEAR_SLOWDOWN;
        climb *= NEAR_SLOWDOWN;
    }
    let wanted = if position[1] - dy < target[1] { 1.0 } else { -1.0 };
    let scale = speed / length;
    [horizontal[0] * scale, climb + (wanted - climb) * CLIMB_LERP, horizontal[1] * scale]
}

pub fn tick(entity: &mut Entity, world: &mut World, level: usize) -> Vec<Effect> {
    let mut effects = Vec::new();
    entity.base_tick(&world.levels[level], &mut effects);
    let [x, y, z] = entity.body.position;
    let delta = entity.body.delta;
    let moved = [x + delta[0], y + delta[1], z + delta[2]];
    let target = eye_mut(entity).and_then(|eye| eye.target);
    if let Some(target) = target {
        entity.body.delta = steered(delta, moved, target);
    }
    entity.body.position = moved;
    let Some(eye) = eye_mut(entity) else {
        return effects;
    };
    eye.life += 1;
    if eye.life <= LIFETIME {
        return effects;
    }
    let (survives, item) = (eye.survive_after_death, eye.item.clone());
    if !entity.silent() {
        effects.push(Effect::Sound(Footstep { sound: sound_id(DEATH_SOUND).into(), volume: 1.0, pitch: 1.0, position: moved }, NEUTRAL));
    }
    effects.push(Effect::Discard);
    if survives {
        effects.push(Effect::Loose(item, moved));
    } else {
        effects.push(Effect::LevelEvent(BROKEN_EVENT, entity.body.block_position(), 0));
    }
    effects
}

impl EyeState {
    pub fn save(&self, put: &mut impl FnMut(&str, Tag)) {
        put("Item", self.item.encode());
    }

    pub fn load(&mut self, input: &mut Input, data: &mut SynchedData) {
        let stack = input.read("Item", ItemStack::decode_reported).unwrap_or_else(default_eye);
        set_item(self, data, &stack);
    }
}
