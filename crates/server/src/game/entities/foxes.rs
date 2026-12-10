use calcite_data::BlockState;
use calcite_items::{EquipmentSlot, ItemStack};
use calcite_protocol::play;
use calcite_random::RandomSource;

use super::data::SILENT;
use super::entity::Behavior;
use super::mob;
use super::vibrations::vibration_source;
use crate::game::Game;
use crate::game::block_drops::item_entity;
use crate::game::play::body::Footstep;
use crate::game::sounds::{NEUTRAL, sound_id};
use crate::world::blocks::UPDATE_CLIENTS;
use crate::world::game_events::{BLOCK_CHANGE, Context};
use crate::world::interaction::{is_true, use_cave_vines, value, with};

const SPIT_PICKUP_DELAY: i32 = 40;
const SWEET_BERRY_BUSH: &str = "minecraft:sweet_berry_bush";
const SWEET_BERRIES: &str = "minecraft:sweet_berries";
const BUSH_PICK: &str = "minecraft:block.sweet_berry_bush.pick_berries";
const AGE: &str = "age";
const PICKED_AGE: &str = "1";
const MAX_AGE: i32 = 3;
const EXTRA_BERRIES: i32 = 2;
const BERRIES: &str = "berries";

impl Game {
    pub(super) fn spit_out(&mut self, level: usize, id: i32, stack: ItemStack, at: [f64; 3]) {
        let Some(thrower) = self.entities[level].get(id).map(|entity| entity.uuid) else {
            return;
        };
        if let Some(mut entity) = item_entity(&self.shared, at, None, stack, SPIT_PICKUP_DELAY) {
            if let Behavior::Item(item) = &mut entity.behavior {
                item.thrower = Some(thrower);
            }
            self.spawn_entity(level, entity);
        }
    }

    pub(super) fn mouth_item_entity(&mut self, level: usize, id: i32, item: i32) {
        self.send_to_entity_trackers(level, item, &play::take_item_entity(item, id, 0));
        self.discard_entity(level, item);
    }

    pub(super) fn calm_fox(&mut self, level: usize, partner: i32) {
        if let Some(entity) = self.entities[level].get_mut(partner) {
            mob::calm_fox(entity);
        }
    }

    pub(super) fn fox_picks_berries(&mut self, level: usize, id: i32, block: [i32; 3]) {
        if !self.shared.world.rules.boolean(calcite_data::game_rule_ids::MOB_GRIEFING) {
            return;
        }
        let Some(entity) = self.entities[level].get(id) else {
            return;
        };
        let source = vibration_source(entity);
        let state = self.shared.world.levels[level].block(block);
        if state.block().name() == SWEET_BERRY_BUSH {
            self.pick_sweet_berries(level, id, block, state);
        } else if is_true(state, BERRIES) {
            use_cave_vines(&mut self.shared.world.levels[level], state, block, Some(source));
        }
        self.send_level_events(level);
    }

    fn pick_sweet_berries(&mut self, level: usize, id: i32, block: [i32; 3], state: BlockState) {
        let age: i32 = value(state, AGE).and_then(|age| age.parse().ok()).unwrap_or(0);
        let mut count = 1 + self.shared.world.levels[level].random.next_int_bounded(EXTRA_BERRIES) + i32::from(age == MAX_AGE);
        let Some(entity) = self.entities[level].get(id) else {
            return;
        };
        let source = vibration_source(entity);
        let silent = entity.data.boolean(SILENT);
        let position = entity.body.position;
        let empty = mob::state(entity).and_then(|mob| mob.equipment.get(EquipmentSlot::MainHand)).is_none_or(ItemStack::is_empty);
        if empty {
            self.wield(level, id, EquipmentSlot::MainHand, Some(mob::stack_of(SWEET_BERRIES)));
            count -= 1;
        }
        let world = &mut self.shared.world.levels[level];
        if count > 0 {
            world.pop_resource(block, mob::stack_of(SWEET_BERRIES).copy_with_count(count));
        }
        if !silent {
            let step = Footstep { sound: sound_id(BUSH_PICK).into(), volume: 1.0, pitch: 1.0, position };
            self.play_footstep(level, &step, NEUTRAL, None);
        }
        let world = &mut self.shared.world.levels[level];
        world.set_block(block, with(state, AGE, PICKED_AGE), UPDATE_CLIENTS);
        world.block_game_event(BLOCK_CHANGE, block, Context::of(Some(source), None));
    }
}
