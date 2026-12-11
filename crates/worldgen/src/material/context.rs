use std::sync::{Arc, RwLock};

use crate::biome::Biome;
use crate::biome_manager::BiomeMask;
use crate::chunk::ChunkBiomeView;
use crate::compile::Function;
use crate::context::{Buffer, SamplerContext};
use crate::definition::{Anchor, ConditionDef, material_conditions};
use crate::material::MaterialSystem;
use crate::mth::floor_f32;
use crate::random_state::RandomState;
use crate::sampler::YGate;
use crate::volume::Volume;

const BELOW_PRELIMINARY_SURFACE: i32 = 8;

struct OreSlab {
    volume: Option<Volume>,
    gate: Option<YGate>,
    buffers: [Buffer; 2],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BiomeAnswer {
    Never,
    Always,
    Lookup,
}

#[derive(Clone, Copy)]
struct Memo {
    stamp: u64,
    value: f64,
}

pub(crate) struct Context<'r, 'c> {
    pub(crate) system: &'r MaterialSystem,
    state: &'r RandomState,
    samplers: &'r mut SamplerContext<'c>,
    biomes: ChunkBiomeView,
    expected: Volume,
    expected_2d: Volume,
    preliminary: Option<Buffer>,
    pub(super) biome_answers: Vec<BiomeAnswer>,
    pub(super) biome_masks: Arc<[crate::biome_manager::BiomeMask]>,
    ore_slabs: Vec<OreSlab>,
    xz_stamp: u64,
    y_stamp: u64,
    pub(super) block_x: i32,
    pub(super) block_z: i32,
    pub(super) gradient_x: i32,
    pub(super) gradient_z: i32,
    pub(super) surface_depth: i32,
    surface_secondary: Memo,
    min_surface_level: (u64, i32),
    pub(super) block_y: i32,
    pub(super) water_height: i32,
    pub(super) stone_below: i32,
    pub(super) stone_above: i32,
    pub(super) bottom_y: i32,
    pub(super) pending_ores: Vec<usize>,
    biome: Option<Biome>,
    noises_2d: Vec<Memo>,
    noises_3d: Vec<Memo>,
}

fn biome_masks() -> Arc<[BiomeMask]> {
    static MASKS: RwLock<Option<(u64, Arc<[BiomeMask]>)>> = RwLock::new(None);
    let generation = calcite_data::tag_generation();
    if let Some((built, masks)) = &*MASKS.read().expect("the biome mask lock is never poisoned")
        && *built == generation
    {
        return Arc::clone(masks);
    }
    let masks: Arc<[BiomeMask]> = material_conditions()
        .iter()
        .map(|condition| match condition {
            ConditionDef::Biome(biomes) => BiomeMask::of(biomes.members().iter().copied()),
            _ => BiomeMask::empty(),
        })
        .collect();
    *MASKS.write().expect("the biome mask lock is never poisoned") = Some((generation, Arc::clone(&masks)));
    masks
}

impl Drop for Context<'_, '_> {
    fn drop(&mut self) {
        for buffer in self.ore_slabs.drain(..).flat_map(|slab| slab.buffers).chain(self.preliminary.take()) {
            self.samplers.give(buffer);
        }
    }
}

impl<'r, 'c> Context<'r, 'c> {
    pub(crate) fn new(
        system: &'r MaterialSystem,
        state: &'r RandomState,
        samplers: &'r mut SamplerContext<'c>,
        biomes: ChunkBiomeView,
        expected: Volume,
        possible: Option<&BiomeMask>,
    ) -> Context<'r, 'c> {
        let biome_masks = biome_masks();
        let biome_answers = material_conditions()
            .iter()
            .zip(biome_masks.iter())
            .map(|(condition, mask)| match (condition, possible) {
                (ConditionDef::Biome(_), Some(possible)) if !possible.intersects(mask) => BiomeAnswer::Never,
                (ConditionDef::Biome(_), Some(possible)) if possible.is_within(mask) => BiomeAnswer::Always,
                _ => BiomeAnswer::Lookup,
            })
            .collect();
        let unset = Memo { stamp: 0, value: 0.0 };
        let noise_count = system.condition_noises.len();
        let mut context = Context {
            system,
            state,
            samplers,
            biomes,
            expected,
            expected_2d: Volume::stepped([expected.size_x, 1, expected.size_z], [expected.min_x, 0, expected.min_z], [expected.step_x, 1, expected.step_z]),
            preliminary: None,
            biome_answers,
            biome_masks,
            ore_slabs: Vec::new(),
            xz_stamp: 0,
            y_stamp: 0,
            block_x: 0,
            block_z: 0,
            gradient_x: 0,
            gradient_z: 0,
            surface_depth: 0,
            surface_secondary: unset,
            min_surface_level: (0, 0),
            block_y: 0,
            water_height: 0,
            stone_below: 0,
            stone_above: 0,
            bottom_y: 0,
            pending_ores: Vec::new(),
            biome: None,
            noises_2d: vec![unset; noise_count],
            noises_3d: vec![unset; noise_count],
        };
        for vein in &system.ore_veins {
            let slab = context.ore_slab(vein.density, vein.richness);
            context.ore_slabs.push(slab);
        }
        context
    }

