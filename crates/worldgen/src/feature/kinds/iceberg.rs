use calcite_math::JavaFloat;
use calcite_data::{Block, BlockState};
use calcite_java::mth::ceil;
use calcite_random::RandomSource;

use crate::feature::level::FeatureLevel;
use crate::feature::blocks::{block, offset};

const UPDATE_ALL: u32 = 3;

struct Shape {
    origin: [i32; 3],
    ellipse: bool,
    ellipse_a: i32,
    ellipse_c: i32,
    angle: f64,
    snow_on_top: bool,
    state: BlockState,
}

struct Blocks {
    packed: Block,
    snow_block: Block,
    blue: Block,
    ice: Block,
    water: Block,
    snow: Block,
}

fn blocks() -> Blocks {
    Blocks {
        packed: block("minecraft:packed_ice"),
        snow_block: block("minecraft:snow_block"),
        blue: block("minecraft:blue_ice"),
        ice: block("minecraft:ice"),
        water: block("minecraft:water"),
        snow: block("minecraft:snow"),
    }
}

fn iceberg_state(blocks: &Blocks, state: BlockState) -> bool {
    [blocks.packed, blocks.snow_block, blocks.blue].contains(&state.block())
}

fn float_ceil(value: f32) -> i32 {
    ceil(value)
}

fn radius_round(random: &mut impl RandomSource, y: i32, height: i32, width: i32) -> i32 {
    let k = 3.5 - random.next_float();
    let mut scale = (1.0 - (y * y) as f32 / (height as f32 * k)) * width as f32;
    if height > 15 + random.next_int_bounded(5) {
        let shifted = if y < 3 + random.next_int_bounded(6) { y / 2 } else { y };
        scale = (1.0 - shifted as f32 / (height as f32 * k * 0.4)) * width as f32;
    }
    float_ceil(scale / 2.0)
}

fn radius_ellipse(y: i32, height: i32, width: i32) -> i32 {
    let scale = (1.0 - (y * y) as f32 / (height as f32 * 1.0)) * width as f32;
    float_ceil(scale / 2.0)
}

fn radius_steep(random: &mut impl RandomSource, y: i32, height: i32, width: i32) -> i32 {
    let k = 1.0 + random.next_float() / 2.0;
    let scale = (1.0 - y as f32 / (height as f32 * k)) * width as f32;
    float_ceil(scale / 2.0)
}

fn distance_ellipse(x: i32, z: i32, origin: [i32; 2], a: i32, c: i32, angle: f64) -> f64 {
    let (dx, dz) = (f64::from(x - origin[0]), f64::from(z - origin[1]));
    let (cos, sin) = (calcite_math::cos(angle), calcite_math::sin(angle));
    let first = (dx * cos - dz * sin) / f64::from(a);
    let second = (dx * sin + dz * cos) / f64::from(c);
    first * first + second * second - 1.0
}

fn distance_circle(x: i32, z: i32, radius: i32, random: &mut impl RandomSource) -> f64 {
    let off = 10.0 * random.next_float().java_clamp(0.2, 0.8) / radius as f32;
    f64::from(off) + f64::from(x) * f64::from(x) + f64::from(z) * f64::from(z) - f64::from(radius) * f64::from(radius)
}

fn ellipse_c(y: i32, height: i32, c: i32) -> i32 {
    if y > 0 && height - y <= 3 { c - (4 - (height - y)) } else { c }
}

impl Shape {
    #[allow(clippy::too_many_arguments)]
    fn block<L: FeatureLevel>(&self, region: &mut L, random: &mut L::Random, height: i32, x: i32, y: i32, z: i32, radius: i32, a: i32) {
        let distance = if self.ellipse {
            distance_ellipse(x, z, [0, 0], a, ellipse_c(y, height, self.ellipse_c), self.angle)
        } else {
            distance_circle(x, z, radius, random)
        };
        if distance >= 0.0 {
            return;
        }
        let position = offset(self.origin, x, y, z);
        let compare = if self.ellipse { -0.5 } else { f64::from(-6 - random.next_int_bounded(3)) };
        if distance > compare && random.next_double() > 0.9 {
            return;
        }
        self.set(region, random, position, height - y, height);
    }

    fn set<L: FeatureLevel>(&self, region: &mut L, random: &mut L::Random, position: [i32; 3], difference: i32, height: i32) {
        let blocks = blocks();
        let state = region.block(position);
        if !(state.is_air() || [blocks.snow_block, blocks.ice, blocks.water].contains(&state.block())) {
            return;
        }
        let randomness = !self.ellipse || random.next_double() > 0.05;
        let divisor = if self.ellipse { 3 } else { 2 };
        let snowy = self.snow_on_top
            && state.block() != blocks.water
            && f64::from(difference) <= f64::from(random.next_int_bounded((height / divisor).max(1))) + f64::from(height) * 0.6
            && randomness;
        let placed = if snowy { blocks.snow_block.default_state() } else { self.state };
        region.set_block(random, position, placed, UPDATE_ALL);
    }

