use calcite_ai::Grazed;
use calcite_data::{Block, BlockState};
use calcite_data::game_rule_ids::MOB_GRIEFING;

use super::{mob, vibration_source};
use crate::game::Game;
use crate::world::blocks::{UPDATE_CLIENTS, UPDATE_LIMIT};
use crate::world::game_events::{BLOCK_CHANGE, Context};
use crate::world::destroy_event::destroyed_by;

const GRASS_BLOCK: &str = "minecraft:grass_block";
const DIRT: &str = "minecraft:dirt";
const AGE: &str = "age";

fn named(name: &str) -> Block {
    Block::from_name(name).unwrap_or_else(|| panic!("{name} is a vanilla block"))
}

impl Game {
    pub(super) fn graze(&mut self, level: usize, id: i32, block: [i32; 3], grazed: Grazed) {
        if self.shared.world.rules.boolean(MOB_GRIEFING) {
            let silent = self.entities[level].get(id).is_some_and(|entity| entity.silent());
            let world = &mut self.shared.world.levels[level];
            match grazed {
                Grazed::Plant => {
                    world.destroy_block(block, false, UPDATE_LIMIT);
                }
                Grazed::Grass => {
                    let grass = named(GRASS_BLOCK).default_state();
                    world.level_event(destroyed_by(silent), block, i32::from(grass.id()));
                    world.set_block(block, named(DIRT).default_state(), UPDATE_CLIENTS);
                }
            }
            self.send_level_events(level);
        }
        if let Some(entity) = self.entities[level].get_mut(id) {
            let eaten = mob::ate(entity);
            let position = entity.body.position;
            self.apply_entity_effects(level, id, position, vec![eaten]);
        }
    }

    pub(super) fn raid(&mut self, level: usize, id: i32, block: [i32; 3], age: i32) {
        let carrots = self.shared.world.block_state(level, block);
        let source = self.entities[level].get(id).map(vibration_source);
        let silent = self.entities[level].get(id).is_some_and(|entity| entity.silent());
        let world = &mut self.shared.world.levels[level];
        let eaten = match carrots.block().property(AGE) {
            Some(property) if age > 0 => carrots.with(property, (age - 1) as usize).unwrap_or(carrots),
            _ => BlockState::AIR,
        };
        world.set_block(block, eaten, UPDATE_CLIENTS);
        if age > 0 {
            world.block_game_event(BLOCK_CHANGE, block, Context::of(source, None));
            world.level_event(destroyed_by(silent), block, i32::from(carrots.id()));
        }
        self.send_level_events(level);
    }
}
