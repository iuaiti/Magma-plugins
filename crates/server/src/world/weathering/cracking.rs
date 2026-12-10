use std::sync::LazyLock;

use calcite_data::{Block, BlockState, Direction, StepRule};
use calcite_lighting::LightLayer;
use calcite_random::RandomSource;

use super::super::Level;
use super::super::blocks::{Pos, UPDATE_CLIENTS, UPDATE_LIMIT, named, sound_event};
use super::super::game_events::{BLOCK_CHANGE, Context};
use super::super::interaction::{value, with};

const AGE: &str = "age";
const MAX_AGE: i32 = 3;
const NEIGHBORS_TO_AGE: usize = 4;
const NEIGHBORS_TO_MELT: usize = 2;
const MELT_LIGHT: i32 = 11;
const MELT_ODDS: i32 = 3;
const PLACE_DELAY: (i32, i32) = (60, 120);
const AGE_DELAY: (i32, i32) = (20, 40);
const THE_END: &str = "minecraft:the_end";
const BRITTLE_TICK_DELAY: i32 = 24;
const BRITTLE_CRACK_SOUND: &str = "minecraft:block.brittle_ice.crack";
const BRITTLE_CRACK_EVENT: i32 = 2014;

static FROSTED_ICE: LazyLock<Block> = LazyLock::new(|| named("minecraft:frosted_ice"));

pub fn is_frosted_ice(block: Block) -> bool {
    block == *FROSTED_ICE
}

fn is_brittle_ice(block: Block) -> bool {
    block.step_rule() == StepRule::BrittleIce
}

fn age(state: BlockState) -> i32 {
    value(state, AGE).and_then(|age| age.parse().ok()).unwrap_or(0)
}

fn between(random: &mut impl RandomSource, (min, max): (i32, i32)) -> i32 {
    if min >= max { min } else { random.next_int_bounded(max - min + 1) + min }
}

impl Level {
    pub(in crate::world) fn frosted_ice_placed(&mut self, pos: Pos) {
        let delay = between(&mut self.random, PLACE_DELAY);
        self.schedule_tick(pos, *FROSTED_ICE, delay);
    }

    pub(in crate::world) fn frosted_ice_neighbor_changed(&mut self, state: BlockState, pos: Pos, source: Block) {
        if source == *FROSTED_ICE && self.fewer_frosted_neighbours(pos, NEIGHBORS_TO_MELT) {
            self.melt_ice(state, pos);
        }
    }

    pub(in crate::world) fn frosted_ice_tick(&mut self, state: BlockState, pos: Pos) {
        if self.frosted_ice_should_crack(state, pos) && self.slightly_melt(state, pos) {
            self.propagate_melting(state.block(), pos);
        } else {
            let delay = self.cracking_delay(state.block());
            self.schedule_tick(pos, *FROSTED_ICE, delay);
        }
    }

    fn frosted_ice_should_crack(&mut self, state: BlockState, pos: Pos) -> bool {
        if self.random.next_int_bounded(MELT_ODDS) != 0 && !self.fewer_frosted_neighbours(pos, NEIGHBORS_TO_AGE) {
            return false;
        }
        let brightness = if self.name == THE_END { self.brightness(LightLayer::Block, pos) } else { self.raw_brightness(pos, self.sky_darken) };
        brightness > MELT_LIGHT - age(state) - i32::from(state.light().dampening())
    }

    pub fn step_on_brittle_ice(&mut self, pos: Pos) {
        let state = self.block(pos);
        let block = state.block();
        if !is_brittle_ice(block) || self.has_scheduled_tick(pos, block) {
            return;
        }
        if self.slightly_melt(state, pos) {
            self.propagate_melting(block, pos);
        }
        let delay = self.cracking_delay(block);
        self.schedule_tick(pos, block, delay);
    }

    fn cracking_delay(&mut self, block: Block) -> i32 {
        if is_brittle_ice(block) { BRITTLE_TICK_DELAY } else { between(&mut self.random, AGE_DELAY) }
    }

    fn propagate_melting(&mut self, block: Block, pos: Pos) {
        for direction in Direction::ALL {
            let neighbour_pos = direction.relative(pos);
            let neighbour = self.block(neighbour_pos);
            if neighbour.block() == block && !self.slightly_melt(neighbour, neighbour_pos) {
                let delay = self.cracking_delay(block);
                self.schedule_tick(neighbour_pos, block, delay);
            }
        }
    }

    fn slightly_melt(&mut self, state: BlockState, pos: Pos) -> bool {
        let age = age(state);
        let brittle = is_brittle_ice(state.block());
        if age < MAX_AGE {
            self.set_block(pos, with(state, AGE, &(age + 1).to_string()), UPDATE_CLIENTS);
            if brittle {
                self.play_sound(sound_event(BRITTLE_CRACK_SOUND), pos, 1.0, 1.0);
                if age == 0 {
                    self.level_event(BRITTLE_CRACK_EVENT, pos, i32::from(state.id()));
                }
            }
            self.block_game_event(BLOCK_CHANGE, pos, Context::of(None, Some(state)));
            return false;
        }
        if brittle {
            self.destroy_block(pos, false, UPDATE_LIMIT);
        } else {
            self.melt_ice(state, pos);
        }
        true
    }

    fn fewer_frosted_neighbours(&self, pos: Pos, limit: usize) -> bool {
        Direction::ALL.iter().filter(|direction| self.block(direction.relative(pos)).block() == *FROSTED_ICE).take(limit).count() < limit
    }
}
