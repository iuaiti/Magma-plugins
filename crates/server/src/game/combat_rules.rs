use calcite_math::java_clamp;
use calcite_random::RandomSource;

use super::play::body::Body;
use calcite_items::ItemStack;

const ARROW_DECAY_TICKS: i32 = 20;
const ARROW_DECAY_CAP: i32 = 30;
const BASE_TOUGHNESS: f32 = 2.0;
const TOUGHNESS_DIVIDER: f32 = 4.0;
const MIN_ARMOR_RATIO: f32 = 0.2;
const MAX_ARMOR: f32 = 20.0;
const ARMOR_DIVIDER: f32 = 25.0;
const TINY_KNOCKBACK: f64 = 1.0e-5_f32 as f64;
const RANDOM_KNOCKBACK: f64 = 0.01;
const MAX_LIFT: f64 = 0.4;

pub const ARMOR_EFFECTIVENESS: &str = "minecraft:armor_effectiveness";

pub fn damage_after_armor(damage: f32, (armor, toughness): (f32, f32), (weapon, effectiveness): (Option<&ItemStack>, impl FnOnce(&[(u32, i32)], f32) -> f32)) -> f32 {
    let toughness = BASE_TOUGHNESS + toughness / TOUGHNESS_DIVIDER;
    let real = java_clamp(armor - damage / toughness, armor * MIN_ARMOR_RATIO, MAX_ARMOR);
    let fraction = real / ARMOR_DIVIDER;
    let fraction = weapon.map_or(fraction, |weapon| java_clamp(effectiveness(&weapon.enchantments(), fraction), 0.0, 1.0));
    damage * (1.0 - fraction)
}

pub fn knockback(body: &mut Body, random: &mut impl RandomSource, resistance: f64, power: f64, mut xd: f64, mut zd: f64) {
    let power = power * (1.0 - resistance);
    if power <= 0.0 {
        return;
    }
    body.needs_sync = true;
    while xd * xd + zd * zd < TINY_KNOCKBACK {
        xd = (random.next_double() - random.next_double()) * RANDOM_KNOCKBACK;
        zd = (random.next_double() - random.next_double()) * RANDOM_KNOCKBACK;
    }
    let length = (xd * xd + zd * zd).sqrt();
    let (push_x, push_z) = if length < TINY_KNOCKBACK {
        (0.0, 0.0)
    } else {
        (xd / length * power, zd / length * power)
    };
    let [dx, dy, dz] = body.delta;
    let y = if body.on_ground { MAX_LIFT.min(dy / 2.0 + power) } else { dy };
    body.delta = [dx / 2.0 - push_x, y, dz / 2.0 - push_z];
}

pub fn decay_stuck_arrows(count: i32, remove_arrow_time: i32) -> (i32, i32) {
    if count <= 0 {
        return (count, remove_arrow_time);
    }
    let mut time = if remove_arrow_time <= 0 { ARROW_DECAY_TICKS * (ARROW_DECAY_CAP - count) } else { remove_arrow_time };
    time -= 1;
    (if time <= 0 { count - 1 } else { count }, time)
}

