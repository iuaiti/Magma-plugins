use std::collections::HashMap;
use std::sync::Arc;

use calcite_java::LongOpenHashSet;

use super::carving::CarvingFilter;
use super::data::{BlendingData, NO_VALUE};
use super::{HEIGHT_RANGE_CHUNKS, shift_noise};
use crate::biome::Biome;
use crate::context::DensityBlender;
use crate::mth::lerp_f64;
use calcite_math::java_clamp;

const HEIGHT_RANGE_CELLS: i32 = (7 << 2) - 1;
const DENSITY_RANGE_CHUNKS: i32 = 5 >> 2;
const DENSITY_RANGE_CELLS: f64 = 2.0;

type Entry = ([i32; 2], Arc<BlendingData>);
type CellValue = fn(&BlendingData, i32, i32, i32) -> f32;

pub struct Blender {
    heights: Vec<Entry>,
    by_chunk: HashMap<[i32; 2], usize>,
    densities: Vec<Entry>,
    carving: Option<CarvingFilter>,
}

pub struct BlendingOutput {
    pub alpha: f32,
    pub offset: f32,
}

impl Blender {
    pub fn new(center: [i32; 2], found: Vec<Entry>, carving: Option<CarvingFilter>) -> Option<Blender> {
        if found.is_empty() && carving.is_none() {
            return None;
        }
        let near = |[x, z]: [i32; 2]| (x - center[0]).abs() <= DENSITY_RANGE_CHUNKS && (z - center[1]).abs() <= DENSITY_RANGE_CHUNKS;
        let densities = hash_order(found.iter().filter(|(pos, _)| near(*pos)).cloned().collect());
        let heights = hash_order(found);
        let by_chunk = heights.iter().enumerate().map(|(index, (pos, _))| (*pos, index)).collect();
        Some(Blender { heights, by_chunk, densities, carving })
    }

    pub fn in_range([dx, dz]: [i32; 2]) -> bool {
        dx * dx + dz * dz <= (HEIGHT_RANGE_CHUNKS + 1) * (HEIGHT_RANGE_CHUNKS + 1)
    }

    pub fn carving_filter(&self) -> Option<&CarvingFilter> {
        self.carving.as_ref()
    }

    pub fn offset_and_factor(&self, block_x: i32, block_z: i32) -> BlendingOutput {
        let (cell_x, cell_z) = (block_x >> 2, block_z >> 2);
        let fixed = self.cell_value(cell_x, 0, cell_z, BlendingData::height);
        if fixed != NO_VALUE {
            return BlendingOutput { alpha: 0.0, offset: height_to_offset(f64::from(fixed)) as f32 };
        }
        let (mut total_weight, mut weighted, mut closest) = (0.0f64, 0.0f64, f64::INFINITY);
        for ([chunk_x, chunk_z], data) in &self.heights {
            data.each_height([chunk_x << 2, chunk_z << 2], &mut |test_x, test_z, height| {
                let distance = f64::from(length2((cell_x - test_x) as f32, (cell_z - test_z) as f32));
                if distance > f64::from(HEIGHT_RANGE_CELLS) {
                    return;
                }
                if distance < closest {
                    closest = distance;
                }
                let weight = 1.0 / (distance * distance * distance * distance);
                weighted += f64::from(height) * weight;
                total_weight += weight;
            });
        }
        if closest == f64::INFINITY {
            return BlendingOutput { alpha: 1.0, offset: 0.0 };
        }
        let average = weighted / total_weight;
        let alpha = java_clamp(closest / f64::from(HEIGHT_RANGE_CELLS + 1), 0.0, 1.0);
        let alpha = 3.0 * alpha * alpha - 2.0 * alpha * alpha * alpha;
        BlendingOutput { alpha: alpha as f32, offset: height_to_offset(average) as f32 }
    }

    pub fn density(&self, block_x: i32, block_y: i32, block_z: i32, noise: f32) -> f32 {
        let (cell_x, cell_y, cell_z) = (block_x >> 2, block_y / 8, block_z >> 2);
        let fixed = self.cell_value(cell_x, cell_y, cell_z, BlendingData::density);
        if fixed != NO_VALUE {
            return fixed;
        }
        let (mut total_weight, mut weighted, mut closest) = (0.0f64, 0.0f64, f64::INFINITY);
        for ([chunk_x, chunk_z], data) in &self.densities {
            data.each_density([chunk_x << 2, chunk_z << 2], [cell_y - 1, cell_y + 1], &mut |[test_x, test_y, test_z], density| {
                let distance = f64::from(length3([cell_x - test_x, (cell_y - test_y) * 2, cell_z - test_z].map(|delta| delta as f32)));
                if distance > DENSITY_RANGE_CELLS {
                    return;
                }
                if distance < closest {
                    closest = distance;
                }
                let weight = 1.0 / (distance * distance * distance * distance);
                weighted += f64::from(density) * weight;
                total_weight += weight;
            });
        }
        if closest == f64::INFINITY {
            return noise;
        }
        let average = weighted / total_weight;
        let alpha = java_clamp(closest / 3.0, 0.0, 1.0);
        lerp_f64(alpha, average, f64::from(noise)) as f32
    }

