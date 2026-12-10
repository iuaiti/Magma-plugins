use std::collections::HashMap;

use calcite_structures::beardifier::kernel;
use calcite_structures::definition::{structures, TerrainAdjustment};
use calcite_structures::references::summaries;
use calcite_structures::{Beardifier, Dimension, Generator, StructureStart, create_references};
use calcite_worldgen::biome_manager::obfuscate_seed;
use calcite_worldgen::{CachedBiomes, CarverBiomes, ContextSampler, HeightmapKind, LastResult, NoiseGrid, ProtoChunk};

const STARTS_PER_FAMILY: usize = 2;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn fnv(hash: u64, value: i64) -> u64 {
    (hash ^ (value as u64 & 0xFFFF_FFFF)).wrapping_mul(0x0100_0000_01b3)
}

pub fn kernel_line() -> String {
    let hash = kernel().iter().fold(FNV_OFFSET, |hash, value| fnv(hash, i64::from(value.to_bits() as i32)));
    format!("beard kernel {}", hash as i64)
}

fn family(name: &str) -> &str {
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    if path.starts_with("village_") {
        "village"
    } else if path.starts_with("abandoned_camp_") {
        "abandoned_camp"
    } else {
        path
    }
}

fn targets(starts: &[&StructureStart]) -> Vec<[i32; 2]> {
    let mut taken: HashMap<&str, usize> = HashMap::new();
    let mut targets = Vec::new();
    for start in starts {
        let definition = &structures()[start.structure];
        if definition.terrain_adaptation == TerrainAdjustment::None {
            continue;
        }
        let count = taken.entry(family(definition.name)).or_insert(0);
        *count += 1;
        if *count > STARTS_PER_FAMILY {
            continue;
        }
        let bb = start.bounding_box();
        let [center_x, _, center_z] = bb.center();
        for target in [[center_x >> 4, center_z >> 4], [bb.min_x >> 4, bb.min_z >> 4]] {
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
    }
    targets
}

pub fn run(
    out: &mut Vec<String>,
    prefix: &str,
    dimension: &Dimension,
    generated: &HashMap<[i32; 2], Vec<StructureStart>>,
    starts: &[&StructureStart],
    seed: i64,
    last: &mut LastResult,
) {
    let starts_in = |chunk: [i32; 2]| generated.get(&chunk).map_or(&[][..], Vec::as_slice);
    for target in targets(starts) {
        let line = format!("{prefix} beard {},{}", target[0], target[1]);
        let references = create_references(target, |source| summaries(starts_in(source)));
        let beardifier = Beardifier::for_structures_in_chunk(target, &references, |structure, source| {
            starts_in(source).iter().find(|start| start.structure == structure)
        });
        let [rigids, junctions] = beardifier.sizes();
        out.push(format!("{line} rigids={rigids} junctions={junctions}"));
        let Generator::Noise { state, noise: generator, biomes } = dimension.generator else {
            continue;
        };
        let settings = generator.settings();
        let min_y = settings.min_y.max(dimension.min_y);
        let max_y = (settings.min_y + settings.height).min(dimension.min_y + dimension.height);
        let mut hash = FNV_OFFSET;
        for x in target[0] << 4..(target[0] << 4) + 16 {
            for z in target[1] << 4..(target[1] << 4) + 16 {
                for y in min_y..max_y {
                    hash = fnv(hash, i64::from(beardifier.sample(x, y, z).to_bits() as i32));
                }
            }
        }
        out.push(format!("{line} density={}", hash as i64));
        let around: Vec<ProtoChunk> = (0..9)
            .map(|index| {
                let mut chunk = ProtoChunk::new(target[0] + index % 3 - 1, target[1] + index / 3 - 1, dimension.min_y, dimension.height);
                biomes.create_noise_biomes(state, None, &mut chunk, last);
                chunk
            })
            .collect();
        let grid = NoiseGrid::gather(target, dimension.min_y >> 4, around[4].section_count(), |quart| {
            let k = (((quart[2] >> 2) - target[1] + 1) * 3 + (quart[0] >> 2) - target[0] + 1) as usize;
            around[k].noise_biomes().expect("every chunk has noise biomes").noise_biome(quart)
        });
        let mut chunk = around.into_iter().nth(4).expect("the center is the fifth chunk");
        let cached = CachedBiomes::new(grid, obfuscate_seed(seed));
        chunk.fill_biomes(|min, _| cached.fill_section(min));
        generator.build_terrain(state, (biomes, last, &mut CarverBiomes::default()), (Some(&beardifier), None), &mut chunk);
        print(out, &line, &chunk);
    }
}

fn print(out: &mut Vec<String>, prefix: &str, chunk: &ProtoChunk) {
    for index in 0..chunk.section_count() {
        let section = chunk.section(index);
        let mut hash = FNV_OFFSET;
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    hash = fnv(hash, i64::from(section.block_state(x, y, z).id()));
                }
            }
        }
        out.push(format!("{prefix} section {} blocks={}", chunk.section_y(index), hash as i64));
    }
    for (kind, key) in HeightmapKind::WORLDGEN.into_iter().zip(["WORLD_SURFACE_WG", "OCEAN_FLOOR_WG"]) {
        let heights: Vec<String> = (0..16)
            .flat_map(|z| (0..16).map(move |x| [x, z]))
            .map(|[x, z]| chunk.first_available(kind, x, z).to_string())
            .collect();
        out.push(format!("{prefix} heightmap {key}={}", heights.join(",")));
    }
}
