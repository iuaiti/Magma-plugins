use std::collections::HashMap;

use calcite_worldgen::biome_manager::obfuscate_seed;
use calcite_worldgen::definition::settings;
use calcite_worldgen::{BiomeSource, CachedBiomes, CarverBiomes, LastResult, NoiseGenerator, NoiseGrid, ParameterList, ProtoChunk, RandomState};

use super::world::TestChunk;

const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;

pub struct Terrain {
    list: ParameterList,
    last: LastResult,
    generator: NoiseGenerator,
    states: HashMap<i64, RandomState>,
}

impl Default for Terrain {
    fn default() -> Terrain {
        let overworld = settings("minecraft:overworld").expect("overworld settings exist");
        Terrain {
            list: ParameterList::preset("minecraft:overworld").expect("the overworld preset exists"),
            last: LastResult::default(),
            generator: NoiseGenerator::new(overworld),
            states: HashMap::new(),
        }
    }
}

impl Terrain {
    pub fn generate(&mut self, seed: i64, chunk_x: i32, chunk_z: i32) -> TestChunk {
        let settings = self.generator.settings();
        let state = self.states.entry(seed).or_insert_with(|| RandomState::new(seed, settings));
        let source = BiomeSource::MultiNoise(&self.list);
        let mut chunks: Vec<ProtoChunk> = (0..9)
            .map(|index| {
                let mut chunk = ProtoChunk::new(chunk_x + index % 3 - 1, chunk_z + index / 3 - 1, MIN_Y, HEIGHT);
                source.create_noise_biomes(state, None, &mut chunk, &mut self.last);
                chunk
            })
            .collect();
        let grid = NoiseGrid::gather([chunk_x, chunk_z], MIN_Y >> 4, (HEIGHT >> 4) as usize, |quart| {
            let slot = ((quart[2] >> 2) - chunk_z + 1) * 3 + (quart[0] >> 2) - chunk_x + 1;
            chunks[slot as usize].noise_biomes().expect("every neighbour has noise biomes").noise_biome(quart)
        });
        let cached = CachedBiomes::new(grid, obfuscate_seed(seed));
        let chunk = &mut chunks[4];
        chunk.fill_biomes(|min, _| cached.fill_section(min));
        self.generator.build_terrain(state, (&source, &mut self.last, &mut CarverBiomes::default()), (None, None), chunk);
        let mut lit = TestChunk::new(MIN_Y, HEIGHT);
        for index in 0..chunk.section_count() {
            let section = chunk.section(index);
            lit.copy_section(index, |x, y, z| section.block_state(x, y, z));
        }
        lit
    }
}
