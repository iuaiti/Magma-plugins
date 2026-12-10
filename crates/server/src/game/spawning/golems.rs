use calcite_data::{BlockState, ShapeRule, entity_type_id};

use super::attempts::{MobSpawnTry, SpawnStrategy};
use super::natural::Spawning;
use crate::game::entities::mob::SpawnReason;

const IRON_GOLEM: &str = "minecraft:iron_golem";
const SPAWN_ATTEMPTS: i32 = 10;
const SPAWN_RANGE_XZ: i32 = 8;
const SPAWN_RANGE_Y: i32 = 6;
const POWDER_SNOW: &str = "minecraft:powder_snow";
const STAINED_GLASS: &str = "_stained_glass";
const STAINED_GLASS_PANE: &str = "_stained_glass_pane";
const SHUNNED: [&str; 13] = [
    "minecraft:cobweb",
    "minecraft:cactus",
    "minecraft:glass_pane",
    "minecraft:conduit",
    "minecraft:ice",
    "minecraft:tnt",
    "minecraft:glowstone",
    "minecraft:beacon",
    "minecraft:sea_lantern",
    "minecraft:frosted_ice",
    "minecraft:tinted_glass",
    "minecraft:glass",
    "minecraft:brittle_ice",
];

fn shunned(state: BlockState) -> bool {
    let name = state.block().name();
    SHUNNED.contains(&name) || name.ends_with(STAINED_GLASS) || name.ends_with(STAINED_GLASS_PANE) || state.block().shape_rule() == ShapeRule::Leaves
}

pub(super) fn legacy_iron_golem_spot(state: BlockState, above: BlockState) -> bool {
    !shunned(state) && (above.is_air() || above.is_liquid()) && (state.is_solid() || state.block().name() == POWDER_SNOW)
}

impl Spawning<'_> {
    pub fn try_spawn_golem(&mut self, start: [i32; 3]) -> Option<i32> {
        let attempt = MobSpawnTry {
            kind: entity_type_id(IRON_GOLEM)?,
            reason: SpawnReason::MobSummoned,
            attempts: SPAWN_ATTEMPTS,
            range_xz: SPAWN_RANGE_XZ,
            range_y: SPAWN_RANGE_Y,
            strategy: SpawnStrategy::LegacyIronGolem,
            check_collisions: false,
        };
        self.try_spawn_mob(start, &attempt).mob
    }
}