    pub fn biome(&self, [quart_x, quart_y, quart_z]: [i32; 3]) -> Option<Biome> {
        let (mut closest, mut closest_biome) = (f32::INFINITY, None);
        for ([chunk_x, chunk_z], data) in &self.heights {
            data.each_biome([chunk_x << 2, quart_y, chunk_z << 2], &mut |test_x, test_z, biome| {
                let distance = length2((quart_x - test_x) as f32, (quart_z - test_z) as f32);
                if distance > HEIGHT_RANGE_CELLS as f32 {
                    return;
                }
                if distance < closest {
                    closest_biome = Some(biome);
                    closest = distance;
                }
            });
        }
        if closest == f32::INFINITY {
            return None;
        }
        let shift = shift_noise().get(f64::from(quart_x), 0.0, f64::from(quart_z)) * 12.0;
        let alpha = java_clamp((closest + shift) / (HEIGHT_RANGE_CELLS + 1) as f32, 0.0, 1.0);
        if alpha > 0.5 { None } else { closest_biome }
    }

    fn cell_value(&self, cell_x: i32, cell_y: i32, cell_z: i32, value: CellValue) -> f32 {
        let (chunk_x, chunk_z) = (cell_x >> 2, cell_z >> 2);
        let (min_x, min_z) = (cell_x & 3 == 0, cell_z & 3 == 0);
        let mut found = self.chunk_value(value, [chunk_x, chunk_z], [cell_x, cell_y, cell_z]);
        if found != NO_VALUE {
            return found;
        }
        if min_x && min_z {
            found = self.chunk_value(value, [chunk_x - 1, chunk_z - 1], [cell_x, cell_y, cell_z]);
        }
        if found != NO_VALUE {
            return found;
        }
        if min_x {
            found = self.chunk_value(value, [chunk_x - 1, chunk_z], [cell_x, cell_y, cell_z]);
        }
        if found == NO_VALUE && min_z {
            found = self.chunk_value(value, [chunk_x, chunk_z - 1], [cell_x, cell_y, cell_z]);
        }
        found
    }

    fn chunk_value(&self, value: CellValue, [chunk_x, chunk_z]: [i32; 2], [cell_x, cell_y, cell_z]: [i32; 3]) -> f32 {
        match self.by_chunk.get(&[chunk_x, chunk_z]) {
            Some(&index) => value(&self.heights[index].1, cell_x - (chunk_x << 2), cell_y, cell_z - (chunk_z << 2)),
            None => NO_VALUE,
        }
    }
}

impl DensityBlender for Blender {
    fn blend_density(&self, x: i32, y: i32, z: i32, density: f32) -> f32 {
        self.density(x, y, z, density)
    }
}

fn hash_order(entries: Vec<Entry>) -> Vec<Entry> {
    let mut keys = LongOpenHashSet::default();
    let mut by_key: HashMap<i64, Entry> = HashMap::new();
    for entry in entries {
        let key = pack(entry.0);
        keys.insert(key);
        by_key.insert(key, entry);
    }
    keys.iter().filter_map(|key| by_key.remove(&key)).collect()
}

fn pack([x, z]: [i32; 2]) -> i64 {
    (i64::from(x) & 0xFFFF_FFFF) | ((i64::from(z) & 0xFFFF_FFFF) << 32)
}

fn height_to_offset(height: f64) -> f64 {
    let target_y = height + 0.5;
    let target_mod = (target_y % 8.0 + 8.0) % 8.0;
    1.0 * (32.0 * (target_y - 128.0) - 3.0 * (target_y - 120.0) * target_mod + 3.0 * target_mod * target_mod)
        / (128.0 * (32.0 - 3.0 * target_mod))
}

fn length2(x: f32, z: f32) -> f32 {
    f64::from(x * x + z * z).sqrt() as f32
}

fn length3([x, y, z]: [f32; 3]) -> f32 {
    f64::from(x * x + y * y + z * z).sqrt() as f32
}
