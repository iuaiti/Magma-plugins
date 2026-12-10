use std::sync::OnceLock;

use calcite_data::{Block, BlockState, poi_type_of_state};

use crate::biome::Biome;
use crate::biome_manager::BiomeMask;
use crate::block_entity::BlockEntity;
use crate::chunk::{ChunkEntity, HeightmapKind, ProtoChunk};
use crate::feature::traits::{Fluid, FluidKind, fluid};
use crate::ticks::Tick;
use crate::providers::{Generation, GeneratorShape};
use crate::seeding::AnyRandom;
use calcite_random::{LegacyRandom, PositionalRandomFactory, RandomSource, XoroshiroRandom};

pub const UPDATE_KNOWN_SHAPE: u32 = 16;
const UNLIT_SKY: i32 = 15;
const BLOCK_ENTITY_TYPES: &str = "minecraft:block_entity_type";
const REGION_RANDOM: &str = "minecraft:worldgen_region_random";

struct Known {
    void_air: BlockState,
    brown_mushroom: Block,
    red_mushroom: Block,
    soul_sand: Block,
    magma_block: Block,
}

fn known() -> &'static Known {
    static KNOWN: OnceLock<Known> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let block = |name: &str| Block::from_name(name).unwrap_or_else(|| panic!("the block {name} exists"));
        Known {
            void_air: block("minecraft:void_air").default_state(),
            brown_mushroom: block("minecraft:brown_mushroom"),
            red_mushroom: block("minecraft:red_mushroom"),
            soul_sand: block("minecraft:soul_sand"),
            magma_block: block("minecraft:magma_block"),
        }
    })
}

pub trait RegionLight {
    fn block_light(&self, position: [i32; 3]) -> i32;
    fn raw_brightness(&self, position: [i32; 3]) -> i32;
}

pub struct Region<'a> {
    chunks: &'a mut [ProtoChunk],
    light: Option<&'a dyn RegionLight>,
    center: [i32; 2],
    min_y: i32,
    height: i32,
    sea_level: i32,
    seed: i64,
    possible_biomes: BiomeMask,
    uncached_biome: Option<&'a dyn Fn([i32; 3]) -> Biome>,
    generation: Generation,
    legacy: bool,
    level_random: Option<AnyRandom>,
    gen_depth: i32,
    errors: Vec<String>,
    warnings: Vec<String>,
}

