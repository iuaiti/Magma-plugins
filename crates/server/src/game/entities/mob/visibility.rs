use calcite_math::JavaFloat;
use calcite_ai::PlayerGlimpse;
use calcite_items::{EquipmentSlot, ItemStack};

use super::MobState;
use crate::game::entities::data::{INVISIBLE_FLAG, SHIFT_KEY_FLAG};
use crate::game::entities::entity::Entity;

const HUMANOID_ARMOR: [EquipmentSlot; 4] = [EquipmentSlot::Feet, EquipmentSlot::Legs, EquipmentSlot::Chest, EquipmentSlot::Head];
const DISCRETE_VISIBILITY: f64 = 0.8;
const INVISIBLE_VISIBILITY: f64 = 0.7;
const MIN_COVER: f32 = 0.1;
const MAX_VISIBILITY: f64 = 10.0;

fn armor_cover<'a>(worn: &impl Fn(EquipmentSlot) -> Option<&'a ItemStack>) -> f32 {
    let covered = HUMANOID_ARMOR.iter().filter(|&&slot| worn(slot).is_some_and(|stack| !stack.is_empty())).count();
    covered as f32 / HUMANOID_ARMOR.len() as f32
}

pub fn visibility<'a>((discrete, invisible): (bool, bool), worn: impl Fn(EquipmentSlot) -> Option<&'a ItemStack>, viewer: Option<usize>) -> f64 {
    let mut visibility = 1.0;
    if discrete {
        visibility *= DISCRETE_VISIBILITY;
    }
    if invisible {
        visibility *= INVISIBLE_VISIBILITY * f64::from(armor_cover(&worn).max(MIN_COVER));
    }
    if let Some(viewer) = viewer {
        for slot in EquipmentSlot::VALUES {
            if let Some(multiplier) = worn(slot).and_then(|stack| stack.mob_visibility(slot, viewer as u32)) {
                visibility *= multiplier;
            }
        }
    }
    visibility.java_clamp(0.0, MAX_VISIBILITY)
}

pub struct Veil {
    pub id: i32,
    pub flags: (bool, bool),
    pub worn: Vec<(EquipmentSlot, ItemStack)>,
}

impl Veil {
    pub fn visibility(&self, viewer: usize) -> f64 {
        let worn = |slot| self.worn.iter().find(|(worn_slot, _)| *worn_slot == slot).map(|(_, stack)| stack);
        visibility(self.flags, worn, Some(viewer))
    }
}

pub fn veiled_glimpses(glimpses: &[PlayerGlimpse], veils: &[Veil], viewer: usize) -> Option<Vec<PlayerGlimpse>> {
    if veils.is_empty() {
        return None;
    }
    let mut veiled = glimpses.to_vec();
    for glimpse in &mut veiled {
        if let Some(veil) = veils.iter().find(|veil| veil.id == glimpse.glimpse.id) {
            glimpse.visibility = veil.visibility(viewer);
        }
    }
    Some(veiled)
}

pub fn visibility_percent(entity: &Entity, mob: &MobState, viewer: Option<usize>) -> f64 {
    let flags = (entity.data.flag(SHIFT_KEY_FLAG), entity.data.flag(INVISIBLE_FLAG));
    visibility(flags, |slot| mob.equipment.get(slot), viewer)
}
