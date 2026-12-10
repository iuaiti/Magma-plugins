#[path = "support/chunk_print.rs"]
mod chunk_print;
#[path = "support/flat.rs"]
mod flat;
#[path = "support/placing.rs"]
mod placing;

use std::collections::HashSet;
use std::time::Duration;

use calcite_parity::{compare_lines, run_java};
use calcite_structures::place::ported_structures;
use calcite_structures::references::summaries;
use calcite_structures::{Beardifier, Dimension, StructureState, create_references};
use calcite_worldgen::definition::settings;
use calcite_worldgen::feature::Decorator;
use calcite_worldgen::biome_manager::obfuscate_seed;
use calcite_worldgen::{BiomeSource, CachedBiomes, CarverBiomes, LastResult, NoiseGenerator, NoiseGrid, ParameterList, ProtoChunk, RandomState};

use placing::{Collected, Placing, Starts, Timing, place_targets, starts_in};

struct Run {
    dimension: &'static str,
    seed: i64,
    radius: i32,
}

const RUNS: [Run; 8] = [
    Run { dimension: "overworld", seed: 0, radius: 160 },
    Run { dimension: "overworld", seed: 8, radius: 40 },
    Run { dimension: "overworld", seed: 1, radius: 160 },
    Run { dimension: "overworld", seed: -8_935_476_845_738_935, radius: 120 },
    Run { dimension: "overworld", seed: 123_456_789, radius: 120 },
    Run { dimension: "nether", seed: 0, radius: 96 },
    Run { dimension: "nether", seed: 42, radius: 96 },
    Run { dimension: "end", seed: 0, radius: 96 },
];

struct Noise<'n> {
    seed: i64,
    state: &'n RandomState,
    noise: &'n NoiseGenerator,
    source: &'n BiomeSource<'n>,
    level: [i32; 2],
}

fn level(name: &str) -> [i32; 2] {
    match name {
        "overworld" => [-64, 384],
        _ => [0, 256],
    }
}

fn terrain(noise: &Noise, last: &mut LastResult, generated: &Starts, [x, z]: [i32; 2]) -> Vec<ProtoChunk> {
    let [min_y, height] = noise.level;
    let mut chunks: Vec<Option<ProtoChunk>> = (0..25)
        .map(|index| {
            let mut chunk = ProtoChunk::new(x + index % 5 - 2, z + index / 5 - 2, min_y, height);
            noise.source.create_noise_biomes(noise.state, None, &mut chunk, last);
            Some(chunk)
        })
        .collect();
    let around = |index: usize, k: usize| (index / 3 + k / 3) * 5 + index % 3 + k % 3;
    let grids: Vec<NoiseGrid> = (0..9)
        .map(|index| {
            let center = chunks[around(index, 4)].as_ref().expect("the chunk is here");
            let [center_x, center_z] = [center.x(), center.z()];
            NoiseGrid::gather([center_x, center_z], min_y >> 4, center.section_count(), |quart| {
                let k = (((quart[2] >> 2) - center_z + 1) * 3 + (quart[0] >> 2) - center_x + 1) as usize;
                let chunk = chunks[around(index, k)].as_ref().expect("the chunk is here");
                chunk.noise_biomes().expect("every chunk has noise biomes").noise_biome(quart)
            })
        })
        .collect();
    let mut region = Vec::new();
    let mut carver_biomes = CarverBiomes::default();
    for (index, grid) in grids.into_iter().enumerate() {
        let mut chunk = chunks[around(index, 4)].take().expect("each chunk gets its terrain once");
        let cached = CachedBiomes::new(grid, obfuscate_seed(noise.seed));
        chunk.fill_biomes(|min, _| cached.fill_section(min));
        let position = [chunk.x(), chunk.z()];
        let references = create_references(position, |source| summaries(starts_in(generated, source)));
        let beardifier = Beardifier::for_structures_in_chunk(position, &references, |structure, source| {
            starts_in(generated, source).iter().find(|start| start.structure == structure)
        });
        noise.noise.build_terrain(noise.state, (noise.source, last, &mut carver_biomes), (Some(&beardifier), None), &mut chunk);
        region.push(chunk);
    }
    region
}

