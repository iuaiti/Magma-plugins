use std::sync::LazyLock;

use calcite_data::{Block, Direction, item_interaction};
use super::super::game_events::{BLOCK_PLACE, Context};
use calcite_items::ItemStack;
use calcite_physics::CollisionContext;

use super::super::Level;
use super::super::blocks::{UPDATE_ALL, UPDATE_ALL_IMMEDIATE, named};
use super::super::interaction::{NotPorted, PlaceContext, can_be_replaced, can_survive, state_for_placement, unobstructed, update_block_state_from_item};
use super::{Outcome, Source};
use crate::physics::Aabb;

const PLACE_PITCH: f32 = 0.8;

static CARVED_PUMPKIN: LazyLock<Block> = LazyLock::new(|| named("minecraft:carved_pumpkin"));

pub(super) fn item_enabled(stack: &ItemStack) -> bool {
    item_block(stack).is_none_or(Block::is_enabled)
}

fn item_block(stack: &ItemStack) -> Option<Block> {
    u16::try_from(item_interaction(stack.item).block).ok().and_then(Block::from_id)
}

impl Level {
    pub fn dispense_block(&mut self, source: Source, stack: &mut ItemStack, obstacles: &[Aabb]) -> Outcome {
        let Some(block) = item_block(stack) else {
            return Outcome::Failure;
        };
        match self.place_from_dispenser(block, source, stack, obstacles) {
            Ok(true) => {
                stack.count -= 1;
                Outcome::Success
            }
            Ok(false) | Err(NotPorted) => Outcome::Failure,
        }
    }

    fn place_from_dispenser(&mut self, block: Block, source: Source, stack: &ItemStack, obstacles: &[Aabb]) -> Result<bool, NotPorted> {
        if !block.is_enabled() {
            return Ok(false);
        }
        let target = source.target();
        let clicked = if self.is_empty_block(Direction::Down.relative(target)) { source.facing } else { Direction::Up };
        let context = PlaceContext::directional(target, source.facing, stack, clicked);
        if !can_be_replaced(self, self.block(target), &context)? {
            return Ok(false);
        }
        let Some(state) = state_for_placement(self, block, &context)? else {
            return Ok(false);
        };
        if !can_survive(self, state, target)? || !unobstructed(self, state, target, obstacles, &CollisionContext::placement_without_entity()) {
            return Ok(false);
        }
        if !self.set_block(target, state, UPDATE_ALL_IMMEDIATE) {
            return Ok(false);
        }
        let mut placed = self.block(target);
        if placed.block() == state.block() {
            placed = update_block_state_from_item(self, target, placed, stack);
            self.load_item_data(target, stack, false);
            self.apply_item_components(target, stack);
        }
        let sounds = placed.sounds();
        if let Some(sound) = sounds.place_sound {
            self.play_sound(sound, target, (sounds.volume + 1.0) / 2.0, sounds.pitch * PLACE_PITCH);
        }
        self.block_game_event(BLOCK_PLACE, target, Context::of(None, Some(placed)));
        Ok(true)
    }

    pub fn place_golem_head(&mut self, source: Source, stack: &mut ItemStack) -> Outcome {
        let target = source.target();
        if !self.is_empty_block(target) || !self.can_spawn_golem(target) {
            return Outcome::Failure;
        }
        self.set_block(target, CARVED_PUMPKIN.default_state(), UPDATE_ALL);
        self.block_game_event(BLOCK_PLACE, target, Context::default());
        stack.count -= 1;
        Outcome::Success
    }
}
