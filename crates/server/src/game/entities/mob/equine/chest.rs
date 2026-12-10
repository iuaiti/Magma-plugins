use calcite_data::entity_data_ids::ABSTRACT_CHESTED_HORSE_DATA_ID_CHEST;
use calcite_items::ItemStack;
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::mob_mut;
use super::steed::Steed;
use super::{breed_of, equine, steed_mut};
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::world::block_entities::{load_items, save_items};

const ROWS: usize = 3;
const CHESTED: &str = "ChestedHorse";
const ITEMS: &str = "Items";
const CHEST_VOLUME: f32 = 1.0;
const CHEST_PITCH_SPREAD: f32 = 0.2;
const PREVENT_EQUIPMENT_DROP: &str = "minecraft:prevent_equipment_drop";

pub fn has_chest(data: &SynchedData) -> bool {
    data.boolean(ABSTRACT_CHESTED_HORSE_DATA_ID_CHEST)
}

pub fn chest_sound(entity: &Entity) -> Option<u32> {
    breed_of(entity).chest_sound()
}

pub fn takes_dispensed_chest(entity: &Entity) -> bool {
    equine(entity).is_some_and(|equine| equine.breed.carries_chests()) && entity.is_alive() && !has_chest(&entity.data) && super::tamed(&entity.data)
}

pub fn set_chest(data: &mut SynchedData, chest: bool) {
    data.set(ABSTRACT_CHESTED_HORSE_DATA_ID_CHEST, EntityValue::Bool(chest));
}

fn strength(entity: &Entity) -> i32 {
    if breed_of(entity).llama() { super::llama::strength(&entity.data) } else { 0 }
}

pub fn columns(entity: &Entity) -> usize {
    match equine(entity) {
        Some(equine) if equine.breed.carries_chests() && has_chest(&entity.data) => equine.breed.chest_columns(strength(entity)),
        _ => 0,
    }
}

pub fn create_inventory(steed: &mut Steed, columns: usize) {
    let mut items = vec![None; columns * ROWS];
    for (slot, item) in steed.items.iter().enumerate().take(items.len()) {
        items[slot] = item.clone();
    }
    steed.items = items;
    steed.inventory_id += 1;
}

pub fn save(steed: &Steed, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
    put(CHESTED, Tag::Byte(i8::from(has_chest(data))));
    if !has_chest(data) {
        return;
    }
    let mut tag = Compound::new();
    save_items(&mut tag, &steed.items, true);
    if let Some(items) = tag.remove(ITEMS) {
        put(ITEMS, items);
    }
}

pub fn load(steed: &mut Steed, tag: &Compound, data: &mut SynchedData, columns: usize) {
    let chest = tag.boolean(CHESTED).unwrap_or(false);
    set_chest(data, chest);
    create_inventory(steed, if chest { columns } else { 0 });
    if chest {
        load_items(tag, &mut steed.items);
    }
}

pub fn equip_chest(entity: &mut Entity, effects: &mut Vec<Effect>) {
    set_chest(&mut entity.data, true);
    let breed = breed_of(entity);
    let pitch = (entity.random.next_float() - entity.random.next_float()) * CHEST_PITCH_SPREAD + 1.0;
    if let Some(sound) = breed.chest_sound().filter(|_| !entity.data.boolean(SILENT)) {
        let source = mob_mut(&mut entity.behavior).sound_source();
        effects.push(Effect::Sound(Footstep { sound: sound.into(), volume: CHEST_VOLUME, pitch, position: entity.body.position }, source));
    }
    let columns = breed.chest_columns(strength(entity));
    create_inventory(steed_mut(entity), columns);
}

pub fn drop_inventory(entity: &mut Entity, effects: &mut Vec<Effect>) {
    let Some(equine) = equine(entity) else {
        return;
    };
    let chested = equine.breed.carries_chests() && has_chest(&entity.data);
    let items: Vec<ItemStack> = equine.steed.items.iter().flatten().filter(|stack| !stack.is_empty() && !stack.has_enchantment_effect(PREVENT_EQUIPMENT_DROP)).cloned().collect();
    effects.extend(items.into_iter().map(Effect::Drop));
    if chested {
        effects.push(Effect::Drop(chest_item()));
        set_chest(&mut entity.data, false);
    }
}

const CHEST_ITEM: &str = "minecraft:chest";

fn chest_item() -> ItemStack {
    let chest = calcite_data::registry("minecraft:item").and_then(|items| items.id_of(CHEST_ITEM)).expect("vanilla has chests");
    ItemStack::new(chest as u32, 1, calcite_items::Patch::default())
}

pub const CHEST_SLOT: i32 = 499;
const INVENTORY_SLOT: i32 = 500;
const CONTAINER_STACK_LIMIT: i32 = 99;

pub fn slot_items(entity: &Entity) -> Vec<(i32, ItemStack)> {
    let Some(equine) = equine(entity) else {
        return Vec::new();
    };
    let mut slots = Vec::new();
    if equine.breed.carries_chests() {
        slots.push((CHEST_SLOT, if has_chest(&entity.data) { chest_item() } else { calcite_loot::empty_slot() }));
    }
    for (index, item) in equine.steed.items.iter().enumerate() {
        slots.push((INVENTORY_SLOT + index as i32, item.clone().unwrap_or_else(calcite_loot::empty_slot)));
    }
    slots
}

pub fn set_slot(entity: &mut Entity, slot: i32, mut stack: ItemStack) -> Option<bool> {
    let breed = equine(entity)?.breed;
    if slot == CHEST_SLOT && breed.carries_chests() {
        return Some(set_chest_slot(entity, &stack));
    }
    let index = usize::try_from(slot - INVENTORY_SLOT).ok()?;
    let target = steed_mut(entity).items.get_mut(index)?;
    stack.count = stack.count.min(CONTAINER_STACK_LIMIT.min(stack.max_stack_size()));
    *target = (!stack.is_empty()).then_some(stack);
    Some(true)
}

fn set_chest_slot(entity: &mut Entity, stack: &ItemStack) -> bool {
    let chested = has_chest(&entity.data);
    let columns = breed_of(entity).chest_columns(strength(entity));
    if stack.is_empty() {
        if chested {
            set_chest(&mut entity.data, false);
            create_inventory(steed_mut(entity), 0);
        }
        return true;
    }
    if !super::super::interact::held_is(stack, CHEST_ITEM) {
        return false;
    }
    if !chested {
        set_chest(&mut entity.data, true);
        create_inventory(steed_mut(entity), columns);
    }
    true
}
