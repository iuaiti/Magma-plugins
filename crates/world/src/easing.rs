use calcite_math::JavaFloat;
const NEWTON_ITERATIONS: usize = 4;
const TOLERANCE: f32 = 1.0e-5;
const MAX_STEP: f32 = 0.25;

#[derive(Clone, Copy)]
struct Curve {
    a: f32,
    b: f32,
    c: f32,
}

impl Curve {
    fn from_controls(first: f32, second: f32) -> Curve {
        Curve { a: 3.0 * first - 3.0 * second + 1.0, b: -6.0 * first + 3.0 * second, c: 3.0 * first }
    }

    fn sample(self, t: f32) -> f32 {
        ((self.a * t + self.b) * t + self.c) * t
    }

    fn gradient(self, t: f32) -> f32 {
        (3.0 * self.a * t + 2.0 * self.b) * t + self.c
    }
}

fn bisect(curve: Curve, x: f32, initial: f32) -> f32 {
    let (mut low, mut high) = (0.0f32, 1.0f32);
    let mut t = initial;
    while low < high {
        let error = curve.sample(t) - x;
        if error.abs() < TOLERANCE {
            return t;
        }
        if error < 0.0 {
            low = t;
        } else {
            high = t;
        }
        t = (high + low) / 2.0;
    }
    t
}

fn solve(curve: Curve, x: f32) -> f32 {
    let mut t = x;
    for _ in 0..NEWTON_ITERATIONS {
        let error = curve.sample(t) - x;
        if error.abs() < TOLERANCE {
            return t;
        }
        let gradient = curve.gradient(t);
        if gradient < TOLERANCE {
            break;
        }
        t -= (error / gradient).java_clamp(-MAX_STEP, MAX_STEP);
    }
    bisect(curve, x, t)
}

