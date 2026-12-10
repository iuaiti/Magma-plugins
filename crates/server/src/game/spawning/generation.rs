use calcite_math::JavaFloat;
use calcite_nbt::Compound;
use calcite_data::{BlockState, DimensionType, Direction, EnvValue, Placement, Spawner, entity_types, env_ids, spawn_type};
use calcite_lighting::LightLayer;
use calcite_pathfinding::{BlockPathTypes, PathComputationType};
use calcite_random::{LegacyRandom, RandomSource};
use calcite_world::HeightmapKind;
use calcite_worldgen::feature::set_decoration_seed;
use calcite_worldgen::seeding::AnyRandom;

use super::mobs::{pick, total_weight};
use super::natural::spawn_box;
use super::obstruction::{Obstacles, check_spawn_obstruction};
use super::placement::is_spawn_position_ok;
use super::rules::{RuleContext, check_spawn_rules, is_thundering, sample};
use super::space::{SpawnSpace, SpawnView};
use super::tuning::tuning;
use calcite_worldgen::template::Nobody;
use crate::game::entities::mob::{SpawnGroup, SpawnReason, walk_target};
use crate::game::entities::{Behavior, Entity, NO_INHABITED_TIME, create_entity, finalize_placed, placed_circumstances};
use crate::physics::{Aabb, can_stand_on_in_chunk, contains_any_liquid_in_chunk, no_collision_in_chunk};
use crate::world::interaction::within_bounds;
use crate::world::environment::{AttributeBiomes, Weather, block_center};
use crate::world::{LightReader, OriginalSpawn, SpawnedMobs};

const FULL_TURN: f32 = 360.0;
const UNSET_ID: i32 = 0;
const PEACEFUL: u8 = 0;

struct GenerationSpace<'a> {
    spawn: OriginalSpawn<'a>,
}

impl GenerationSpace<'_> {
    fn holds(&self, x: i32, z: i32) -> bool {
        (x >> 4, z >> 4) == self.spawn.pos
    }

    fn attribute(&self, attribute: usize, pos: [i32; 3]) -> EnvValue {
        self.spawn.level.fixed_environment.value(attribute, block_center(pos), &Weather::CLEAR, self)
    }
}

impl AttributeBiomes for GenerationSpace<'_> {
    fn attribute_biome(&self, block: [i32; 3]) -> Option<u32> {
        Some((self.spawn.biomes)(block))
    }
}

impl LightReader for GenerationSpace<'_> {
    fn raw_brightness_at(&self, pos: [i32; 3], sky_darken: i32) -> i32 {
        self.spawn.level.raw_brightness(pos, sky_darken)
    }

    fn sky_darkening(&self) -> i32 {
        0
    }

    fn dimension(&self) -> &'static DimensionType {
        self.spawn.level.dimension_type
    }
}

impl SpawnView for GenerationSpace<'_> {
    fn block(&self, [x, y, z]: [i32; 3]) -> BlockState {
        if self.holds(x, z) { self.spawn.chunk.block((x & 15) as usize, y, (z & 15) as usize) } else { BlockState::AIR }
    }

    fn face_sturdy_up(&self, pos: [i32; 3]) -> bool {
        self.block(pos).is_face_sturdy(Direction::Up)
    }

    fn redstone_conductor(&self, pos: [i32; 3]) -> bool {
        self.block(pos).is_redstone_conductor()
    }

    fn collision_shape_full_block(&self, state: BlockState, _pos: [i32; 3]) -> bool {
        state.is_collision_shape_full_block()
    }

    fn brightness(&self, layer: LightLayer, pos: [i32; 3]) -> i32 {
        self.spawn.level.brightness(layer, pos)
    }

    fn height(&self, kind: HeightmapKind, x: i32, z: i32) -> i32 {
        if self.holds(x, z) { self.spawn.chunk.height(kind, (x & 15) as usize, (z & 15) as usize) + 1 } else { self.min_y() }
    }

    fn biome_id(&self, block: [i32; 3]) -> Option<u32> {
        Some((self.spawn.biomes)(block))
    }

    fn sea_level(&self) -> i32 {
        self.spawn.level.sea_level
    }

    fn min_y(&self) -> i32 {
        self.spawn.level.min_y()
    }

    fn thundering(&self) -> bool {
        is_thundering(self.spawn.level)
    }

    fn surface_slime_chance(&self, pos: [i32; 3]) -> f32 {
        self.attribute(env_ids::SURFACE_SLIME_SPAWN_CHANCE, pos).float()
    }

    fn seed(&self) -> i64 {
        self.spawn.seed
    }

    fn inside_border(&self, x: f64, z: f64) -> bool {
        within_bounds(&self.spawn.level.border, x, z)
    }

    fn no_collision(&self, area: Aabb) -> bool {
        no_collision_in_chunk(self.spawn.chunk, self.spawn.pos, area)
    }

    fn contains_any_liquid(&self, area: &Aabb) -> bool {
        contains_any_liquid_in_chunk(self.spawn.chunk, self.spawn.pos, area)
    }
}

impl Obstacles for GenerationSpace<'_> {
    type View = Self;

    fn view(&self) -> &Self {
        self
    }

    fn unobstructed(&self, _area: &Aabb) -> bool {
        true
    }

    fn can_stand_on(&self, entity: &Entity, block: [i32; 3]) -> bool {
        can_stand_on_in_chunk(self.spawn.chunk, self.spawn.pos, block, &entity.collision_context())
    }
}

impl SpawnSpace for GenerationSpace<'_> {
    type Random = AnyRandom;

    fn random(&mut self) -> &mut AnyRandom {
        self.spawn.region_random
    }
}

