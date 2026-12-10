use std::ops::{Add, Div, Mul, Sub};

use calcite_math::{java_max, java_min};

#[derive(Clone, Copy, Debug)]
pub struct Interval {
    pub min: f32,
    pub max: f32,
}

impl Interval {
    pub const NAI: Interval = Interval {
        min: f32::NAN,
        max: f32::NAN,
    };
    pub const INFINITE: Interval = Interval {
        min: f32::NEG_INFINITY,
        max: f32::INFINITY,
    };

    pub fn of(min: f32, max: f32) -> Interval {
        assert!(
            !min.is_nan() && !max.is_nan(),
            "Bounds cannot include NaN [{min}; {max}]"
        );
        assert!(max >= min, "max ({max}) < min ({min})");
        Interval { min, max }
    }

    pub fn symmetric(range: f32) -> Interval {
        Interval::of(-range, range)
    }

    pub fn exact(value: f32) -> Interval {
        Interval::of(value, value)
    }

    pub fn is_nai(self) -> bool {
        self.min.is_nan()
    }

    pub fn contains(self, value: f32) -> bool {
        value >= self.min && value <= self.max
    }

    pub fn encapsulating(intervals: impl IntoIterator<Item = Interval>) -> Interval {
        let mut low = f32::INFINITY;
        let mut high = f32::NEG_INFINITY;
        for interval in intervals {
            if !interval.is_nai() {
                low = java_min(interval.min, low);
                high = java_max(interval.max, high);
            }
        }
        if high < low {
            Interval::NAI
        } else {
            Interval::of(low, high)
        }
    }

    pub fn encapsulating_values(first: f32, second: f32) -> Interval {
        if first.is_nan() && second.is_nan() {
            Interval::NAI
        } else if first.is_nan() {
            Interval::exact(second)
        } else if second.is_nan() {
            Interval::exact(first)
        } else {
            Interval::of(java_min(first, second), java_max(first, second))
        }
    }

    pub fn reciprocal(input: Interval) -> Interval {
        if input.is_nai() || (input.min == 0.0 && input.max == 0.0) {
            Interval::NAI
        } else if !input.contains(0.0) {
            Interval::of(1.0 / input.max, 1.0 / input.min)
        } else if input.max == 0.0 {
            Interval::of(f32::NEG_INFINITY, 1.0 / input.min)
        } else if input.min == 0.0 {
            Interval::of(1.0 / input.max, f32::INFINITY)
        } else {
            Interval::INFINITE
        }
    }

    pub fn min(left: Interval, right: Interval) -> Interval {
        if left.is_nai() || right.is_nai() {
            Interval::NAI
        } else {
            Interval::of(java_min(left.min, right.min), java_min(left.max, right.max))
        }
    }

    pub fn max(left: Interval, right: Interval) -> Interval {
        if left.is_nai() || right.is_nai() {
            Interval::NAI
        } else {
            Interval::of(java_max(left.min, right.min), java_max(left.max, right.max))
        }
    }

    pub fn clamp(input: Interval, low: f32, high: f32) -> Interval {
        assert!(low <= high, "min ({low}) > max ({high})");
        if input.is_nai() {
            Interval::NAI
        } else if input.min >= high {
            Interval::of(high, high)
        } else if input.max <= low {
            Interval::of(low, low)
        } else {
            Interval::of(java_max(input.min, low), java_min(input.max, high))
        }
    }

    pub fn abs(input: Interval) -> Interval {
        if input.is_nai() {
            return Interval::NAI;
        }
        let high = java_max(input.min.abs(), input.max.abs());
        if input.contains(0.0) {
            Interval::of(0.0, high)
        } else {
            Interval::of(java_min(input.min.abs(), input.max.abs()), high)
        }
    }