fn run(run: &Run, list: &ParameterList, last: &mut LastResult, collected: Collected, timing: Timing) {
    let settings = settings(&format!("minecraft:{}", run.dimension)).expect("the settings exist");
    let state = RandomState::new(run.seed, settings);
    let generator = NoiseGenerator::new(settings);
    let source = match run.dimension {
        "end" => BiomeSource::the_end(),
        _ => BiomeSource::MultiNoise(list),
    };
    let dimension = Dimension::noise(&state, &generator, &source, level(run.dimension));
    let structure_state = StructureState::new(&dimension, run.seed);
    let decorator = Decorator::new(&source);
    let placing = Placing {
        name: run.dimension,
        seed: run.seed,
        radius: run.radius,
        dimension: &dimension,
        structure_state: &structure_state,
        decorator: &decorator,
        shape: generator.shape(),
    };
    let noise = Noise { seed: run.seed, state: &state, noise: &generator, source: &source, level: level(run.dimension) };
    let mut build = |generated: &Starts, target, last: &mut LastResult| terrain(&noise, last, generated, target);
    place_targets(&placing, last, (collected, timing), &mut build, &|| {});
}

#[test]
fn placed_structures_match_vanilla() {
    calcite_parity::install_reference();
    calcite_registries::install_vanilla();
    let structures: Vec<&str> = ported_structures().collect();
    let ported: HashSet<&str> = structures.iter().copied().collect();
    let overworld = ParameterList::preset("minecraft:overworld").expect("the overworld preset exists");
    let nether = ParameterList::preset("minecraft:nether").expect("the nether preset exists");
    let mut overworld_last = LastResult::default();
    let mut nether_last = LastResult::default();
    let mut end_last = LastResult::default();
    let mut out = Vec::new();
    let mut placement = Duration::ZERO;
    let mut placed_chunks = 0;
    for each in &RUNS {
        let (list, last) = match each.dimension {
            "nether" => (&nether, &mut nether_last),
            "end" => (&overworld, &mut end_last),
            _ => (&overworld, &mut overworld_last),
        };
        let timing = Timing { placement: &mut placement, placed_chunks: &mut placed_chunks, print: true };
        run(each, list, last, Collected { out: &mut out, ported: &ported }, timing);
    }
    for each in &flat::RUNS {
        let timing = Timing { placement: &mut placement, placed_chunks: &mut placed_chunks, print: true };
        flat::run(each, Collected { out: &mut out, ported: &ported }, timing);
    }
    let (mut placement, mut placed_chunks) = (Duration::ZERO, 0);
    let timing = Timing { placement: &mut placement, placed_chunks: &mut placed_chunks, print: false };
    run(&RUNS[0], &overworld, &mut overworld_last, Collected { out: &mut out, ported: &ported }, timing);
    let mut input = String::new();
    for name in &structures {
        input += &format!("structure {name}\n");
    }
    for each in &flat::RUNS {
        input += &format!("flat {} {} {} {}\n", each.name, each.seed, each.radius, each.json());
    }
    let lines = run_java(env!("CARGO_MANIFEST_DIR"), "tests/PlacementParity.java", &[], input.as_bytes());
    let (timings, vanilla): (Vec<String>, Vec<String>) = lines.into_iter().partition(|line| line.starts_with("timing"));
    for line in &timings {
        println!("{line}");
    }
    println!("timing ours place_structures {placed_chunks} chunks {:.1} ms", placement.as_secs_f64() * 1000.0);
    println!("ported structures: {}", structures.join(", "));
    let count = |marker: &str| out.iter().filter(|line| line.contains(marker)).count();
    println!(
        "coverage: {} block entities ({} loot containers, {} spawners), {} entities, {} fluid ticks",
        count(" block_entity "),
        count(" block_entity ") - count(" pending") - count("mob_spawner"),
        count("entity=minecraft:"),
        count(" entity minecraft:"),
        count(" tick fluid ")
    );
    let differing: Vec<_> = vanilla.iter().zip(&out).filter(|(expected, actual)| expected != actual).collect();
    for (expected, actual) in differing.iter().take(40) {
        println!("vanilla: {expected}\nours:    {actual}");
    }
    println!("{} of {} lines differ", differing.len(), vanilla.len());
    compare_lines(&vanilla, &out);
}
