use calcite_data::damage_type_ids::FREEZE;
use calcite_data::effect_ids::FREEZING;
use calcite_protocol::play::EntityValue;

use super::hurt::{Place as HurtPlace, hurt};
use super::mob_mut;
use crate::game::entities::data::TICKS_FROZEN;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::freezing::{Chill, damage, thawed, update_slowdown};
use crate::game::play::DamageSource;

pub fn tick_freezing(entity: &mut Entity, place: &HurtPlace, effects: &mut Vec<Effect>) {
    let freezing_effect = mob_mut(&mut entity.behavior).living.effects.has(FREEZING);
    let chill = Chill { in_powder_snow: entity.in_powder_snow, freezing_effect };
    let before = entity.data.int(TICKS_FROZEN);
    let frozen = thawed(before, &chill, || entity.can_freeze());
    if frozen != before {
        entity.data.set(TICKS_FROZEN, EntityValue::Int(frozen));
    }
    update_slowdown(&mut mob_mut(&mut entity.behavior).living.attributes, frozen);
    if let Some(amount) = damage(i64::from(entity.tick_count), frozen, &chill, || entity.can_freeze()) {
        hurt(entity, &DamageSource::of(FREEZE.get()), amount, place, effects);
    }
}
