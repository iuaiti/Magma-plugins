use calcite_math::JavaFloat;
use calcite_java::mth::floor;

use crate::combat::CombatView;
use crate::flags::{Flag, Flags};
use crate::selector::Goal;

const SEE_TIME_TO_STOP: i32 = 5;
const LOOK_SPEED: f32 = 30.0;
const MIN_POWER: f32 = 0.1;
const MAX_POWER: f32 = 1.0;

pub trait RangedAttackMob: CombatView {
    fn perform_ranged_attack(&mut self, target: i32, power: f32);
}

pub struct RangedAttackGoal {
    target: Option<i32>,
    attack_time: i32,
    speed_modifier: f64,
    see_time: i32,
    attack_interval_min: i32,
    attack_interval_max: i32,
    attack_radius: f32,
    attack_radius_sqr: f32,
    stop_when_in_range: bool,
}

impl RangedAttackGoal {
    pub fn new(speed_modifier: f64, attack_interval: i32, attack_radius: f32) -> RangedAttackGoal {
        RangedAttackGoal::between(speed_modifier, attack_interval, attack_interval, attack_radius)
    }

    pub fn between(speed_modifier: f64, attack_interval_min: i32, attack_interval_max: i32, attack_radius: f32) -> RangedAttackGoal {
        RangedAttackGoal {
            target: None,
            attack_time: -1,
            speed_modifier,
            see_time: 0,
            attack_interval_min,
            attack_interval_max,
            attack_radius,
            attack_radius_sqr: attack_radius * attack_radius,
            stop_when_in_range: true,
        }
    }

    pub(crate) fn walking_in_range(self) -> RangedAttackGoal {
        RangedAttackGoal { stop_when_in_range: false, ..self }
    }

    pub(crate) fn set_intervals(&mut self, [min, max]: [i32; 2]) {
        self.attack_interval_min = min;
        self.attack_interval_max = max;
    }

    pub(crate) fn target_alive<C: RangedAttackMob>(&self, mob: &C) -> bool {
        self.target.and_then(|id| mob.combatant(id)).is_some_and(|target| target.glimpse.alive)
    }

    fn update_sight(&mut self, sees: bool) {
        self.see_time = if sees { self.see_time + 1 } else { 0 };
    }

    fn first_attack_time(&self, distance: f64) -> i32 {
        let delta = distance.sqrt() / f64::from(self.attack_radius);
        let min = f64::from(self.attack_interval_min);
        floor(min + delta * (f64::from(self.attack_interval_max) - min))
    }

    fn attack<C: RangedAttackMob>(&mut self, mob: &mut C, target: i32, distance: f64) {
        let dist = distance.sqrt() as f32 / self.attack_radius;
        mob.perform_ranged_attack(target, dist.java_clamp(MIN_POWER, MAX_POWER));
        let spread = (self.attack_interval_max - self.attack_interval_min) as f32;
        self.attack_time = floor(f64::from(dist * spread + self.attack_interval_min as f32));
    }
}

impl<C: RangedAttackMob> Goal<C> for RangedAttackGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Move, Flag::Look])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        let best = mob.target().filter(|&id| mob.combatant(id).is_some_and(|target| target.glimpse.alive));
        if best.is_some() {
            self.target = best;
        }
        best.is_some()
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        self.can_use(mob) || self.target_alive(mob) && !mob.navigation_done()
    }

    fn stop(&mut self, _mob: &mut C) {
        self.target = None;
        self.see_time = 0;
        self.attack_time = -1;
    }

    fn requires_update_every_tick(&self) -> bool {
        true
    }

    fn tick(&mut self, mob: &mut C) {
        let Some(target) = self.target.and_then(|id| mob.glimpse(id)) else {
            return;
        };
        let distance = mob.distance_to_sqr(target.position);
        let sees = mob.has_line_of_sight(&target);
        self.update_sight(sees);
        if distance <= f64::from(self.attack_radius_sqr) && self.see_time >= SEE_TIME_TO_STOP && self.stop_when_in_range {
            mob.stop_navigation();
        } else {
            mob.move_to_entity(target.id, self.speed_modifier);
        }
        mob.controls().look.set_look_at_with([target.position[0], target.eye_y, target.position[2]], LOOK_SPEED, LOOK_SPEED);
        self.attack_time -= 1;
        if self.attack_time == 0 {
            if sees {
                self.attack(mob, target.id, distance);
            }
        } else if self.attack_time < 0 {
            self.attack_time = self.first_attack_time(distance);
        }
    }
}
