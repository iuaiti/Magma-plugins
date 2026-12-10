use calcite_data::BlockState;
use calcite_random::RandomSource;

use crate::feature::blocks::{below, known, offset, tag, with_flag};
use crate::feature::defs::MushroomDef;
use crate::feature::level::{FeatureLevel, LevelReader};

const UPDATE_ALL: u32 = 3;
const SIDES: [&str; 4] = ["west", "east", "north", "south"];

fn place_block<L: FeatureLevel>(region: &mut L, random: &mut L::Random, position: [i32; 3], state: BlockState) {
    let current = region.block(position);
    if current.is_air() || tag("minecraft:replaceable_by_mushrooms").contains(current.block()) {
        region.set_block(random, position, state, UPDATE_ALL);
    }
}

fn try_flag(state: BlockState, name: &str, value: bool) -> BlockState {
    let boolean = state.block().property(name).is_some_and(|property| property.values() == ["true", "false"]);
    if boolean { with_flag(state, name, value) } else { state }
}

fn with_sides(state: BlockState, sides: [bool; 4]) -> BlockState {
    SIDES.iter().zip(sides).fold(state, |state, (side, value)| try_flag(state, side, value))
}

fn radius_at(def: &MushroomDef, y: i32) -> i32 {
    if def.red || y <= 3 { 0 } else { def.radius }
}

fn valid_position<L: LevelReader>(def: &MushroomDef, region: &L, origin: [i32; 3], height: i32) -> bool {
    let y = origin[1];
    if y < region.min_y() + 1 || y + height + 1 > region.max_y() || !def.can_place_on.test(region, below(origin)) {
        return false;
    }
    for dy in 0..=height {
        let radius = radius_at(def, dy);
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let state = region.block(offset(origin, dx, dy, dz));
                if !state.is_air() && !known().leaves.contains(state.block()) {
                    return false;
                }
            }
        }
    }
    true
}

pub fn place<L: FeatureLevel>(def: &MushroomDef, region: &mut L, random: &mut L::Random, origin: [i32; 3]) -> bool {
    let mut height = random.next_int_bounded(3) + 4;
    if random.next_int_bounded(12) == 0 {
        height *= 2;
    }
    if !valid_position(def, region, origin, height) {
        return false;
    }
    if def.red {
        red_cap(def, region, random, origin, height);
    } else {
        brown_cap(def, region, random, origin, height);
    }
    for dy in 0..height {
        let stem = def.stem.state(region, random, origin);
        place_block(region, random, offset(origin, 0, dy, 0), stem);
    }
    true
}

fn brown_cap<L: FeatureLevel>(def: &MushroomDef, region: &mut L, random: &mut L::Random, origin: [i32; 3], height: i32) {
    let radius = def.radius;
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            let (min_x, max_x, min_z, max_z) = (dx == -radius, dx == radius, dz == -radius, dz == radius);
            let (x_edge, z_edge) = (min_x || max_x, min_z || max_z);
            if x_edge && z_edge {
                continue;
            }
            let west = min_x || z_edge && dx == 1 - radius;
            let east = max_x || z_edge && dx == radius - 1;
            let north = min_z || x_edge && dz == 1 - radius;
            let south = max_z || x_edge && dz == radius - 1;
            let state = with_sides(def.cap.state(region, random, origin), [west, east, north, south]);
            place_block(region, random, offset(origin, dx, height, dz), state);
        }
    }
}

fn red_cap<L: FeatureLevel>(def: &MushroomDef, region: &mut L, random: &mut L::Random, origin: [i32; 3], height: i32) {
    for dy in height - 3..=height {
        let radius = if dy < height { def.radius } else { def.radius - 1 };
        let center = def.radius - 2;
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let x_edge = dx == -radius || dx == radius;
                let z_edge = dz == -radius || dz == radius;
                if dy < height && x_edge == z_edge {
                    continue;
                }
                let state = try_flag(def.cap.state(region, random, origin), "up", dy >= height - 1);
                let state = with_sides(state, [dx < -center, dx > center, dz < -center, dz > center]);
                place_block(region, random, offset(origin, dx, dy, dz), state);
            }
        }
    }
}
