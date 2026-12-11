use calcite_data::BlockState;

use crate::context::SamplerContext;
use crate::mth::{chunk_key, clamped_map_f64, floor_f32, map_f64, quantize};
use calcite_math::java_clamp;
use crate::random_state::RandomState;
use crate::volume::Volume;

use super::{
    EXCLUSION, FLOODEDNESS, FluidStatus, LAVA, NoiseBasedAquifer, SPREAD, SURFACE_LEVEL, SURFACE_OFFSET, Samplers,
    Y_SPACING,
};

const WAY_BELOW_MIN_Y: i32 = -2032 << 4;
const SURFACE_SAMPLING_OFFSETS_IN_CHUNKS: [[i32; 2]; 13] = [
    [0, 0],
    [-2, -1],
    [-1, -1],
    [0, -1],
    [1, -1],
    [-3, 0],
    [-2, 0],
    [-1, 0],
    [1, 0],
    [-2, 1],
    [-1, 1],
    [0, 1],
    [1, 1],
];

impl NoiseBasedAquifer {
    pub(super) fn max_surface_level(&mut self, state: &RandomState, ctx: &mut SamplerContext, min: [i32; 2], max: [i32; 2]) -> i32 {
        let [min_quart_x, min_quart_z] = min.map(|block| block >> 2);
        let [max_quart_x, max_quart_z] = max.map(|block| block >> 2);
        let volume = Volume::stepped(
            [max_quart_x - min_quart_x + 1, 1, max_quart_z - min_quart_z + 1],
            [min_quart_x << 2, 0, min_quart_z << 2],
            [4, 1, 4],
        );
        let mut buffer = vec![0.0; volume.len()];
        state.sample_volume(ctx, self.functions[SURFACE_LEVEL], &mut buffer, &volume);
        let mut max_y = i32::MIN;
        for z in 0..volume.size_z {
            for x in 0..volume.size_x {
                let level = floor_f32(buffer[volume.index(x, 0, z)]);
                self.surface_levels
                    .insert(chunk_key(volume.block_x(x), volume.block_z(z)), level);
                max_y = max_y.max(level);
            }
        }
        max_y
    }

    fn surface_level(&mut self, samplers: &mut Samplers, x: i32, z: i32) -> i32 {
        let quantized_x = (x >> 2) << 2;
        let quantized_z = (z >> 2) << 2;
        let function = self.functions[SURFACE_LEVEL];
        *self
            .surface_levels
            .entry(chunk_key(quantized_x, quantized_z))
            .or_insert_with(|| samplers.state.column_level(samplers.ctx, function, [quantized_x, quantized_z]))
    }

    pub(super) fn compute_fluid(&mut self, samplers: &mut Samplers, [x, y, z]: [i32; 3]) -> FluidStatus {
        let global = self.picker.compute_fluid(x, y, z);
        let mut lowest_surface = i32::MAX;
        let top = y + Y_SPACING;
        let bottom = y - Y_SPACING;
        let mut center_under_fluid = false;
        for [offset_x, offset_z] in SURFACE_SAMPLING_OFFSETS_IN_CHUNKS {
            let sample_x = x.wrapping_add(offset_x << 4);
            let sample_z = z.wrapping_add(offset_z << 4);
            let surface = self.surface_level(samplers, sample_x, sample_z);
            let adjusted = surface + SURFACE_OFFSET;
            let start = offset_x == 0 && offset_z == 0;
            if start && bottom > adjusted {
                return global;
            }
            let pokes_above = top > adjusted;
            if pokes_above || start {
                let at_surface = self.picker.compute_fluid(sample_x, adjusted, sample_z);
                if !at_surface.at(adjusted).is_air() {
                    center_under_fluid |= start;
                    if pokes_above {
                        return at_surface;
                    }
                }
            }
            lowest_surface = lowest_surface.min(surface);
        }
        let level = self.compute_surface_level(samplers, [x, y, z], global, lowest_surface, center_under_fluid);
        FluidStatus {
            level,
            fluid: self.compute_fluid_type(samplers, [x, y, z], global, level),
        }
    }

    fn compute_surface_level(
        &self,
        samplers: &mut Samplers,
        [x, y, z]: [i32; 3],
        global: FluidStatus,
        lowest_surface: i32,
        center_under_fluid: bool,
    ) -> i32 {
        let (partially, fully) = if f64::from(samplers.sample(self.functions[EXCLUSION], x, y, z)) > 0.0 {
            (-1.0, -1.0)
        } else {
            let below_surface = lowest_surface + SURFACE_OFFSET - y;
            let factor = if center_under_fluid {
                clamped_map_f64(f64::from(below_surface), 0.0, 64.0, 1.0, 0.0)
            } else {
                0.0
            };
            let noise = java_clamp(f64::from(samplers.sample(self.functions[FLOODEDNESS], x, y, z)), -1.0, 1.0);
            let fully_threshold = map_f64(factor, 1.0, 0.0, -0.3, 0.8);
            let partially_threshold = map_f64(factor, 1.0, 0.0, -0.8, 0.4);
            (noise - partially_threshold, noise - fully_threshold)
        };
        if fully > 0.0 {
            global.level
        } else if partially > 0.0 {
            let cell_y = y.div_euclid(40);
            let spread = samplers.sample(self.functions[SPREAD], x.div_euclid(16), cell_y, z.div_euclid(16)) * 10.0;
            let target = cell_y * 40 + 20 + quantize(f64::from(spread), 3);
            lowest_surface.min(target)
        } else {
            WAY_BELOW_MIN_Y
        }
    }

    fn compute_fluid_type(&self, samplers: &mut Samplers, [x, y, z]: [i32; 3], global: FluidStatus, level: i32) -> BlockState {
        if level <= -10 && level != WAY_BELOW_MIN_Y && global.fluid != self.picker.lava_state() {
            let lava = samplers.sample(self.functions[LAVA], x.div_euclid(64), y.div_euclid(40), z.div_euclid(64));
            if f64::from(lava).abs() > 0.3 {
                return self.picker.lava_state();
            }
        }
        global.fluid
    }
}
