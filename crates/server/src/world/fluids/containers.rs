use std::sync::LazyLock;

use calcite_data::{BlockState, FluidState, LiquidContainer};

use super::super::Level;
use super::super::blocks::{Pos, UPDATE_ALL, sound_event};
use super::super::game_events::{BLOCK_CHANGE, Context};
use super::super::interaction::{is_true, value, with_bool};
use super::{WATER, WATERLOGGED};

const LIT: &str = "lit";
const TYPE: &str = "type";
const DOUBLE: &str = "double";

static EXTINGUISH_FIRE: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:entity.generic.extinguish_fire"));
static PLACE_IN_WATER: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:block.dried_ghast.place_in_water"));

pub fn can_place_liquid(state: BlockState, fluid: FluidState, creative: bool) -> bool {
    let takes_water = is_water_source(fluid);
    match state.block().liquid_container() {
        LiquidContainer::None | LiquidContainer::Refuses => false,
        LiquidContainer::Barrier => creative && takes_water,
        LiquidContainer::Slab => value(state, TYPE) != Some(DOUBLE) && takes_water,
        LiquidContainer::Waterlogged | LiquidContainer::Campfire | LiquidContainer::Candle | LiquidContainer::DriedGhast => {
            takes_water
        }
    }
}

fn is_water_source(fluid: FluidState) -> bool {
    fluid.kind() == *WATER && fluid.is_source()
}

impl Level {
    pub fn place_liquid(&mut self, pos: Pos, state: BlockState, fluid: FluidState) -> bool {
        let rule = state.block().liquid_container();
        let accepts = match rule {
            LiquidContainer::None | LiquidContainer::Refuses => false,
            LiquidContainer::Slab => value(state, TYPE) != Some(DOUBLE),
            _ => true,
        };
        if !accepts || is_true(state, WATERLOGGED) || !is_water_source(fluid) {
            return false;
        }
        let waterlogged = with_bool(state, WATERLOGGED, true);
        match rule {
            LiquidContainer::Campfire => {
                if is_true(state, LIT) {
                    self.play_sound(*EXTINGUISH_FIRE, pos, 1.0, 1.0);
                    self.block_game_event(BLOCK_CHANGE, pos, Context::default());
                }
                self.set_block(pos, with_bool(waterlogged, LIT, false), UPDATE_ALL);
            }
            LiquidContainer::Candle if is_true(state, LIT) => {
                self.extinguish_candle(pos, waterlogged, None);
            }
            _ => {
                self.set_block(pos, waterlogged, UPDATE_ALL);
            }
        }
        let delay = self.fluid_tick_delay(fluid.kind());
        self.schedule_fluid_tick(pos, fluid.kind(), delay);
        if rule == LiquidContainer::DriedGhast {
            self.play_sound(*PLACE_IN_WATER, pos, 1.0, 1.0);
        }
        true
    }
}
