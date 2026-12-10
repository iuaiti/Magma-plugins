use calcite_data::game_rule_ids::ENTITY_DROPS;
use calcite_random::LegacyRandom;

use super::leash;
use super::mob::{self, CopperAct};
use super::tick::Effect;
use super::vibrations::vibration_source;
use crate::game::Game;
use crate::world::blocks::{Pos, UPDATE_ALL};
use crate::world::block_entities::components::set_in;
use crate::world::block_entities::name_value;

const CONTAINER_RANGE: f64 = 3.0;
const CUSTOM_NAME: &str = "minecraft:custom_name";

impl Game {
    pub(super) fn copper_act(&mut self, level: usize, id: i32, act: CopperAct) {
        match act {
            CopperAct::Open(positions) => self.copper_open(level, id, &positions),
            CopperAct::Close(pos) => self.copper_close(level, id, pos),
            CopperAct::Transfer { writes, changed } => self.copper_transfer(level, writes, &changed),
            CopperAct::Weather => self.copper_weather(level, id),
        }
    }

    pub(in crate::game) fn play_copper_spawn_sound(&self, level: usize, entity: &super::entity::Entity) {
        if let Some(Effect::Sound(step, source)) = mob::copper_spawn_sound(entity) {
            self.play_footstep(level, &step, source, None);
        }
    }

    fn copper_open(&mut self, level: usize, id: i32, positions: &[Pos]) {
        let Some(source) = self.entities[level].get(id).map(vibration_source) else {
            return;
        };
        for pos in positions {
            self.shared.world.levels[level].start_open(*pos, CONTAINER_RANGE, source.clone());
        }
        self.send_container_sounds(level);
    }

    fn copper_close(&mut self, level: usize, id: i32, pos: Pos) {
        let Some(source) = self.entities[level].get(id).map(vibration_source) else {
            return;
        };
        self.shared.world.levels[level].stop_open(pos, source);
        self.send_container_sounds(level);
    }

    fn copper_transfer(&mut self, level: usize, writes: Vec<(Pos, usize, Option<calcite_items::ItemStack>)>, changed: &[Pos]) {
        let world = &mut self.shared.world.levels[level];
        world.settle_unpacks();
        for (pos, slot, stack) in writes {
            world.set_container_item(pos, slot, stack);
        }
        for pos in changed {
            world.block_entity_changed(*pos);
        }
    }

    fn copper_weather(&mut self, level: usize, id: i32) {
        let Some(mut entity) = self.entities[level].take(id) else {
            return;
        };
        let game_time = self.shared.world.levels[level].game_time();
        let mut random = std::mem::replace(&mut *self.shared.world.levels[level].random, LegacyRandom::new(0));
        let turns = mob::update_weathering(&mut entity, &self.shared.world.levels[level], game_time, &mut random);
        *self.shared.world.levels[level].random = random;
        if !turns {
            self.entities[level].restore(entity);
            return;
        }
        let statue = mob::statue_of(&mut entity);
        let name = entity.custom_name.clone();
        self.entities[level].restore(entity);
        let world = &mut self.shared.world.levels[level];
        world.set_block(statue.pos, statue.state, UPDATE_ALL);
        let Some(block_entity) = world.block_entity_mut(statue.pos) else {
            return;
        };
        set_in(&mut block_entity.components, CUSTOM_NAME, name.as_ref().map(name_value));
        world.block_entity_changed(statue.pos);
        self.become_statue(level, id);
    }

    fn become_statue(&mut self, level: usize, id: i32) {
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        let mut drops: Vec<Effect> = Vec::new();
        mob::drop_preserved_equipment(entity, &mut drops);
        let position = entity.body.position;
        self.apply_entity_effects(level, id, position, drops);
        let entity_drops = self.shared.world.rules.boolean(ENTITY_DROPS);
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        let sound = mob::become_statue_sound(entity);
        let unleashed = leash::drop_leash(entity, false, entity_drops);
        self.discard_entity(level, id);
        if let Some(Effect::Sound(step, source)) = sound {
            self.play_footstep(level, &step, source, None);
        }
        if let Some(unleashed) = unleashed {
            self.unleashed(level, id, unleashed);
        }
    }
}
