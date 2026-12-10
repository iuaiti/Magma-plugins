use calcite_data::Block;
use calcite_java::double_to_string;
use calcite_worldgen::template::classes::is_randomizable_container;
use calcite_structures::place::SpawnedEntity;
use calcite_worldgen::block_entity::BlockEntity;
use calcite_worldgen::{HeightmapKind, ProtoChunk};

const HEIGHTMAPS: [(HeightmapKind, &str); 6] = [
    (HeightmapKind::WorldSurfaceWg, "WORLD_SURFACE_WG"),
    (HeightmapKind::WorldSurface, "WORLD_SURFACE"),
    (HeightmapKind::OceanFloorWg, "OCEAN_FLOOR_WG"),
    (HeightmapKind::OceanFloor, "OCEAN_FLOOR"),
    (HeightmapKind::MotionBlocking, "MOTION_BLOCKING"),
    (HeightmapKind::MotionBlockingNoLeaves, "MOTION_BLOCKING_NO_LEAVES"),
];
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn fnv(hash: u64, value: i64) -> u64 {
    (hash ^ (value as u64 & 0xFFFF_FFFF)).wrapping_mul(0x0100_0000_01b3)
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
        BlockEntity::Beehive { .. } => "minecraft:beehive".to_owned(),
        BlockEntity::Gateway { .. } => "minecraft:end_gateway".to_owned(),
        BlockEntity::Other(kind) => name(*kind).to_owned(),
        BlockEntity::Loaded { kind, data } => {
            let mut line = name(*kind).to_owned();
            if let Some(table) = data.string("LootTable").filter(|_| is_randomizable_container(*kind) || name(*kind) == "minecraft:brushable_block") {
                line += &format!(" loot={table}:{}", data.long("LootTableSeed").unwrap_or(0));
            }
            let spawned = data.compound("SpawnData").and_then(|spawn| spawn.compound("entity")).and_then(|entity| entity.string("id"));
            if let Some(entity) = spawned.filter(|_| name(*kind) == "minecraft:mob_spawner") {
                line += &format!(" entity={entity}");
            }
            line
        }
    }
}

pub fn print(out: &mut Vec<String>, prefix: &str, chunk: &ProtoChunk, entities: &[SpawnedEntity]) {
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
    let mut block_entities: Vec<(&[i32; 3], &BlockEntity)> = chunk.block_entities().iter().collect();
    block_entities.sort_by_key(|([x, y, z], _)| (*y, *z, *x));
    for ([x, y, z], entity) in block_entities {
        out.push(format!("{prefix} block_entity {x},{y},{z} {}", describe(entity)));
    }
    for entity in entities {
        let [x, y, z] = entity.position.map(double_to_string);
        let mut line = format!("{prefix} entity {} {x},{y},{z}", entity.kind);
        if let Some((table, seed)) = &entity.loot_table {
            line += &format!(" loot={table}:{seed}");
        }
        if entity.tag.byte("PersistenceRequired").is_some_and(|persistent| persistent != 0) {
            line += " persistent";
        }
        for rider in entity.tag.list("Passengers").into_iter().flatten() {
            if let calcite_nbt::Tag::Compound(rider) = rider {
                line += &format!(" rider={}", rider.string("id").unwrap_or(""));
            }
        }
        out.push(line);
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
