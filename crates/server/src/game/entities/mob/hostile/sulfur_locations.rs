use calcite_data::{LocationEffect, SulfurCubeArchetype};
use calcite_items::{EquipmentSlot, ItemStack};
use calcite_random::LegacyRandom;

use super::super::enchanted_location::{apply_parts, deactivate_parts, holds};
use super::super::mob_mut;
use super::sulfur::matching_archetypes;
use super::sulfur_life::{sulfur, sulfur_of_mut};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::Applied;
use crate::world::World;

const ARCHETYPE_LEVEL: i32 = 1;

fn body(entity: &Entity) -> Option<ItemStack> {
    super::super::state(entity)?.equipment.get(EquipmentSlot::Body).cloned()
}

fn is_active(entity: &Entity, effect: &LocationEffect) -> bool {
    sulfur(entity).is_some_and(|sulfur| sulfur.active_locations.contains(&effect.key))
}

fn set_active(entity: &mut Entity, effect: &LocationEffect, active: bool) {
    if let Some(sulfur) = sulfur_of_mut(mob_mut(&mut entity.behavior)) {
        sulfur.active_locations.retain(|key| *key != effect.key);
        if active {
            sulfur.active_locations.push(effect.key);
        }
    }
}

fn activate(entity: &mut Entity, effect: &'static LocationEffect, became_active: bool, (world, level): (&World, usize), random: &mut LegacyRandom, effects: &mut Vec<Effect>) {
    let applied = Applied { slot: EquipmentSlot::Body, enchantment_level: ARCHETYPE_LEVEL, became_active };
    apply_parts(entity, effect.parts, &applied, (&world.levels[level], random), effects);
}

pub fn changed_block(entity: &mut Entity, around: (&World, usize), random: &mut LegacyRandom, effects: &mut Vec<Effect>) {
    if sulfur(entity).is_none() {
        return;
    }
    let item = body(entity);
    for archetype in matching_archetypes(item.as_ref()) {
        for effect in archetype.location_effects {
            let active = is_active(entity, effect);
            if holds(entity, around, &effect.requirement, (ARCHETYPE_LEVEL, active), random) {
                activate(entity, effect, !active, around, random, effects);
                set_active(entity, effect, true);
            } else if active {
                deactivate_parts(mob_mut(&mut entity.behavior), effect.parts, EquipmentSlot::Body);
                set_active(entity, effect, false);
            }
        }
    }
}

pub fn body_changed(entity: &mut Entity, previous: Option<&ItemStack>, around: (&World, usize), random: &mut LegacyRandom, effects: &mut Vec<Effect>) {
    let Some(active) = sulfur_of_mut(mob_mut(&mut entity.behavior)).map(|sulfur| std::mem::take(&mut sulfur.active_locations)) else {
        return;
    };
    let every: Vec<&'static LocationEffect> = calcite_data::sulfur_cube_archetypes().iter().flat_map(|archetype| archetype.location_effects).collect();
    for key in active {
        if let Some(effect) = every.iter().find(|effect| effect.key == key) {
            deactivate_parts(mob_mut(&mut entity.behavior), effect.parts, EquipmentSlot::Body);
        }
    }
    let before: Vec<&'static SulfurCubeArchetype> = matching_archetypes(previous).collect();
    let current = body(entity);
    let added: Vec<&'static LocationEffect> = matching_archetypes(current.as_ref())
        .filter(|archetype| !before.iter().any(|known| std::ptr::eq(*known, *archetype)))
        .flat_map(|archetype| archetype.location_effects)
        .collect();
    for effect in added {
        if holds(entity, around, &effect.requirement, (ARCHETYPE_LEVEL, false), random) {
            activate(entity, effect, true, around, random, effects);
            set_active(entity, effect, true);
        }
    }
}