pub fn cubic_bezier([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    Curve::from_controls(y1, y2).sample(solve(Curve::from_controls(x1, x2), x))
}

const C1: f32 = 1.70158;
const C3: f32 = 2.70158;
const C2: f32 = 2.5949094;
const HALF_PI: f32 = std::f32::consts::FRAC_PI_2;
const PI: f32 = std::f32::consts::PI;

fn square(x: f32) -> f32 {
    x * x
}

fn cube(x: f32) -> f32 {
    x * x * x
}

fn pow2(exponent: f64) -> f64 {
    calcite_math::pow(2.0, exponent)
}

fn third_turn() -> f64 {
    f64::from((std::f64::consts::PI * 2.0 / 3.0) as f32)
}

fn out_bounce(x: f32) -> f32 {
    if x < 0.363_636_37 {
        7.5625 * square(x)
    } else if x < 0.727_272_75 {
        7.5625 * square(x - 0.545_454_56) + 0.75
    } else if f64::from(x) < 0.909_090_909_090_909_1 {
        7.5625 * square(x - 0.818_181_8) + 0.9375
    } else {
        7.5625 * square(x - 0.954_545_44) + 0.984375
    }
}

fn in_elastic(x: f32) -> f32 {
    if x == 0.0 || x == 1.0 {
        return x;
    }
    (-pow2(10.0 * f64::from(x) - 10.0) * calcite_math::sin((f64::from(x) * 10.0 - 10.75) * third_turn())) as f32
}

fn out_elastic(x: f32) -> f32 {
    if x == 0.0 || x == 1.0 {
        return x;
    }
    (pow2(-10.0 * f64::from(x)) * calcite_math::sin((f64::from(x) * 10.0 - 0.75) * third_turn()) + 1.0) as f32
}

fn in_out_elastic(x: f32) -> f32 {
    if x == 0.0 || x == 1.0 {
        return x;
    }
    let x64 = f64::from(x);
    let sin = calcite_math::sin((20.0 * x64 - 11.125) * f64::from(PI) * 4.0 / 9.0);
    if x < 0.5 { (-(pow2(20.0 * x64 - 10.0) * sin) / 2.0) as f32 } else { (pow2(-20.0 * x64 + 10.0) * sin / 2.0 + 1.0) as f32 }
}

fn in_out_power(x: f32, below: f32, power: f64) -> f32 {
    if x < 0.5 { below } else { (1.0 - calcite_math::pow(-2.0 * f64::from(x) + 2.0, power) / 2.0) as f32 }
}

fn in_out_circ(x: f32) -> f32 {
    let x64 = f64::from(x);
    if x < 0.5 {
        ((1.0 - (1.0 - calcite_math::pow(2.0 * x64, 2.0)).sqrt()) / 2.0) as f32
    } else {
        (((1.0 - calcite_math::pow(-2.0 * x64 + 2.0, 2.0)).sqrt() + 1.0) / 2.0) as f32
    }
}

fn in_out_expo(x: f32) -> f32 {
    let x64 = f64::from(x);
    if x < 0.5 {
        if x == 0.0 { 0.0 } else { (pow2(20.0 * x64 - 10.0) / 2.0) as f32 }
    } else if x == 1.0 {
        1.0
    } else {
        ((2.0 - pow2(-20.0 * x64 + 10.0)) / 2.0) as f32
    }
}

fn in_out_back(x: f32) -> f32 {
    if x < 0.5 {
        return 4.0 * x * x * (7.189_819 * x - C2) / 2.0;
    }
    let dt = 2.0 * x - 2.0;
    (dt * dt * (3.594_909_4 * dt + C2) + 2.0) / 2.0
}

pub fn named_ease(name: &str, x: f32) -> f32 {
    match name {
        "constant" => 0.0,
        "in_back" => square(x) * (C3 * x - C1),
        "in_bounce" => 1.0 - out_bounce(1.0 - x),
        "in_circ" => (-f64::from(1.0 - x * x).sqrt()) as f32 + 1.0,
        "in_cubic" => cube(x),
        "in_elastic" => in_elastic(x),
        "in_expo" => if x == 0.0 { 0.0 } else { pow2(10.0 * f64::from(x) - 10.0) as f32 },
        "in_quad" => x * x,
        "in_quart" => square(square(x)),
        "in_quint" => square(square(x)) * x,
        "in_sine" => 1.0 - calcite_java::mth::cos(f64::from(x * HALF_PI)),
        "in_out_back" => in_out_back(x),
        "in_out_bounce" => if x < 0.5 { (1.0 - out_bounce(1.0 - 2.0 * x)) / 2.0 } else { (1.0 + out_bounce(2.0 * x - 1.0)) / 2.0 },
        "in_out_circ" => in_out_circ(x),
        "in_out_cubic" => in_out_power(x, 4.0 * cube(x), 3.0),
        "in_out_elastic" => in_out_elastic(x),
        "in_out_expo" => in_out_expo(x),
        "in_out_quad" => in_out_power(x, 2.0 * square(x), 2.0),
        "in_out_quart" => in_out_power(x, 8.0 * square(square(x)), 4.0),
        "in_out_quint" => in_out_power(x, 16.0 * x * x * x * x * x, 5.0),
        "in_out_sine" => -(calcite_java::mth::cos(f64::from(PI * x)) - 1.0) / 2.0,
        "out_back" => 1.0 + C3 * cube(x - 1.0) + C1 * square(x - 1.0),
        "out_bounce" => out_bounce(x),
        "out_circ" => f64::from(1.0 - square(x - 1.0)).sqrt() as f32,
        "out_cubic" => 1.0 - cube(1.0 - x),
        "out_elastic" => out_elastic(x),
        "out_expo" => if x == 1.0 { 1.0 } else { 1.0 - pow2(-10.0 * f64::from(x)) as f32 },
        "out_quad" => 1.0 - square(1.0 - x),
        "out_quart" => 1.0 - square(square(1.0 - x)),
        "out_quint" => 1.0 - calcite_math::pow(1.0 - f64::from(x), 5.0) as f32,
        "out_sine" => calcite_java::mth::sin(f64::from(x * HALF_PI)),
        _ => x,
    }
}
