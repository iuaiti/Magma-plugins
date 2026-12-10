use calcite_data::{BlockState, SpawnCount, entity_types, monster_spawn_light, tags};
use calcite_lighting::LightLayer;
use calcite_random::{LegacyRandom, RandomSource};
use calcite_world::HeightmapKind;

use super::placement::{in_block_tag, is_valid_spawn};
use super::space::{SpawnSpace, SpawnView};
use super::state::SpawnPlayer;
use super::tuning::{Rule, RuleKind, tuning};
use crate::game::entities::mob::SpawnReason;
use crate::world::Level;

const BIOME_REGISTRY: &str = "minecraft:worldgen/biome";
const COLD_VARIANTS_UNDERGROUND: &str = "minecraft:spawns_cold_variants_underground";
const NETHER_WART_BLOCK: &str = "minecraft:nether_wart_block";
const POWDER_SNOW: &str = "minecraft:powder_snow";
const WATER: &str = "minecraft:water";
const SAND: &str = "minecraft:sand";
const BATS_SPAWNABLE_ON: &str = "minecraft:bats_spawnable_on";
const ANIMALS_SPAWNABLE_ON: &str = "minecraft:animals_spawnable_on";
const POLAR_ALTERNATE_BIOMES: &str = "minecraft:polar_bears_spawn_on_alternate_blocks";
const POLAR_ALTERNATE_BLOCKS: &str = "minecraft:polar_bears_spawnable_on_alternate";
const TROPICAL_ANY_HEIGHT: &str = "minecraft:allows_tropical_fish_spawns_at_any_height";
const MORE_DROWNED: &str = "minecraft:more_frequent_drowned_spawns";
const FULL_SKY: i32 = 15;
const NO_BLOCK_LIGHT_LIMIT: i32 = 15;
const TURTLE_SEA_MARGIN: i32 = 4;
const GLOW_SQUID_DEPTH: i32 = 33;
const DROWNED_DEPTH: i32 = 5;
const DROWNED_FREQUENT_ONE_IN: i32 = 15;
const DROWNED_ONE_IN: i32 = 40;
const GUARDIAN_ONE_IN: i32 = 20;
const GHAST_ONE_IN: i32 = 20;
const BAT_DARKNESS_ROLL: i32 = 4;
const PEST_PLAYER_DISTANCE_SQR: f64 = 25.0;
const TROPICAL_DEPTH: i32 = 13;
const SURFACE_SLIMES: &str = "minecraft:allows_surface_slime_spawns";

pub fn sample(count: SpawnCount, random: &mut impl RandomSource) -> i32 {
    count.sample(random)
}

pub struct RuleContext<'a, S: SpawnSpace> {
    pub level: &'a mut S,
    pub players: &'a [SpawnPlayer],
    pub peaceful: bool,
    pub reason: SpawnReason,
}

fn is_spawner(reason: SpawnReason) -> bool {
    matches!(reason, SpawnReason::Spawner | SpawnReason::TrialSpawner)
}

fn ignores_light(reason: SpawnReason) -> bool {
    reason == SpawnReason::TrialSpawner
}

pub(super) fn in_biome_tag(level: &impl SpawnView, tag: &str, pos: [i32; 3]) -> bool {
    let Some(biome) = level.biome_id(pos) else {
        return false;
    };
    tags().get(BIOME_REGISTRY, tag).is_some_and(|biomes| biomes.contains(&biome))
}

fn below([x, y, z]: [i32; 3]) -> [i32; 3] {
    [x, y - 1, z]
}

fn above([x, y, z]: [i32; 3]) -> [i32; 3] {
    [x, y + 1, z]
}

fn is_block(state: BlockState, name: &str) -> bool {
    state.block().name() == name
}

fn can_see_sky(level: &impl SpawnView, pos: [i32; 3]) -> bool {
    level.brightness(LightLayer::Sky, pos) >= FULL_SKY
}

fn can_see_sky_from_below_water(level: &impl SpawnView, [x, y, z]: [i32; 3]) -> bool {
    if y >= level.sea_level() {
        return can_see_sky(level, [x, y, z]);
    }
    let scan = [x, level.sea_level(), z];
    if !can_see_sky(level, scan) {
        return false;
    }
    (y + 1..level.sea_level()).rev().all(|height| {
        let state = level.block([x, height, z]);
        state.light().dampening() == 0 || state.is_liquid()
    })
}

fn bright_enough(level: &impl SpawnView, pos: [i32; 3]) -> bool {
    level.raw_brightness_at(pos, 0) > tuning().light.animal_min_brightness
}

pub fn is_thundering(level: &Level) -> bool {
    level.is_thundering()
}

fn dark_enough(level: &mut impl SpawnSpace, pos: [i32; 3]) -> bool {
    let light = &tuning().light;
    if level.brightness(LightLayer::Sky, pos) > level.random().next_int_bounded(light.sky_roll) {
        return false;
    }
    let monster = monster_spawn_light(level.dimension().name).expect("every dimension type has monster light rules");
    if monster.block_light_limit < NO_BLOCK_LIGHT_LIMIT && level.brightness(LightLayer::Block, pos) > monster.block_light_limit {
        return false;
    }
    let brightness = if level.thundering() {
        level.max_local_raw_brightness_with(pos, light.thunder_darkening)
    } else {
        level.max_local_raw_brightness(pos)
    };
    brightness <= sample(monster.light_level, level.random())
}