    fn smooth<L: FeatureLevel>(&self, region: &mut L, random: &mut L::Random, width: i32, height: i32) {
        let blocks = blocks();
        let a = if self.ellipse { self.ellipse_a } else { width / 2 };
        for x in -a..=a {
            for z in -a..=a {
                for y in 0..=height {
                    let position = offset(self.origin, x, y, z);
                    let state = region.block(position);
                    if !iceberg_state(&blocks, state) && state.block() != blocks.snow {
                        continue;
                    }
                    if region.block(offset(position, 0, -1, 0)).is_air() {
                        region.set_block(random, position, BlockState::AIR, UPDATE_ALL);
                        region.set_block(random, offset(position, 0, 1, 0), BlockState::AIR, UPDATE_ALL);
                    } else if iceberg_state(&blocks, state) {
                        let sides = [[-1, 0], [1, 0], [0, -1], [0, 1]];
                        let open = sides
                            .iter()
                            .filter(|[dx, dz]| !iceberg_state(&blocks, region.block(offset(position, *dx, 0, *dz))))
                            .count();
                        if open >= 3 {
                            region.set_block(random, position, BlockState::AIR, UPDATE_ALL);
                        }
                    }
                }
            }
        }
    }

    fn carve<L: FeatureLevel>(&self, region: &mut L, random: &mut L::Random, radius: i32, y: i32, under_water: bool, (angle, local): (f64, [i32; 2])) {
        let blocks = blocks();
        let a = radius + 1 + self.ellipse_a / 3;
        let c = (radius - 3).min(3) + self.ellipse_c / 2 - 1;
        for x in -a..a {
            for z in -a..a {
                if distance_ellipse(x, z, local, a, c, angle) >= 0.0 {
                    continue;
                }
                let position = offset(self.origin, x, y, z);
                let state = region.block(position);
                if !iceberg_state(&blocks, state) && state.block() != blocks.snow_block {
                    continue;
                }
                if under_water {
                    region.set_block(random, position, blocks.water.default_state(), UPDATE_ALL);
                } else {
                    region.set_block(random, position, BlockState::AIR, UPDATE_ALL);
                    let above = offset(position, 0, 1, 0);
                    if region.block(above).block() == blocks.snow {
                        region.set_block(random, above, BlockState::AIR, UPDATE_ALL);
                    }
                }
            }
        }
    }

    fn cut_out<L: FeatureLevel>(&self, region: &mut L, random: &mut L::Random, width: i32, height: i32) {
        let sign_x = if random.next_boolean() { -1 } else { 1 };
        let sign_z = if random.next_boolean() { -1 } else { 1 };
        let mut x_offset = random.next_int_bounded((width / 2 - 2).max(1));
        if random.next_boolean() {
            x_offset = width / 2 + 1 - random.next_int_bounded((width - width / 2 - 1).max(1));
        }
        let mut z_offset = random.next_int_bounded((width / 2 - 2).max(1));
        if random.next_boolean() {
            z_offset = width / 2 + 1 - random.next_int_bounded((width - width / 2 - 1).max(1));
        }
        if self.ellipse {
            x_offset = random.next_int_bounded((self.ellipse_a - 5).max(1));
            z_offset = x_offset;
        }
        let local = [sign_x * x_offset, sign_z * z_offset];
        let angle = if self.ellipse {
            self.angle + std::f64::consts::FRAC_PI_2
        } else {
            random.next_double() * 2.0 * std::f64::consts::PI
        };
        for y in 0..height - 3 {
            let radius = radius_round(random, y, height, width);
            self.carve(region, random, radius, y, false, (angle, local));
        }
        let mut y = -1;
        while y > -height + random.next_int_bounded(5) {
            let radius = radius_steep(random, -y, height, width);
            self.carve(region, random, radius, y, true, (angle, local));
            y -= 1;
        }
    }
}

pub fn place<L: FeatureLevel>(state: BlockState, region: &mut L, random: &mut L::Random, origin: [i32; 3]) -> bool {
    let origin = [origin[0], region.sea_level(), origin[2]];
    let snow_on_top = random.next_double() > 0.7;
    let angle = random.next_double() * 2.0 * std::f64::consts::PI;
    let ellipse_a = 11 - random.next_int_bounded(5);
    let ellipse_c = 3 + random.next_int_bounded(3);
    let ellipse = random.next_double() > 0.7;
    let mut over_water = if ellipse { random.next_int_bounded(6) + 6 } else { random.next_int_bounded(15) + 3 };
    if !ellipse && random.next_double() > 0.9 {
        over_water += random.next_int_bounded(19) + 7;
    }
    let under_water = (over_water + random.next_int_bounded(11)).min(18);
    let width = (over_water + random.next_int_bounded(7) - random.next_int_bounded(5)).min(11);
    let a = if ellipse { ellipse_a } else { 11 };
    let shape = Shape { origin, ellipse, ellipse_a, ellipse_c, angle, snow_on_top, state };
    for x in -a..a {
        for z in -a..a {
            for y in 0..over_water {
                let radius = if ellipse { radius_ellipse(y, over_water, width) } else { radius_round(random, y, over_water, width) };
                if ellipse || x < radius {
                    shape.block(region, random, over_water, x, y, z, radius, a);
                }
            }
        }
    }
    shape.smooth(region, random, width, over_water);
    for x in -a..a {
        for z in -a..a {
            let mut y = -1;
            while y > -under_water {
                let shrunk = if ellipse {
                    float_ceil(a as f32 * (1.0 - (y * y) as f32 / (under_water as f32 * 8.0)))
                } else {
                    a
                };
                let radius = radius_steep(random, -y, under_water, width);
                if x < radius {
                    shape.block(region, random, under_water, x, y, z, radius, shrunk);
                }
                y -= 1;
            }
        }
    }
    let cut_out = if ellipse { random.next_double() > 0.1 } else { random.next_double() > 0.7 };
    if cut_out {
        shape.cut_out(region, random, width, over_water);
    }
    true
}
