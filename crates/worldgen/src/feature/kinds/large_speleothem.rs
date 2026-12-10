use calcite_java::mth::{cos, floor, sin};
use calcite_data::Block;
use calcite_random::RandomSource;

use crate::feature::level::FeatureLevel;
use crate::chunk::HeightmapKind;
use crate::feature::blocks::{block, tag};
use crate::feature::defs::LargeSpeleothemDef;
use crate::feature::kinds::speleothem::{column, is_base, is_empty_or_water, is_empty_or_water_or_lava};

const UPDATE_CLIENTS: u32 = 2;
const CUTOFF: f64 = 0.384;
const MAX_TRIES: i32 = 10;

struct Wind {
    origin_y: i32,
    speed: Option<[f64; 2]>,
    max_offset: i32,
}

impl Wind {
    fn offset(&self, [x, y, z]: [i32; 3]) -> [i32; 3] {
        let Some([speed_x, speed_z]) = self.speed else {
            return [x, y, z];
        };
        let dy = f64::from(self.origin_y - y);
        let dx = floor(speed_x * dy).clamp(-self.max_offset, self.max_offset);
        let dz = floor(speed_z * dy).clamp(-self.max_offset, self.max_offset);
        [x + dx, y, z + dz]
    }
}

struct LargeSpeleothem {
    base: Block,
    root: [i32; 3],
    up: bool,
    radius: i32,
    bluntness: f64,
    scale: f64,
}

pub fn speleothem_height(distance: f64, radius: f64, scale: f64, bluntness: f64) -> f64 {
    let distance = if distance < bluntness { bluntness } else { distance };
    let r = distance / radius * CUTOFF;
    let first = 0.75 * calcite_math::pow(r, 1.333_333_333_333_333_3);
    let second = calcite_math::pow(r, 0.666_666_666_666_666_6);
    let third = 0.333_333_333_333_333_3 * calcite_math::log(r);
    let height = (scale * (first - second - third)).max(0.0);
    height / CUTOFF * radius
}

fn mostly_in_stone<L: FeatureLevel>(region: &L, center: [i32; 3], radius: i32) -> bool {
    if is_empty_or_water_or_lava(region.block(center)) {
        return false;
    }
    let increment = 6.0 / radius as f32;
    let mut angle = 0.0f32;
    while angle < std::f32::consts::TAU {
        let dx = (cos(f64::from(angle)) * radius as f32) as i32;
        let dz = (sin(f64::from(angle)) * radius as f32) as i32;
        if is_empty_or_water_or_lava(region.block([center[0] + dx, center[1], center[2] + dz])) {
            return false;
        }
        angle += increment;
    }
    true
}

impl LargeSpeleothem {
    fn height_at(&self, radius: f32) -> i32 {
        speleothem_height(f64::from(radius), f64::from(self.radius), self.scale, self.bluntness) as i32
    }

    fn settle<L: FeatureLevel>(&mut self, region: &L, wind: &Wind) -> bool {
        let lava = block("minecraft:lava");
        while self.radius > 1 {
            let mut root = self.root;
            for _ in 0..MAX_TRIES.min(self.height_at(0.0)) {
                if region.block(root).block() == lava {
                    return false;
                }
                if mostly_in_stone(region, wind.offset(root), self.radius) {
                    self.root = root;
                    return true;
                }
                root[1] += if self.up { -1 } else { 1 };
            }
            self.radius /= 2;
        }
        false
    }

    fn place<L: FeatureLevel>(&self, region: &mut L, random: &mut L::Random, wind: &Wind) {
        let base = self.base.default_state();
        let stone = tag("minecraft:base_stone_overworld");
        for dx in -self.radius..=self.radius {
            for dz in -self.radius..=self.radius {
                let current = ((dx * dx + dz * dz) as f32).sqrt();
                if current > self.radius as f32 {
                    continue;
                }
                let mut height = self.height_at(current);
                if height <= 0 {
                    continue;
                }
                if f64::from(random.next_float()) < 0.2 {
                    height = (height as f32 * (random.next_float() * (1.0f32 - 0.8) + 0.8)) as i32;
                }
                let mut position = [self.root[0] + dx, self.root[1], self.root[2] + dz];
                let max_y = if self.up {
                    region.height(HeightmapKind::WorldSurfaceWg, position[0], position[2])
                } else {
                    i32::MAX
                };
                let mut left_stone = false;
                let mut index = 0;
                while index < height && position[1] < max_y {
                    let adjusted = wind.offset(position);
                    let state = region.block(adjusted);
                    if is_empty_or_water_or_lava(state) {
                        left_stone = true;
                        region.set_block(random, adjusted, base, UPDATE_CLIENTS);
                    } else if left_stone && stone.contains(state.block()) {
                        break;
                    }
                    position[1] += if self.up { 1 } else { -1 };
                    index += 1;
                }
            }
        }
    }
}

pub fn place<L: FeatureLevel>(def: &LargeSpeleothemDef, region: &mut L, random: &mut L::Random, origin: [i32; 3]) -> bool {
    if !is_empty_or_water(region.block(origin)) {
        return false;
    }
    let base = def.base.get();
    let lava = block("minecraft:lava");
    let edge = |state| is_base(state, base, &def.replaceable) || calcite_data::BlockState::block(state) == lava;
    let Some([Some(floor_y), Some(ceiling_y)]) = column(region, origin, def.search_range, is_empty_or_water, edge) else {
        return false;
    };
    let height = ceiling_y - floor_y - 1;
    if height < 4 {
        return false;
    }
    let by_height = (height as f32 * def.radius_ratio) as i32;
    let (min, max) = (def.column_radius.min_inclusive(), def.column_radius.max_inclusive());
    let max_radius = by_height.max(min).min(max);
    let radius = random.next_int_bounded(max_radius - min + 1) + min;
    let at = |y: i32| [origin[0], y, origin[2]];
    let mut stalactite = LargeSpeleothem {
        base,
        root: at(ceiling_y - 1),
        up: false,
        radius,
        bluntness: f64::from(def.stalactite_bluntness.sample(random)),
        scale: f64::from(def.height_scale.sample(random)),
    };
    let mut stalagmite = LargeSpeleothem {
        base,
        root: at(floor_y + 1),
        up: true,
        radius,
        bluntness: f64::from(def.stalagmite_bluntness.sample(random)),
        scale: f64::from(def.height_scale.sample(random)),
    };
    let windy = |drip: &LargeSpeleothem| drip.radius >= def.wind_radius && drip.bluntness >= f64::from(def.wind_bluntness);
    let wind = if windy(&stalactite) && windy(&stalagmite) {
        let speed = def.wind_speed.sample(random);
        let direction = random.next_float() * std::f32::consts::PI;
        Wind {
            origin_y: origin[1],
            speed: Some([f64::from(cos(f64::from(direction)) * speed), f64::from(sin(f64::from(direction)) * speed)]),
            max_offset: 16 - radius,
        }
    } else {
        Wind { origin_y: 0, speed: None, max_offset: 0 }
    };
    let stalactite_embedded = stalactite.settle(region, &wind);
    let stalagmite_embedded = stalagmite.settle(region, &wind);
    if stalactite_embedded {
        stalactite.place(region, random, &wind);
    }
    if stalagmite_embedded {
        stalagmite.place(region, random, &wind);
    }
    true
}
