use calcite_items::ItemStack;

use super::super::Level;
use super::{Outcome, Source};

const CONTAINER_STACK_LIMIT: i32 = 99;

impl Level {
    pub fn consume_with_remainder(&mut self, source: Source, stack: &mut ItemStack, remainder: ItemStack) -> Outcome {
        stack.count -= 1;
        if stack.is_empty() {
            return Outcome::Replaced(remainder);
        }
        let leftover = match self.block_entity_mut(source.pos).and_then(|entity| entity.container_mut()) {
            Some(container) => {
                container.items[source.slot] = Some(stack.clone());
                let leftover = insert_item(&mut container.items, remainder);
                if let Some(Some(stored)) = container.items.get(source.slot) {
                    *stack = stored.clone();
                }
                leftover
            }
            None => remainder,
        };
        if !leftover.is_empty() {
            self.spawn_item(source.pos, source.facing, leftover);
            self.dispensed_with_click(source);
        }
        Outcome::Success
    }
}

fn insert_item(items: &mut [Option<ItemStack>], mut stack: ItemStack) -> ItemStack {
    let max = stack.max_stack_size().min(CONTAINER_STACK_LIMIT);
    for slot in items.iter_mut() {
        let same = slot.as_ref().is_none_or(|target| target.is_empty() || target.item == stack.item && target.patch.same_entries(&stack.patch));
        if !same {
            continue;
        }
        let held = slot.as_ref().filter(|target| !target.is_empty()).map_or(0, |target| target.count);
        let moved = stack.count.min(max - held);
        if moved > 0 {
            match slot.as_mut().filter(|target| !target.is_empty()) {
                Some(target) => {
                    target.count += moved;
                    stack.count -= moved;
                }
                None => *slot = Some(stack.split(moved)),
            }
        }
        if stack.is_empty() {
            break;
        }
    }
    stack
}
