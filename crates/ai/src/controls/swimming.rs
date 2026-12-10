use calcite_java::mth::{self, DEG_TO_RAD, wrap_degrees};

use super::movement::{MAX_TURN, MIN_SPEED_SQR, SmoothSwimming, x_rot_towards, y_rot_towards};
use super::{Controlled, MoveControl, Operation};
use crate::rotation::{rotate_towards, rotlerp};
use calcite_math::java_clamp;

const NEAR: f64 = 1.0e-5f32 as f64;
const BUOYANCY: [f64; 3] = [0.0, 0.005, 0.0];
const PITCH_TURN: f32 = 5.0;
const FULL_SPEED_TURN_THRESHOLD: f32 = 10.0;
const STOP_TURN_RANGE: f32 = 50.0;
const FISH_ACCELERATION: f32 = 0.125;
const FISH_CLIMB: f64 = 0.1;

impl MoveControl {
    pub(super) fn tick_smooth_swimming(&mut self, mob: &mut (impl Controlled + ?Sized), swimming: &SmoothSwimming, navigating: bool) {
        if swimming.apply_gravity && mob.in_water() {
            mob.push(BUOYANCY);
        }
        if self.operation != Operation::MoveTo || !navigating {
            mob.set_speed(0.0);
            mob.set_xxa(0.0);
            mob.set_yya(0.0);
            mob.set_zza(0.0);
            return;
        }
        let [x, y, z] = mob.position();
        let (xd, yd, zd) = (self.wanted[0] - x, self.wanted[1] - y, self.wanted[2] - z);
        if xd * xd + yd * yd + zd * zd < MIN_SPEED_SQR {
            mob.set_zza(0.0);
            return;
        }
        let y_rot_d = y_rot_towards(xd, zd);
        mob.set_y_rot(rotlerp(mob.y_rot(), y_rot_d, swimming.max_turn_y as f32));
        mob.set_y_body_rot(mob.y_rot());
        mob.set_y_head_rot(mob.y_rot());
        let speed = (self.speed_modifier * mob.movement_speed()) as f32;
        if mob.in_water() {
            swim_towards(mob, [speed, swimming.in_water_speed_modifier], (yd, (xd * xd + zd * zd).sqrt()), swimming.max_turn_x as f32);
        } else {
            let left_to_turn = wrap_degrees(mob.y_rot() - y_rot_d).abs();
            mob.set_speed(speed * swimming.outside_water_speed_modifier * turning_speed_factor(left_to_turn));
        }
    }

    pub(super) fn tick_fish(&mut self, mob: &mut (impl Controlled + ?Sized), navigating: bool) {
        if mob.eye_in_water() {
            mob.push(BUOYANCY);
        }
        if self.operation != Operation::MoveTo || !navigating {
            mob.set_speed(0.0);
            return;
        }
        let target_speed = (self.speed_modifier * mob.movement_speed()) as f32;
        let current = mob.speed();
        mob.set_speed(current + FISH_ACCELERATION * (target_speed - current));
        let [x, y, z] = mob.position();
        let (xd, yd, zd) = (self.wanted[0] - x, self.wanted[1] - y, self.wanted[2] - z);
        if yd != 0.0 {
            let dd = (xd * xd + yd * yd + zd * zd).sqrt();
            mob.push([0.0, f64::from(mob.speed()) * (yd / dd) * FISH_CLIMB, 0.0]);
        }
        if xd != 0.0 || zd != 0.0 {
            mob.set_y_rot(rotlerp(mob.y_rot(), y_rot_towards(xd, zd), MAX_TURN));
            mob.set_y_body_rot(mob.y_rot());
        }
    }
}

fn swim_towards(mob: &mut (impl Controlled + ?Sized), [speed, modifier]: [f32; 2], (yd, sd): (f64, f64), max_turn_x: f32) {
    mob.set_speed(speed * modifier);
    if yd.abs() > NEAR || sd.abs() > NEAR {
        let x_rot_d = java_clamp(wrap_degrees(x_rot_towards(yd, sd)), -max_turn_x, max_turn_x);
        mob.set_x_rot(rotate_towards(mob.x_rot(), x_rot_d, PITCH_TURN));
    }
    let pitch = f64::from(mob.x_rot() * DEG_TO_RAD);
    let (cos, sin) = (mth::cos(pitch), mth::sin(pitch));
    mob.set_zza(cos * speed);
    mob.set_yya(-sin * speed);
}

fn turning_speed_factor(left_to_turn: f32) -> f32 {
    1.0 - java_clamp((left_to_turn - FULL_SPEED_TURN_THRESHOLD) / STOP_TURN_RANGE, 0.0, 1.0)
}
