use calcite_data::attribute_ids::OXYGEN_BONUS;
use calcite_data::damage_type_ids::{DROWN, IN_WALL};
use calcite_data::effect_ids::{BREATH_OF_THE_NAUTILUS, CONDUIT_POWER, WATER_BREATHING};
use calcite_data::entity_data_ids::ENTITY_DATA_AIR_SUPPLY_ID;
use std::sync::LazyLock;

use calcite_data::{Block, DataDefault, entity_data_layout};
use calcite_protocol::play;
use calcite_random::RandomSource;

use super::hurt::{Place, hurt, in_entity_tag};
use super::living::health;
use super::mob_mut;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::DamageSource;
use crate::physics::remembered_in_wall;

const CAN_BREATHE_UNDER_WATER: &str = "minecraft:can_breathe_under_water";
const BUBBLE_COLUMN: &str = "minecraft:bubble_column";
static BUBBLE_COLUMN_BLOCK: LazyLock<Block> = LazyLock::new(|| Block::from_name(BUBBLE_COLUMN).expect("a vanilla block"));
const DISMOUNTS_UNDERWATER: &str = "minecraft:dismounts_underwater";
const AIR_REFILL: i32 = 4;
const DROWNED_AIR: i32 = -20;
const DROWN_EVENT: u8 = 67;
const DROWN_DAMAGE: f32 = 2.0;
const IN_WALL_DAMAGE: f32 = 1.0;

pub fn dismounts_underwater(kind: usize) -> bool {
    in_entity_tag(kind, DISMOUNTS_UNDERWATER)
}

fn max_air(entity: &Entity) -> i32 {
    match entity_data_layout(entity.kind)[usize::from(ENTITY_DATA_AIR_SUPPLY_ID)].default {
        DataDefault::Int(air) => air,
        _ => unreachable!("the air supply is an int"),
    }
}

fn refilled(entity: &Entity) -> i32 {
    if super::aquatic::breathes_air(entity) {
        return max_air(entity);
    }
    (entity.data.air() + AIR_REFILL).min(max_air(entity))
}

fn decreased(entity: &mut Entity) -> i32 {
    let air = entity.data.air();
    if super::golem::holds_breath(entity) {
        return air;
    }
    let Entity { random, behavior, .. } = entity;
    let attributes = &mut mob_mut(behavior).living.attributes;
    attributes.ensure(OXYGEN_BONUS);
    let bonus = attributes.value(OXYGEN_BONUS);
    if bonus > 0.0 && random.next_double() >= 1.0 / (bonus + 1.0) { air } else { air - 1 }
}

pub fn breathe(entity: &mut Entity, place: &Place, effects: &mut Vec<Effect>) {
    let alive = !entity.removed && health(&entity.data) > 0.0;
    if !alive {
        return;
    }
    let [x, y, z] = entity.body.position;
    let eye = [x, y + f64::from(entity.size().eye_height), z].map(|axis| axis.floor() as i32);
    if !entity.eye_in_water() || place.world.block_state(place.level, eye).block() == *BUBBLE_COLUMN_BLOCK {
        if entity.data.air() < max_air(entity) {
            let air = refilled(entity);
            entity.data.set_air(air);
        }
        return;
    }
    let active = &mob_mut(&mut entity.behavior).living.effects;
    let water_breathing = active.has(WATER_BREATHING) || active.has(CONDUIT_POWER) || active.has(BREATH_OF_THE_NAUTILUS);
    let refills = !active.has(BREATH_OF_THE_NAUTILUS) || active.has(WATER_BREATHING) || active.has(CONDUIT_POWER);
    let breathes = in_entity_tag(entity.kind, CAN_BREATHE_UNDER_WATER) || super::happy_ghast::breathes_under_water(entity);
    if !breathes && !super::hostile::sulfur_swallowed(entity) && !water_breathing {
        let air = decreased(entity);
        entity.data.set_air(air);
        if entity.data.air() <= DROWNED_AIR {
            entity.data.set_air(0);
            effects.push(Effect::ToTrackers(play::entity_event(entity.id, DROWN_EVENT)));
            hurt(entity, &DamageSource::of(DROWN.get()), DROWN_DAMAGE, place, effects);
        }
    } else if entity.data.air() < max_air(entity) && refills {
        let air = refilled(entity);
        entity.data.set_air(air);
    }
    let carrier = entity.vehicle.and_then(|vehicle| place.store?.get(vehicle));
    if carrier.is_some_and(|carrier| dismounts_underwater(carrier.kind)) {
        effects.push(Effect::Alight);
    }
}


pub fn suffocate(entity: &mut Entity, place: &Place, effects: &mut Vec<Effect>) {
    let alive = !entity.removed && health(&entity.data) > 0.0;
    if !alive || entity.no_physics {
        return;
    }
    let size = entity.size();
    let [x, y, z] = entity.body.position;
    let sleeping = crate::game::entities::mob_sleep::is_sleeping(entity);
    if !sleeping && remembered_in_wall(place.world, place.level, [x, y + f64::from(size.eye_height), z], size.width, &mut entity.body.wall_memo) {
        hurt(entity, &DamageSource::of(IN_WALL.get()), IN_WALL_DAMAGE, place, effects);
    }
}
