use calcite_math::JavaFloat;
use calcite_random::RandomSource;

use crate::goals::ranged::RangedAttackMob;
use calcite_java::mth::{atan2, rad_to_deg, wrap_degrees};

use crate::controls::{Controlled, RIGHT_ANGLE};
use crate::flags::{Flag, Flags};
use crate::hands::{Hand, ItemHands};
use crate::mob::Glimpse;
use crate::selector::Goal;

const SEE_TIME_TO_STOP: i32 = 20;
const STRAFE_SWITCH_TIME: i32 = 20;
const STRAFE_SWITCH_CHANCE: f64 = 0.3;
const FAR_SHARE: f32 = 0.75;
const NEAR_SHARE: f32 = 0.25;
const STRAFE_SPEED: f32 = 0.5;
const LOOK_SPEED: f32 = 30.0;
const LOST_SIGHT_LIMIT: i32 = -60;
const FULL_DRAW: i32 = 20;

pub trait ArcherView: RangedAttackMob + ItemHands {
    fn holding_bow(&self) -> bool;

    fn bow_hand(&self) -> Hand;

    fn bow_interval(&self) -> i32;

    fn vehicle_look_at(&mut self, target: &Glimpse);
}

pub fn power_for_time(ticks: i32) -> f32 {
    let draw = ticks as f32 / FULL_DRAW as f32;
    ((draw * draw + draw * 2.0) / 3.0).min(1.0)
}

fn mob_rotlerp(from: f32, to: f32, max: f32) -> f32 {
    from + wrap_degrees(to - from).java_clamp(-max, max)
}

pub fn look_at_rotation(from: [f64; 3], eye_y: f64, target: &Glimpse, [y_rot, x_rot]: [f32; 2], max: f32) -> [f32; 2] {
    let xd = target.position[0] - from[0];
    let zd = target.position[2] - from[2];
    let yd = target.eye_y - eye_y;
    let sd = (xd * xd + zd * zd).sqrt();
    let y_rot_d = rad_to_deg(atan2(zd, xd)) as f32 - RIGHT_ANGLE;
    let x_rot_d = (-rad_to_deg(atan2(yd, sd))) as f32;
    [mob_rotlerp(y_rot, y_rot_d, max), mob_rotlerp(x_rot, x_rot_d, max)]
}

pub struct RangedBowAttackGoal {
    speed_modifier: f64,
    attack_radius_sqr: f32,
    attack_time: i32,
    see_time: i32,
    strafing_clockwise: bool,
    strafing_backwards: bool,
    strafing_time: i32,
}

impl RangedBowAttackGoal {
    pub fn new(speed_modifier: f64, attack_radius: f32) -> RangedBowAttackGoal {
        RangedBowAttackGoal {
            speed_modifier,
            attack_radius_sqr: attack_radius * attack_radius,
            attack_time: -1,
            see_time: 0,
            strafing_clockwise: false,
            strafing_backwards: false,
            strafing_time: -1,
        }
    }

    fn update_sight(&mut self, sees: bool) {
        if sees != (self.see_time > 0) {
            self.see_time = 0;
        }
        self.see_time += if sees { 1 } else { -1 };
    }

    fn approach<C: ArcherView>(&mut self, mob: &mut C, target: &Glimpse, distance: f64) {
        if distance <= f64::from(self.attack_radius_sqr) && self.see_time >= SEE_TIME_TO_STOP {
            mob.stop_navigation();
            self.strafing_time += 1;
        } else {
            mob.move_to_entity(target.id, self.speed_modifier);
            self.strafing_time = -1;
        }
        if self.strafing_time >= STRAFE_SWITCH_TIME {
            if f64::from(mob.random().next_float()) < STRAFE_SWITCH_CHANCE {
                self.strafing_clockwise = !self.strafing_clockwise;
            }
            if f64::from(mob.random().next_float()) < STRAFE_SWITCH_CHANCE {
                self.strafing_backwards = !self.strafing_backwards;
            }
            self.strafing_time = 0;
        }
    }

    fn aim<C: ArcherView>(&mut self, mob: &mut C, target: &Glimpse, distance: f64) {
        if self.strafing_time <= -1 {
            mob.controls().look.set_look_at_with([target.position[0], target.eye_y, target.position[2]], LOOK_SPEED, LOOK_SPEED);
            return;
        }
        if distance > f64::from(self.attack_radius_sqr * FAR_SHARE) {
            self.strafing_backwards = false;
        } else if distance < f64::from(self.attack_radius_sqr * NEAR_SHARE) {
            self.strafing_backwards = true;
        }
        let forwards = if self.strafing_backwards { -STRAFE_SPEED } else { STRAFE_SPEED };
        let right = if self.strafing_clockwise { STRAFE_SPEED } else { -STRAFE_SPEED };
        mob.controls().movement.strafe(forwards, right);
        mob.vehicle_look_at(target);
        let body = mob.body();
        let [y_rot, x_rot] = look_at_rotation(body.position(), body.eye_y(), target, [body.y_rot(), body.x_rot()], LOOK_SPEED);
        let (body, _) = mob.parts();
        body.set_x_rot(x_rot);
        body.set_y_rot(y_rot);
    }

    fn shoot<C: ArcherView>(&mut self, mob: &mut C, target: &Glimpse, sees: bool) {
        if mob.using_item() {
            if !sees && self.see_time < LOST_SIGHT_LIMIT {
                mob.stop_using_item();
            } else if sees {
                let pull = mob.ticks_using_item();
                if pull >= FULL_DRAW {
                    mob.stop_using_item();
                    mob.perform_ranged_attack(target.id, power_for_time(pull));
                    self.attack_time = mob.bow_interval();
                }
            }
            return;
        }
        self.attack_time -= 1;
        if self.attack_time <= 0 && self.see_time >= LOST_SIGHT_LIMIT {
            let hand = mob.bow_hand();
            mob.start_using_item(hand);
        }
    }
}

impl<C: ArcherView> Goal<C> for RangedBowAttackGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Move, Flag::Look])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        mob.target().is_some() && mob.holding_bow()
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        (self.can_use(mob) || !mob.navigation_done()) && mob.holding_bow()
    }

    fn start(&mut self, mob: &mut C) {
        mob.set_aggressive(true);
    }

    fn stop(&mut self, mob: &mut C) {
        mob.set_aggressive(false);
        self.see_time = 0;
        self.attack_time = -1;
        mob.stop_using_item();
    }

    fn requires_update_every_tick(&self) -> bool {
        true
    }

    fn tick(&mut self, mob: &mut C) {
        let Some(target) = mob.target().and_then(|id| mob.glimpse(id)) else {
            return;
        };
        let distance = mob.distance_to_sqr(target.position);
        let sees = mob.has_line_of_sight(&target);
        self.update_sight(sees);
        self.approach(mob, &target, distance);
        self.aim(mob, &target, distance);
        self.shoot(mob, &target, sees);
    }

    fn weapon_goal(&self) -> bool {
        true
    }
}
