use calcite_data::{BlockState, GameEvent};
use calcite_protocol::play;

use super::data::SILENT;
use super::entity::{Behavior, Entity};
use super::game_event_on;
use super::mob::RiderFall;
use super::tick::Effect;
use crate::game::fall_rules::{FallOn, HIT_GROUND, Impact, fall_on, hit_ground_state};
use calcite_data::game_rule_ids::TNT_EXPLODES;
use crate::game::play::body::{Footstep, Landing, Physique};
use crate::game::sounds::{NEUTRAL, sound_id};
use crate::world::World;

const AMBIENT: i32 = 8;
const HONEY_SLIDE: &str = "minecraft:block.honey_block.slide";
const HONEY_EVENT: u8 = 54;

pub fn sound_source(entity: &Entity) -> i32 {
    match &entity.behavior {
        Behavior::Mob(mob) => mob.sound_source(),
        Behavior::Item(_) | Behavior::Orb(_) => AMBIENT,
        _ => NEUTRAL,
    }
}

pub fn inert_physique(entity: &Entity, gravity: f64, movement_offset: f32) -> Physique {
    let immersion = entity.wetness.immersion(entity.fluid_jump_threshold());
    entity.physique(gravity, movement_offset).immersed(immersion, Default::default())
}

pub fn land(entity: &mut Entity, landing: &Landing, place: &super::mob::Place, effects: &mut Vec<Effect>) {
    let (world, level) = (place.world, place.level);
    match entity.behavior {
        Behavior::Mob(_) => super::mob::land(entity, landing, place, effects),
        Behavior::Falling(_) => super::falling::land_falling(entity, (world, level), landing, effects),
        Behavior::Minecart(_) => super::minecart::land(entity, (world, level), world.rules.boolean(TNT_EXPLODES), landing, effects),
        _ => land_inert(entity, world, level, landing, effects),
    }
}

fn land_inert(entity: &mut Entity, world: &World, level: usize, landing: &Landing, effects: &mut Vec<Effect>) {
    let block = world.block_state(level, landing.pos);
    if let Some(impact) = fall_on_inert(entity, block, landing.distance, effects) {
        fall_to_passengers(entity, impact, effects);
    }
    hit_ground(entity, world, level, block, effects);
}

pub fn fall_on_inert(entity: &Entity, block: BlockState, distance: f64, effects: &mut Vec<Effect>) -> Option<Impact> {
    match fall_on(block, distance, false) {
        FallOn::Honey(impact) => {
            honey_slide(entity, effects);
            Some(impact)
        }
        FallOn::Trample(impact) => {
            effects.push(Effect::LevelRoll);
            Some(impact)
        }
        FallOn::Damage(impact) | FallOn::Egg(impact) => Some(impact),
        FallOn::PowderSnow(_) | FallOn::Nothing => None,
    }
}

pub fn fall_to_passengers(entity: &Entity, impact: Impact, effects: &mut Vec<Effect>) {
    for &rider in &entity.passengers {
        effects.push(Effect::RiderFall(Box::new(RiderFall { rider, impact })));
    }
}

pub fn hit_ground(entity: &Entity, world: &World, level: usize, block: BlockState, effects: &mut Vec<Effect>) {
    let affected = hit_ground_state(world, level, entity.body.support(), block);
    effects.push(game_event_on(entity, GameEvent::named(HIT_GROUND), entity.body.position, Some(affected)));
}

fn honey_slide(entity: &Entity, effects: &mut Vec<Effect>) {
    if !entity.data.boolean(SILENT) {
        let sound = Footstep { sound: sound_id(HONEY_SLIDE).into(), volume: 1.0, pitch: 1.0, position: entity.body.position };
        effects.push(Effect::Sound(sound, sound_source(entity)));
    }
    effects.push(Effect::ToTrackers(play::entity_event(entity.id, HONEY_EVENT)));
}
