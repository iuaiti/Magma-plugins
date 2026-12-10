#[path = "support/features.rs"]
mod features;


use features::{print, terrain};
use calcite_parity::{compare_lines, run_java};
use calcite_worldgen::definition::settings;
use calcite_worldgen::feature::{Decorator, Region};
use calcite_worldgen::{BiomeSource, CarverBiomes, LastResult, NoiseGenerator, ParameterList, RandomState};

const SEEDS: [i64; 6] = [0, 1, -1, 42, 123_456_789, -8_935_476_845_738_935];
const DIMENSIONS: [&str; 3] = ["overworld", "nether", "end"];
const CHUNKS: [[i32; 2]; 6] = [[0, 0], [-1, -1], [-3, -7], [5, 12], [100, -40], [-1_234_567, 1_500_000]];
const FEATURE_CHUNKS: [[i32; 2]; 15] = [
    [-136, 147],
    [5, -219],
    [37, -109],
    [26, -111],
    [-90, -143],
    [23, -19],
    [-1, -11],
    [41, 52],
    [-211, 205],
    [-39, -62],
    [-114, 145],
    [-32, -20],
    [-24, -24],
    [-12, 9],
    [0, 18],
];
const DECORATION_CHUNKS: [[i32; 2]; 8] = [[-65, -100], [-86, -86], [26, -86], [-79, -100], [-37, -93], [-37, 19], [-65, -51], [33, -30]];
const TREE_CHUNKS: [[i32; 2]; 24] = [
    [162, -204], [-144, -186], [-192, -150], [-36, -138], [144, -228], [138, -210], [162, -84], [-72, -234], [210, -114],
    [186, 66], [24, 192], [-78, -198], [-96, -102], [216, -54], [174, -216], [-126, -204], [180, -228], [180, -234],
    [168, -240], [174, -240], [168, -222], [174, -222], [-210, -156], [-234, -240],
];
const CAVE_CHUNKS: [[i32; 2]; 7] = [[-72, -240], [-66, -240], [54, -240], [48, -240], [-132, -234], [18, -234], [168, -210]];
const OCEAN_CHUNKS: [[i32; 2]; 8] = [[60, -228], [66, -228], [234, -90], [228, -84], [234, -84], [216, -84], [-210, 102], [-198, 114]];
const TEMPLATE_CHUNKS: [[i32; 2]; 9] = [[23, -17], [25, -18], [-26, 65], [-78, 22], [-82, 51], [-80, 25], [-85, 16], [-39, -154], [108, -157]];
const NETHER_CHUNKS: [[i32; 2]; 6] = [[-228, -240], [-216, -240], [-204, -240], [-174, -240], [-198, -240], [-222, -240]];
const END_CHUNKS: [[i32; 2]; 4] = [[2, 0], [-3, 0], [6, 0], [0, 2]];

struct Lists {
    overworld: ParameterList,
    nether: ParameterList,
    overworld_last: LastResult,
    nether_last: LastResult,
}

impl Lists {
    fn new() -> Lists {
        Lists {
            overworld: ParameterList::preset("minecraft:overworld").expect("the overworld preset exists"),
            nether: ParameterList::preset("minecraft:nether").expect("the nether preset exists"),
            overworld_last: LastResult::default(),
            nether_last: LastResult::default(),
        }
    }

    fn source(&mut self, name: &str) -> (BiomeSource<'_>, Option<&mut LastResult>) {
        match name {
            "nether" => (BiomeSource::MultiNoise(&self.nether), Some(&mut self.nether_last)),
            "end" => (BiomeSource::the_end(), None),
            _ => (BiomeSource::MultiNoise(&self.overworld), Some(&mut self.overworld_last)),
        }
    }
}

#[test]
fn features_match_vanilla() {
    calcite_parity::install_reference();
    calcite_registries::install_vanilla();
    let mut out = Vec::new();
    let mut lists = Lists::new();
    for seed in SEEDS {
        for name in DIMENSIONS {
            let settings = settings(&format!("minecraft:{name}")).expect("the settings exist");
            let state = RandomState::new(seed, settings);
            let generator = NoiseGenerator::new(settings);
            let decorator = Decorator::new(&lists.source(name).0);
            let mut positions = CHUNKS.to_vec();
            positions.push([(seed.wrapping_mul(31).rem_euclid(41) - 20) as i32, (seed.wrapping_mul(17).rem_euclid(37) - 18) as i32]);
            if seed == 0 && name == "end" {
                positions.extend(END_CHUNKS);
            }
            if seed == 0 && name == "nether" {
                positions.extend(NETHER_CHUNKS);
            }
            if seed == 0 && name == "overworld" {
                positions.extend(FEATURE_CHUNKS);
                positions.extend(DECORATION_CHUNKS);
                positions.extend(TREE_CHUNKS);
                positions.extend(CAVE_CHUNKS);
                positions.extend(OCEAN_CHUNKS);
                positions.extend(TEMPLATE_CHUNKS);
            }
            let mut carver_biomes = CarverBiomes::default();
            for pos in positions {
                let (source, last) = lists.source(name);
                let mut unused = LastResult::default();
                let last = last.unwrap_or(&mut unused);
                let mut chunks = terrain(seed, name, &state, &generator, &source, last, &mut carver_biomes, pos);
                let mut region = Region::new(seed, generator.shape(), &mut chunks);
                decorator.decorate(&mut region);
                for (index, chunk) in chunks.iter().enumerate() {
                    let offset = [index as i32 % 3 - 1, index as i32 / 3 - 1];
                    print(&mut out, &format!("{seed} {name} {},{} {},{}", pos[0], pos[1], offset[0], offset[1]), chunk);
                }
            }
        }
    }
    let vanilla = run_java(env!("CARGO_MANIFEST_DIR"), "tests/FeatureParity.java", &[], &[]);
    let count = |marker: &str| out.iter().filter(|line| line.contains(marker)).count();
    println!(
        "coverage: {} block entities ({} spawners, {} loot chests, {} beehives), {} entities, {} block ticks, {} fluid ticks",
        count(" block_entity "),
        count("entity=minecraft:"),
        count(" loot="),
        count(" bees="),
        count(" entity "),
        count(" tick block "),
        count(" tick fluid ")
    );
    let differing: Vec<_> = vanilla.iter().zip(&out).filter(|(expected, actual)| expected != actual).collect();
    for (expected, actual) in differing.iter().take(40) {
        println!("vanilla: {expected}\nours:    {actual}");
    }
    println!("{} of {} lines differ", differing.len(), vanilla.len());
    compare_lines(&vanilla, &out);
}
