use calcite_ai::PlayerGlimpse;
use calcite_data::{FluidType, tags};

use super::mob_mut;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::{Physique, Place};
use crate::game::entities::Entities;
use crate::game::entities::data::SWIMMING_FLAG;
use crate::world::fluids::lava;
use crate::world::{Level, World};

const Y: usize = 1;
const LIQUID_JUMP: f32 = 0.04;
const BEE_LIQUID_JUMP: f64 = 0.01;
const SINKER_LIQUID_JUMP: f64 = 0.3;
const JUMP_DELAY: i32 = 10;
const ENTITY_TYPES: &str = "minecraft:entity_type";
const FLOATS_WHILE_RIDDEN: &str = "minecraft:can_float_while_ridden";

pub fn update_flag(entity: &mut Entity, around: (&Entities, &[PlayerGlimpse]), world: &World, level: usize) {
    let swimming = super::drowned::swims(entity, around, world.difficulty).unwrap_or_else(|| sprints_swimming(entity, &world.levels[level]));
    entity.data.set_flag(SWIMMING_FLAG, swimming);
}

fn sprints_swimming(entity: &Entity, level: &Level) -> bool {
    let free = entity.data.sprinting() && entity.vehicle.is_none();
    entity.wetness.swimming(entity.data.swimming(), free, || level.fluid(entity.body.block_position()).kind())
}

pub fn jump(entity: &mut Entity, place: &Place, physique: &Physique) -> Option<Effect> {
    let on_ground = entity.body.on_ground;
    if !mob_mut(&mut entity.behavior).living.jumping {
        mob_mut(&mut entity.behavior).living.no_jump_delay = 0;
        return None;
    }
    let threshold = if on_ground { entity.fluid_jump_threshold() } else { 0.0 };
    let fluids = entity.wetness.contact.fluids_to_jump_in(threshold);
    if !fluids.is_empty() {
        jump_in_liquid(entity, &fluids);
        return None;
    }
    let living = &mut mob_mut(&mut entity.behavior).living;
    if on_ground && living.no_jump_delay == 0 {
        living.no_jump_delay = JUMP_DELAY;
        if super::sniffer::is_sniffer(entity) {
            super::sniffer::jump_from_ground(entity, place, physique);
            return None;
        }
        if super::hostile::cube_jump_from_ground(entity, place, physique) {
            return None;
        }
        return super::rabbit::jump_from_ground(entity, place, physique);
    }
    None
}

fn jump_in_liquid(entity: &mut Entity, fluids: &[FluidType]) {
    if fluids == [lava()] && super::hostile::cube_jump_in_lava(entity) {
        return;
    }
    entity.body.delta[Y] += if super::fauna::is_bee(entity) {
        BEE_LIQUID_JUMP
    } else if mob_mut(&mut entity.behavior).navigation.path.can_float() {
        f64::from(LIQUID_JUMP)
    } else {
        SINKER_LIQUID_JUMP
    };
}

pub fn travel(entity: &mut Entity, place: &Place, physique: &Physique, input: [f32; 3], speed: f32) {
    let in_fluid = entity.in_water() || entity.in_lava();
    entity.body.travel_with_input(place, physique, input, speed);
    if in_fluid {
        float_while_ridden(entity);
        super::hostile::sulfur_float_in_fluid(entity);
    }
}

pub(super) fn float_while_ridden(entity: &mut Entity) {
    let floats = tags().get(ENTITY_TYPES, FLOATS_WHILE_RIDDEN).is_some_and(|types| types.contains(&(entity.kind as u32)));
    let threshold = entity.fluid_jump_threshold();
    if !entity.passengers.is_empty() && floats && entity.fluid_height(FluidType::is_entity_floatable) > threshold {
        entity.body.delta[Y] += f64::from(LIQUID_JUMP);
    }
}
