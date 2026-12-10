use calcite_data::entity_data_ids::OMINOUS_ITEM_SPAWNER_DATA_ITEM;
use calcite_items::ItemStack;
use calcite_nbt::Tag;
use calcite_protocol::play::EntityValue;

use super::data::SynchedData;
use super::entity::{Behavior, Entity};
use super::item::encoded;
use super::tick::Effect;
use super::{ENTITY_DIE, game_event};
use crate::game::play::body::Footstep;
use crate::game::sounds::{NEUTRAL, sound_id};
use crate::game::value_input::Input;
use crate::world::World;
use crate::world::interaction::block_center;

pub const OMINOUS_ITEM_SPAWNER: &str = "minecraft:ominous_item_spawner";
const ITEM: &str = "item";
const SPAWN_ITEM_AFTER_TICKS: &str = "spawn_item_after_ticks";
const WARNING_TICKS: i64 = 36;
const ABOUT_TO_SPAWN: &str = "minecraft:block.trial_spawner.about_to_spawn_item";

pub struct SpawnerState {
    pub item: ItemStack,
    pub spawn_item_after_ticks: i64,
}

fn empty() -> ItemStack {
    ItemStack::new(0, 0, calcite_items::Patch::default())
}

impl SpawnerState {
    pub fn new() -> SpawnerState {
        SpawnerState { item: empty(), spawn_item_after_ticks: 0 }
    }

    pub fn set_item(&mut self, data: &mut SynchedData, stack: ItemStack) {
        data.set(OMINOUS_ITEM_SPAWNER_DATA_ITEM, EntityValue::Item(encoded(&stack)));
        self.item = stack;
    }

    pub fn load(&mut self, input: &mut Input, data: &mut SynchedData) {
        let stack = input.read(ITEM, ItemStack::decode_reported).unwrap_or_else(empty);
        self.set_item(data, stack);
        self.spawn_item_after_ticks = input.long_or(SPAWN_ITEM_AFTER_TICKS, 0);
    }

    pub fn save(&self, put: &mut impl FnMut(&str, Tag)) {
        if !self.item.is_empty() {
            put(ITEM, self.item.encode());
        }
        put(SPAWN_ITEM_AFTER_TICKS, Tag::Long(self.spawn_item_after_ticks));
    }
}

fn state(entity: &Entity) -> &SpawnerState {
    match &entity.behavior {
        Behavior::ItemSpawner(spawner) => spawner,
        _ => unreachable!("only ominous item spawners tick as item spawners"),
    }
}

pub fn tick(entity: &mut Entity, world: &World, level: usize) -> Vec<Effect> {
    let mut effects = Vec::new();
    entity.base_tick(&world.levels[level], &mut effects);
    let age = i64::from(entity.tick_count);
    let spawn_after = state(entity).spawn_item_after_ticks;
    if age == spawn_after - WARNING_TICKS {
        let position = block_center(entity.body.block_position());
        effects.push(Effect::Sound(Footstep { sound: sound_id(ABOUT_TO_SPAWN).into(), volume: 1.0, pitch: 1.0, position }, NEUTRAL));
    }
    if age >= spawn_after {
        effects.push(Effect::SpawnOminousItem);
        effects.push(Effect::Die);
        effects.push(game_event(entity, ENTITY_DIE));
    }
    effects
}
