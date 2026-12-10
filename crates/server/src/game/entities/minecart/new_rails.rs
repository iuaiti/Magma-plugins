use calcite_math::JavaFloat;
use calcite_data::BlockState;

use super::track::exits;
use super::vector::{Vec3, add, bottom_center, degrees_of, distance, distance_squared, dot, horizontal, horizontal_distance, length, length_squared, normalize, of_ints, scale, sub};
use super::{state, state_mut};
use crate::game::entities::entity::Entity;
use crate::world::rails::{RailShape, is_rail};

const ON_RAIL_Y_OFFSET: f64 = 0.1;
const EPSILON: f32 = 1.0e-5;
const MAX_X_ROT: f32 = 45.0;
const FLIP_LOW: f64 = 175.0;
const FLIP_HIGH: f64 = 185.0;
const HALF_TURN: f32 = 180.0;
const FULL_TURN: f32 = 360.0;
const V_SHAPE_SPEED: f64 = 0.005;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinecartStep {
    pub position: Vec3,
    pub movement: Vec3,
    pub y_rot: f32,
    pub x_rot: f32,
    pub weight: f32,
}

fn flipped(entity: &Entity) -> bool {
    state(entity).is_some_and(|cart| cart.flipped)
}

fn flip_turn(entity: &Entity) -> f32 {
    if flipped(entity) { HALF_TURN } else { 0.0 }
}

pub fn record_step(entity: &mut Entity, weight: f32) {
    let step = MinecartStep { position: entity.body.position, movement: entity.body.delta, y_rot: entity.body.rotation[0], x_rot: entity.body.rotation[1], weight };
    if let Some(cart) = state_mut(entity) {
        cart.lerp_steps.push(step);
    }
}

fn half_exits(shape: RailShape) -> (Vec3, Vec3) {
    let (exit0, exit1) = exits(shape);
    (scale(of_ints(exit0), 0.5), scale(of_ints(exit1), 0.5))
}

pub fn adjust_to_rails(entity: &mut Entity, pos: [i32; 3], rail: BlockState, instant: bool) {
    if !is_rail(rail) {
        return;
    }
    let shape = RailShape::of(rail);
    let (exit0, exit1) = half_exits(shape);
    let (mut out_direction, mut in_direction) = (horizontal(exit0), horizontal(exit1));
    let delta = entity.body.delta;
    if length(delta) > f64::from(EPSILON) && dot(delta, out_direction) < dot(delta, in_direction) || is_descending(in_direction, shape) {
        std::mem::swap(&mut out_direction, &mut in_direction);
    }
    let mut y_rot = HALF_TURN - degrees_of(out_direction[2], out_direction[0]) + flip_turn(entity);
    let previous = entity.body.position;
    let target = if exit0[0] != exit1[0] && exit0[2] != exit1[2] {
        let along = sub(exit1, exit0);
        let from_start = sub(sub(previous, bottom_center(pos)), exit0);
        let travel = scale(along, dot(along, from_start) / dot(along, along));
        y_rot = HALF_TURN - degrees_of(travel[2], travel[0]) + flip_turn(entity);
        add(add(bottom_center(pos), exit0), travel)
    } else {
        let gap = sub(exit0, exit1);
        let center = |axis: usize| f64::from(pos[axis]) + 0.5;
        [if gap[2] != 0.0 { center(0) } else { previous[0] }, f64::from(pos[1]), if gap[0] != 0.0 { center(2) } else { previous[2] }]
    };
    entity.body.set_position(add(previous, sub(target, previous)));
    let mut x_rot = 0.0;
    if exit0[1] != exit1[1] {
        let rise = distance(add(bottom_center(pos), in_direction), entity.body.position);
        entity.body.set_position(add(entity.body.position, [0.0, rise + ON_RAIL_Y_OFFSET, 0.0]));
        x_rot = if flipped(entity) { MAX_X_ROT } else { -MAX_X_ROT };
    } else {
        entity.body.set_position(add(entity.body.position, [0.0, ON_RAIL_Y_OFFSET, 0.0]));
    }
    set_rotation(entity, y_rot, x_rot);
    let adjusted = distance(previous, entity.body.position);
    if adjusted > 0.0 {
        record_step(entity, if instant { 0.0 } else { adjusted as f32 });
    }
}

