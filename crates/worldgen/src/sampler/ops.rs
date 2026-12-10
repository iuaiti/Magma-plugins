use crate::definition::{Axis, Metric, Rounding, Tiling};
use crate::interval_pow::signum;
use crate::mth::sqrt;
use calcite_math::java_max;

#[derive(Clone, Copy, Debug)]
pub enum MapOp {
    Sqrt,
    Reciprocal,
    Log,
    Sign,
    Round(Rounding),
    PowBase(f64),
    PowExponent(f64),
}

#[derive(Clone, Copy, Debug)]
pub enum ZipOp {
    Pow,
    Round(Rounding),
}

#[derive(Clone, Copy, Debug)]
pub struct GradientNode {
    pub axis: Axis,
    pub tiling: Tiling,
    pub from: i32,
    pub to: i32,
    pub from_value: f32,
    pub factor: f32,
}

impl MapOp {
    pub fn apply(self, value: f32) -> f32 {
        match self {
            MapOp::Sqrt => sqrt(value),
            MapOp::Reciprocal => 1.0 / value,
            MapOp::Log => calcite_math::log(f64::from(value)) as f32,
            MapOp::Sign => signum(value),
            MapOp::Round(rounding) => round(rounding, value),
            MapOp::PowBase(base) => calcite_math::pow(base, f64::from(value)) as f32,
            MapOp::PowExponent(exponent) => calcite_math::pow(f64::from(value), exponent) as f32,
        }
    }
}

impl ZipOp {
    pub fn apply(self, left: f32, right: f32) -> f32 {
        match self {
            ZipOp::Pow => calcite_math::pow(f64::from(left), f64::from(right)) as f32,
            ZipOp::Round(_) if right == 0.0 => left,
            ZipOp::Round(rounding) => round(rounding, left / right) * right,
        }
    }
}

pub fn round(rounding: Rounding, value: f32) -> f32 {
    let value = f64::from(value);
    match rounding {
        Rounding::Floor => value.floor() as f32,
        Rounding::Ceil => value.ceil() as f32,
        Rounding::Round => (value + 0.5).floor() as i32 as f32,
        Rounding::Truncate if value > 0.0 => value.floor() as f32,
        Rounding::Truncate => value.ceil() as f32,
    }
}

pub fn distance(metric: Metric, [dx, dy, dz]: [f32; 3]) -> f32 {
    match metric {
        Metric::Euclidean => sqrt(dx * dx + dy * dy + dz * dz),
        Metric::EuclideanSquared => dx * dx + dy * dy + dz * dz,
        Metric::Manhattan => dx.abs() + dy.abs() + dz.abs(),
        Metric::Chebyshev => java_max(java_max(dx.abs(), dy.abs()), dz.abs()),
    }
}

impl GradientNode {
    pub fn compute(&self, coordinate: i32) -> f32 {
        let span = self.to.wrapping_sub(self.from);
        match self.tiling {
            Tiling::ClampToEdge => {
                let clamped = coordinate.clamp(self.from.min(self.to), self.from.max(self.to));
                self.from_value + clamped.wrapping_sub(self.from) as f32 * self.factor
            }
            Tiling::Repeat => self.from_value + floor_mod(coordinate.wrapping_sub(self.from), span) as f32 * self.factor,
            Tiling::MirroredRepeat => {
                let relative = coordinate.wrapping_sub(self.from);
                let tile = floor_div(relative, span);
                let local = relative.wrapping_sub(tile.wrapping_mul(span));
                let steps = if tile & 1 == 0 { local } else { span.wrapping_sub(local) };
                self.from_value + steps as f32 * self.factor
            }
        }
    }
}

fn floor_div(value: i32, divisor: i32) -> i32 {
    let quotient = value.wrapping_div(divisor);
    if value.wrapping_rem(divisor) != 0 && (value ^ divisor) < 0 { quotient - 1 } else { quotient }
}

fn floor_mod(value: i32, divisor: i32) -> i32 {
    value.wrapping_sub(floor_div(value, divisor).wrapping_mul(divisor))
}
