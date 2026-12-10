use calcite_math::JavaFloat;
use calcite_random::RandomSource;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FloatProvider {
    Constant(f32),
    Uniform(f32, f32),
    ClampedNormal { mean: f32, deviation: f32, min: f32, max: f32 },
    Trapezoid { min: f32, max: f32, plateau: f32 },
}

impl FloatProvider {
    pub fn sample(self, random: &mut impl RandomSource) -> f32 {
        match self {
            FloatProvider::Constant(value) => value,
            FloatProvider::Uniform(min, max) => random.next_float() * (max - min) + min,
            FloatProvider::ClampedNormal { mean, deviation, min, max } => (mean + random.next_gaussian() as f32 * deviation).java_clamp(min, max),
            FloatProvider::Trapezoid { min, max, plateau } => {
                let range = max - min;
                let plateau_start = (range - plateau) / 2.0;
                let plateau_end = range - plateau_start;
                min + random.next_float() * plateau_end + random.next_float() * plateau_start
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContainerKind {
    Container,
    BundleContents,
    ChargedProjectiles,
}
