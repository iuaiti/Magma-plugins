use crate::context::SamplerContext;
use crate::sampler::{NodeId, Program};
use crate::volume::Volume;

const VALUE_TO_VOLUME_COST: i64 = 16;

fn sample_naively(volume: &Volume, min: [i32; 3], max: [i32; 3]) -> bool {
    let sizes = [0, 1, 2].map(|axis| i64::from(max[axis]) - i64::from(min[axis]) + 1);
    match sizes[0].checked_mul(sizes[1]).and_then(|area| area.checked_mul(sizes[2])) {
        Some(count) => count > i64::from(i32::MAX) || count > volume.len() as i64 * VALUE_TO_VOLUME_COST,
        None => false,
    }
}

struct Bounds {
    min: [i32; 3],
    max: [i32; 3],
}

impl Bounds {
    fn new() -> Bounds {
        Bounds { min: [i32::MAX; 3], max: [i32::MIN; 3] }
    }

    fn include(&mut self, axis: usize, value: i32) {
        self.min[axis] = self.min[axis].min(value);
        self.max[axis] = self.max[axis].max(value);
    }
}

impl Program {
    pub(crate) fn warp_const_volume(&self, ctx: &mut SamplerContext, input: NodeId, offset: [i32; 3], out: &mut [f32], volume: &Volume) {
        let shifted = Volume {
            min_x: volume.min_x.wrapping_add(offset[0]),
            min_y: volume.min_y.wrapping_add(offset[1]),
            min_z: volume.min_z.wrapping_add(offset[2]),
            ..*volume
        };
        self.sample_volume(ctx, input, out, &shifted);
    }

    pub(crate) fn sample_warped_xz(&self, ctx: &mut SamplerContext, [input, offset_x, offset_z]: [NodeId; 3], [x, y, z]: [i32; 3]) -> f32 {
        let shift_x = self.sample(ctx, offset_x, x, y, z) as i32;
        let shift_z = self.sample(ctx, offset_z, x, y, z) as i32;
        self.sample(ctx, input, x.wrapping_add(shift_x), 0, z.wrapping_add(shift_z))
    }

    pub(crate) fn sample_warped(&self, ctx: &mut SamplerContext, input: NodeId, offsets: [NodeId; 3], [x, y, z]: [i32; 3]) -> f32 {
        let shift_x = self.sample(ctx, offsets[0], x, y, z) as i32;
        let shift_y = self.sample(ctx, offsets[1], x, y, z) as i32;
        let shift_z = self.sample(ctx, offsets[2], x, y, z) as i32;
        self.sample(ctx, input, x.wrapping_add(shift_x), y.wrapping_add(shift_y), z.wrapping_add(shift_z))
    }

    pub(crate) fn warped_xz_volume(&self, ctx: &mut SamplerContext, [input, offset_x, offset_z]: [NodeId; 3], out: &mut [f32], volume: &Volume) {
        let mut coordinates = vec![[0i32; 3]; volume.len()];
        let mut bounds = Bounds::new();
        bounds.min[1] = 0;
        bounds.max[1] = 0;
        self.warp_axis(ctx, offset_x, out, volume, 0, (&mut coordinates, &mut bounds));
        self.warp_axis(ctx, offset_z, out, volume, 2, (&mut coordinates, &mut bounds));
        self.gather(ctx, input, out, volume, (&coordinates, &bounds));
    }

    pub(crate) fn warped_volume(&self, ctx: &mut SamplerContext, input: NodeId, offsets: [NodeId; 3], out: &mut [f32], volume: &Volume) {
        let mut coordinates = vec![[0i32; 3]; volume.len()];
        let mut bounds = Bounds::new();
        for (axis, offset) in offsets.into_iter().enumerate() {
            self.warp_axis(ctx, offset, out, volume, axis, (&mut coordinates, &mut bounds));
        }
        self.gather(ctx, input, out, volume, (&coordinates, &bounds));
    }

    fn warp_axis(
        &self,
        ctx: &mut SamplerContext,
        offset: NodeId,
        out: &mut [f32],
        volume: &Volume,
        axis: usize,
        (coordinates, bounds): (&mut [[i32; 3]], &mut Bounds),
    ) {
        self.sample_volume(ctx, offset, out, volume);
        let mut index = 0;
        for x in 0..volume.size_x {
            for z in 0..volume.size_z {
                for y in 0..volume.size_y {
                    let block = match axis {
                        0 => volume.block_x(x),
                        1 => volume.block_y(y),
                        _ => volume.block_z(z),
                    };
                    let warped = block.wrapping_add(out[index] as i32);
                    bounds.include(axis, warped);
                    coordinates[index][axis] = warped;
                    index += 1;
                }
            }
        }
    }

    fn gather(&self, ctx: &mut SamplerContext, input: NodeId, out: &mut [f32], volume: &Volume, (coordinates, bounds): (&[[i32; 3]], &Bounds)) {
        if sample_naively(volume, bounds.min, bounds.max) {
            for (value, [x, y, z]) in out.iter_mut().zip(coordinates) {
                *value = self.sample(ctx, input, *x, *y, *z);
            }
            return;
        }
        let sizes = [0, 1, 2].map(|axis| bounds.max[axis].wrapping_sub(bounds.min[axis]).wrapping_add(1));
        let input_volume = Volume::blocks(sizes, bounds.min);
        let mut values = ctx.take(input_volume.len());
        self.sample_volume(ctx, input, &mut values, &input_volume);
        for (value, [x, y, z]) in out.iter_mut().zip(coordinates) {
            *value = values[input_volume.index(x.wrapping_sub(bounds.min[0]), y.wrapping_sub(bounds.min[1]), z.wrapping_sub(bounds.min[2]))];
        }
        ctx.give(values);
    }
}
