use calcite_java::mth::{self, wrap_degrees};
use calcite_math::java_clamp;

use crate::controls::Controlled;

const FULL_TURN: f32 = 360.0;
const PARTIAL_TICK: f32 = 0.0;

pub fn degrees_difference(from: f32, to: f32) -> f32 {
    wrap_degrees(to - from)
}

pub fn rotate_towards(from: f32, to: f32, max: f32) -> f32 {
    from + java_clamp(degrees_difference(from, to), -max, max)
}

pub fn rotate_if_necessary(base: f32, target: f32, max: f32) -> f32 {
    target - java_clamp(degrees_difference(base, target), -max, max)
}

pub fn rotlerp(from: f32, to: f32, max: f32) -> f32 {
    let mut difference = wrap_degrees(to - from);
    if difference > max {
        difference = max;
    }
    if difference < -max {
        difference = -max;
    }
    let result = from + difference;
    if result < 0.0 {
        result + FULL_TURN
    } else if result > FULL_TURN {
        result - FULL_TURN
    } else {
        result
    }
}

pub fn view_vector(x_rot: f32, y_rot: f32) -> [f64; 3] {
    let real_x = x_rot * mth::DEG_TO_RAD;
    let real_y = -y_rot * mth::DEG_TO_RAD;
    let (y_cos, y_sin) = (mth::cos(f64::from(real_y)), mth::sin(f64::from(real_y)));
    let (x_cos, x_sin) = (mth::cos(f64::from(real_x)), mth::sin(f64::from(real_x)));
    [f64::from(y_sin * x_cos), f64::from(-x_sin), f64::from(y_cos * x_cos)]
}

pub fn tick_start_view_vector(body: &(impl Controlled + ?Sized)) -> [f64; 3] {
    let [x_rot_o, y_head_rot_o] = body.old_view_rotation();
    let x_rot = x_rot_o + PARTIAL_TICK * (body.x_rot() - x_rot_o);
    let y_rot = y_head_rot_o + PARTIAL_TICK * wrap_degrees(body.y_head_rot() - y_head_rot_o);
    view_vector(x_rot, y_rot)
}

