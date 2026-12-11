use calcite_world::{SavedPlayer, SavedWardenTracker};

use super::sleeping::SLEEP_LONG_ENOUGH;
use super::entity_data::{EntityData, MAX_AIR};

const THAW_PER_TICK: i32 = 2;
const SLEEP_WAKE_TICKS: i32 = 110;
const WARNING_DECAY_TICKS: i32 = 12000;
const MAX_WARNING_LEVEL: i32 = 4;

pub struct Timers {
    pub age: u32,
    pub fire: i32,
    has_visual_fire: bool,
    pub portal_cooldown: i32,
    pub invulnerable_time: i32,
    pub hurt_time: i32,
    pub impulse_grace: i32,
    pub sleep_timer: i32,
    pub warden: SavedWardenTracker,
    pub take_xp_delay: i32,
    pub in_powder_snow: bool,
    pub was_in_powder_snow: bool,
    pub fall_fly_ticks: i32,
    pub shoulder_sat_at: i64,
    remove_arrow_time: i32,
    remove_stinger_time: i32,
}

impl Timers {
    pub fn load(saved: Option<&SavedPlayer>, data: &mut EntityData) -> Timers {
        if let Some(saved) = saved {
            data.set_air(saved.air.unwrap_or(MAX_AIR));
            data.set_ticks_frozen(saved.ticks_frozen.unwrap_or(0));
            data.set_fall_flying(saved.fall_flying.unwrap_or(false));
        }
        Timers {
            age: 0,
            fire: saved.map_or(0, |saved| saved.fire.map_or(0, i32::from)),
            has_visual_fire: saved.is_some_and(|saved| saved.kept.boolean("HasVisualFire") == Some(true)),
            portal_cooldown: saved.and_then(|saved| saved.portal_cooldown).unwrap_or(0),
            invulnerable_time: saved.and_then(|saved| saved.invulnerable_time).unwrap_or(0),
            hurt_time: saved.and_then(|saved| saved.hurt_time).map_or(0, i32::from),
            impulse_grace: saved.and_then(|saved| saved.impulse_grace).unwrap_or(0),
            sleep_timer: saved.and_then(|saved| saved.sleep_timer).map_or(0, i32::from),
            warden: saved.and_then(|saved| saved.warden).unwrap_or_default(),
            take_xp_delay: 0,
            in_powder_snow: false,
            was_in_powder_snow: false,
            fall_fly_ticks: 0,
            shoulder_sat_at: 0,
            remove_arrow_time: 0,
            remove_stinger_time: 0,
        }
    }

    pub fn decay_stingers(&mut self, data: &mut EntityData) {
        let count = data.stinger_count();
        let (left, time) = crate::game::combat_rules::decay_stuck_arrows(count, self.remove_stinger_time);
        self.remove_stinger_time = time;
        if left != count {
            data.set_stinger_count(left);
        }
    }

    pub fn decay_arrows(&mut self, data: &mut EntityData) {
        let count = data.arrow_count();
        let (left, time) = crate::game::combat_rules::decay_stuck_arrows(count, self.remove_arrow_time);
        self.remove_arrow_time = time;
        if left != count {
            data.set_arrow_count(left);
        }
    }

    pub fn tick_common(&mut self) {
        if self.invulnerable_time > 0 {
            self.invulnerable_time -= 1;
        }
        self.age = self.age.wrapping_add(1);
    }

    pub fn tick_warden_tracker(&mut self) {
        let warden = &mut self.warden;
        if warden.ticks_since_last_warning >= WARNING_DECAY_TICKS {
            warden.warning_level = (warden.warning_level - 1).clamp(0, MAX_WARNING_LEVEL);
            warden.ticks_since_last_warning = 0;
        } else {
            warden.ticks_since_last_warning += 1;
        }
        if warden.cooldown_ticks > 0 {
            warden.cooldown_ticks -= 1;
        }
    }

    pub fn tick_sleep(&mut self, sleeping: bool) {
        if sleeping {
            self.sleep_timer = (self.sleep_timer + 1).min(SLEEP_LONG_ENOUGH);
        } else if self.sleep_timer > 0 {
            self.sleep_timer += 1;
            if self.sleep_timer >= SLEEP_WAKE_TICKS {
                self.sleep_timer = 0;
            }
        }
    }

    pub fn tick_base(&mut self, data: &mut EntityData) {
        self.was_in_powder_snow = std::mem::take(&mut self.in_powder_snow);
        if self.fire > 0 {
            self.fire -= 1;
        }
        data.set_on_fire(self.fire > 0 || self.has_visual_fire);
        if self.hurt_time > 0 {
            self.hurt_time -= 1;
        }
    }

    pub fn thaw(&mut self, data: &mut EntityData) {
        data.set_ticks_frozen((data.ticks_frozen() - THAW_PER_TICK).max(0));
    }

    pub fn tick_impulse_grace(&mut self) {
        if self.impulse_grace > 0 {
            self.impulse_grace -= 1;
        }
    }

    pub fn has_visual_fire(&self) -> bool {
        self.has_visual_fire
    }

    pub fn set_visual_fire(&mut self, value: bool) {
        self.has_visual_fire = value;
    }
}
