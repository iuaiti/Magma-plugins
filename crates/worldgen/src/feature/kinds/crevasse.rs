use std::collections::{HashMap, HashSet};

use calcite_data::{Block, BlockState, Direction};
use calcite_java::mth::{ceil, floor};
use calcite_random::RandomSource;

use crate::feature::blocks::HORIZONTAL;
use crate::feature::defs::CrevasseDef;
use crate::feature::level::FeatureLevel;

const UPDATE_CLIENTS: u32 = 2;
const MAX_STEP_HEIGHT_DIFFERENCE: i32 = 1;

#[derive(Clone, Copy)]
struct CarveColumn {
    surface: [i32; 3],
    original_surface: BlockState,
    depth: i32,
}

impl CarveColumn {
    fn bottom_y(&self) -> i32 {
        self.surface[1] - self.depth
    }

    fn contains_y(&self, y: i32) -> bool {
        y >= self.bottom_y() && y <= self.surface[1]
    }
}

type Columns = HashMap<[i32; 2], CarveColumn>;

fn key([x, _, z]: [i32; 3]) -> [i32; 2] {
    [x, z]
}

fn find_surface<L: FeatureLevel>(def: &CrevasseDef, region: &L, [x, y, z]: [i32; 3], range: i32) -> Option<([i32; 3], BlockState)> {
    let top = y + range / 2;
    let mut above_empty = region.block([x, top + 1, z]).is_air();
    let min_y = region.min_y().max(top - range);
    let mut position = [x, top, z];
    while position[1] >= min_y {
        let state = region.block(position);
        if def.carvable.test(region, position) && above_empty {
            return Some((position, state));
        }
        above_empty = state.is_air();
        position[1] -= 1;
    }
    None
}

fn steep_neighbor(columns: &Columns, column: &CarveColumn) -> bool {
    HORIZONTAL.iter().any(|direction| {
        columns
            .get(&key(direction.relative(column.surface)))
            .is_some_and(|neighbor| (column.surface[1] - neighbor.surface[1]).abs() > MAX_STEP_HEIGHT_DIFFERENCE)
    })
}

fn keep_connected(columns: &mut Columns, origin: [i32; 3]) {
    let Some(origin_column) = columns.get(&key(origin)).copied().filter(|column| !steep_neighbor(columns, column)) else {
        columns.clear();
        return;
    };
    let mut connected = vec![origin_column];
    let mut processed = HashSet::from([key(origin)]);
    let mut index = 0;
    while index < connected.len() {
        let surface = connected[index].surface;
        for direction in HORIZONTAL {
            let neighbor_key = key(direction.relative(surface));
            if let Some(neighbor) = columns.get(&neighbor_key)
                && !processed.contains(&neighbor_key)
                && !steep_neighbor(columns, neighbor)
            {
                connected.push(*neighbor);
                processed.insert(neighbor_key);
            }
        }
        index += 1;
    }
    *columns = connected.into_iter().map(|column| (key(column.surface), column)).collect();
}

#[allow(clippy::too_many_arguments)]
fn append_branch<L: FeatureLevel>(
    def: &CrevasseDef,
    columns: &mut Columns,
    region: &L,
    random: &mut L::Random,
    origin: [i32; 3],
    length: i32,
    carve_depth: i32,
    mut yaw: f32,
) {
    let mut cursor_x = f64::from(origin[0]);
    let mut cursor_z = f64::from(origin[2]);
    let mut previous_surface_y = origin[1];
    let mut yaw_acceleration = 0.0f32;
    for step in 0..length {
        cursor_x += calcite_math::cos(f64::from(yaw));
        cursor_z += calcite_math::sin(f64::from(yaw));
        let turn_direction = random.next_gaussian() as f32;
        let turn_magnitude = random.next_float();
        yaw_acceleration = yaw_acceleration * 0.5 + turn_direction * turn_magnitude * def.twistiness;
        yaw += yaw_acceleration * def.turn_factor;
        let block_x = floor(cursor_x);
        let block_z = floor(cursor_z);
        let Some((surface, _)) = find_surface(def, region, [block_x, previous_surface_y, block_z], def.cursor_search_range) else {
            continue;
        };
        let progress = step as f32 / length as f32;
        let taper = 1.0 - progress * def.tapering;
        let radius = (def.max_width as f32 * 0.5 * taper).max(0.5);
        let radius_squared = radius * radius;
        let max_depth = ((carve_depth as f32 * taper) as i32).max(1);
        let expanded = ceil(radius);
        for x in block_x - expanded..=block_x + expanded {
            for z in block_z - expanded..=block_z + expanded {
                let (dx, dz) = ((x - block_x) as f32, (z - block_z) as f32);
                if dx * dx + dz * dz > radius_squared || columns.contains_key(&[x, z]) {
                    continue;
                }
                let Some((column_surface, original)) = find_surface(def, region, [x, surface[1], z], def.column_search_range) else {
                    continue;
                };
                let mut depth = 1;
                let mut test = Direction::Down.relative(column_surface);
                while depth < max_depth && def.carvable.test(region, test) {
                    test[1] -= 1;
                    depth += 1;
                }
                columns.insert([x, z], CarveColumn { surface: column_surface, original_surface: original, depth: depth - 1 });
            }
        }
        previous_surface_y = surface[1];
    }
}

