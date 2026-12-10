use crate::outbox::Outbox;
use calcite_items::ItemStack;
use calcite_protocol::play::BlockHit;

use super::PlayListener;
use super::block_item::Used;
use crate::game::Shared;

impl PlayListener {
    pub(super) fn pour_bottle(&mut self, stack: &mut ItemStack, hit: BlockHit, commands: &Outbox, shared: &mut Shared) -> Used {
        let level = &mut shared.world.levels[self.level];
        if !level.pour_water_bottle(hit.pos, hit.direction, stack) {
            return Used::Pass;
        }
        let mut effects = Vec::new();
        level.drain_events(&mut effects);
        self.apply_effects(commands, effects);
        stack.consume(1, self.has_infinite_materials());
        Used::Success { to_self: false }
    }
}
