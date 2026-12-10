use calcite_math::JavaFloat;
use crate::brain::behavior::{Conditions, Task};
use crate::brain::keys::{ATTACK_TARGET, CHARGE_COOLDOWN_TICKS};
use crate::brain::kinds::MemoryKind;
use crate::brain::memory::{EntityRef, MemoryStatus};
use crate::brain::vec::{length_sqr, normalize, scale, subtract};
use crate::brain::view::{BrainBody, BrainMob, Living};
use crate::controls::Controlled;
use crate::goals::look_at_rotation;

const ENTRY: [(MemoryKind, MemoryStatus); 2] =
    [(MemoryKind::ChargeCooldownTicks, MemoryStatus::ValueAbsent), (MemoryKind::AttackTarget, MemoryStatus::ValuePresent)];
const LOOK_SPEED: f32 = 360.0;
const MIN_SPEED_FACTOR: f32 = 0.2;
const MAX_SPEED_FACTOR: f32 = 2.0;
const EFFECT_SPEED_STEP: f32 = 0.25;

pub trait SpeedEffects {
    fn effect_levels(&self) -> (i32, i32);
}

pub trait ChargeView: BrainMob + SpeedEffects {
    fn tame(&self) -> bool;

    fn charge_targets(&mut self) -> Vec<i32>;

    fn set_delta_movement(&mut self, delta: [f64; 3]);

    fn play_charge_sound(&mut self, sound: &'static str);

    fn charge(&mut self, target: i32, knockback: f32);
}

pub struct ChargeAttack {
    time_between_attacks: i32,
    speed: f32,
    knockback_force: f32,
    max_charge_distance: f64,
    max_target_detection_distance: f64,
    sound: &'static str,
    velocity: [f64; 3],
    start_position: [f64; 3],
}

impl ChargeAttack {
    pub fn new(time_between_attacks: i32, (speed, knockback_force): (f32, f32), (max_charge_distance, max_target_detection_distance): (f64, f64), sound: &'static str) -> ChargeAttack {
        ChargeAttack { time_between_attacks, speed, knockback_force, max_charge_distance, max_target_detection_distance, sound, velocity: [0.0; 3], start_position: [0.0; 3] }
    }

    fn target<C: ChargeView>(mob: &C) -> Option<Living> {
        let EntityRef(id) = mob.memories().get_copy(ATTACK_TARGET)?;
        mob.living(id)
    }

    fn knockback<C: ChargeView>(&self, mob: &C) -> f32 {
        let (speed, slowness) = mob.effect_levels();
        let boost = EFFECT_SPEED_STEP * (speed - slowness) as f32;
        let factor = (self.speed * mob.body().movement_speed() as f32).java_clamp(MIN_SPEED_FACTOR, MAX_SPEED_FACTOR) + boost;
        factor * self.knockback_force
    }

    fn finish<C: ChargeView>(&self, mob: &mut C) {
        mob.memories_mut().set(CHARGE_COOLDOWN_TICKS, self.time_between_attacks);
        mob.memories_mut().erase(MemoryKind::AttackTarget);
    }
}

impl<C: ChargeView> Task<C> for ChargeAttack {
    fn entry_condition(&self) -> &Conditions {
        &ENTRY
    }

    fn check_extra_start_conditions(&mut self, mob: &mut C) -> bool {
        mob.memories().has(MemoryKind::AttackTarget)
    }

    fn can_still_use(&mut self, mob: &mut C, _time: i64) -> bool {
        let Some(target) = ChargeAttack::target(mob) else {
            return false;
        };
        if mob.tame() {
            return false;
        }
        let position = BrainBody::position(mob);
        if length_sqr(subtract(position, self.start_position)) >= self.max_charge_distance * self.max_charge_distance {
            return false;
        }
        if length_sqr(subtract(target.glimpse.position, position)) >= self.max_target_detection_distance * self.max_target_detection_distance {
            return false;
        }
        mob.line_of_sight(&target.glimpse) && !mob.memories().has(MemoryKind::ChargeCooldownTicks)
    }

    fn start(&mut self, mob: &mut C, time: i64) {
        let position = BrainBody::position(mob);
        self.start_position = position;
        let target = ChargeAttack::target(mob).map_or(position, |target| target.glimpse.position);
        self.velocity = scale(normalize(subtract(target, position)), f64::from(self.speed));
        if self.can_still_use(mob, time) {
            mob.play_charge_sound(self.sound);
        }
    }

    fn tick(&mut self, mob: &mut C, _time: i64) {
        let Some(target) = ChargeAttack::target(mob) else {
            return;
        };
        let body = mob.parts().0;
        let [y_rot, x_rot] = look_at_rotation(body.position(), body.eye_y(), &target.glimpse, [body.y_rot(), body.x_rot()], LOOK_SPEED);
        body.set_x_rot(x_rot);
        body.set_y_rot(y_rot);
        mob.set_delta_movement(self.velocity);
        let Some(&hit) = mob.charge_targets().first() else {
            return;
        };
        if mob.has_passenger(hit) {
            return;
        }
        let knockback = self.knockback(mob);
        mob.charge(hit, knockback);
        self.finish(mob);
    }

    fn stop(&mut self, mob: &mut C, _time: i64) {
        self.finish(mob);
    }
}