fn exposes_side_liquid<L: FeatureLevel>(region: &L, position: [i32; 3]) -> bool {
    HORIZONTAL.iter().any(|direction| !region.fluid(direction.relative(position)).is_empty())
}

fn seal_sides<L: FeatureLevel>(def: &CrevasseDef, region: &mut L, random: &mut L::Random, columns: &Columns, column: &CarveColumn, position: [i32; 3], placed: Block) {
    for direction in HORIZONTAL {
        let neighbor = direction.relative(position);
        if def.barrier.test(region, neighbor) {
            continue;
        }
        if columns.get(&key(neighbor)).is_some_and(|other| other.contains_y(position[1])) {
            continue;
        }
        if region.block(neighbor).block() != placed {
            region.set_block(random, neighbor, column.original_surface, UPDATE_CLIENTS);
        }
    }
}

fn carve<L: FeatureLevel>(def: &CrevasseDef, region: &mut L, random: &mut L::Random, columns: &Columns, column: &CarveColumn, fill_level: i32) {
    let bottom = column.bottom_y();
    let mut carved = false;
    let mut position = column.surface;
    while position[1] >= bottom {
        let fill = def.fill.optional_state(region, random, position);
        let fill = fill.filter(|_| position[1] <= fill_level);
        if fill.is_none() && exposes_side_liquid(region, position) {
            break;
        }
        let state = fill.unwrap_or(BlockState::AIR);
        seal_sides(def, region, random, columns, column, position, state.block());
        region.set_block(random, position, state, UPDATE_CLIENTS);
        if fill.is_some() && position[1] == bottom {
            let below = Direction::Down.relative(position);
            if !def.barrier.test(region, below) && region.block(below).block() != state.block() {
                region.set_block(random, below, column.original_surface, UPDATE_CLIENTS);
            }
        }
        carved = true;
        position[1] -= 1;
    }
    if carved && let Some(surface) = def.surface.optional_state(region, random, column.surface) {
        region.set_block(random, column.surface, surface, UPDATE_CLIENTS);
    }
}

pub fn place<L: FeatureLevel>(def: &CrevasseDef, region: &mut L, random: &mut L::Random, origin: [i32; 3]) -> bool {
    let carve_depth = def.carve_depth.sample(random);
    if origin[1] <= region.min_y() + carve_depth {
        return false;
    }
    let length = def.max_length / 2;
    let yaw = random.next_float() * std::f64::consts::TAU as f32;
    let fill_depth = def.fill_depth.sample(random);
    let mut columns = Columns::new();
    for direction in 0..2 {
        append_branch(def, &mut columns, region, random, origin, length, carve_depth, yaw + direction as f32 * std::f64::consts::PI as f32);
    }
    keep_connected(&mut columns, origin);
    if (columns.len() as i32) < def.min_footprint {
        return false;
    }
    let lowest = columns.values().map(|column| column.surface[1]).min().expect("the footprint is not empty");
    let fill_level = (origin[1] - fill_depth).min(lowest - 1);
    let mut ordered: Vec<CarveColumn> = columns.values().copied().collect();
    ordered.sort_by_key(|column| (column.surface[0], column.surface[2]));
    for column in &ordered {
        carve(def, region, random, &columns, column, fill_level);
    }
    true
}