fn mob_rule(level: &impl SpawnView, spawner: bool, kind: usize, pos: [i32; 3]) -> bool {
    spawner || is_valid_spawn(level, below(pos), kind)
}

pub(super) fn monster(level: &mut impl SpawnSpace, (spawner, lit): (bool, bool), kind: usize, pos: [i32; 3]) -> bool {
    (lit || dark_enough(level, pos)) && mob_rule(level, spawner, kind, pos)
}

fn surface_water(level: &impl SpawnView, pos: [i32; 3], depth: i32, min_depth: i32) -> bool {
    let sea = level.sea_level();
    pos[1] >= sea - depth
        && pos[1] <= sea - min_depth
        && level.block(below(pos)).fluid().is_water()
        && is_block(level.block(above(pos)), WATER)
}

fn survivor_near(players: &[SpawnPlayer], [x, y, z]: [i32; 3]) -> bool {
    let center = [f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5];
    players.iter().filter(|player| !player.spectator && !player.creative).any(|player| {
        let [dx, dy, dz] = [player.position[0] - center[0], player.position[1] - center[1], player.position[2] - center[2]];
        dx * dx + dy * dy + dz * dz < PEST_PLAYER_DISTANCE_SQR
    })
}

fn drowned<S: SpawnSpace>(context: &mut RuleContext<S>, pos: [i32; 3]) -> bool {
    let spawner = is_spawner(context.reason);
    let lit = ignores_light(context.reason);
    let level = &mut *context.level;
    if !level.block(below(pos)).fluid().is_water() && !spawner {
        return false;
    }
    let frequent = in_biome_tag(level, MORE_DROWNED, pos);
    let can_spawn = !context.peaceful && (lit || dark_enough(level, pos)) && (spawner || level.block(pos).fluid().is_water());
    if can_spawn && (spawner || context.reason == SpawnReason::Reinforcement) {
        return true;
    }
    if frequent {
        level.random().next_int_bounded(DROWNED_FREQUENT_ONE_IN) == 0 && can_spawn
    } else {
        level.random().next_int_bounded(DROWNED_ONE_IN) == 0 && pos[1] < level.sea_level() - DROWNED_DEPTH && can_spawn
    }
}

fn bat(level: &mut impl SpawnSpace, spawner: bool, kind: usize, pos: [i32; 3]) -> bool {
    if pos[1] >= level.height(HeightmapKind::WorldSurface, pos[0], pos[2]) {
        return false;
    }
    if level.random().next_boolean() {
        return false;
    }
    if level.max_local_raw_brightness(pos) > level.random().next_int_bounded(BAT_DARKNESS_ROLL) {
        return false;
    }
    in_block_tag(BATS_SPAWNABLE_ON, level.block(below(pos))) && mob_rule(level, spawner, kind, pos)
}

fn cold_variant(level: &mut impl SpawnSpace, (spawner, lit): (bool, bool), kind: usize, pos: [i32; 3]) -> bool {
    let can_spawn = monster(level, (spawner, lit), kind, pos);
    if in_biome_tag(level, COLD_VARIANTS_UNDERGROUND, pos) {
        return can_spawn;
    }
    let mut check = above(pos);
    while is_block(level.block(check), POWDER_SNOW) {
        check = above(check);
    }
    can_spawn && (spawner || can_see_sky(level, below(check)))
}

fn strider(level: &impl SpawnView, pos: [i32; 3]) -> bool {
    let mut check = above(pos);
    while level.block(check).fluid().is_lava() {
        check = above(check);
    }
    level.block(check).is_air()
}

fn slime_chunk(seed: i64, [x, _, z]: [i32; 3]) -> bool {
    let slime = &tuning().slime;
    let (chunk_x, chunk_z) = (x >> 4, z >> 4);
    let terms = [
        i64::from(chunk_x.wrapping_mul(chunk_x).wrapping_mul(slime.x_square)),
        i64::from(chunk_x.wrapping_mul(slime.x_factor)),
        i64::from(chunk_z.wrapping_mul(chunk_z)).wrapping_mul(slime.z_square),
        i64::from(chunk_z.wrapping_mul(slime.z_factor)),
    ];
    let chunk_seed = terms.iter().fold(seed, |sum, &term| sum.wrapping_add(term)) ^ slime.salt;
    LegacyRandom::new(chunk_seed).next_int_bounded(slime.chunk_one_in) == 0
}

