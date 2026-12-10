use calcite_world::{Chunk, Container};
use calcite_worldgen::{Biome, ChunkBiomes, ProtoChunk};

pub enum NoiseSource<'a> {
    Grid(&'a ChunkBiomes),
    Raw(&'a ProtoChunk),
    Sections(&'a [Container], i32),
    Chunk(&'a Chunk),
}

impl NoiseSource<'_> {
    pub fn noise_biome(&self, [x, y, z]: [i32; 3]) -> Biome {
        match self {
            NoiseSource::Grid(grid) => grid.noise_biome([x, y, z]),
            NoiseSource::Raw(raw) => raw.biome(x << 2, y << 2, z << 2),
            NoiseSource::Sections(sections, min_y) => {
                let quart_y = (y - (min_y >> 2)).clamp(0, sections.len() as i32 * 4 - 1);
                let slot = ((quart_y & 3) << 4) | ((z & 3) << 2) | (x & 3);
                sections[(quart_y >> 2) as usize].get(slot as usize) as Biome
            }
            NoiseSource::Chunk(chunk) => chunk.biome([x << 2, y << 2, z << 2]) as Biome,
        }
    }
}