    fn ore_slab(&mut self, density: Function, richness: Function) -> OreSlab {
        let expected = self.expected;
        let gate = self.state.y_gate(density, [expected.min_y, expected.max_y()]);
        let volume = match gate {
            None => Some(expected),
            Some(YGate { inside: None, .. }) => None,
            Some(YGate { inside: Some([low, high]), .. }) => {
                let (low, high) = (low.max(expected.min_y), high.min(expected.max_y()));
                (low <= high).then(|| Volume::blocks([expected.size_x, high - low + 1, expected.size_z], [expected.min_x, low, expected.min_z]))
            }
        };
        let buffers = match volume {
            Some(volume) => [density, richness].map(|function| {
                let mut buffer = self.samplers.take(volume.len());
                self.state.sample_volume(self.samplers, function, &mut buffer, &volume);
                buffer
            }),
            None => [Buffer::default(), Buffer::default()],
        };
        OreSlab { volume, gate, buffers }
    }

    pub(crate) fn samplers(&mut self) -> &mut SamplerContext<'c> {
        self.samplers
    }

    pub(crate) fn update_xz(&mut self, block_x: i32, block_z: i32, gradient_x: i32, gradient_z: i32) {
        self.xz_stamp += 1;
        self.y_stamp += 1;
        self.block_x = block_x;
        self.block_z = block_z;
        self.gradient_x = gradient_x;
        self.gradient_z = gradient_z;
        self.surface_depth = self.system.surface_depth(block_x, block_z);
    }

    pub(crate) fn update_y(&mut self, (stone_above, stone_below): (i32, i32), water_height: i32, [block_y, bottom_y]: [i32; 2]) {
        self.y_stamp += 1;
        self.bottom_y = bottom_y;
        self.biome = None;
        self.block_y = block_y;
        self.water_height = water_height;
        self.stone_below = stone_below;
        self.stone_above = stone_above;
    }

    pub(super) fn surface_secondary(&mut self) -> f64 {
        if self.surface_secondary.stamp != self.xz_stamp {
            self.surface_secondary = Memo {
                stamp: self.xz_stamp,
                value: self.system.surface_secondary(self.block_x, self.block_z),
            };
        }
        self.surface_secondary.value
    }

    pub(super) fn biome(&mut self) -> Biome {
        if let Some(biome) = self.biome {
            return biome;
        }
        let biome = self.biomes.biome(self.block_x, self.block_y, self.block_z);
        self.biome = Some(biome);
        biome
    }

    pub(super) fn biome_at(&self, y: i32) -> Biome {
        self.biomes.biome(self.block_x, y, self.block_z)
    }

