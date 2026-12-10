use calcite_data::Block;
use calcite_items::ItemStack;

use super::super::Level;
use super::super::blocks::{UPDATE_ALL, item_named};
use super::super::game_events::{BLOCK_PLACE, Context};
use super::super::interaction::{segment_of_direction, with};
use super::{Outcome, Source};

const WITHER_SKULL: &str = "minecraft:wither_skeleton_skull";
const ROTATION: &str = "rotation";

impl Level {
    pub fn dispense_wither_skull(&mut self, source: Source, stack: &mut ItemStack, peaceful: bool) -> Outcome {
        let target = source.target();
        if stack.item != item_named(WITHER_SKULL) || !self.is_empty_block(target) || !self.can_spawn_wither(target, peaceful) {
            return Outcome::Failure;
        }
        let skull = Block::from_name(WITHER_SKULL).expect("vanilla has wither skeleton skulls").default_state();
        let state = with(skull, ROTATION, &segment_of_direction(source.facing).to_string());
        self.set_block(target, state, UPDATE_ALL);
        self.block_game_event(BLOCK_PLACE, target, Context::default());
        self.wither_skull_placed(target, peaceful);
        stack.count -= 1;
        Outcome::Success
    }
}
