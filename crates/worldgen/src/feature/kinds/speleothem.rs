use calcite_math::JavaFloat;
use calcite_data::{Block, BlockState, Direction};
use calcite_random::RandomSource;

use crate::feature::level::FeatureLevel;
use crate::feature::blocks::{HORIZONTAL, block, try_with, with, with_flag};
use crate::feature::defs::{BlockSet, ClusterDef, ClusterMode, SpeleothemDef};

const UPDATE_CLIENTS: u32 = 2;

pub fn is_empty_or_water(state: BlockState) -> bool {
    state.is_air() || state.block() == block("minecraft:water")
}

pub fn is_empty_or_water_or_lava(state: BlockState) -> bool {
    is_empty_or_water(state) || state.block() == block("minecraft:lava")
}

pub fn is_base(state: BlockState, base: Block, replaceable: &BlockSet) -> bool {
    state.block() == base || replaceable.contains(state)
}

pub fn place_base<L: FeatureLevel>(region: &mut L, random: &mut L::Random, position: [i32; 3], base: Block, replaceable: &BlockSet) -> bool {
    if !replaceable.contains(region.block(position)) {
        return false;
    }
    region.set_block(random, position, base.default_state(), UPDATE_CLIENTS);
    true
}

pub fn column<L: FeatureLevel>(
    region: &L,
    position: [i32; 3],
    range: i32,
    inside: impl Fn(BlockState) -> bool,
    edge: impl Fn(BlockState) -> bool,
) -> Option<[Option<i32>; 2]> {
    if !inside(region.block(position)) {
        return None;
    }
    let scan = |step: i32| {
        let mut y = position[1];
        let mut index = 1;
        while index < range && inside(region.block([position[0], y, position[2]])) {
            y += step;
            index += 1;
        }
        edge(region.block([position[0], y, position[2]])).then_some(y)
    };
    let ceiling = scan(1);
    let floor = scan(-1);
    Some([floor, ceiling])
}

pub struct Speleothem<'d> {
    pub base: Block,
    pub pointed: Block,
    pub replaceable: &'d BlockSet,
    pub set_attached: bool,
}

impl Speleothem<'_> {
    pub fn grow<L: FeatureLevel>(&self, region: &mut L, random: &mut L::Random, start: [i32; 3], tip: Direction, height: i32, merged: bool) {
        if !is_base(region.block(tip.opposite().relative(start)), self.base, self.replaceable) {
            return;
        }
        let vertical = tip.name();
        let mut parts = Vec::with_capacity(height.max(0) as usize);
        if height >= 3 {
            parts.push("base");
            parts.extend(std::iter::repeat_n("middle", (height - 3) as usize));
        }
        if height >= 2 {
            parts.push("frustum");
        }
        if height >= 1 {
            parts.push(if merged { "tip_merge" } else { "tip" });
        }
        let mut position = start;
        for (index, thickness) in parts.into_iter().enumerate() {
            let state = with(with(self.pointed.default_state(), "vertical_direction", vertical), "thickness", thickness);
            let state = if index == 0 && self.set_attached { try_with(state, "attached", "true") } else { state };
            let state = with_flag(state, "waterlogged", region.fluid(position).is_water());
            region.set_block(random, position, state, UPDATE_CLIENTS);
            position = tip.relative(position);
        }
    }
}

pub fn place<L: FeatureLevel>(def: &SpeleothemDef, region: &mut L, random: &mut L::Random, origin: [i32; 3]) -> bool {
    let shape = Speleothem { base: def.base.get(), pointed: def.pointed.get(), replaceable: &def.replaceable, set_attached: false };
    let above = is_base(region.block(Direction::Up.relative(origin)), shape.base, shape.replaceable);
    let below = is_base(region.block(Direction::Down.relative(origin)), shape.base, shape.replaceable);
    let tip = match (above, below) {
        (true, true) => {
            if random.next_boolean() {
                Direction::Down
            } else {
                Direction::Up
            }
        }
        (true, false) => Direction::Down,
        (false, true) => Direction::Up,
        (false, false) => return false,
    };
    let root = tip.opposite().relative(origin);
    place_base(region, random, root, shape.base, shape.replaceable);
    for direction in HORIZONTAL {
        if random.next_float() > def.directional {
            continue;
        }
        let first = direction.relative(root);
        place_base(region, random, first, shape.base, shape.replaceable);
        if random.next_float() > def.radius2 {
            continue;
        }
        let second = Direction::ALL[random.next_int_bounded(6) as usize].relative(first);
        place_base(region, random, second, shape.base, shape.replaceable);
        if random.next_float() > def.radius3 {
            continue;
        }
        let third = Direction::ALL[random.next_int_bounded(6) as usize].relative(second);
        place_base(region, random, third, shape.base, shape.replaceable);
    }
    let taller = random.next_float() < def.taller && is_empty_or_water(region.block(tip.relative(origin)));
    shape.grow(region, random, origin, tip, if taller { 2 } else { 1 }, false);
    true
}

