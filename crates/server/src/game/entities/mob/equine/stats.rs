use calcite_data::attribute_ids::{JUMP_STRENGTH, MAX_HEALTH, MOVEMENT_SPEED};
use calcite_math::java_clamp;
use calcite_random::RandomSource;

const BASE_HEALTH: f32 = 15.0;
const HEALTH_BOUNDS: [i32; 2] = [8, 9];
const BASE_SPEED: f32 = 0.45;
const SPEED_STEP: f64 = 0.3;
const SPEED_SCALE: f64 = 0.25;
const BASE_JUMP: f32 = 0.4;
const JUMP_STEP: f64 = 0.2;
const MARGIN: f64 = 0.15;
const QUALITY_DRAWS: f64 = 3.0;
const QUALITY_CENTER: f64 = 0.5;

const ZOMBIE_BASE_JUMP: f64 = 0.5;
const ZOMBIE_JUMP_STEP: f64 = 0.066_666_666_666_666_67;
const ZOMBIE_BASE_SPEED: f64 = 9.0;
const ZOMBIE_SPEED_STEP: f64 = 1.0;
const ZOMBIE_SPEED_FACTOR: f32 = 42.16;

pub const OFFSPRING_STATS: [usize; 3] = [MAX_HEALTH, JUMP_STRENGTH, MOVEMENT_SPEED];

pub fn max_health(mut bounded: impl FnMut(i32) -> i32) -> f32 {
    let first = bounded(HEALTH_BOUNDS[0]);
    BASE_HEALTH + first as f32 + bounded(HEALTH_BOUNDS[1]) as f32
}

pub fn speed(mut chance: impl FnMut() -> f64) -> f64 {
    let base = f64::from(BASE_SPEED) + chance() * SPEED_STEP;
    let base = base + chance() * SPEED_STEP;
    (base + chance() * SPEED_STEP) * SPEED_SCALE
}

pub fn jump_strength(mut chance: impl FnMut() -> f64) -> f64 {
    let base = f64::from(BASE_JUMP) + chance() * JUMP_STEP;
    let base = base + chance() * JUMP_STEP;
    base + chance() * JUMP_STEP
}

pub fn zombie_jump_strength(mut chance: impl FnMut() -> f64) -> f64 {
    let base = ZOMBIE_BASE_JUMP + chance() * ZOMBIE_JUMP_STEP;
    let base = base + chance() * ZOMBIE_JUMP_STEP;
    base + chance() * ZOMBIE_JUMP_STEP
}

pub fn zombie_speed(mut chance: impl FnMut() -> f64) -> f64 {
    let base = ZOMBIE_BASE_SPEED + chance() * ZOMBIE_SPEED_STEP;
    let base = base + chance() * ZOMBIE_SPEED_STEP;
    (base + chance() * ZOMBIE_SPEED_STEP) / f64::from(ZOMBIE_SPEED_FACTOR)
}

fn bounds(attribute: usize) -> (f64, f64) {
    match attribute {
        MAX_HEALTH => (f64::from(max_health(|_| 0)), f64::from(max_health(|bound| bound - 1))),
        JUMP_STRENGTH => (f64::from(jump_strength(|| 0.0) as f32), f64::from(jump_strength(|| 1.0) as f32)),
        _ => (f64::from(speed(|| 0.0) as f32), f64::from(speed(|| 1.0) as f32)),
    }
}

pub fn offspring_stat(attribute: usize, parents: (f64, f64), random: &mut impl RandomSource) -> f64 {
    let (min, max) = bounds(attribute);
    let first = java_clamp(parents.0, min, max);
    let second = java_clamp(parents.1, min, max);
    let margin = MARGIN * (max - min);
    let range = (first - second).abs() + margin * 2.0;
    let average = (first + second) / 2.0;
    let draws = random.next_double() + random.next_double();
    let quality = (draws + random.next_double()) / QUALITY_DRAWS - QUALITY_CENTER;
    let value = average + range * quality;
    if value > max {
        max - (value - max)
    } else if value < min {
        min + (min - value)
    } else {
        value
    }
}
