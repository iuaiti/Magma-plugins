use calcite_data::attribute_ids::MOVEMENT_SPEED;

use crate::game::play::attributes::Attributes;

pub const TICKS_TO_FREEZE: i32 = 140;
pub const EFFECT_FREEZE_TICKS: i32 = 1;
const THAW_PER_TICK: i32 = 2;
const DAMAGE_PERIOD: i64 = 40;
const DAMAGE: f32 = 1.0;
const EFFECT_DAMAGE: f32 = 1.5;
const POWDER_SNOW_SLOWDOWN: &str = "minecraft:powder_snow";
const SLOW_AMOUNT: f32 = -0.05;
const ADD_VALUE: u8 = 0;

pub struct Chill {
    pub in_powder_snow: bool,
    pub freezing_effect: bool,
}

pub fn frozen_for(frozen: i32, ticks: i32) -> i32 {
    TICKS_TO_FREEZE.min(frozen + ticks)
}

pub fn thawed(frozen: i32, chill: &Chill, can_freeze: impl FnOnce() -> bool) -> i32 {
    if (chill.in_powder_snow || chill.freezing_effect) && can_freeze() {
        frozen
    } else {
        (frozen - THAW_PER_TICK).max(0)
    }
}

pub fn update_slowdown(attributes: &mut Attributes, frozen: i32) {
    if !attributes.ensure(MOVEMENT_SPEED) {
        return;
    }
    if frozen > 0 {
        let percent = frozen.min(TICKS_TO_FREEZE) as f32 / TICKS_TO_FREEZE as f32;
        attributes.replace_modifier(MOVEMENT_SPEED, POWDER_SNOW_SLOWDOWN, f64::from(SLOW_AMOUNT * percent), ADD_VALUE);
    } else {
        attributes.remove_modifier(MOVEMENT_SPEED, POWDER_SNOW_SLOWDOWN);
    }
}

pub fn damage(tick_count: i64, frozen: i32, chill: &Chill, can_freeze: impl FnOnce() -> bool) -> Option<f32> {
    let due = tick_count % DAMAGE_PERIOD == 0 && frozen >= TICKS_TO_FREEZE && can_freeze();
    due.then_some(if chill.freezing_effect { EFFECT_DAMAGE } else { DAMAGE })
}
