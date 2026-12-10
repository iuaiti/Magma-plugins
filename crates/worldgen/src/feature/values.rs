use calcite_math::JavaFloat;
use calcite_random::{RandomSource, pick_weighted};

use crate::feature::defs::{FloatDef, HeightDef, Weighted};
use crate::providers::Generation;

fn next_int(random: &mut impl RandomSource, min: i32, max: i32) -> i32 {
    if min >= max { min } else { random.next_int_bounded(max - min + 1) + min }
}

fn normal(random: &mut impl RandomSource, mean: f32, deviation: f32) -> f32 {
    mean + random.next_gaussian() as f32 * deviation
}

impl<T> Weighted<T> {
    pub fn pick(&self, random: &mut impl RandomSource) -> &'static T {
        pick_weighted(self.entries, self.total, random)
    }
}

impl FloatDef {
    pub fn sample(&self, random: &mut impl RandomSource) -> f32 {
        match *self {
            FloatDef::Constant(value) => value,
            FloatDef::Uniform { min, max } => random.next_float() * (max - min) + min,
            FloatDef::ClampedNormal { mean, deviation, min, max } => normal(random, mean, deviation).java_clamp(min, max),
            FloatDef::Trapezoid { min, max, plateau } => {
                let range = max - min;
                let plateau_start = (range - plateau) / 2.0;
                let plateau_end = range - plateau_start;
                min + random.next_float() * plateau_end + random.next_float() * plateau_start
            }
        }
    }
}

impl HeightDef {
    pub fn sample(&self, random: &mut impl RandomSource, generation: &Generation) -> i32 {
        match *self {
            HeightDef::Constant(anchor) => generation.resolve(anchor),
            HeightDef::Uniform { min, max } => {
                let (min, max) = (generation.resolve(min), generation.resolve(max));
                if min > max { min } else { random.next_int_between_inclusive(min, max) }
            }
            HeightDef::Trapezoid { min, max, plateau } => {
                let (min, max) = (generation.resolve(min), generation.resolve(max));
                if min > max {
                    return min;
                }
                let range = max - min;
                if plateau >= range {
                    return random.next_int_between_inclusive(min, max);
                }
                let plateau_start = (range - plateau) / 2;
                let plateau_end = range - plateau_start;
                min + random.next_int_between_inclusive(0, plateau_end) + random.next_int_between_inclusive(0, plateau_start)
            }
            HeightDef::BiasedToBottom { min, max, inner } => {
                let (min, max) = (generation.resolve(min), generation.resolve(max));
                if max - min - inner < 0 {
                    return min;
                }
                let limit = random.next_int_bounded(max - min - inner + 1);
                random.next_int_bounded(limit + inner) + min
            }
            HeightDef::VeryBiasedToBottom { min, max, inner } => {
                let (min, max) = (generation.resolve(min), generation.resolve(max));
                if max - min - inner < 0 {
                    return min;
                }
                let upper = next_int(random, min + inner, max);
                let biased = next_int(random, min, upper - 1);
                next_int(random, min, biased - 1 + inner)
            }
            HeightDef::WeightedList(ref list) => list.pick(random).sample(random, generation),
        }
    }
}
