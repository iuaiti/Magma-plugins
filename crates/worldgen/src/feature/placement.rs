use std::sync::OnceLock;

use calcite_data::{Block, BlockState};
use calcite_java::JavaException;
use calcite_random::RandomSource;

use crate::biome::{Biome, biome_names};
use crate::chunk::HeightmapKind;
use crate::feature::defs::{ModifierDef, PlacedId, biome_features};
use crate::feature::level::{FeatureLevel, LevelReader};
use crate::temperature::biome_info_noise;

const ILLEGAL_STATE: &str = "java.lang.IllegalStateException";
const UNREGISTERED_BIOME_CHECK: &str = "Tried to biome check an unregistered feature, or a feature that should not restrict the biome";

pub type HasFeature<'f> = dyn Fn(Biome, PlacedId) -> bool + Sync + 'f;

type Top<'c> = Option<(PlacedId, &'c HasFeature<'c>)>;

pub fn place<L: FeatureLevel>(level: &mut L, random: &mut L::Random, placed: PlacedId, origin: [i32; 3], biome_check: Option<&HasFeature<'_>>) -> bool {
    let def = crate::feature::defs::placed_def(placed);
    if def.placement.is_empty() {
        return level.place_feature(random, def.feature, origin);
    }
    let top = biome_check.map(|has| (placed, has));
    apply(level, random, placed, top, 0, origin)
}

fn apply<L: FeatureLevel>(
    level: &mut L,
    random: &mut L::Random,
    placed: PlacedId,
    top: Top,
    index: usize,
    position: [i32; 3],
) -> bool {
    let def = crate::feature::defs::placed_def(placed);
    let mut outputs = Vec::new();
    modify(&def.placement[index], level, random, top, position, &mut outputs);
    let mut placed_any = false;
    for output in outputs {
        placed_any |= if index + 1 < def.placement.len() {
            apply(level, random, placed, top, index + 1, output)
        } else {
            level.place_feature(random, def.feature, output)
        };
    }
    placed_any
}

fn modify<L: LevelReader + ?Sized>(
    modifier: &ModifierDef,
    region: &L,
    random: &mut impl RandomSource,
    top: Top,
    [x, y, z]: [i32; 3],
    out: &mut Vec<[i32; 3]>,
) {
    let repeat = |count: i32, out: &mut Vec<[i32; 3]>| {
        for _ in 0..count {
            out.push([x, y, z]);
        }
    };
    match modifier {
        ModifierDef::Biome => {
            let Some((feature, has)) = top else {
                JavaException::throw(ILLEGAL_STATE, UNREGISTERED_BIOME_CHECK);
            };
            if has(region.biome([x, y, z]), feature) {
                out.push([x, y, z]);
            }
        }
        ModifierDef::InSquare => {
            let x = random.next_int_bounded(16) + x;
            let z = random.next_int_bounded(16) + z;
            out.push([x, y, z]);
        }
        ModifierDef::Count(count) => repeat(count.sample(random), out),
        ModifierDef::CountOnEveryLayer(count) => count_on_every_layer(count, region, random, [x, y, z], out),
        ModifierDef::Rarity(chance) => {
            if random.next_float() < 1.0 / *chance as f32 {
                out.push([x, y, z]);
            }
        }
        ModifierDef::RandomChance(chance) => {
            if random.next_float() < *chance {
                out.push([x, y, z]);
            }
        }
        ModifierDef::HeightRange(height) => out.push([x, height.sample(random, &region.generation()), z]),
        ModifierDef::Heightmap(kind) => {
            let height = region.height(*kind, x, z);
            if height > region.min_y() {
                out.push([x, height, z]);
            }
        }
        ModifierDef::Filter(predicate) => {
            if predicate.test(region, [x, y, z]) {
                out.push([x, y, z]);
            }
        }
        ModifierDef::SurfaceWaterDepth(max) => {
            let floor = region.height(HeightmapKind::OceanFloor, x, z);
            let surface = region.height(HeightmapKind::WorldSurface, x, z);
            if surface - floor <= *max {
                out.push([x, y, z]);
            }
        }
        ModifierDef::SurfaceRelative { heightmap, min, max } => {
            let surface = i64::from(region.height(*heightmap, x, z));
            if surface + i64::from(*min) <= i64::from(y) && i64::from(y) <= surface + i64::from(*max) {
                out.push([x, y, z]);
            }
        }
        ModifierDef::NoiseBasedCount { ratio, factor, offset } => {
            let noise = f64::from(biome_info_noise(f64::from(x) / factor, f64::from(z) / factor));
            repeat(((noise + offset) * f64::from(*ratio)).ceil() as i32, out);
        }
        ModifierDef::NoiseThresholdCount { level, below, above } => {
            let noise = f64::from(biome_info_noise(f64::from(x) / 200.0, f64::from(z) / 200.0));
            repeat(if noise < *level { *below } else { *above }, out);
        }
        ModifierDef::Cuboid { xz_size, y_size, edges, interior } => {
            let height = y_size.sample(random);
            let width = xz_size.sample(random);
            let length = xz_size.sample(random);
            for dx in 0..width {
                for dy in 0..height {
                    for dz in 0..length {
                        let x_edge = dx == 0 || dx == width - 1;
                        let y_edge = dy == 0 || dy == height - 1;
                        let z_edge = dz == 0 || dz == length - 1;
                        if (*edges || !(x_edge && y_edge)) && (*edges || !(z_edge && y_edge)) && (*edges || !(x_edge && z_edge))
                            && (*interior || x_edge || y_edge || z_edge)
                        {
                            out.push([x + dx, y + dy, z + dz]);
                        }
                    }
                }
            }
        }
        ModifierDef::EnvironmentScan { up, target, allowed, max_steps } => {
            let step = if *up { 1 } else { -1 };
            let mut position = [x, y, z];
            if !allowed.test(region, position) {
                return;
            }
            for _ in 0..*max_steps {
                if target.test(region, position) {
                    out.push(position);
                    return;
                }
                position[1] += step;
                if region.is_outside_build_height(position[1]) {
                    return;
                }
                if !allowed.test(region, position) {
                    break;
                }
            }
            if target.test(region, position) {
                out.push(position);
            }
        }
        ModifierDef::Offset([dx, dy, dz]) => {
            let dx = dx.sample(random);
            let dy = dy.sample(random);
            let dz = dz.sample(random);
            out.push([x + dx, y + dy, z + dz]);
        }
        ModifierDef::RandomlySelected(list) => {
            let chosen = &list[random.next_int_bounded(list.len() as i32) as usize];
            modify(chosen, region, random, top, [x, y, z], out);
        }
        ModifierDef::Fixed(positions) => {
            for &position in positions.iter() {
                if position[0] >> 4 == x >> 4 && position[2] >> 4 == z >> 4 {
                    out.push(position);
                }
            }
        }
    }
}

