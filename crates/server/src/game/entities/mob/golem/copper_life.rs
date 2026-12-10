use std::sync::LazyLock;

use calcite_ai::brain::mobs::copper_golem::GolemState;
use calcite_data::BlockState;
use calcite_items::EquipmentSlot;
use calcite_random::{LegacyRandom, RandomSource};

use super::super::interact::stack_of;
use super::super::voice::sound_id;
use super::super::wearing::set_item_slot;
use super::super::{mob_mut, state};
use super::copper::{
    CopperAct, IGNORE_WEATHERING, OXIDIZED, UNAFFECTED, UNSET_WEATHERING, copper_golem, copper_golem_mut, force_weather_state, next_weather, previous_weather,
    set_golem_state, set_weather_state, weather_state,
};
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::world::Level;
use crate::world::blocks::{Pos, named};
use crate::world::interaction::{Looking, with};

const WEATHERING_FROM: i32 = 504_000;
const WEATHERING_TO: i32 = 552_000;
const TURN_TO_STATUE_CHANCE: f32 = 0.0058;
const STATUE_POSES: [&str; 4] = ["standing", "sitting", "running", "star"];
const POSE: &str = "copper_golem_pose";
const FACING: &str = "facing";
const SPAWN_SOUND: &str = "minecraft:entity.copper_golem.spawn";
const BECOME_STATUE_SOUND: &str = "minecraft:entity.copper_golem_become_statue";
const POPPY: &str = "minecraft:poppy";

static OXIDIZED_STATUE: LazyLock<BlockState> = LazyLock::new(|| named("minecraft:oxidized_copper_golem_statue").default_state());

pub struct Statue {
    pub pos: Pos,
    pub state: BlockState,
}

pub fn tick_end(entity: &Entity, effects: &mut Vec<Effect>) {
    if copper_golem(entity).is_some() && !entity.removed {
        effects.push(Effect::Copper(Box::new(CopperAct::Weather)));
    }
}

fn weathering_delay(random: &mut LegacyRandom) -> i64 {
    i64::from(random.next_int_between_inclusive(WEATHERING_FROM, WEATHERING_TO))
}

pub fn update_weathering(entity: &mut Entity, level: &Level, game_time: i64, random: &mut LegacyRandom) -> bool {
    let block = entity.body.block_position();
    let weather = weather_state(&entity.data);
    let Some(golem) = copper_golem_mut(entity) else {
        return false;
    };
    if golem.next_weathering_tick == IGNORE_WEATHERING {
        return false;
    }
    if golem.next_weathering_tick == UNSET_WEATHERING {
        golem.next_weathering_tick = game_time + weathering_delay(random);
        return false;
    }
    let oxidized = weather == OXIDIZED;
    if game_time >= golem.next_weathering_tick && !oxidized {
        let next = next_weather(weather);
        golem.next_weathering_tick = if next == OXIDIZED { 0 } else { golem.next_weathering_tick + weathering_delay(random) };
        set_weather_state(&mut entity.data, next);
    }
    oxidized && level.block(block).is_air() && random.next_float() <= TURN_TO_STATUE_CHANCE
}

pub fn statue_of(entity: &mut Entity) -> Statue {
    let pose = entity.random.next_int_in_range(0, STATUE_POSES.len() as i32) as usize;
    let yaw = entity.body.rotation[0];
    let facing = Looking { yaw, head_yaw: yaw, pitch: 0.0 }.direction();
    let state = with(with(*OXIDIZED_STATUE, POSE, STATUE_POSES[pose]), FACING, facing.name());
    Statue { pos: entity.body.block_position(), state }
}

pub fn drop_preserved_equipment(entity: &mut Entity, effects: &mut Vec<Effect>) {
    for slot in EquipmentSlot::VALUES {
        let equipment = &mob_mut(&mut entity.behavior).equipment;
        let Some(stack) = equipment.get(slot).filter(|stack| !stack.is_empty()).cloned() else {
            continue;
        };
        if equipment.is_preserved(slot) {
            set_item_slot(entity, slot, None, effects);
            effects.push(Effect::Drop(stack));
        }
    }
}

pub fn drop_equipment(entity: &mut Entity, effects: &mut Vec<Effect>) {
    if copper_golem(entity).is_some() {
        drop_preserved_equipment(entity, effects);
    }
}

pub fn receive_flower(entity: &mut Entity, effects: &mut Vec<Effect>) {
    set_item_slot(entity, EquipmentSlot::Saddle, Some(stack_of(POPPY)), effects);
    mob_mut(&mut entity.behavior).equipment.set_guaranteed_drop(EquipmentSlot::Saddle);
}

pub fn hurt(entity: &mut Entity) {
    if copper_golem(entity).is_some() {
        set_golem_state(&mut entity.data, GolemState::Idle);
    }
}

pub fn thunder_hit(entity: &mut Entity, bolt: u128) {
    let Some(golem) = copper_golem_mut(entity) else {
        return;
    };
    if golem.last_lightning_bolt == Some(bolt) {
        return;
    }
    golem.last_lightning_bolt = Some(bolt);
    let waxed = golem.next_weathering_tick == IGNORE_WEATHERING;
    let weather = weather_state(&entity.data);
    if weather != UNAFFECTED && !waxed {
        if let Some(golem) = copper_golem_mut(entity) {
            golem.next_weathering_tick = UNSET_WEATHERING;
        }
        force_weather_state(&mut entity.data, previous_weather(weather));
    }
}

pub fn golem_sound(entity: &Entity, name: &str) -> Option<Effect> {
    if entity.data.boolean(SILENT) {
        return None;
    }
    let source = state(entity)?.sound_source();
    let step = Footstep { sound: sound_id(name).into(), volume: 1.0, pitch: 1.0, position: entity.body.position };
    Some(Effect::Sound(step, source))
}

pub fn spawn_sound(entity: &Entity) -> Option<Effect> {
    copper_golem(entity)?;
    golem_sound(entity, SPAWN_SOUND)
}

pub fn become_statue_sound(entity: &Entity) -> Option<Effect> {
    golem_sound(entity, BECOME_STATUE_SOUND)
}
