pub fn floor(value: f64) -> i32 {
    let truncated = value as i32;
    if value < f64::from(truncated) { truncated - 1 } else { truncated }
}

pub fn lfloor(value: f64) -> i64 {
    let truncated = value as i64;
    if value < truncated as f64 { truncated - 1 } else { truncated }
}

pub fn frac(value: f64) -> f64 {
    value - lfloor(value) as f64
}

pub fn sign(value: f64) -> i32 {
    if value == 0.0 {
        0
    } else if value > 0.0 {
        1
    } else {
        -1
    }
}

pub fn lerp(alpha: f64, start: f64, end: f64) -> f64 {
    start + alpha * (end - start)
}

pub fn round(value: f64) -> i64 {
    if value.is_nan() {
        return 0;
    }
    let floor = value.floor();
    if value - floor >= 0.5 { floor as i64 + 1 } else { floor as i64 }
}

pub fn seed(x: i32, y: i32, z: i32) -> i64 {
    let mut seed = i64::from(x.wrapping_mul(3_129_871)) ^ i64::from(z).wrapping_mul(116_129_781) ^ i64::from(y);
    seed = seed.wrapping_mul(seed).wrapping_mul(42_317_861).wrapping_add(seed.wrapping_mul(11));
    seed >> 16
}

pub fn gcd(mut first: i64, mut second: i64) -> i64 {
    while second != 0 {
        let rest = first % second;
        first = second;
        second = rest;
    }
    first
}
