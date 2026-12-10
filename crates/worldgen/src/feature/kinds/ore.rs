use calcite_data::{BlockState, Direction};
use calcite_java::mth::{ceil, ceil_double, floor, sin as table_sin};
use calcite_java::round_float;
use calcite_random::RandomSource;

use crate::feature::level::FeatureLevel;
use crate::chunk::HeightmapKind;
use crate::feature::defs::OreDef;

const PI: f32 = std::f64::consts::PI as f32;

pub fn place<L: FeatureLevel>(def: &OreDef, region: &mut L, random: &mut L::Random, [x, y, z]: [i32; 3]) -> bool {
    let direction = random.next_float() * PI;
    let spread = def.size as f32 / 8.0;
    let max_radius = ceil((def.size as f32 / 16.0 * 2.0 + 1.0) / 2.0);
    let sin = calcite_math::sin(f64::from(direction));
    let cos = calcite_math::cos(f64::from(direction));
    let ends = [
        f64::from(x) + sin * f64::from(spread),
        f64::from(x) - sin * f64::from(spread),
        f64::from(z) + cos * f64::from(spread),
        f64::from(z) - cos * f64::from(spread),
        f64::from(y + random.next_int_bounded(3) - 2),
        f64::from(y + random.next_int_bounded(3) - 2),
    ];
    let reach = ceil(spread);
    let start = [x - reach - max_radius, y - 2 - max_radius, z - reach - max_radius];
    let size_xz = 2 * (reach + max_radius);
    if any_height_at_least(region, [start[0], start[2]], [start[0] + size_xz - 1, start[2] + size_xz - 1], start[1]) {
        return place_blob(def, region, random, ends, [start[0], start[2]], size_xz);
    }
    false
}

