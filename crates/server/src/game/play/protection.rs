use calcite_math::JavaFloat;
use calcite_data::damage_tags::BYPASSES_ENCHANTMENTS;
use calcite_data::reads_loot;
use calcite_items::{EquipmentSlot, ItemStack};

use super::PlayListener;
use super::combat::{Arena, DamageSource};
use crate::game::enchanted::{DAMAGE_PROTECTION, immunity_reads_loot, worn};
use crate::game::enchanted_conditions::StruckVictim;
use crate::game::entities::player_kind;

const MAX_PROTECTION: f32 = 20.0;
const PROTECTION_SCALE: f32 = 25.0;

pub fn after_enchantment_protection(damage: f32, protection: f32) -> f32 {
    damage * (1.0 - protection.java_clamp(0.0, MAX_PROTECTION) / PROTECTION_SCALE)
}

pub fn after_protection(source: &DamageSource, damage: f32, protection: impl FnOnce() -> f32) -> f32 {
    if damage <= 0.0 {
        return 0.0;
    }
    if source.is(BYPASSES_ENCHANTMENTS) {
        return damage;
    }
    let protection = protection();
    if protection > 0.0 { after_enchantment_protection(damage, protection) } else { damage }
}


impl PlayListener {
    pub(super) fn worn_enchantments(&self) -> Vec<(u32, i32)> {
        let stacks: Vec<(EquipmentSlot, &ItemStack)> =
            EquipmentSlot::VALUES.into_iter().filter_map(|slot| self.inventory.item_by_slot(slot).filter(|stack| !stack.is_empty()).map(|stack| (slot, stack))).collect();
        worn(stacks)
    }

    pub(in crate::game) fn struck_victim<'a>(&self, (source, arena): (&'a DamageSource, &'a Arena), reads: bool) -> StruckVictim<'a> {
        StruckVictim {
            level: &arena.shared.world.levels[self.level],
            source,
            kind: player_kind(),
            origin: self.position(),
            facts: reads.then(|| self.loot_facts(arena.shared)),
        }
    }

    pub(super) fn struck_value(&mut self, (source, arena): (&DamageSource, &Arena), (enchantments, kind): (&[(u32, i32)], &str), value: f32) -> f32 {
        let struck = self.struck_victim((source, arena), reads_loot(enchantments, kind));
        struck.value(&mut self.random, (enchantments, kind), value)
    }

    pub(super) fn immune_by_enchantment(&self, source: &DamageSource, arena: &Arena) -> bool {
        let worn = self.worn_enchantments();
        self.struck_victim((source, arena), immunity_reads_loot(&worn)).immune(&worn)
    }

    pub(super) fn after_protection(&mut self, source: &DamageSource, arena: &Arena, damage: f32) -> f32 {
        after_protection(source, damage, || {
            let worn = self.worn_enchantments();
            self.struck_value((source, arena), (&worn, DAMAGE_PROTECTION), 0.0)
        })
    }
}
