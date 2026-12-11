use std::time::{Duration, Instant};

use calcite_worldgen::biome_manager::obfuscate_seed;
use calcite_worldgen::definition::settings;
use calcite_worldgen::{BiomeSource, CachedBiomes, CarverBiomes, LastResult, NoiseGenerator, NoiseGrid, ParameterList, ProtoChunk, RandomState};

const CHUNKS: i32 = 64;
const STEPS: [&str; 3] = ["create_noise_biomes", "create_biomes", "build_terrain"];

fn main() {
    let rounds: usize = std::env::args().nth(1).map_or(6, |rounds| rounds.parse().expect("rounds is a number"));
    let spacing: i32 = std::env::args().nth(2).map_or(3, |spacing| spacing.parse().expect("spacing is a number"));
    calcite_parity::install_reference();
    let settings = settings("minecraft:overworld").expect("overworld settings exist");
    let generator = NoiseGenerator::new(settings);
    let list = ParameterList::preset("minecraft:overworld").expect("the overworld preset exists");
    let source = BiomeSource::MultiNoise(&list);
    let mut last = LastResult::default();
    let mut best = [Duration::MAX; 3];
    for _ in 0..rounds {
        let mut totals = [Duration::ZERO; 3];
        let mut carver_biomes = CarverBiomes::default();
        let state = RandomState::new(0, settings);
        for index in 0..CHUNKS {
            let [x, z] = [index % 8 * spacing, index / 8 * spacing];
            let mut chunks: Vec<ProtoChunk> = Vec::new();
            for neighbor in 0..9 {
                let mut chunk = ProtoChunk::new(x + neighbor % 3 - 1, z + neighbor / 3 - 1, -64, 384);
                let start = Instant::now();
                source.create_noise_biomes(&state, None, &mut chunk, &mut last);
                if neighbor == 4 {
                    totals[0] += start.elapsed();
                }
                chunks.push(chunk);
            }
            let start = Instant::now();
            let grid = NoiseGrid::gather([x, z], -4, 24, |quart| {
                let slot = ((quart[2] >> 2) - z + 1) * 3 + (quart[0] >> 2) - x + 1;
                chunks[slot as usize].noise_biomes().expect("every neighbour has noise biomes").noise_biome(quart)
            });
            let cached = CachedBiomes::new(grid, obfuscate_seed(0));
            let chunk = &mut chunks[4];
            chunk.fill_biomes(|min, _| cached.fill_section(min));
            let upscaled = Instant::now();
            generator.build_terrain(&state, (&source, &mut last, &mut carver_biomes), (None, None), chunk);
            totals[1] += upscaled - start;
            totals[2] += upscaled.elapsed();
        }
        for (best, total) in best.iter_mut().zip(totals) {
            *best = (*best).min(total);
        }
    }
    for (step, total) in STEPS.iter().zip(best) {
        println!("{step} {:.3} ms", total.as_secs_f64() * 1000.0 / f64::from(CHUNKS));
    }
}