    pub fn square(input: Interval) -> Interval {
        if input.is_nai() {
            return Interval::NAI;
        }
        let high = java_max(input.min * input.min, input.max * input.max);
        if input.contains(0.0) {
            Interval::of(0.0, high)
        } else {
            Interval::of(java_min(input.min * input.min, input.max * input.max), high)
        }
    }

    pub fn map_monotonic(input: Interval, op: impl Fn(f32) -> f32) -> Interval {
        if input.is_nai() {
            return Interval::NAI;
        }
        let low = op(input.min);
        let high = op(input.max);
        assert!(
            !low.is_nan() && !high.is_nan(),
            "Monotonic operator should not produce NaN"
        );
        Interval::of(java_min(low, high), java_max(low, high))
    }

    pub fn lerp(alpha: Interval, first: Interval, second: Interval) -> Interval {
        if alpha.is_nai() || first.is_nai() || second.is_nai() {
            return Interval::NAI;
        }
        Interval::encapsulating([
            lerp_bounds(alpha, first.min, second.min),
            lerp_bounds(alpha, first.max, second.min),
            lerp_bounds(alpha, first.min, second.max),
            lerp_bounds(alpha, first.max, second.max),
        ])
    }
}

impl Add for Interval {
    type Output = Interval;

    fn add(self, right: Interval) -> Interval {
        let low = self.min + right.min;
        let high = self.max + right.max;
        if low.is_nan() || high.is_nan() {
            Interval::NAI
        } else {
            Interval::of(low, high)
        }
    }
}

impl Sub for Interval {
    type Output = Interval;

    fn sub(self, right: Interval) -> Interval {
        let low = self.min - right.max;
        let high = self.max - right.min;
        if low.is_nan() || high.is_nan() {
            Interval::NAI
        } else {
            Interval::of(low, high)
        }
    }
}

impl Mul for Interval {
    type Output = Interval;

    fn mul(self, right: Interval) -> Interval {
        if self.is_nai() || right.is_nai() {
            return Interval::NAI;
        }
        let min_min = mul_bound(self.min, right.min);
        let min_max = mul_bound(self.min, right.max);
        let max_min = mul_bound(self.max, right.min);
        let max_max = mul_bound(self.max, right.max);
        Interval::of(
            java_min(java_min(min_min, min_max), java_min(max_min, max_max)),
            java_max(java_max(min_min, min_max), java_max(max_min, max_max)),
        )
    }
}

impl Div for Interval {
    type Output = Interval;

    fn div(self, right: Interval) -> Interval {
        Mul::mul(self, Interval::reciprocal(right))
    }
}

fn mul_bound(left: f32, right: f32) -> f32 {
    if left != 0.0 && right != 0.0 {
        left * right
    } else {
        0.0
    }
}

fn lerp_bounds(alpha: Interval, first: f32, second: f32) -> Interval {
    if alpha.is_nai() || first.is_nan() || second.is_nan() {
        Interval::NAI
    } else if first.is_finite() && second.is_finite() {
        Interval::encapsulating_values(
            first + mul_bound(alpha.min, second - first),
            first + mul_bound(alpha.max, second - first),
        )
    } else if first == second {
        Interval::exact(first)
    } else {
        let low = lerp_infinite_bound(alpha.min, first, second);
        let high = lerp_infinite_bound(alpha.max, first, second);
        if low.is_nan() || high.is_nan() {
            Interval::NAI
        } else {
            Interval::encapsulating_values(low, high)
        }
    }
}

fn lerp_infinite_bound(alpha: f32, first: f32, second: f32) -> f32 {
    let first_part = mul_bound(1.0 - alpha, first);
    let second_part = mul_bound(alpha, second);
    if !first_part.is_infinite() || !second_part.is_infinite() {
        first_part + second_part
    } else if alpha <= 0.0 {
        if second > first {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        }
    } else if alpha >= 1.0 {
        if second > first {
            f32::INFINITY
        } else {
            f32::NEG_INFINITY
        }
    } else {
        f32::NAN
    }
}