fn clamped_map_float(value: f32, from_max: f32, to_min: f32, to_max: f32) -> f32 {
    let factor = value / from_max;
    if factor < 0.0 {
        to_min
    } else if factor > 1.0 {
        to_max
    } else {
        to_min + factor * (to_max - to_min)
    }
}

fn clamped_map_double(value: f64, from_max: f64, to_min: f64, to_max: f64) -> f64 {
    let factor = value / from_max;
    if factor < 0.0 {
        to_min
    } else if factor > 1.0 {
        to_max
    } else {
        to_min + factor * (to_max - to_min)
    }
}

pub fn place_cluster<L: FeatureLevel>(def: &ClusterDef, region: &mut L, random: &mut L::Random, origin: [i32; 3]) -> bool {
    if !is_empty_or_water(region.block(origin)) {
        return false;
    }
    let height = def.height.sample(random);
    let wetness = def.wetness.sample(random);
    let density = def.density.sample(random);
    let x_radius = def.radius.sample(random);
    let z_radius = def.radius.sample(random);
    for dx in -x_radius..=x_radius {
        for dz in -z_radius..=z_radius {
            let edge = (x_radius - dx.abs()).min(z_radius - dz.abs());
            let chance = f64::from(clamped_map_float(edge as f32, def.edge_distance as f32, def.edge_chance, 1.0));
            let position = [origin[0] + dx, origin[1], origin[2] + dz];
            cluster_column(def, region, random, position, [dx, dz], wetness, chance, height, density);
        }
    }
    true
}

fn speleothem_height(def: &ClusterDef, random: &mut impl RandomSource, [dx, dz]: [i32; 2], density: f32, max_height: i32) -> i32 {
    if random.next_float() > density {
        return 0;
    }
    let distance = dx.abs() + dz.abs();
    let mean = clamped_map_double(f64::from(distance), f64::from(def.center_distance), f64::from(max_height) / 2.0, 0.0) as f32;
    let sample = mean + random.next_gaussian() as f32 * def.height_deviation as f32;
    sample.java_clamp(0.0, max_height as f32) as i32
}

