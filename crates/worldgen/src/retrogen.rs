use std::sync::OnceLock;

use calcite_data::{Block, BlockState};

use crate::biome::Biome;
use crate::blending::OldArea;
use crate::chunk::{ChunkBiomes, ProtoChunk};
use crate::tags::LiveIds;

pub const UPGRADE_MIN_Y: i32 = -64;
pub const UPGRADE_HEIGHT: i32 = 64;
const MAX_GENERATED_BEDROCK_Y: i32 = 4;
const BIOME_REGISTRY: &str = "minecraft:worldgen/biome";
const RETAINED_BIOMES: &str = "minecraft:generated_in_below_zero_retrogen";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Retrogen {
    missing_bedrock: Vec<u64>,
}

impl Retrogen {
    pub fn new(missing_bedrock: Vec<u64>) -> Retrogen {
        Retrogen { missing_bedrock }
    }

    pub fn has_bedrock_holes(&self) -> bool {
        self.missing_bedrock.iter().any(|&word| word != 0)
    }

    pub fn has_bedrock_hole(&self, x: i32, z: i32) -> bool {
        let bit = ((z & 15) * 16 + (x & 15)) as usize;
        self.missing_bedrock.get(bit / 64).is_some_and(|word| word >> (bit % 64) & 1 != 0)
    }
}

fn retained(biome: Biome) -> bool {
    static RETAINED: OnceLock<LiveIds> = OnceLock::new();
    RETAINED.get_or_init(|| LiveIds::load(BIOME_REGISTRY, RETAINED_BIOMES)).ids().contains(&u32::from(biome))
}

pub fn retrogen_biome(old: Option<&ChunkBiomes>, [x, _, z]: [i32; 3], noise_biome: Biome) -> Biome {
    match old {
        Some(old) if !retained(noise_biome) => old.noise_biome([x, 0, z]),
        _ => noise_biome,
    }
}

fn state(name: &str) -> BlockState {
    Block::from_name(name).unwrap_or_else(|| panic!("{name} is a block")).default_state()
}

pub fn replace_old_bedrock(chunk: &mut ProtoChunk) {
    let bedrock = state("minecraft:bedrock").block();
    let deepslate = state("minecraft:deepslate");
    for z in 0..16 {
        for y in 0..=MAX_GENERATED_BEDROCK_Y {
            for x in 0..16 {
                if chunk.block_state(x, y, z).block() == bedrock {
                    chunk.set_block(x, y, z, deepslate);
                }
            }
        }
    }
}

pub fn apply_bedrock_mask(retrogen: &Retrogen, chunk: &mut ProtoChunk) {
    let (min_y, max_y) = (chunk.generation_min_y(), chunk.generation_max_y());
    for x in 0..16 {
        for z in 0..16 {
            if retrogen.has_bedrock_hole(x, z) {
                for y in min_y..=max_y {
                    chunk.set_block(x, y, z, BlockState::AIR);
                }
            }
        }
    }
}

pub fn finish_terrain(chunk: &mut ProtoChunk) {
    let Some(retrogen) = chunk.retrogen().cloned() else {
        return;
    };
    replace_old_bedrock(chunk);
    if retrogen.has_bedrock_holes() {
        apply_bedrock_mask(&retrogen, chunk);
    }
}

impl ProtoChunk {
    pub fn retrogen(&self) -> Option<&Retrogen> {
        self.retrogen.as_ref()
    }

    pub fn set_retrogen(&mut self, retrogen: Option<Retrogen>) {
        self.retrogen = retrogen;
    }

    pub fn is_upgrading(&self) -> bool {
        self.retrogen.is_some()
    }

    pub fn generation_min_y(&self) -> i32 {
        if self.is_upgrading() { UPGRADE_MIN_Y } else { self.min_y() }
    }

    pub fn generation_height(&self) -> i32 {
        if self.is_upgrading() { UPGRADE_HEIGHT } else { self.height() }
    }

    pub fn generation_max_y(&self) -> i32 {
        self.generation_min_y() + self.generation_height() - 1
    }

    pub fn old_area(&self) -> Option<OldArea> {
        self.old_area
    }

    pub fn is_old_noise_generation(&self) -> bool {
        self.old_area.is_some()
    }

    pub fn set_old_area(&mut self, area: Option<OldArea>) {
        self.old_area = area;
    }
}
