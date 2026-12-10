use calcite_math::JavaFloat;
use calcite_data::attribute_ids::KNOCKBACK_RESISTANCE;
use calcite_java::mth;

use super::super::state;
use super::sulfur_life::{sulfur, swallowed};
use super::sulfur_swallow::plain_sound;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::DamageSource;

const HORIZONTAL_HIT_ANGLE_SCALE: f32 = 1.6;
const VERTICAL_HIT_ANGLE_SCALE: f32 = 0.5;
const VERTICAL_POSITION_ANGLE_SCALE: f32 = 0.8;
const EFFECT_POWER_SCALE: f32 = 0.25;
const HORIZONTAL_SCALE: f32 = 0.4;
const POWER_LIMIT: f32 = 128.0;
const VERTICAL_LIFT: f64 = 1.2;
const NORMALIZE_EPSILON: f64 = 1.0E-5_f32 as f64;
const HALF: f32 = 0.5;

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn normalize([x, y, z]: [f64; 3]) -> [f64; 3] {
    let length = (x * x + y * y + z * z).sqrt();
    if length < NORMALIZE_EPSILON { [0.0; 3] } else { [x / length, y / length, z / length] }
}

fn rotate([x, y]: [f32; 2], radians: f64) -> [f32; 2] {
    let cosine = mth::cos(radians);
    let sine = mth::sin(radians);
    [x * cosine - y * sine, y * cosine + x * sine]
}

fn clamped_map(value: f64, from_min: f64, from_max: f64, to_min: f64, to_max: f64) -> f64 {
    let factor = (value - from_min) / (from_max - from_min);
    if factor < 0.0 {
        to_min
    } else if factor > 1.0 {
        to_max
    } else {
        to_min + factor * (to_max - to_min)
    }
}

fn horizontal_hit_angle(angle: [f32; 2], eye: [f64; 3], look: [f64; 3], center: [f64; 3]) -> [f32; 2] {
    let to_target = normalize(sub(center, eye));
    let difference = calcite_math::atan2(look[0] * to_target[2] - look[2] * to_target[0], look[0] * to_target[0] + look[2] * to_target[2]) as f32;
    rotate(angle, f64::from(difference * HORIZONTAL_HIT_ANGLE_SCALE))
}

fn vertical_hit_power([horizontal, vertical]: [f32; 2], eye: [f64; 3], look: [f64; 3], center: [f64; 3], height: f32) -> [f32; 2] {
    let half = f64::from(HALF * height);
    let to_top = normalize(sub([center[0], center[1] + half, center[2]], eye));
    let to_bottom = normalize(sub([center[0], center[1] - half, center[2]], eye));
    let factor = clamped_map(look[1], to_top[1], to_bottom[1], -1.0, 1.0) as f32;
    let mut ratio = (factor * VERTICAL_HIT_ANGLE_SCALE).abs();
    if factor < 0.0 {
        ratio = -ratio;
    }
    [horizontal * (1.0 - ratio), vertical * (1.0 + ratio)]
}

fn vertical_position_power(power: [f32; 2], original: [f32; 2], attacker: [f64; 3], target: [f64; 3]) -> [f32; 2] {
    let [x, y, z] = sub(target, attacker);
    let angle = calcite_math::atan2(-y, (x * x + z * z).sqrt()) as f32;
    let rotated = rotate(power, f64::from(-angle * VERTICAL_POSITION_ANGLE_SCALE));
    let ratio = |rotated: f32, original: f32| if original > 0.0 { rotated.abs() / original } else { 0.0 };
    let largest = ratio(rotated[0], original[0]).max(ratio(rotated[1], original[1]));
    if largest > 1.0 { rotated.map(|power| power * (1.0 / largest)) } else { rotated }
}

pub fn knock_back(entity: &mut Entity, source: &DamageSource, (power, xd, zd): (f64, f64, f64), damage: f32, from_effect: bool) -> Option<Option<Effect>> {
    let culprit = source.causing.as_ref()?;
    let aim = culprit.aim?;
    if !swallowed(entity) {
        return None;
    }
    let (original, hit_sound) = sulfur(entity).map(|sulfur| (sulfur.knockback, sulfur.sounds.hit))?;
    let look = normalize(aim.look);
    let area = entity.bounding_box();
    let center = std::array::from_fn(|axis| area.min[axis] + 0.5 * (area.max[axis] - area.min[axis]));
    let angle = horizontal_hit_angle([xd as f32, zd as f32], aim.eye, look, center);
    let transferred = vertical_hit_power(original, aim.eye, look, center, entity.size().height);
    let [mut horizontal, mut vertical] = vertical_position_power(transferred, original, culprit.position, entity.body.position);
    let multiplier = damage.sqrt() * if from_effect { power as f32 * EFFECT_POWER_SCALE } else { 1.0 };
    horizontal *= multiplier;
    vertical *= multiplier;
    let resistance = state(entity)?.living.attributes.value(KNOCKBACK_RESISTANCE);
    horizontal *= (1.0 - resistance) as f32;
    vertical *= (1.0 - resistance) as f32;
    horizontal *= HORIZONTAL_SCALE;
    horizontal = horizontal.java_clamp(-POWER_LIMIT, POWER_LIMIT);
    vertical = vertical.java_clamp(-POWER_LIMIT, POWER_LIMIT);
    let [x, _, z] = normalize([f64::from(angle[0]), 0.0, f64::from(angle[1])]).map(|axis| axis * f64::from(horizontal));
    let [dx, dy, dz] = entity.body.delta;
    entity.body.delta = [dx - x, dy + f64::from(vertical) * VERTICAL_LIFT, dz - z];
    Some(hit_sound.and_then(|sound| plain_sound(entity, sound)))
}
