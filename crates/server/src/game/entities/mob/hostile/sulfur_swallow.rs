use calcite_items::{EquipmentSlot, ItemStack, Value, component_id};

use super::super::gear_shearing::drop_position;
use super::super::voice::sound_id;
use super::super::wearing::set_item_slot;
use super::super::{MobState, mob_mut};
use super::sulfur::{PICKUP_TIMER_DURATION, swallowable};
use super::sulfur_fuse::primed;
use super::sulfur_life::{apply_body_change, sulfur_of, sulfur_of_mut};
use crate::game::entities::data::SILENT;
use crate::game::entities::drop::spawnable;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

const ABSORB_SOUND: &str = "minecraft:entity.sulfur_cube.absorb";
const EJECT_SOUND: &str = "minecraft:entity.sulfur_cube.eject";
const SULFUR_CUBE_CONTENT: &str = "minecraft:sulfur_cube_content";
const VOLUME: f32 = 1.0;
const PITCH: f32 = 1.0;

fn body(mob: &MobState) -> Option<&ItemStack> {
    mob.equipment.get(EquipmentSlot::Body)
}

pub fn plain_sound(entity: &Entity, sound: impl Into<calcite_data::SoundEvent>) -> Option<Effect> {
    let source = super::super::state(entity)?.sound_source();
    let step = Footstep { sound: sound.into(), volume: VOLUME, pitch: PITCH, position: entity.body.position };
    (!entity.data.boolean(SILENT)).then_some(Effect::Sound(step, source))
}

fn mob_sound(entity: &Entity, sound: &str) -> Option<Effect> {
    plain_sound(entity, sound_id(sound))
}

pub fn can_hold(mob: &MobState, stack: &ItemStack) -> bool {
    body(mob).is_none() && swallowable(stack) && !mob.baby()
}

pub fn pick_up(entity: &mut Entity, item: i32, stack: &ItemStack, effects: &mut Vec<Effect>) -> bool {
    let Some(mob) = super::super::state(entity) else {
        return false;
    };
    let Some(sulfur) = sulfur_of(mob) else {
        return false;
    };
    if !can_hold(mob, stack) || sulfur.pickup_timer > 0 {
        return true;
    }
    effects.push(Effect::ThrownPickup(item));
    set_item_slot(entity, EquipmentSlot::Body, Some(stack.copy_with_count(1)), effects);
    effects.extend(mob_sound(entity, ABSORB_SOUND));
    mob_mut(&mut entity.behavior).equipment.set_guaranteed_drop(EquipmentSlot::Body);
    effects.push(Effect::PickedUp(item, 1));
    true
}

pub fn equip(entity: &mut Entity, held: &ItemStack, effects: &mut Vec<Effect>) -> bool {
    let Some(mob) = super::super::state(entity) else {
        return false;
    };
    if mob.baby() || primed(entity) {
        return false;
    }
    let previous = body(mob).cloned();
    if let Some(previous) = &previous {
        if previous.item == held.item {
            return false;
        }
        effects.push(Effect::DropAt(previous.clone(), drop_position(entity)));
    }
    let swallowed = held.copy_with_count(1);
    set_item_slot(entity, EquipmentSlot::Body, Some(swallowed.clone()), effects);
    mob_mut(&mut entity.behavior).equipment.set_guaranteed_drop(EquipmentSlot::Body);
    if let Some(previous) = previous {
        apply_body_change(mob_mut(&mut entity.behavior), Some(&previous), Some(&swallowed));
        effects.push(Effect::SulfurBodyChanged(Box::new(previous)));
    }
    effects.extend(mob_sound(entity, ABSORB_SOUND));
    true
}

pub fn shear(entity: &mut Entity, effects: &mut Vec<Effect>) {
    let at = drop_position(entity);
    let Some(swallowed) = super::super::state(entity).and_then(body).cloned() else {
        return;
    };
    set_item_slot(entity, EquipmentSlot::Body, None, effects);
    let dropped = spawnable(&swallowed);
    effects.push(Effect::DropAt(swallowed, at));
    if !dropped {
        return;
    }
    effects.extend(mob_sound(entity, EJECT_SOUND));
    if let Some(sulfur) = sulfur_of_mut(mob_mut(&mut entity.behavior)) {
        sulfur.pickup_timer = PICKUP_TIMER_DURATION;
    }
}

pub fn content_component(mob: &MobState) -> Option<(u16, Value)> {
    sulfur_of(mob)?;
    Some((component_id(SULFUR_CUBE_CONTENT)?, body(mob)?.as_template()))
}

pub fn apply_content(entity: &mut Entity, stack: &ItemStack) {
    let Some(content) = stack.sulfur_cube_content() else {
        return;
    };
    if super::super::state(entity).and_then(sulfur_of).is_none() {
        return;
    }
    let mut effects = Vec::new();
    set_item_slot(entity, EquipmentSlot::Body, Some(content), &mut effects);
    mob_mut(&mut entity.behavior).equipment.set_guaranteed_drop(EquipmentSlot::Body);
}