fn count_on_every_layer<L: LevelReader + ?Sized>(
    count: &crate::feature::defs::IntDef,
    region: &L,
    random: &mut impl RandomSource,
    [x, _, z]: [i32; 3],
    out: &mut Vec<[i32; 3]>,
) {
    let mut layer = 0;
    loop {
        let mut found = false;
        let mut index = 0;
        while index < count.sample(random) {
            let column_x = random.next_int_bounded(16) + x;
            let column_z = random.next_int_bounded(16) + z;
            let start = region.height(HeightmapKind::MotionBlocking, column_x, column_z);
            if let Some(y) = on_ground(region, column_x, start, column_z, layer) {
                out.push([column_x, y, column_z]);
                found = true;
            }
            index += 1;
        }
        layer += 1;
        if !found {
            break;
        }
    }
}

fn on_ground<L: LevelReader + ?Sized>(region: &L, x: i32, start: i32, z: i32, wanted: i32) -> Option<i32> {
    let bedrock = bedrock();
    let mut layer = 0;
    let mut current = region.block([x, start, z]);
    let mut y = start;
    while y > region.min_y() {
        let below = region.block([x, y - 1, z]);
        if !is_empty(below) && is_empty(current) && below.block() != bedrock {
            if layer == wanted {
                return Some(y);
            }
            layer += 1;
        }
        current = below;
        y -= 1;
    }
    None
}

fn bedrock() -> Block {
    static BEDROCK: OnceLock<Block> = OnceLock::new();
    *BEDROCK.get_or_init(|| Block::from_name("minecraft:bedrock").expect("bedrock is a block"))
}

fn is_empty(state: BlockState) -> bool {
    static FLUIDS: OnceLock<[Block; 2]> = OnceLock::new();
    let [water, lava] = FLUIDS.get_or_init(|| {
        let block = |name: &str| Block::from_name(name).unwrap_or_else(|| panic!("{name} is a block"));
        [block("minecraft:water"), block("minecraft:lava")]
    });
    state.is_air() || state.block() == *water || state.block() == *lava
}

pub fn biome_has_feature(biome: Biome, placed: PlacedId) -> bool {
    static SETS: OnceLock<Vec<OnceLock<Vec<u64>>>> = OnceLock::new();
    let sets = SETS.get_or_init(|| (0..biome_names().len()).map(|_| OnceLock::new()).collect());
    let set = sets[usize::from(biome)].get_or_init(|| {
        let mut set = vec![0u64; crate::feature::defs::placed().len().div_ceil(64)];
        for step in biome_features(biome).steps {
            for &feature in step.members().iter() {
                set[usize::from(feature) / 64] |= 1 << (feature % 64);
            }
        }
        set
    });
    set[usize::from(placed) / 64] & 1 << (placed % 64) != 0
}
