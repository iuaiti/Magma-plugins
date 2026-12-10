use std::sync::LazyLock;

use calcite_data::BlockState;

use super::Level;
use super::blocks::Pos;
use super::game_events::Source;
use super::tags::{BLOCK_REGISTRY, Tag};

const WITHER_IMMUNE: &str = "minecraft:wither_immune";
const BREAK_EVENT: i32 = 1022;

static WITHER_IMMUNE_BLOCKS: LazyLock<Tag> = LazyLock::new(|| Tag::load(BLOCK_REGISTRY, WITHER_IMMUNE));

pub fn wither_can_destroy(state: BlockState) -> bool {
    !state.is_air() && !WITHER_IMMUNE_BLOCKS.contains(state)
}

impl Level {
    pub fn wither_break_blocks(&mut self, min: Pos, max: Pos, breaker: Source, event: Pos, silent: bool) {
        let mut destroyed = false;
        for z in min[2]..=max[2] {
            for y in min[1]..=max[1] {
                for x in min[0]..=max[0] {
                    let pos = [x, y, z];
                    if wither_can_destroy(self.block(pos)) {
                        destroyed = self.destroy_block_by(pos, breaker, None) || destroyed;
                    }
                }
            }
        }
        if destroyed && !silent {
            self.level_event(BREAK_EVENT, event, 0);
        }
    }
}
