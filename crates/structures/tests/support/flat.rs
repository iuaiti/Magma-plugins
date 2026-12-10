use calcite_data::Block;
use calcite_structures::definition::structure_sets;
use calcite_structures::{Dimension, StructureState};
use calcite_worldgen::biome::biome;
use calcite_worldgen::feature::Decorator;
use calcite_worldgen::flat::FLAT_SHAPE;
use calcite_worldgen::{BlockBiomes, ChunkStatus, FlatTerrain, HeightmapKind, LastResult, ProtoChunk};

use super::placing::{Collected, Placing, Starts, Timing, place_targets};

const LEVEL: [i32; 2] = [-64, 384];

pub struct FlatRun {
    pub name: &'static str,
    pub seed: i64,
    pub radius: i32,
    pub layers: &'static [(&'static str, usize)],
    pub biome: &'static str,
    pub lakes: bool,
    pub features: bool,
    pub overrides: Option<&'static [&'static str]>,
}

pub const RUNS: [FlatRun; 2] = [
    FlatRun {
        name: "flat_village",
        seed: 0,
        radius: 48,
        layers: &[("minecraft:bedrock", 1), ("minecraft:dirt", 2), ("minecraft:grass_block", 1), ("minecraft:snow", 1)],
        biome: "minecraft:plains",
        lakes: true,
        features: true,
        overrides: Some(&["minecraft:strongholds", "minecraft:villages"]),
    },
    FlatRun {
        name: "flat_desert",
        seed: 42,
        radius: 40,
        layers: &[("minecraft:bedrock", 1), ("minecraft:stone", 3), ("minecraft:sandstone", 1), ("minecraft:sand", 2)],
        biome: "minecraft:desert",
        lakes: false,
        features: false,
        overrides: None,
    },
];

impl FlatRun {
    pub fn json(&self) -> String {
        let layers: Vec<String> =
            self.layers.iter().map(|(block, height)| format!("{{\"block\":\"{block}\",\"height\":{height}}}")).collect();
        let overrides = self.overrides.map_or(String::new(), |sets| {
            let quoted: Vec<String> = sets.iter().map(|set| format!("\"{set}\"")).collect();
            format!(",\"structure_overrides\":[{}]", quoted.join(","))
        });
        format!(
            "{{\"layers\":[{}],\"biome\":\"{}\",\"lakes\":{},\"features\":{}{overrides}}}",
            layers.join(","),
            self.biome,
            self.lakes,
            self.features
        )
    }

    fn terrain(&self) -> FlatTerrain {
        let layers = self
            .layers
            .iter()
            .flat_map(|(block, height)| {
                let state = Block::from_name(block).unwrap_or_else(|| panic!("{block} is a block")).default_state();
                std::iter::repeat_n(state, *height)
            })
            .collect();
        FlatTerrain::new(layers, biome(self.biome), self.lakes, self.features)
    }

    fn overrides(&self) -> Option<Vec<usize>> {
        self.overrides.map(|sets| {
            sets.iter().map(|name| structure_sets().iter().position(|set| set.name == *name).expect("the structure set exists")).collect()
        })
    }
}

fn build(terrain: &FlatTerrain, [x, z]: [i32; 2]) -> Vec<ProtoChunk> {
    let [min_y, height] = LEVEL;
    (0..9)
        .map(|index| {
            let mut chunk = ProtoChunk::new(x + index % 3 - 1, z + index / 3 - 1, min_y, height);
            chunk.fill_biomes(|_, _| BlockBiomes::uniform(terrain.biome()));
            chunk.set_status(ChunkStatus::Biomes);
            for (layer, state) in terrain.terrain_layers(height as usize) {
                for block_x in 0..16 {
                    for block_z in 0..16 {
                        chunk.set_block(block_x, min_y + layer as i32, block_z, state);
                    }
                }
            }
            chunk.prime_heightmaps(&HeightmapKind::FINAL);
            chunk.set_status(ChunkStatus::Terrain);
            chunk
        })
        .collect()
}

pub fn run(run: &FlatRun, collected: Collected, timing: Timing) {
    let terrain = run.terrain();
    let dimension = Dimension::flat(&terrain, LEVEL);
    let structure_state = StructureState::flat(&dimension, run.seed, run.overrides().as_deref());
    let decorator = Decorator::flat(&terrain);
    let placing = Placing {
        name: run.name,
        seed: run.seed,
        radius: run.radius,
        dimension: &dimension,
        structure_state: &structure_state,
        decorator: &decorator,
        shape: FLAT_SHAPE,
    };
    let mut build_terrain = |_: &Starts, target, _: &mut LastResult| build(&terrain, target);
    let mut last = LastResult::default();
    place_targets(&placing, &mut last, (collected, timing), &mut build_terrain, &|| terrain.adjust());
}