fn slime<S: SpawnSpace>(context: &mut RuleContext<S>, kind: usize, pos: [i32; 3]) -> bool {
    if context.peaceful {
        return false;
    }
    let slime = &tuning().slime;
    let level = &mut *context.level;
    if is_spawner(context.reason) {
        return mob_rule(level, true, kind, pos);
    }
    if in_biome_tag(level, SURFACE_SLIMES, pos) && pos[1] > slime.surface_min_y && pos[1] < slime.surface_max_y {
        let chance = level.surface_slime_chance(pos);
        if level.random().next_float() < chance && level.max_local_raw_brightness(pos) <= level.random().next_int_bounded(slime.surface_light_roll) {
            return mob_rule(level, false, kind, pos);
        }
    }
    let in_chunk = slime_chunk(level.seed(), pos);
    level.random().next_int_bounded(slime.chunk_one_in) == 0 && in_chunk && pos[1] < slime.chunk_max_y && mob_rule(level, false, kind, pos)
}

fn apply<S: SpawnSpace>(rule: &Rule, context: &mut RuleContext<S>, kind: usize, pos: [i32; 3]) -> Option<bool> {
    let spawner = is_spawner(context.reason);
    let lit = ignores_light(context.reason);
    let level = &mut *context.level;
    let not_on_wart = |level: &S| !is_block(level.block(below(pos)), NETHER_WART_BLOCK);
    Some(match rule.kind {
        RuleKind::Always => true,
        RuleKind::Mob | RuleKind::AnyLightMonster => mob_rule(level, spawner, kind, pos),
        RuleKind::Animal => in_block_tag(&rule.tag, level.block(below(pos))) && (lit || bright_enough(level, pos)),
        RuleKind::BrightOn => bright_enough(level, pos) && in_block_tag(&rule.tag, level.block(below(pos))),
        RuleKind::SkeletonHorse => (lit || bright_enough(level, pos)) && (spawner || in_block_tag(&rule.tag, level.block(below(pos)))),
        RuleKind::BelowTag => in_block_tag(&rule.tag, level.block(below(pos))),
        RuleKind::Monster => monster(level, (spawner, lit), kind, pos),
        RuleKind::SurfaceMonster => monster(level, (spawner, lit), kind, pos) && (spawner || can_see_sky(level, pos)),
        RuleKind::NotPeaceful => !context.peaceful,
        RuleKind::NotOnWart => not_on_wart(level),
        RuleKind::ZombifiedPiglin => !context.peaceful && not_on_wart(level),
        RuleKind::Patrolling => level.brightness(LightLayer::Block, pos) <= tuning().light.patrol_max_block_light && mob_rule(level, spawner, kind, pos),
        RuleKind::LonePest => mob_rule(level, spawner, kind, pos) && (spawner || !survivor_near(context.players, pos)),
        RuleKind::Ghast => !context.peaceful && level.random().next_int_bounded(GHAST_ONE_IN) == 0 && mob_rule(level, spawner, kind, pos),
        RuleKind::Chance => level.random().next_int_bounded(rule.one_in) != 0,
        RuleKind::Bat => bat(level, spawner, kind, pos),
        RuleKind::SurfaceWater => surface_water(level, pos, rule.depth, rule.min_depth),
        RuleKind::TropicalFish => {
            level.block(below(pos)).fluid().is_water()
                && is_block(level.block(above(pos)), WATER)
                && (in_biome_tag(level, TROPICAL_ANY_HEIGHT, pos) || surface_water(level, pos, TROPICAL_DEPTH, 0))
        }
        RuleKind::GlowSquid => {
            pos[1] <= level.sea_level() - GLOW_SQUID_DEPTH && level.raw_brightness_at(pos, 0) == 0 && is_block(level.block(pos), WATER)
        }
        RuleKind::Drowned => drowned(context, pos),
        RuleKind::Guardian => {
            (level.random().next_int_bounded(GUARDIAN_ONE_IN) == 0 || !can_see_sky_from_below_water(level, pos))
                && !context.peaceful
                && (spawner || level.block(pos).fluid().is_water())
                && level.block(below(pos)).fluid().is_water()
        }
        RuleKind::PolarBear => {
            if in_biome_tag(level, POLAR_ALTERNATE_BIOMES, pos) {
                bright_enough(level, pos) && in_block_tag(POLAR_ALTERNATE_BLOCKS, level.block(below(pos)))
            } else {
                in_block_tag(ANIMALS_SPAWNABLE_ON, level.block(below(pos))) && (lit || bright_enough(level, pos))
            }
        }
        RuleKind::Turtle => {
            pos[1] < level.sea_level() + TURTLE_SEA_MARGIN && in_block_tag(SAND, level.block(below(pos))) && bright_enough(level, pos)
        }
        RuleKind::ColdVariant => cold_variant(level, (spawner, lit), kind, pos),
        RuleKind::Strider => strider(level, pos),
        RuleKind::Slime => slime(context, kind, pos),
    })
}

pub fn check_spawn_rules<S: SpawnSpace>(context: &mut RuleContext<S>, kind: usize, pos: [i32; 3]) -> Option<bool> {
    if !entity_types()[kind].peaceful && context.peaceful {
        return Some(false);
    }
    match tuning().rule(kind) {
        Some(rule) => apply(rule, context, kind, pos),
        None => Some(true),
    }
}