pub fn set_rotation(entity: &mut Entity, mut y_rot: f32, mut x_rot: f32) {
    let difference = f64::from((y_rot - entity.body.rotation[0]).abs());
    if (FLIP_LOW..=FLIP_HIGH).contains(&difference) {
        if let Some(cart) = state_mut(entity) {
            cart.flipped = !cart.flipped;
        }
        y_rot -= HALF_TURN;
        x_rot *= -1.0;
    }
    let x_rot = x_rot.java_clamp(-MAX_X_ROT, MAX_X_ROT) % FULL_TURN;
    let y_rot = y_rot % FULL_TURN;
    if x_rot.is_finite() {
        entity.body.rotation[1] = x_rot;
    }
    if y_rot.is_finite() {
        entity.body.rotation[0] = y_rot;
    }
}

pub fn is_descending(movement: Vec3, shape: RailShape) -> bool {
    match shape {
        RailShape::AscendingEast => movement[0] < 0.0,
        RailShape::AscendingWest => movement[0] > 0.0,
        RailShape::AscendingNorth => movement[2] > 0.0,
        RailShape::AscendingSouth => movement[2] < 0.0,
        _ => false,
    }
}

pub struct Stepped {
    pub out: Vec3,
    pub in_hill: bool,
    pub target: Vec3,
    pub movement: Vec3,
    pub left: f64,
}

pub fn plan_step(entity: &Entity, pos: [i32; 3], shape: RailShape, movement_left: f64) -> Option<Stepped> {
    let old = entity.body.position;
    let (exit0, exit1) = half_exits(shape);
    let movement = horizontal(entity.body.delta);
    if length(movement) < f64::from(EPSILON) {
        return None;
    }
    let in_hill = exit0[1] != exit1[1];
    let in_direction = horizontal(exit1);
    let mut out_direction = horizontal(exit0);
    if dot(movement, out_direction) < dot(movement, in_direction) {
        out_direction = in_direction;
    }
    let mut out = add(add(add(bottom_center(pos), out_direction), [0.0, ON_RAIL_Y_OFFSET, 0.0]), scale(normalize(out_direction), f64::from(EPSILON)));
    if in_hill && !is_descending(movement, shape) {
        out = add(out, [0.0, 1.0, 0.0]);
    }
    let towards = normalize(sub(out, old));
    let movement = scale(towards, length(movement) / horizontal_distance(towards));
    let reach = movement_left * f64::from(if in_hill { std::f32::consts::SQRT_2 } else { 1.0 });
    let target = add(old, scale(normalize(movement), reach));
    if distance_squared(old, out) <= distance_squared(old, target) {
        Some(Stepped { out, in_hill, target: out, movement, left: horizontal_distance(sub(out, target)) })
    } else {
        Some(Stepped { out, in_hill, target, movement, left: 0.0 })
    }
}

pub fn settle_hill(entity: &mut Entity, shape: RailShape, out: Vec3, movement: Vec3, new_rail: Option<RailShape>) -> bool {
    if let Some(new_shape) = new_rail
        && rests_at_v_shape(entity, shape, new_shape)
    {
        entity.body.delta = [0.0; 3];
        return true;
    }
    let away = distance(horizontal(out), horizontal(entity.body.position));
    let projected = out[1] + if is_descending(movement, shape) { away } else { -away };
    let [x, y, z] = entity.body.position;
    if y < projected {
        entity.body.set_position([x, projected, z]);
    }
    false
}

fn rests_at_v_shape(entity: &Entity, current: RailShape, new: RailShape) -> bool {
    let delta = entity.body.delta;
    length_squared(delta) < V_SHAPE_SPEED && new.is_slope() && is_descending(delta, current) && !is_descending(delta, new)
}

pub fn stalled(old: Vec3, now: Vec3, target: Vec3) -> bool {
    distance(now, old) < f64::from(EPSILON) && distance(target, old) > f64::from(EPSILON)
}
