use calcite_nbt::Tag;

use crate::components::dispensing::BEHAVIOR_LIST;
use crate::stack::ItemStack;
use crate::to_nbt::to_nbt;
use crate::value::Value;

const DISPENSE_BEHAVIOR: &str = "minecraft:dispense_behavior";

pub enum DispenseHolder {
    Registered(u32),
    Inline(Tag),
}

impl ItemStack {
    pub fn dispense_behavior(&self) -> Option<DispenseHolder> {
        match self.component(DISPENSE_BEHAVIOR)? {
            Value::Reference(id) => Some(DispenseHolder::Registered(*id)),
            Value::Inline(behaviors) => Some(DispenseHolder::Inline(to_nbt(&BEHAVIOR_LIST, behaviors))),
            other => unreachable!("a dispense behavior is a holder, not {other:?}"),
        }
    }
}
