use calcite_data::Block;
use calcite_worldgen::block_entity::BlockEntity;
use calcite_worldgen::biome_manager::obfuscate_seed;
use calcite_worldgen::{BiomeSource, CachedBiomes, CarverBiomes, HeightmapKind, LastResult, NoiseGenerator, NoiseGrid, ProtoChunk, RandomState};

const HEIGHTMAPS: [(HeightmapKind, &str); 6] = [
    (HeightmapKind::WorldSurfaceWg, "WORLD_SURFACE_WG"),
    (HeightmapKind::WorldSurface, "WORLD_SURFACE"),
    (HeightmapKind::OceanFloorWg, "OCEAN_FLOOR_WG"),
    (HeightmapKind::OceanFloor, "OCEAN_FLOOR"),
    (HeightmapKind::MotionBlocking, "MOTION_BLOCKING"),
    (HeightmapKind::MotionBlockingNoLeaves, "MOTION_BLOCKING_NO_LEAVES"),
];
pub const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

pub fn fnv(hash: u64, value: i64) -> u64 {
    (hash ^ (value as u64 & 0xFFFF_FFFF)).wrapping_mul(0x0100_0000_01b3)
}

pub fn dimension(name: &str) -> [i32; 2] {
    match name {
        "nether" | "end" => [0, 256],
        _ => [-64, 384],
    }
}

#[allow(clippy::too_many_arguments)]
pub fn terrain(
    seed: i64,
    name: &str,
    state: &RandomState,
    generator: &NoiseGenerator,
    source: &BiomeSource,
    last: &mut LastResult,
    carver_biomes: &mut CarverBiomes,
    [x, z]: [i32; 2],
) -> Vec<ProtoChunk> {
    let [min_y, height] = dimension(name);
    let mut chunks: Vec<Option<ProtoChunk>> = (0..25)
        .map(|index| {
            let mut chunk = ProtoChunk::new(x + index % 5 - 2, z + index / 5 - 2, min_y, height);
            source.create_noise_biomes(state, None, &mut chunk, last);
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
    for (index, grid) in grids.into_iter().enumerate() {
        let mut chunk = chunks[around(index, 4)].take().expect("each chunk gets its terrain once");
        let cached = CachedBiomes::new(grid, obfuscate_seed(seed));
        chunk.fill_biomes(|min, _| cached.fill_section(min));
        generator.build_terrain(state, (source, last, carver_biomes), (None, None), &mut chunk);
        region.push(chunk);
    }
    region
}

fn describe(entity: &BlockEntity) -> String {
    let types = calcite_data::registry("minecraft:block_entity_type").expect("block entity types are a registry");
    let name = |kind: u16| types.name_of(usize::from(kind)).expect("the block entity type exists");
    match entity {
        BlockEntity::Pending => "pending".to_owned(),
        BlockEntity::Container { kind, loot_table } => match loot_table {
            Some((table, seed)) => format!("{} loot={table}:{seed}", name(*kind)),
            None => name(*kind).to_owned(),
        },
        BlockEntity::Spawner { entity } => match entity {
            Some(entity) => format!("minecraft:mob_spawner entity={entity}"),
            None => "minecraft:mob_spawner".to_owned(),
        },
        BlockEntity::Beehive { bees } => {
            let bees: Vec<String> = bees.iter().map(i32::to_string).collect();
            format!("minecraft:beehive bees={}", bees.join(","))
        }
        BlockEntity::Gateway { exit, exact } => match exit {
            Some([x, y, z]) => format!("minecraft:end_gateway exit={x},{y},{z} exact={exact}"),
            None => "minecraft:end_gateway".to_owned(),
        },
        BlockEntity::Other(kind) | BlockEntity::Loaded { kind, .. } => name(*kind).to_owned(),
    }
}

pub fn print(out: &mut Vec<String>, prefix: &str, chunk: &ProtoChunk) {
    for index in 0..chunk.section_count() {
        let section = chunk.section(index);
        let section_y = chunk.section_y(index);
        let mut hash = FNV_OFFSET;
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    hash = fnv(hash, i64::from(section.block_state(x, y, z).id()));
                }
            }
        }
        out.push(format!("{prefix} section {section_y} blocks={}", hash as i64));
        let marks = chunk.post_processing(index);
        let post = marks.iter().fold(FNV_OFFSET, |hash, &mark| fnv(hash, i64::from(mark)));
        out.push(format!("{prefix} section {section_y} post={}:{}", marks.len(), post as i64));
    }
    for (kind, key) in HEIGHTMAPS {
        let heights: Vec<String> = (0..16)
            .flat_map(|z| (0..16).map(move |x| [x, z]))
            .map(|[x, z]| chunk.first_available(kind, x, z).to_string())
            .collect();
        out.push(format!("{prefix} heightmap {key}={}", heights.join(",")));
    }
    let mut entities: Vec<(&[i32; 3], &BlockEntity)> = chunk.block_entities().iter().collect();
    entities.sort_by_key(|([x, y, z], _)| (*y, *z, *x));
    for ([x, y, z], entity) in entities {
        out.push(format!("{prefix} block_entity {x},{y},{z} {}", describe(entity)));
    }
    for entity in chunk.entities() {
        let [x, y, z] = entity.position.map(|value| value.to_bits() as i64);
        let [yaw, pitch] = entity.rotation.map(|value| value.to_bits() as i32);
        out.push(format!("{prefix} entity {} {x},{y},{z} {yaw},{pitch}", entity.kind));
    }
    for tick in chunk.block_ticks().list() {
        let name = Block::from_id(tick.kind).expect("a ticked block exists").name();
        let [x, y, z] = tick.position;
        out.push(format!("{prefix} tick block {name} {x},{y},{z} 0 {}", tick.priority));
    }
    for tick in chunk.fluid_ticks().list() {
        let fluids = calcite_data::registry("minecraft:fluid").expect("fluids are a registry");
        let name = fluids.name_of(usize::from(tick.kind)).expect("a ticked fluid exists");
        let [x, y, z] = tick.position;
        out.push(format!("{prefix} tick fluid {name} {x},{y},{z} 0 {}", tick.priority));
    }
}
