use calcite_nbt::Compound;

const BLOCK_ENTITY_TYPES: &str = "minecraft:block_entity_type";
const CONTAINERS: [&str; 16] = [
    "minecraft:chest",
    "minecraft:trapped_chest",
    "minecraft:barrel",
    "minecraft:dispenser",
    "minecraft:dropper",
    "minecraft:hopper",
    "minecraft:furnace",
    "minecraft:blast_furnace",
    "minecraft:smoker",
    "minecraft:brewing_stand",
    "minecraft:shulker_box",
    "minecraft:crafter",
    "minecraft:jukebox",
    "minecraft:chiseled_bookshelf",
    "minecraft:decorated_pot",
    "minecraft:shelf",
];

#[derive(Clone, Debug, PartialEq)]
pub enum BlockEntity {
    Pending,
    Container { kind: u16, loot_table: Option<(&'static str, i64)> },
    Spawner { entity: Option<&'static str> },
    Beehive { bees: Vec<i32> },
    Gateway { exit: Option<[i32; 3]>, exact: bool },
    Other(u16),
    Loaded { kind: u16, data: Box<Compound> },
}

impl BlockEntity {
    pub fn is_container(&self) -> bool {
        match self {
            BlockEntity::Container { .. } => true,
            BlockEntity::Other(kind) | BlockEntity::Loaded { kind, .. } => calcite_data::registry(BLOCK_ENTITY_TYPES)
                .and_then(|types| types.name_of(usize::from(*kind)))
                .is_some_and(|name| CONTAINERS.contains(&name)),
            BlockEntity::Pending | BlockEntity::Spawner { .. } | BlockEntity::Beehive { .. } | BlockEntity::Gateway { .. } => false,
        }
    }
}
