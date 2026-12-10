use crate::mth::{floor, lerp3, smoothstep};
use crate::noise::gradient::{GradientNoise, wrap};
use crate::noise::perlin::fudge_y;
use crate::volume::Volume;

const CORNERS: usize = 8;

pub struct VolumePoints<'p> {
    pub volume: &'p Volume,
    pub mask: Option<&'p [bool]>,
}

#[derive(Default)]
pub struct NoiseScratch {
    xs: Vec<Coordinate>,
    zs: Vec<Coordinate>,
    alphas: Vec<f32>,
    gradients: Vec<f32>,
    runs: Vec<Run>,
}

#[derive(Clone, Copy, Default)]
struct Coordinate {
    floor: i32,
    relative: f32,
    alpha: f32,
    hashes: [i32; 2],
}

#[derive(Clone, Copy)]
struct Run {
    start: usize,
    end: usize,
    floor_y: i32,
}

impl GradientNoise {
    pub fn add_perlin_volume(
        &self,
        out: &mut [f32],
        points: &VolumePoints,
        scale: [f64; 2],
        amplitude: f32,
        scratch: &mut NoiseScratch,
    ) {
        self.add_volume(out, points, scale, amplitude, None, scratch);
    }

    pub fn add_smeared_volume(
        &self,
        out: &mut [f32],
        points: &VolumePoints,
        scale: [f64; 2],
        amplitude: f32,
        fudge: f64,
        scratch: &mut NoiseScratch,
    ) {
        self.add_volume(out, points, scale, amplitude, Some(fudge), scratch);
    }

    fn add_volume(
        &self,
        out: &mut [f32],
        points: &VolumePoints,
        scale: [f64; 2],
        amplitude: f32,
        fudge: Option<f64>,
        scratch: &mut NoiseScratch,
    ) {
        let volume = points.volume;
        scratch.prepare(self, volume, scale, fudge);
        let size_y = volume.size_y as usize;
        let mut columns = out.chunks_exact_mut(size_y).enumerate();
        for x in 0..scratch.xs.len() {
            for z in 0..scratch.zs.len() {
                let Some((index, column)) = columns.next() else {
                    return;
                };
                let wanted = points.mask.map(|mask| &mask[index * size_y..(index + 1) * size_y]);
                scratch.add_runs(self, column, (&scratch.xs[x], &scratch.zs[z]), wanted, amplitude);
            }
        }
    }
}

fn skipped(wanted: Option<&[bool]>, run: &Run) -> bool {
    wanted.is_some_and(|wanted| !wanted[run.start..run.end].contains(&true))
}

impl NoiseScratch {
    fn prepare(&mut self, noise: &GradientNoise, volume: &Volume, [xz_scale, y_scale]: [f64; 2], fudge: Option<f64>) {
        self.xs.clear();
        self.xs.extend((0..volume.size_x).map(|x| {
            let mut coordinate = coordinate(volume.block_x(x), xz_scale, noise.offset_x);
            coordinate.hashes = [noise.permute(coordinate.floor), noise.permute(coordinate.floor.wrapping_add(1))];
            coordinate
        }));
        self.zs.clear();
        self.zs.extend((0..volume.size_z).map(|z| coordinate(volume.block_z(z), xz_scale, noise.offset_z)));
        self.alphas.clear();
        self.gradients.clear();
        self.runs.clear();
        for index in 0..volume.size_y as usize {
            let original_y = f64::from(volume.block_y(index as i32)) * y_scale;
            let y = wrap(original_y) + noise.offset_y;
            let floor_y = floor(y);
            let relative_y = y - f64::from(floor_y);
            self.alphas.push(smoothstep(relative_y as f32));
            self.gradients.push(match fudge {
                None => relative_y as f32,
                Some(fudge) => (relative_y - fudge_y(original_y, relative_y, fudge)) as f32,
            });
            match self.runs.last_mut() {
                Some(run) if run.floor_y == floor_y => run.end = index + 1,
                _ => self.runs.push(Run {
                    start: index,
                    end: index + 1,
                    floor_y,
                }),
            }
        }
    }

    fn add_runs(
        &self,
        noise: &GradientNoise,
        column: &mut [f32],
        (x, z): (&Coordinate, &Coordinate),
        wanted: Option<&[bool]>,
        amplitude: f32,
    ) {
        for run in &self.runs {
            if skipped(wanted, run) {
                continue;
            }
            let corners = Corners::new(noise, x, run.floor_y, z);
            let span = run.start..run.end;
            let rows = self.alphas[span.clone()].iter().zip(&self.gradients[span.clone()]);
            for (slot, (alpha_y, gradient)) in column[span].iter_mut().zip(rows) {
                *slot += amplitude * corners.lerp([x.alpha, *alpha_y, z.alpha], *gradient);
            }
        }
    }
}

fn coordinate(block: i32, scale: f64, offset: f64) -> Coordinate {
    let value = wrap(f64::from(block) * scale) + offset;
    let floor = floor(value);
    let relative = (value - f64::from(floor)) as f32;
    Coordinate {
        floor,
        relative,
        alpha: smoothstep(relative),
        hashes: [0; 2],
    }
}

struct Corners {
    xz: [f32; CORNERS],
    y: [f32; CORNERS],
}

impl Corners {
    #[inline(always)]
    fn new(noise: &GradientNoise, x: &Coordinate, floor_y: i32, z: &Coordinate) -> Corners {
        let [x0, x1] = x.hashes;
        let xy00 = noise.permute(x0.wrapping_add(floor_y));
        let xy01 = noise.permute(x0.wrapping_add(floor_y).wrapping_add(1));
        let xy10 = noise.permute(x1.wrapping_add(floor_y));
        let xy11 = noise.permute(x1.wrapping_add(floor_y).wrapping_add(1));
        let z0 = z.floor;
        let z1 = z0.wrapping_add(1);
        let relative_x = x.relative;
        let relative_z = z.relative;
        let hashes = [
            (xy00.wrapping_add(z0), relative_x, relative_z),
            (xy10.wrapping_add(z0), relative_x - 1.0, relative_z),
            (xy01.wrapping_add(z0), relative_x, relative_z),
            (xy11.wrapping_add(z0), relative_x - 1.0, relative_z),
            (xy00.wrapping_add(z1), relative_x, relative_z - 1.0),
            (xy10.wrapping_add(z1), relative_x - 1.0, relative_z - 1.0),
            (xy01.wrapping_add(z1), relative_x, relative_z - 1.0),
            (xy11.wrapping_add(z1), relative_x - 1.0, relative_z - 1.0),
        ];
        let mut corners = Corners {
            xz: [0.0; CORNERS],
            y: [0.0; CORNERS],
        };
        for (corner, (hash, x, z)) in hashes.into_iter().enumerate() {
            let [gx, gy, gz] = noise.gradient(hash);
            corners.xz[corner] = gx * x + gz * z;
            corners.y[corner] = gy;
        }
        corners
    }

    #[inline(always)]
    fn lerp(&self, [alpha_x, alpha_y, alpha_z]: [f32; 3], relative_y: f32) -> f32 {
        let below = relative_y;
        let above = relative_y - 1.0;
        lerp3(
            alpha_x,
            alpha_y,
            alpha_z,
            self.xz[0] + self.y[0] * below,
            self.xz[1] + self.y[1] * below,
            self.xz[2] + self.y[2] * above,
            self.xz[3] + self.y[3] * above,
            self.xz[4] + self.y[4] * below,
            self.xz[5] + self.y[5] * below,
            self.xz[6] + self.y[6] * above,
            self.xz[7] + self.y[7] * above,
        )
    }
}