impl<'a> Region<'a> {
    pub fn new(seed: i64, shape: GeneratorShape, chunks: &'a mut [ProtoChunk]) -> Region<'a> {
        assert_eq!(chunks.len(), 9, "a region holds the 3x3 chunks around its center");
        let center = [chunks[4].x(), chunks[4].z()];
        let generation = shape.generation(chunks[4].min_y(), chunks[4].height());
        let sea_level = shape.sea_level;
        let mut possible_biomes = BiomeMask::empty();
        for chunk in chunks.iter() {
            chunk.add_possible_biomes(&mut possible_biomes);
        }
        let (min_y, height) = (chunks[4].min_y(), chunks[4].height());
        Region {
            chunks,
            light: None,
            center,
            min_y,
            height,
            sea_level,
            seed,
            possible_biomes,
            uncached_biome: None,
            generation,
            legacy: shape.legacy_random_source,
            level_random: None,
            gen_depth: shape.height,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn level_random(&mut self) -> &mut AnyRandom {
        let [x, z] = self.center;
        let (seed, legacy) = (self.seed, self.legacy);
        self.level_random.get_or_insert_with(|| {
            let mut world = if legacy {
                AnyRandom::Legacy(LegacyRandom::new(seed))
            } else {
                AnyRandom::Xoroshiro(XoroshiroRandom::new(seed))
            };
            world.fork_positional().from_hash_of(REGION_RANDOM).fork_positional().at(x << 4, 0, z << 4)
        })
    }

    pub fn gen_depth(&self) -> i32 {
        self.gen_depth
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    pub fn center(&self) -> [i32; 2] {
        self.center
    }

    pub fn sea_level(&self) -> i32 {
        self.sea_level
    }

    pub fn generation(&self) -> &Generation {
        &self.generation
    }

    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    pub fn max_y(&self) -> i32 {
        self.min_y + self.height - 1
    }

    pub fn is_outside_build_height(&self, y: i32) -> bool {
        y < self.min_y || y > self.max_y()
    }

    pub fn chunks(&self) -> &[ProtoChunk] {
        self.chunks
    }

    fn index(&self, [x, _, z]: [i32; 3]) -> Option<usize> {
        let dx = (x >> 4) - self.center[0] + 1;
        let dz = (z >> 4) - self.center[1] + 1;
        ((0..3).contains(&dx) && (0..3).contains(&dz)).then_some((dz * 3 + dx) as usize)
    }

    pub fn block(&self, position: [i32; 3]) -> BlockState {
        let [x, y, z] = position;
        match self.index(position) {
            Some(index) => self.chunks[index].block_state(x, y, z),
            None if self.is_outside_build_height(y) => known().void_air,
            None => BlockState::AIR,
        }
    }

    pub fn section_block(&self, position: [i32; 3]) -> BlockState {
        if self.is_outside_build_height(position[1]) {
            return BlockState::AIR;
        }
        self.block(position)
    }

    pub fn fluid(&self, position: [i32; 3]) -> Fluid {
        fluid(self.block(position))
    }

    pub fn with_light(mut self, light: &'a dyn RegionLight) -> Region<'a> {
        self.light = Some(light);
        self
    }

    pub fn raw_brightness(&self, position: [i32; 3]) -> i32 {
        self.light.map_or(UNLIT_SKY, |light| light.raw_brightness(position))
    }

    pub fn block_light(&self, position: [i32; 3]) -> i32 {
        self.light.map_or(0, |light| light.block_light(position))
    }

    pub fn is_empty_block(&self, position: [i32; 3]) -> bool {
        self.block(position).is_air()
    }

    pub fn height(&self, kind: HeightmapKind, x: i32, z: i32) -> i32 {
        match self.index([x, 0, z]) {
            Some(index) => self.chunks[index].first_available(kind, x & 15, z & 15),
            None => self.min_y,
        }
    }

    pub fn with_uncached_biome(mut self, uncached_biome: &'a dyn Fn([i32; 3]) -> Biome) -> Region<'a> {
        self.uncached_biome = Some(uncached_biome);
        self
    }

    pub fn possible_biomes(&self) -> &BiomeMask {
        &self.possible_biomes
    }

    pub fn biome(&self, position: [i32; 3]) -> Biome {
        let [x, y, z] = position;
        match self.index(position) {
            Some(index) => self.chunks[index].biome(x, y, z),
            None => (self.uncached_biome.expect("biomes outside a region come from the level"))(position),
        }
    }

    pub fn ensure_can_write(&self, position: [i32; 3]) -> bool {
        self.writable(position).is_some()
    }

    fn writable(&self, position: [i32; 3]) -> Option<usize> {
        let index = self.index(position)?;
        let center = &self.chunks[4];
        let y = position[1];
        let outside = center.is_upgrading() && (y < center.generation_min_y() || y > center.generation_max_y());
        (!outside).then_some(index)
    }

    pub fn set_block(&mut self, position: [i32; 3], state: BlockState, flags: u32) -> bool {
        let Some(index) = self.writable(position) else {
            return false;
        };
        let [x, y, z] = position;
        let chunk = &mut self.chunks[index];
        let previous = chunk.set_block(x, y, z, state);
        if poi_type_of_state(u32::from(previous.id())) != poi_type_of_state(u32::from(state.id())) {
            chunk.note_poi_change((position, previous, state));
        }
        if state.has_block_entity() {
            if chunk.block_entities().get(&position).is_none_or(|entity| *entity == BlockEntity::Pending) {
                chunk.set_block_entity(position, BlockEntity::Pending);
            }
        } else if previous.has_block_entity() {
            chunk.remove_block_entity(position);
        }
        if flags & UPDATE_KNOWN_SHAPE == 0
            && let Some(marked) = post_process_position(state, position)
        {
            self.mark_for_post_processing(marked);
        }
        true
    }

    pub fn set_section_block(&mut self, position: [i32; 3], state: BlockState) {
        if let Some(index) = self.index(position) {
            let [x, y, z] = position;
            self.chunks[index].set_block_state(x, y, z, state);
        }
    }

    pub fn safe_set_block(&mut self, position: [i32; 3], state: BlockState, can_replace: impl Fn(BlockState) -> bool) {
        if can_replace(self.block(position)) {
            self.set_block(position, state, 2);
        }
    }

    pub fn mark_above_for_post_processing(&mut self, [x, y, z]: [i32; 3]) {
        for above in y + 1..=y + 2 {
            if self.block([x, above, z]).is_air() {
                return;
            }
            self.mark_for_post_processing([x, above, z]);
        }
    }

    pub fn schedule_block_tick(&mut self, position: [i32; 3], block: Block) {
        if let Some(index) = self.index(position) {
            let tick = Tick { kind: block.id(), position, priority: 0, delay: 0 };
            self.chunks[index].block_ticks_mut().schedule(tick);
        }
    }

    pub fn has_block_tick(&self, position: [i32; 3], block: Block) -> bool {
        self.index(position).is_some_and(|index| self.chunks[index].block_ticks().has(block.id(), position))
    }

    pub fn schedule_fluid_tick(&mut self, position: [i32; 3], fluid: FluidKind) {
        if let Some(index) = self.index(position) {
            let tick = Tick { kind: fluid as u16, position, priority: 0, delay: 0 };
            self.chunks[index].fluid_ticks_mut().schedule(tick);
        }
    }

    pub fn block_entity(&mut self, position: [i32; 3]) -> Option<&mut BlockEntity> {
        let index = self.index(position)?;
        let state = self.block(position);
        let chunk = &mut self.chunks[index];
        let entity = chunk.block_entity_mut(position)?;
        if *entity == BlockEntity::Pending {
            *entity = loaded(state)?;
        }
        Some(entity)
    }

    pub fn add_entity(&mut self, entity: ChunkEntity) {
        let [x, y, z] = entity.position.map(|value| value.floor() as i32);
        if let Some(index) = self.index([x, y, z]) {
            self.chunks[index].add_entity(entity);
        }
    }

    pub fn log_error(&mut self, message: String) {
        self.errors.push(message);
    }

    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }

    pub fn log_warning(&mut self, message: String) {
        self.warnings.push(message);
    }

    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }

    pub fn mark_for_post_processing(&mut self, position: [i32; 3]) {
        if let Some(index) = self.index(position) {
            let [x, y, z] = position;
            self.chunks[index].mark_for_post_processing(x, y, z);
        }
    }
}

fn loaded(state: BlockState) -> Option<BlockEntity> {
    static KINDS: OnceLock<[u16; 4]> = OnceLock::new();
    let [chest, spawner, beehive, gateway] = *KINDS.get_or_init(|| {
        let registry = calcite_data::registry(BLOCK_ENTITY_TYPES).expect("block entity types are a registry");
        let id = |name: &str| registry.id_of(name).unwrap_or_else(|| panic!("{name} is a block entity type")) as u16;
        [id("minecraft:chest"), id("minecraft:mob_spawner"), id("minecraft:beehive"), id("minecraft:end_gateway")]
    });
    let kind = state.block_entity_type()?;
    Some(if kind == chest {
        BlockEntity::Container { kind, loot_table: None }
    } else if kind == spawner {
        BlockEntity::Spawner { entity: None }
    } else if kind == beehive {
        BlockEntity::Beehive { bees: Vec::new() }
    } else if kind == gateway {
        BlockEntity::Gateway { exit: None, exact: false }
    } else {
        BlockEntity::Other(kind)
    })
}

fn post_process_position(state: BlockState, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
    let known = known();
    let block = state.block();
    if block == known.brown_mushroom || block == known.red_mushroom {
        Some([x, y, z])
    } else if block == known.soul_sand || block == known.magma_block {
        Some([x, y + 1, z])
    } else {
        None
    }
}