    pub(crate) fn min_surface_level(&mut self) -> i32 {
        if self.min_surface_level.0 != self.xz_stamp {
            let function = self.system.preliminary_surface;
            let level = match self.expected_2d.index_of_block(self.block_x, 0, self.block_z) {
                Some(index) => {
                    if self.preliminary.is_none() {
                        let mut buffer = self.samplers.take(self.expected_2d.len());
                        self.state.sample_volume(self.samplers, function, &mut buffer, &self.expected_2d);
                        self.preliminary = Some(buffer);
                    }
                    self.preliminary.as_ref().expect("the buffer is filled")[index]
                }
                None => self.state.sample(self.samplers, function, self.block_x, 0, self.block_z),
            };
            let min = floor_f32(level) + self.surface_depth - BELOW_PRELIMINARY_SURFACE;
            self.min_surface_level = (self.xz_stamp, min);
        }
        self.min_surface_level.1
    }

    pub(super) fn noise(&mut self, noise: u16, is_3d: bool) -> f64 {
        let index = usize::from(noise);
        let stamp = if is_3d { self.y_stamp } else { self.xz_stamp };
        let memos = if is_3d { &self.noises_3d } else { &self.noises_2d };
        if memos[index].stamp == stamp {
            return memos[index].value;
        }
        let sampler = self.system.condition_noises[index]
            .as_ref()
            .expect("every reachable noise is prepared");
        let y = if is_3d { f64::from(self.block_y) } else { 0.0 };
        let value = f64::from(sampler.get(f64::from(self.block_x), y, f64::from(self.block_z)));
        let memos = if is_3d { &mut self.noises_3d } else { &mut self.noises_2d };
        memos[index] = Memo { stamp, value };
        value
    }

    pub(super) fn highest_ore_in(&mut self, vein: usize, [low, high]: [i32; 2]) -> Option<i32> {
        let (x, z) = (self.block_x, self.block_z);
        let held = self.ore_slabs[vein].volume.and_then(|volume| {
            let bottom = volume.index_of_block(x, volume.min_y, z)?;
            let (first, last) = (low.max(volume.min_y), high.min(volume.max_y()));
            (first <= last).then_some((volume.min_y, bottom, [first, last]))
        });
        let Some((min_y, bottom, [first, last])) = held else {
            return (low..=high).rev().find(|&y| self.ore_density_at(vein, 0, y) > 0.0);
        };
        if let Some(y) = (last + 1..=high).rev().find(|&y| self.ore_density_at(vein, 0, y) > 0.0) {
            return Some(y);
        }
        let column = &self.ore_slabs[vein].buffers[0][bottom..];
        if let Some(y) = (first..=last).rev().find(|&y| column[(y - min_y) as usize] > 0.0) {
            return Some(y);
        }
        (low..first).rev().find(|&y| self.ore_density_at(vein, 0, y) > 0.0)
    }

    pub(super) fn ore_density(&mut self, vein: usize, buffer: usize) -> f32 {
        self.ore_density_at(vein, buffer, self.block_y)
    }

    pub(super) fn ore_density_at(&mut self, vein: usize, buffer: usize, y: i32) -> f32 {
        let (x, z) = (self.block_x, self.block_z);
        let slab = &self.ore_slabs[vein];
        if buffer == 0
            && let Some(gate) = slab.gate
            && !gate.holds(y)
        {
            return gate.outside;
        }
        if let Some(index) = slab.volume.and_then(|volume| volume.index_of_block(x, y, z)) {
            return slab.buffers[buffer][index];
        }
        let vein = &self.system.ore_veins[vein];
        let function = if buffer == 0 { vein.density } else { vein.richness };
        self.state.sample(self.samplers, function, x, y, z)
    }

    pub(super) fn sample(&mut self, function: Function) -> f32 {
        self.state.sample(self.samplers, function, self.block_x, self.block_y, self.block_z)
    }

    pub(super) fn resolve(&self, anchor: Anchor) -> i32 {
        self.state.anchors().resolve(anchor)
    }
}
