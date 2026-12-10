use calcite_data::game_rule_ids::RESPAWN_RADIUS;
use calcite_data::Direction;
use calcite_world::{HeightmapKind, Spawn};
use calcite_worldgen::feature::LevelReader;

use super::chunk_map::{KINDS, Readiness};
use super::interaction::within_bounds;
use super::{ChunkState, World};
use crate::physics::{Dimensions, Fluids, no_collision};

const MAX_CANDIDATES: i64 = 1024;
const ADVENTURE: u8 = 2;
const SPECTATOR: u8 = 3;
const CEILING_SPAWN_HEIGHT: i32 = 64;

pub struct SpawnSearch {
    level: usize,
    origin: (i32, i32, i32),
    radius: i32,
    count: i32,
    coprime: i32,
    offset: i32,
    next: i32,
    requested: Option<(i32, i32)>,
}

#[derive(Clone, Copy)]
pub enum SpawnRule {
    Exact,
    Surface,
    Search,
}

impl SpawnRule {
    pub fn of(default_game_mode: u8) -> SpawnRule {
        match default_game_mode {
            SPECTATOR => SpawnRule::Exact,
            ADVENTURE => SpawnRule::Surface,
            _ => SpawnRule::Search,
        }
    }
}

pub enum Search {
    Found([f64; 3]),
    Searching(SpawnSearch),
}

impl SpawnSearch {
    pub fn start(
        world: &World,
        level: usize,
        origin: (i32, i32, i32),
        rule: SpawnRule,
        size: &Dimensions,
    ) -> Search {
        match rule {
            SpawnRule::Exact => return Search::Found(bottom_center(origin)),
            SpawnRule::Surface => return Search::Found(fixup_height(world, level, origin, size)),
            SpawnRule::Search => {}
        }
        let mut radius = world.rules.int(RESPAWN_RADIUS).max(0);
        let to_border = world.levels[level]
            .border
            .distance_to_edge(f64::from(origin.0), f64::from(origin.2))
            .floor() as i32;
        if to_border < radius {
            radius = to_border;
        }
        if to_border <= 1 {
            radius = 1;
        }
        let side = i64::from(radius) * 2 + 1;
        let count = (side * side).min(MAX_CANDIDATES) as i32;
        Search::Searching(SpawnSearch {
            level,
            origin,
            radius,
            count,
            coprime: if count <= 16 { count - 1 } else { 17 },
            offset: uniform(count),
            next: 0,
            requested: None,
        })
    }

    pub fn poll(&mut self, world: &mut World, size: &Dimensions) -> Option<[f64; 3]> {
        loop {
            let side = self.radius * 2 + 1;
            let (x, z) = if self.next < self.count {
                let value = (self.offset + self.coprime * self.next) % self.count;
                (
                    self.origin.0 + value % side - self.radius,
                    self.origin.2 + value / side - self.radius,
                )
            } else {
                (self.origin.0, self.origin.2)
            };
            let chunk = (x >> 4, z >> 4);
            let chunk_map = &mut world.levels[self.level].chunk_map;
            if self.requested != Some(chunk) {
                chunk_map.add_ticket_with_radius(chunk, KINDS.spawn_search, 0);
                self.requested = Some(chunk);
            }
            if chunk_map.readiness(chunk) == Readiness::Waiting {
                return None;
            }
            if self.next >= self.count {
                return Some(fixup_height(world, self.level, self.origin, size));
            }
            self.next += 1;
            if let Some(y) = respawn_height(world, self.level, x, z)
                && no_collision_no_liquid(world, self.level, (x, y, z), size)
            {
                return Some(bottom_center((x, y, z)));
            }
        }
    }
}

pub fn find_spawn_now(world: &mut World, level: usize, origin: (i32, i32, i32), rule: SpawnRule, size: &Dimensions) -> [f64; 3] {
    let mut search = match SpawnSearch::start(world, level, origin, rule, size) {
        Search::Found(position) => return position,
        Search::Searching(search) => search,
    };
    loop {
        if let Some(position) = search.poll(world, size) {
            return position;
        }
        world.wait_for_chunk();
    }
}

impl World {
    pub fn respawn_level(&self) -> usize {
        self.level_index(&self.data.spawn.dimension).unwrap_or(0)
    }

    pub fn update_respawn_data(&mut self) {
        let spawn = &self.data.spawn;
        let level = self.respawn_level();
        let border = &self.levels[level].border;
        if within_bounds(border, f64::from(spawn.x), f64::from(spawn.z)) {
            self.respawn_data = spawn.clone();
            return;
        }
        let (center_x, center_z) = border.center();
        let (x, z) = (center_x.floor() as i32, center_z.floor() as i32);
        let y = match self.chunk(level, x >> 4, z >> 4) {
            ChunkState::Loaded(chunk) => chunk.height(HeightmapKind::MotionBlocking, (x & 15) as usize, (z & 15) as usize) + 1,
            _ => self.levels[level].dimension_type.min_y,
        };
        self.respawn_data = Spawn {
            dimension: spawn.dimension.clone(),
            x,
            y,
            z,
            yaw: spawn.yaw,
            pitch: spawn.pitch,
        };
    }
}

fn uniform(bound: i32) -> i32 {
    let bound = bound as u32;
    let limit = u32::MAX - u32::MAX % bound;
    loop {
        let mut bytes = [0u8; 4];
        getrandom::fill(&mut bytes).expect("the operating system provides random numbers");
        let value = u32::from_le_bytes(bytes);
        if value < limit {
            return (value % bound) as i32;
        }
    }
}

fn bottom_center((x, y, z): (i32, i32, i32)) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

pub(super) fn respawn_height(world: &World, level: usize, x: i32, z: i32) -> Option<i32> {
    let ChunkState::Loaded(chunk) = world.chunk(level, x >> 4, z >> 4) else {
        return None;
    };
    let dimension = world.levels[level].dimension_type;
    let (column_x, column_z) = ((x & 15) as usize, (z & 15) as usize);
    let top = if dimension.has_ceiling {
        CEILING_SPAWN_HEIGHT
    } else {
        chunk.height(HeightmapKind::MotionBlocking, column_x, column_z)
    };
    if top < dimension.min_y {
        return None;
    }
    let surface = chunk.height(HeightmapKind::WorldSurface, column_x, column_z);
    if surface <= top && surface > chunk.height(HeightmapKind::OceanFloor, column_x, column_z) {
        return None;
    }
    for y in (dimension.min_y..=top + 1).rev() {
        let state = chunk.block(column_x, y, column_z);
        if state.has_fluid() {
            return None;
        }
        if world.levels[level].collision_face_full(state, [x, y, z], Direction::Up) {
            return Some(y + 1);
        }
    }
    None
}

fn fixup_height(
    world: &World,
    level: usize,
    (x, y, z): (i32, i32, i32),
    size: &Dimensions,
) -> [f64; 3] {
    let dimension = world.levels[level].dimension_type;
    let max_y = dimension.min_y + dimension.height - 1;
    let mut y = y;
    while !no_collision_no_liquid(world, level, (x, y, z), size) && y < max_y {
        y += 1;
    }
    y -= 1;
    while no_collision_no_liquid(world, level, (x, y, z), size) && y > dimension.min_y {
        y -= 1;
    }
    bottom_center((x, y + 1, z))
}

fn no_collision_no_liquid(
    world: &World,
    level: usize,
    position: (i32, i32, i32),
    size: &Dimensions,
) -> bool {
    let area = size.area(bottom_center(position));
    no_collision(world, level, area, Fluids::Collide)
}