fn any_height_at_least<L: FeatureLevel>(region: &L, [min_x, min_z]: [i32; 2], [max_x, max_z]: [i32; 2], min_y: i32) -> bool {
    for chunk_z in min_z >> 4..=max_z >> 4 {
        let z_from = min_z.max(chunk_z << 4);
        let z_to = max_z.min((chunk_z << 4) + 15);
        for chunk_x in min_x >> 4..=max_x >> 4 {
            let x_from = min_x.max(chunk_x << 4);
            let x_to = max_x.min((chunk_x << 4) + 15);
            for x in x_from..=x_to {
                for z in z_from..=z_to {
                    if region.height(HeightmapKind::OceanFloorWg, x, z) >= min_y {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn place_blob<L: FeatureLevel>(
    def: &OreDef,
    region: &mut L,
    random: &mut L::Random,
    [x0, x1, z0, z1, y0, y1]: [f64; 6],
    [x_start, z_start]: [i32; 2],
    size_xz: i32,
) -> bool {
    let size = def.size as usize;
    let mut spheres = vec![[0.0f64; 4]; size];
    let mut max_radius = 0.0f64;
    for (index, sphere) in spheres.iter_mut().enumerate() {
        let step = index as f32 / def.size as f32;
        let lerp = |from: f64, to: f64| from + f64::from(step) * (to - from);
        let spread = random.next_double() * f64::from(def.size) / 16.0;
        let radius = (f64::from(table_sin(f64::from(PI * step)) + 1.0) * spread + 1.0) / 2.0;
        *sphere = [lerp(x0, x1), lerp(y0, y1), lerp(z0, z1), radius];
        max_radius = max_radius.max(radius);
    }
    let (dx, dy, dz) = (x1 - x0, y1 - y0, z1 - z0);
    let step_distance = (dx * dx + dy * dy + dz * dz).sqrt() / f64::from(def.size);
    for first in 0..size.saturating_sub(1) {
        let radius = spheres[first][3];
        if radius <= 0.0 {
            continue;
        }
        for second in first + 1..size {
            let other = spheres[second][3];
            if other <= 0.0 {
                continue;
            }
            let distance = (second - first) as f64 * step_distance;
            let dr = radius - other;
            if dr * dr > distance * distance {
                if dr <= 0.0 {
                    spheres[first][3] = -1.0;
                    break;
                }
                spheres[second][3] = -1.0;
            }
            if distance > max_radius {
                break;
            }
        }
    }
    let (lowest, highest) = (region.min_y(), region.max_y());
    let grid_max = [x_start + size_xz - 1, z_start + size_xz - 1];
    let cells = (size_xz * size_xz) as usize;
    let mut column_min = vec![i32::MAX; cells];
    let mut column_max = vec![i32::MIN; cells];
    let mut touched_min = [size_xz, size_xz];
    let mut touched_max = [-1, -1];
    for &[xx, yy, zz, radius] in &spheres {
        if radius < 0.0 {
            continue;
        }
        let radius_sq = radius * radius;
        let x_min = floor(xx - radius).max(x_start);
        let z_min = floor(zz - radius).max(z_start);
        let x_max = floor(xx + radius).clamp(x_min, grid_max[0]);
        let z_max = floor(zz + radius).clamp(z_min, grid_max[1]);
        touched_min = [touched_min[0].min(x_min - x_start), touched_min[1].min(z_min - z_start)];
        touched_max = [touched_max[0].max(x_max - x_start), touched_max[1].max(z_max - z_start)];
        for x in x_min..=x_max {
            let dx = f64::from(x) + 0.5 - xx;
            let after_x = radius_sq - dx * dx;
            if after_x <= 0.0 {
                continue;
            }
            let row = (x - x_start) * size_xz - z_start;
            for z in z_min..=z_max {
                let dz = f64::from(z) + 0.5 - zz;
                let remaining = after_x - dz * dz;
                if remaining <= 0.0 {
                    continue;
                }
                let half_span = remaining.sqrt();
                let y_low = (floor(yy - 0.5 - half_span) + 1).max(lowest);
                let y_high = (ceil_double(yy - 0.5 + half_span) - 1).min(highest);
                if y_low <= y_high {
                    let index = (row + z) as usize;
                    column_min[index] = column_min[index].min(y_low);
                    column_max[index] = column_max[index].max(y_high);
                }
            }
        }
    }
    let mut placed = 0;
    for grid_x in touched_min[0]..=touched_max[0] {
        let x = x_start + grid_x;
        for grid_z in touched_min[1]..=touched_max[1] {
            let index = (grid_x * size_xz + grid_z) as usize;
            let y_min = column_min[index];
            if y_min == i32::MAX {
                continue;
            }
            let y_max = column_max[index];
            let z = z_start + grid_z;
            let whole_column = region.ensure_can_write([x, y_min, z]) && (y_max == y_min || region.ensure_can_write([x, y_max, z]));
            for y in y_min..=y_max {
                let position = [x, y, z];
                if !whole_column && !region.ensure_can_write(position) {
                    continue;
                }
                let state = region.section_block(position);
                for target in def.targets {
                    if target.target.test(state, position, random) {
                        if keeps_air_exposure(def, |at| region.section_block(at), random, position) {
                            region.set_section_block(position, target.state.get());
                            placed += 1;
                        }
                        break;
                    }
                }
            }
        }
    }
    placed > 0
}

pub fn place_scattered<L: FeatureLevel>(def: &OreDef, region: &mut L, random: &mut L::Random, origin: [i32; 3]) -> bool {
    let tries = random.next_int_bounded(def.size + 1);
    for index in 0..tries {
        let reach = index.min(7);
        let mut offset = || round_float((random.next_float() - random.next_float()) * reach as f32);
        let dx = offset();
        let dy = offset();
        let dz = offset();
        let position = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
        let state = region.block(position);
        for target in def.targets {
            if target.target.test(state, position, random) {
                if keeps_air_exposure(def, |at| region.block(at), random, position) {
                    region.set_block(random, position, target.state.get(), 2);
                }
                break;
            }
        }
    }
    true
}

fn keeps_air_exposure(def: &OreDef, block: impl Fn([i32; 3]) -> BlockState, random: &mut impl RandomSource, position: [i32; 3]) -> bool {
    let skip_air_check = if def.discard_chance <= 0.0 {
        true
    } else if def.discard_chance >= 1.0 {
        false
    } else {
        random.next_float() >= def.discard_chance
    };
    skip_air_check || !Direction::ALL.iter().any(|direction| block(direction.relative(position)).is_air())
}
