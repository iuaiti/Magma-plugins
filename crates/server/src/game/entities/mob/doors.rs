use calcite_ai::{DoorBreakerView, DoorOpenerView, DoorView};
use calcite_data::game_rule_ids::MOB_GRIEFING;
use calcite_data::{BlockState, UseRule};
use calcite_protocol::play;

use super::view::MobCtx;
use crate::game::entities::data::SILENT;
use crate::game::entities::tick::Effect;
use crate::world::interaction::is_true;

const OPEN: &str = "open";
const KNOCK_EVENT: i32 = 1019;

pub(super) fn wooden_door(state: BlockState) -> bool {
    let block = state.block();
    block.use_rule() == UseRule::Door && block.open_sounds().is_some_and(|sounds| sounds.by_hand)
}

impl DoorView for MobCtx<'_> {
    fn horizontal_collision(&self) -> bool {
        self.me.body.horizontal_collision()
    }

    fn path_nodes_ahead(&self) -> Option<Vec<[i32; 3]>> {
        let path = self.navigation.path.path().filter(|path| !path.is_done())?;
        let count = (path.next_node_index() + 2).min(path.node_count());
        Some((0..count).map(|index| path.node(index)).map(|node| [node.x, node.y, node.z]).collect())
    }

    fn is_wooden_door(&self, block: [i32; 3]) -> bool {
        wooden_door(self.me.world.block_state(self.me.level, block))
    }

    fn door_open(&self, block: [i32; 3]) -> Option<bool> {
        let state = self.me.world.block_state(self.me.level, block);
        (state.block().use_rule() == UseRule::Door).then(|| is_true(state, OPEN))
    }
}

impl DoorOpenerView for MobCtx<'_> {
    fn set_door_open(&mut self, block: [i32; 3], open: bool) {
        self.strike(Effect::DoorOpen(block, open));
    }
}

impl DoorBreakerView for MobCtx<'_> {
    fn griefing(&self) -> bool {
        self.me.world.rules.boolean(MOB_GRIEFING)
    }

    fn difficulty(&self) -> u8 {
        self.me.world.difficulty
    }

    fn swinging(&self) -> bool {
        self.me.living.swinging.is_swinging()
    }

    fn knock_on_door(&mut self, door: [i32; 3], swing: bool) {
        self.effects.push(Effect::LevelEvent(KNOCK_EVENT, door, 0));
        if swing {
            self.swing_main_hand();
        }
    }

    fn door_progress(&mut self, door: [i32; 3], progress: i32) {
        self.effects.push(Effect::BlockProgress(play::block_destruction(self.id, door, progress), door));
    }

    fn break_door(&mut self, door: [i32; 3]) {
        self.strike(Effect::BreakDoor(door, self.data.boolean(SILENT)));
    }
}
