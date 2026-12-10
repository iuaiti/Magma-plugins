use crate::interval::Interval;
use calcite_math::{java_max, java_min};

fn java_pow(base: f32, exponent: f32) -> f32 {
    calcite_math::pow(f64::from(base), f64::from(exponent)) as f32
}

impl Interval {
    pub fn pow(base: Interval, exponent: Interval) -> Interval {
        if base.is_nai() || exponent.is_nai() {
            return Interval::NAI;
        }
        if base.min == base.max {
            return pow_of(base.min, exponent);
        }
        let mut result = Interval::encapsulating([pow_of(base.min, exponent), pow_of(base.max, exponent)]);
        if base.contains(0.0) {
            if base.max > 0.0 {
                result = Interval::encapsulating([result, pow_of(0.0, exponent)]);
            }
            if base.min < 0.0 {
                result = Interval::encapsulating([result, pow_of(-0.0, exponent)]);
            }
        }
        result
    }

    pub fn log(input: Interval) -> Interval {
        if input.max < 0.0 {
            return Interval::NAI;
        }
        let clipped = Interval::max(input, Interval::exact(0.0));
        Interval::map_monotonic(clipped, |value| calcite_math::log(f64::from(value)) as f32)
    }

    pub fn sign(input: Interval) -> Interval {
        if input.is_nai() {
            return Interval::NAI;
        }
        if input.min == input.max {
            return Interval::exact(signum(input.min));
        }
        if !input.contains(0.0) {
            return Interval::exact(if input.min > 0.0 { 1.0 } else { -1.0 });
        }
        if input.min == 0.0 {
            Interval::of(0.0, 1.0)
        } else if input.max == 0.0 {
            Interval::of(-1.0, 0.0)
        } else {
            Interval::of(-1.0, 1.0)
        }
    }
}

pub fn signum(value: f32) -> f32 {
    if value == 0.0 || value.is_nan() { value } else { 1.0f32.copysign(value) }
}

fn pow_of(base: f32, exponent: Interval) -> Interval {
    if base.is_nan() || exponent.is_nai() {
        return Interval::NAI;
    }
    if exponent.min == exponent.max {
        let value = java_pow(base, exponent.min);
        return if value.is_nan() { Interval::NAI } else { Interval::exact(value) };
    }
    if base == 0.0 {
        return zero_base(exponent) * Interval::exact(1.0f32.copysign(base));
    }
    if base == 1.0 {
        return Interval::exact(1.0);
    }
    if base > 0.0 { positive_base(base, exponent) } else { negative_base(base, exponent) }
}

fn positive_base(base: f32, exponent: Interval) -> Interval {
    if exponent.min.is_finite() && exponent.max.is_finite() {
        return Interval::encapsulating_values(java_pow(base, exponent.min), java_pow(base, exponent.max));
    }
    if exponent.min.is_infinite() && exponent.max.is_infinite() {
        return Interval::of(0.0, f32::INFINITY);
    }
    if exponent.min.is_infinite() {
        let high = java_pow(base, exponent.max);
        return if base < 1.0 { Interval::of(high, f32::INFINITY) } else { Interval::of(0.0, high) };
    }
    let low = java_pow(base, exponent.min);
    if base < 1.0 { Interval::of(0.0, low) } else { Interval::of(low, f32::INFINITY) }
}

fn zero_base(exponent: Interval) -> Interval {
    if !exponent.contains(0.0) {
        return Interval::exact(if exponent.max < 0.0 { f32::INFINITY } else { 0.0 });
    }
    if exponent.max == 0.0 {
        Interval::of(1.0, f32::INFINITY)
    } else if exponent.min == 0.0 {
        Interval::of(0.0, 1.0)
    } else {
        Interval::of(0.0, f32::INFINITY)
    }
}

fn negative_base(base: f32, exponent: Interval) -> Interval {
    let lowest = f64::from(exponent.min).ceil() as f32;
    let highest = f64::from(exponent.max).floor() as f32;
    if highest < lowest {
        return Interval::NAI;
    }
    let at_lowest = java_pow(base, lowest);
    let at_highest = java_pow(base, highest);
    let mut result = Interval::encapsulating_values(at_lowest, at_highest);
    if lowest.is_infinite() {
        result = with_value(result, -at_lowest);
    } else if lowest + 1.0 < highest {
        result = with_value(result, java_pow(base, lowest + 1.0));
    }
    if highest.is_infinite() {
        result = with_value(result, -at_highest);
    } else if highest - 1.0 > lowest {
        result = with_value(result, java_pow(base, highest - 1.0));
    }
    result
}

fn with_value(first: Interval, second: f32) -> Interval {
    if second.is_nan() {
        return first;
    }
    if first.is_nai() { Interval::exact(second) } else { Interval::of(java_min(first.min, second), java_max(first.max, second)) }
}
