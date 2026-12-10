use calcite_items::ItemStack;

use super::super::Level;
use super::super::blocks::UPDATE_ALL;
use super::super::game_events::{BLOCK_CHANGE, BLOCK_PLACE, Context};
use super::super::interaction::{can_light, with_bool};
use super::super::tnt::is_tnt;
use super::{Outcome, Source};

const LIT: &str = "lit";
const ENTITY_PLACE: &str = "minecraft:entity_place";

impl Level {
    pub fn spawn_tnt_from_dispenser(&mut self, source: Source, stack: &mut ItemStack) -> Outcome {
        if !self.spawn_primed_tnt(source.target(), None) {
            return Outcome::Failure;
        }
        self.block_game_event(ENTITY_PLACE, source.target(), Context::default());
        stack.count -= 1;
        Outcome::Success
    }

    pub fn ignite_block(&mut self, source: Source) -> bool {
        let target = source.target();
        let state = self.block(target);
        if self.can_place_fire(target, source.facing) {
            let fire = self.fire_state(target);
            self.set_block(target, fire, UPDATE_ALL);
            self.block_game_event(BLOCK_PLACE, target, Context::default());
            return true;
        }
        if can_light(state) {
            self.set_block(target, with_bool(state, LIT, true), UPDATE_ALL);
            self.block_game_event(BLOCK_CHANGE, target, Context::default());
            return true;
        }
        if is_tnt(state.block()) && self.prime_tnt(target) {
            self.remove_block(target);
            return true;
        }
        false
    }
}
