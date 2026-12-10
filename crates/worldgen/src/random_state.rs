use std::sync::Mutex;

use crate::compile::{Compiler, Function};
use crate::context::{BufferPool, SamplerContext};
use crate::definition::SettingsDef;
use crate::material::MaterialSystem;
use crate::providers::Generation;
use crate::sampler::Program;
use crate::seeding::{Positional, Seeding};
use crate::volume::Volume;

pub struct SpawnBound {
    pub function: Function,
    pub min: i64,
    pub max: i64,
}

pub struct RandomState {
    seed: i64,
    program: Program,
    router: [Function; 8],
    aquifers: Option<[Function; 6]>,
    aquifer_random: Positional,
    materials: MaterialSystem,
    spawn_target: Vec<Vec<SpawnBound>>,
    anchors: Generation,
    buffer_pools: Mutex<Vec<BufferPool>>,
}

const AQUIFER_RANDOM: &str = "minecraft:aquifer";
const CHUNK_SURFACE_LEVEL: usize = 6;
const FINAL_DENSITY: usize = 7;
const MAX_BUFFER_POOLS: usize = 16;

impl RandomState {
    pub fn new(seed: i64, settings: &SettingsDef) -> RandomState {
        let anchors = Generation { min_y: settings.min_y, depth: settings.height, sea_level: settings.sea_level };
        RandomState::for_level(seed, settings, anchors)
    }

    pub fn for_level(seed: i64, settings: &SettingsDef, anchors: Generation) -> RandomState {
        let seeding = Seeding::new(seed, settings.legacy_random_source);
        let mut compiler = Compiler::new(&seeding, anchors);
        let mut compile = |def| compiler.compile(def);
        let router = settings.router.map(&mut compile);
        let aquifers = settings.aquifers.map(|aquifers| aquifers.map(&mut compile));
        let materials = MaterialSystem::new(&seeding, &mut compiler, settings, router[CHUNK_SURFACE_LEVEL]);
        let spawn_target = settings
            .spawn_target
            .iter()
            .map(|point| point.iter().map(|bound| SpawnBound { function: compiler.compile(bound.function), min: bound.min, max: bound.max }).collect())
            .collect();
        RandomState {
            seed,
            program: compiler.finish(),
            router,
            aquifers,
            aquifer_random: seeding.random_factory(AQUIFER_RANDOM),
            materials,
            spawn_target,
            anchors,
            buffer_pools: Mutex::new(Vec::new()),
        }
    }

    pub fn cached_context<'c>(&self) -> SamplerContext<'c> {
        let pool = self.buffer_pools.lock().expect("no thread panics holding the pools").pop();
        SamplerContext::cached_in(pool.unwrap_or_default())
    }

    pub fn release_context(&self, ctx: SamplerContext) {
        let pool = ctx.into_pool();
        let mut pools = self.buffer_pools.lock().expect("no thread panics holding the pools");
        if pools.len() < MAX_BUFFER_POOLS {
            pools.push(pool);
        }
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    pub fn anchors(&self) -> Generation {
        self.anchors
    }

    pub fn router(&self) -> &[Function; 8] {
        &self.router
    }

    pub fn aquifers(&self) -> Option<&[Function; 6]> {
        self.aquifers.as_ref()
    }

    pub fn climate(&self) -> [Function; 6] {
        [0, 1, 2, 3, 4, 5].map(|index| self.router[index])
    }

    pub fn final_density(&self) -> Function {
        self.router[FINAL_DENSITY]
    }

    pub fn aquifer_random(&self) -> Positional {
        self.aquifer_random
    }

    pub fn spawn_target(&self) -> &[Vec<SpawnBound>] {
        &self.spawn_target
    }

    pub fn materials(&self) -> &MaterialSystem {
        &self.materials
    }

    pub fn sample(&self, ctx: &mut SamplerContext, function: Function, x: i32, y: i32, z: i32) -> f32 {
        self.program.sample(ctx, function.node, x, y, z)
    }

    pub fn sample_volume(&self, ctx: &mut SamplerContext, function: Function, out: &mut [f32], volume: &Volume) {
        assert!(out.len() == volume.len(), "the buffer doesn't fit the volume");
        self.program.sample_volume(ctx, function.node, out, volume);
    }
}
