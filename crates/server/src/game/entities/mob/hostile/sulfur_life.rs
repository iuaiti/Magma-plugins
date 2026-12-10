use calcite_data::FluidType;
use calcite_items::{EquipmentSlot, ItemStack};
use calcite_random::LegacyRandom;

use super::super::{MobKind, MobState};
use super::Hostile;
use super::sulfur::{FROM_BUCKET, Sulfur};
use super::sulfur_goals::follow_swallowing;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::world::World;
use super::super::ageable::baby_start_age;

const ADULT_SIZE: i32 = 2;
const FLOAT_VIBE: f32 = 0.2;
const FLOAT_VIBE_SPEED: f32 = 0.4;
const FLOAT_LIFT: f32 = 0.04;

pub fn sulfur_of(mob: &MobState) -> Option<&Sulfur> {
    match &mob.kind {
        MobKind::Hostile(Hostile::Cube(cube)) => cube.sulfur(),
        _ => None,
    }
}

pub fn sulfur_of_mut(mob: &mut MobState) -> Option<&mut Sulfur> {
    match &mut mob.kind {
        MobKind::Hostile(Hostile::Cube(cube)) => cube.sulfur_mut(),
        _ => None,
    }
}

pub fn is_sulfur(mob: &MobState) -> bool {
    sulfur_of(mob).is_some()
}

pub fn sulfur(entity: &Entity) -> Option<&Sulfur> {
    super::super::state(entity).and_then(sulfur_of)
}

pub fn is_sulfur_cube(entity: &Entity) -> bool {
    sulfur(entity).is_some()
}

pub fn swallowed(entity: &Entity) -> bool {
    super::super::state(entity).is_some_and(|mob| sulfur_of(mob).is_some() && mob.equipment.get(EquipmentSlot::Body).is_some())
}

pub fn persists(entity: &Entity) -> bool {
    swallowed(entity) || is_sulfur_cube(entity) && entity.data.boolean(FROM_BUCKET)
}

pub fn float_in_fluid(entity: &mut Entity) {
    if !swallowed(entity) || !sulfur(entity).is_some_and(|sulfur| sulfur.floats_in_liquids) {
        return;
    }
    let vibe = FLOAT_VIBE * calcite_java::mth::sin(f64::from(entity.tick_count as f32 * FLOAT_VIBE_SPEED));
    let height = entity.fluid_height(if entity.in_water() { FluidType::is_water } else { FluidType::is_lava });
    let immersion = height - entity.fluid_jump_threshold() + f64::from(vibe);
    if immersion > 0.0 {
        entity.body.delta[1] += immersion.min(1.0) * f64::from(FLOAT_LIFT);
    }
}

pub fn make_baby(entity: &mut Entity) {
    let Entity { data, behavior, kind, .. } = entity;
    let Behavior::Mob(mob) = behavior else {
        return;
    };
    if let Some(sulfur) = sulfur_of_mut(mob) {
        sulfur.ageable.set_age(data, baby_start_age(*kind));
    }
}

pub fn follow_age(entity: &mut Entity, was_baby: bool, effects: &mut Vec<Effect>) {
    let grown = was_baby && super::super::state(entity).is_some_and(|mob| sulfur_of(mob).is_some() && !mob.baby());
    if grown {
        super::cube_life::set_size(entity, ADULT_SIZE, true, effects);
    }
}

pub fn follow_body(entity: &mut Entity, changed: &[(EquipmentSlot, Option<ItemStack>)], around: (&World, usize), random: &mut LegacyRandom, effects: &mut Vec<Effect>) {
    let Some((_, previous)) = changed.iter().find(|(slot, _)| *slot == EquipmentSlot::Body) else {
        return;
    };
    let Behavior::Mob(mob) = &mut entity.behavior else {
        return;
    };
    if sulfur_of(mob).is_none() {
        return;
    }
    let current = mob.equipment.get(EquipmentSlot::Body).cloned();
    apply_body_change(mob, previous.as_ref(), current.as_ref());
    super::sulfur_locations::body_changed(entity, previous.as_ref(), around, random, effects);
}

pub fn apply_body_change(mob: &mut MobState, previous: Option<&ItemStack>, current: Option<&ItemStack>) {
    follow_swallowing(mob, current.is_some());
    let MobState { kind, living, .. } = mob;
    if let MobKind::Hostile(Hostile::Cube(cube)) = kind
        && let Some(sulfur) = cube.sulfur_mut()
    {
        sulfur.change_body(previous, current, &mut living.attributes);
    }
}