#[allow(clippy::too_many_arguments)]
fn cluster_column<L: FeatureLevel>(
    def: &ClusterDef,
    region: &mut L,
    random: &mut L::Random,
    position: [i32; 3],
    offset: [i32; 2],
    wetness: f32,
    chance: f64,
    cluster_height: i32,
    density: f32,
) {
    let options = &def.placement;
    let shape = Speleothem { base: def.base.get(), pointed: def.pointed.get(), replaceable: &def.replaceable, set_attached: options.set_attached };
    let can_place = |state: BlockState| if options.allow_water { is_empty_or_water(state) } else { state.is_air() };
    let Some([scanned_floor, scanned_ceiling]) = column(region, position, def.search_range, can_place, |state| !is_empty_or_water(state)) else {
        return;
    };
    let scanned_height = match (scanned_floor, scanned_ceiling) {
        (Some(floor_y), Some(ceiling_y)) => Some(ceiling_y - floor_y - 1),
        _ => None,
    };
    let base_floor = scanned_floor.filter(|_| options.mode != ClusterMode::CeilingOnly);
    let ceiling = scanned_ceiling.filter(|_| options.mode != ClusterMode::FloorOnly);
    if ceiling.is_none() && base_floor.is_none() {
        return;
    }
    let max_for_column = match scanned_height {
        Some(height) if options.mode != ClusterMode::FloorAndCeiling => cluster_height.min(height),
        _ => cluster_height,
    };
    let at = |y: i32| [position[0], y, position[2]];
    let wants_pool = random.next_float() < wetness;
    let mut floor = base_floor;
    if let Some(floor_y) = base_floor
        && wants_pool
        && can_place_pool(def, region, at(floor_y))
    {
        floor = Some(floor_y - 1);
        region.set_block(random, at(floor_y), block("minecraft:water").default_state(), UPDATE_CLIENTS);
    }
    let lava = block("minecraft:lava");
    let wants_stalactite = random.next_double() < chance;
    let stalactite = match ceiling {
        Some(ceiling_y) if wants_stalactite && region.block(at(ceiling_y)).block() != lava => {
            let thickness = def.layer_thickness.sample(random);
            replace_with_base(&shape, region, random, at(ceiling_y), thickness, Direction::Up);
            let max = match floor {
                Some(floor_y) if options.mode == ClusterMode::FloorAndCeiling => cluster_height.min(ceiling_y - floor_y),
                _ => max_for_column,
            };
            speleothem_height(def, random, offset, density, max)
        }
        _ => 0,
    };
    let wants_stalagmite = random.next_double() < chance;
    let stalagmite = match floor {
        Some(floor_y) if wants_stalagmite && region.block(at(floor_y)).block() != lava => {
            let thickness = def.layer_thickness.sample(random);
            replace_with_base(&shape, region, random, at(floor_y), thickness, Direction::Down);
            if ceiling.is_some() {
                let difference = def.max_height_diff;
                0.max(stalactite + random.next_int_bounded(difference * 2 + 1) - difference)
            } else {
                speleothem_height(def, random, offset, density, max_for_column)
            }
        }
        _ => 0,
    };
    let (mut actual_stalactite, mut actual_stalagmite) = match (ceiling, floor) {
        (Some(ceiling_y), Some(floor_y)) if ceiling_y - stalactite <= floor_y + stalagmite => {
            let lowest_bottom = (ceiling_y - stalactite).max(floor_y + 1);
            let highest_top = (floor_y + stalagmite).min(ceiling_y - 1);
            let bottom = random.next_int_bounded(highest_top + 1 - lowest_bottom + 1) + lowest_bottom;
            (ceiling_y - bottom, bottom - 1 - floor_y)
        }
        _ => (stalactite, stalagmite),
    };
    let available = |start: [i32; 3], step: i32, desired: i32| {
        let mut height = 0;
        while height < desired && can_place(region.block([start[0], start[1] + step * height, start[2]])) {
            height += 1;
        }
        height
    };
    if let Some(ceiling_y) = ceiling {
        actual_stalactite = available(at(ceiling_y - 1), -1, actual_stalactite);
    }
    if let Some(floor_y) = floor {
        actual_stalagmite = available(at(floor_y + 1), 1, actual_stalagmite);
    }
    let column_height = match (floor, ceiling) {
        (Some(floor_y), Some(ceiling_y)) => Some(ceiling_y - floor_y - 1),
        _ => None,
    };
    let merge = random.next_boolean()
        && actual_stalactite > 0
        && actual_stalagmite > 0
        && column_height == Some(actual_stalactite + actual_stalagmite);
    if let Some(ceiling_y) = ceiling {
        shape.grow(region, random, at(ceiling_y - 1), Direction::Down, actual_stalactite, merge);
    }
    if let Some(floor_y) = floor {
        shape.grow(region, random, at(floor_y + 1), Direction::Up, actual_stalagmite, merge);
    }
}

fn can_place_pool<L: FeatureLevel>(def: &ClusterDef, region: &L, position: [i32; 3]) -> bool {
    let state = region.block(position).block();
    if state == block("minecraft:water") || state == def.base.get() || state == def.pointed.get() {
        return false;
    }
    if region.fluid(Direction::Up.relative(position)).is_water() {
        return false;
    }
    let adjacent = |at: [i32; 3]| {
        let neighbor = region.block(at);
        crate::feature::blocks::tag("minecraft:base_stone_overworld").contains(neighbor.block()) || region.fluid(at).is_water()
    };
    HORIZONTAL.iter().all(|direction| adjacent(direction.relative(position))) && adjacent(Direction::Down.relative(position))
}

fn replace_with_base<L: FeatureLevel>(shape: &Speleothem, region: &mut L, random: &mut L::Random, first: [i32; 3], count: i32, direction: Direction) {
    let mut position = first;
    for _ in 0..count {
        if !place_base(region, random, position, shape.base, shape.replaceable) {
            return;
        }
        position = direction.relative(position);
    }
}