enum Attempt {
    Spawned(Compound),
    Moved,
    Retry,
}

fn heightmap(kind: usize) -> HeightmapKind {
    let name = spawn_type(kind).heightmap;
    HeightmapKind::ALL.into_iter().find(|each| each.key() == name).expect("spawn heightmaps are vanilla heightmaps")
}

fn top_non_colliding(space: &GenerationSpace, kind: usize, x: i32, z: i32) -> [i32; 3] {
    let mut y = space.height(heightmap(kind), x, z);
    if space.dimension().has_ceiling {
        y -= 1;
        while !space.block([x, y, z]).is_air() {
            y -= 1;
        }
        y -= 1;
        while space.block([x, y, z]).is_air() && y > space.min_y() {
            y -= 1;
        }
    }
    let below = [x, y - 1, z];
    let on_ground = spawn_type(kind).placement == Placement::OnGround;
    if on_ground && BlockPathTypes::current().is_pathfindable(space.block(below), PathComputationType::Land) { below } else { [x, y, z] }
}

impl GenerationSpace<'_> {
    fn attempt(&mut self, spawner: &Spawner, [x, z]: [i32; 2], random: &mut LegacyRandom, group: &mut Option<SpawnGroup>, created: &mut usize) -> Attempt {
        let kind = usize::from(spawner.entity_type);
        let pos = top_non_colliding(self, kind, x, z);
        if !entity_types()[kind].summon || !is_spawn_position_ok(self, kind, pos) {
            return Attempt::Moved;
        }
        let width = f64::from(entity_types()[kind].width);
        let [xo, zo] = [self.spawn.pos.0 << 4, self.spawn.pos.1 << 4].map(f64::from);
        let fx = f64::from(x).java_clamp(xo + width, xo + 16.0 - width);
        let fz = f64::from(z).java_clamp(zo + width, zo + 16.0 - width);
        let at = [fx, f64::from(pos[1]), fz];
        let block = at.map(|value| value.floor() as i32);
        let peaceful = self.spawn.conditions.difficulty == PEACEFUL;
        if !self.no_collision(spawn_box(kind, at)) || check_spawn_rules(&mut RuleContext { level: self, players: &[], peaceful, reason: SpawnReason::ChunkGeneration }, kind, block) != Some(true) {
            return Attempt::Retry;
        }
        *created += 1;
        let created_entity = create_entity(kind, UNSET_ID);
        let yaw = random.next_float() * FULL_TURN;
        let Some(mut entity) = created_entity else {
            return Attempt::Moved;
        };
        entity.body.position = at;
        entity.body.rotation = [yaw, 0.0];
        let Behavior::Mob(mob) = &entity.behavior else {
            return Attempt::Moved;
        };
        if walk_target(&mob.kind)(self, block) < 0.0 || !check_spawn_obstruction(&entity, self) {
            return Attempt::Moved;
        }
        let spawn = placed_circumstances(&self.spawn.conditions, (self.biome_id(block), NO_INHABITED_TIME), SpawnReason::ChunkGeneration, &[]);
        match finalize_placed(entity, &spawn, self.random(), group, (true, &Nobody)) {
            Some(placed) => Attempt::Spawned(placed.tag),
            None => Attempt::Moved,
        }
    }
}

fn walk_step(random: &mut LegacyRandom) -> i32 {
    let spread = tuning().generation.walk_spread;
    random.next_int_bounded(spread) - random.next_int_bounded(spread)
}

fn walk(random: &mut LegacyRandom, [x, z]: &mut [i32; 2], start: [i32; 2], [xo, zo]: [i32; 2]) {
    *x += walk_step(random);
    *z += walk_step(random);
    while *x < xo || *x >= xo + 16 || *z < zo || *z >= zo + 16 {
        *x = start[0] + walk_step(random);
        *z = start[1] + walk_step(random);
    }
}

pub fn spawn_original_mobs(spawn: OriginalSpawn) -> SpawnedMobs {
    let mut spawned = SpawnedMobs::default();
    let origin = [spawn.pos.0 << 4, spawn.pos.1 << 4];
    let max_y = spawn.level.min_y() + spawn.level.dimension_type.height - 1;
    let space = &mut GenerationSpace { spawn };
    let source = [origin[0], max_y, origin[1]];
    let spawns = space.attribute(env_ids::NATURAL_MOB_SPAWNS, source);
    let generation = &tuning().generation;
    let mobs = spawns.spawns().spawners(generation.category());
    if total_weight(mobs) == 0 {
        return spawned;
    }
    let probability = space.attribute(env_ids::CREATURE_WORLD_GEN_SPAWN_PROBABILITY, source).float();
    let mut random = LegacyRandom::new(0);
    set_decoration_seed(&mut random, space.spawn.seed, origin[0], origin[1]);
    while random.next_float() < probability {
        let Some(spawner) = pick(mobs, &mut random) else {
            continue;
        };
        let count = sample(spawner.count, &mut random);
        let mut group = None;
        let start = [origin[0] + random.next_int_bounded(16), origin[1] + random.next_int_bounded(16)];
        let mut at = start;
        for _ in 0..count {
            let mut attempts = 0;
            while attempts < generation.attempts {
                attempts += 1;
                match space.attempt(&spawner, at, &mut random, &mut group, &mut spawned.created) {
                    Attempt::Retry => continue,
                    Attempt::Spawned(saved) => {
                        spawned.tags.push(saved);
                        walk(&mut random, &mut at, start, origin);
                        break;
                    }
                    Attempt::Moved => walk(&mut random, &mut at, start, origin),
                }
            }
        }
    }
    spawned
}
