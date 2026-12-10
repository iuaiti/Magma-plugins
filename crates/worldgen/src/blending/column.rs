use calcite_data::{Block, BlockState};
use calcite_physics::{BlockGetter, CollisionContext, collision_shape};

use super::data::{BlendingData, INSIDE_MAX, OUTSIDE_MAX, NO_VALUE, inside_index, outside_index};
use super::{EAST, NORTH, NORTH_EAST, NORTH_WEST, SOUTH, SOUTH_EAST, Sides, WEST};
use crate::biome::Biome;
use crate::mth::floor_f32;
use crate::tags::BlockTag;

const SURFACE_BLOCKS: [&str; 11] = [
    "minecraft:podzol",
    "minecraft:gravel",
    "minecraft:grass_block",
    "minecraft:stone",
    "minecraft:coarse_dirt",
    "minecraft:sand",
    "minecraft:red_sand",
    "minecraft:mycelium",
    "minecraft:snow_block",
    "minecraft:terracotta",
    "minecraft:dirt",
];
static EMPTY_CONTEXT: CollisionContext = CollisionContext::Empty { fluids: false };

pub trait OldChunk: BlockGetter {
    fn primed_world_surface_wg(&self, x: i32, z: i32) -> Option<i32>;

    fn old_biome(&self, block: [i32; 2], quart_y: i32) -> Biome;
}

struct Ground {
    surface: Vec<Block>,
    leaves: BlockTag,
    logs: BlockTag,
    mushrooms: [Option<Block>; 2],
}

impl Ground {
    fn new() -> Ground {
        Ground {
            surface: SURFACE_BLOCKS.iter().filter_map(|name| Block::from_name(name)).collect(),
            leaves: BlockTag::load("minecraft:leaves"),
            logs: BlockTag::load("minecraft:logs"),
            mushrooms: [Block::from_name("minecraft:brown_mushroom_block"), Block::from_name("minecraft:red_mushroom_block")],
        }
    }

    fn is_ground(&self, chunk: &dyn OldChunk, pos: [i32; 3]) -> bool {
        let state = chunk.block_state(pos);
        if state.is_air() || self.leaves.contains(state.block()) || self.logs.contains(state.block()) {
            return false;
        }
        if self.mushrooms.contains(&Some(state.block())) {
            return false;
        }
        !collision_shape(state, &Getter(chunk), pos, &EMPTY_CONTEXT).is_empty()
    }
}

struct Getter<'c>(&'c dyn OldChunk);

impl BlockGetter for Getter<'_> {
    fn block_state(&self, pos: [i32; 3]) -> BlockState {
        self.0.block_state(pos)
    }

    fn block_entity_shape(&self, pos: [i32; 3]) -> Option<calcite_physics::BlockEntityShape> {
        self.0.block_entity_shape(pos)
    }
}

impl BlendingData {
    pub fn calculate(&mut self, chunk: &dyn OldChunk, new_sides: Sides) {
        let ground = Ground::new();
        let add = |data: &mut BlendingData, index: usize, x: i32, z: i32| data.add_column(&ground, chunk, index, [x, z]);
        if new_sides.any(NORTH | WEST | NORTH_WEST) {
            add(self, inside_index(0, 0), 0, 0);
        }
        if new_sides.has(NORTH) {
            for i in 1..=INSIDE_MAX {
                add(self, inside_index(i, 0), 4 * i, 0);
            }
        }
        if new_sides.has(WEST) {
            for i in 1..=INSIDE_MAX {
                add(self, inside_index(0, i), 0, 4 * i);
            }
        }
        if new_sides.has(EAST) {
            for i in 1..=INSIDE_MAX {
                add(self, outside_index(OUTSIDE_MAX, i), 15, 4 * i);
            }
        }
        if new_sides.has(SOUTH) {
            for i in 0..=INSIDE_MAX {
                add(self, outside_index(i, OUTSIDE_MAX), 4 * i, 15);
            }
        }
        if new_sides.has(EAST) && new_sides.has(NORTH_EAST) {
            add(self, outside_index(OUTSIDE_MAX, 0), 15, 0);
        }
        if new_sides.has(EAST) && new_sides.has(SOUTH) && new_sides.has(SOUTH_EAST) {
            add(self, outside_index(OUTSIDE_MAX, OUTSIDE_MAX), 15, 15);
        }
    }

    fn add_column(&mut self, ground: &Ground, chunk: &dyn OldChunk, index: usize, [x, z]: [i32; 2]) {
        if self.heights[index] == NO_VALUE {
            self.heights[index] = self.height_at(ground, chunk, x, z) as f32;
        }
        self.densities[index] = Some(self.density_column(ground, chunk, [x, z], floor_f32(self.heights[index])));
        self.biomes[index] = Some(self.biome_column(chunk, x, z));
    }

    fn height_at(&self, ground: &Ground, chunk: &dyn OldChunk, x: i32, z: i32) -> i32 {
        let max_y = self.area.max_y();
        let top = chunk.primed_world_surface_wg(x, z).map_or(max_y, |height| height.min(max_y));
        let min_y = self.area.min_y;
        let mut y = top;
        while y > min_y {
            if ground.surface.contains(&chunk.block_state([x, y, z]).block()) {
                return y;
            }
            y -= 1;
        }
        min_y
    }

    fn density_column(&self, ground: &Ground, chunk: &dyn OldChunk, [x, z]: [i32; 2], height: i32) -> Vec<f32> {
        let mut densities = vec![-1.0f32; self.cell_count_per_column() as usize];
        let mut y = self.area.max_y() + 1;
        let mut read1 = || {
            y -= 1;
            if ground.is_ground(chunk, [x, y, z]) { 1.0f32 } else { -1.0 }
        };
        let mut last7 = read7(&mut read1);
        for cell in (0..densities.len().saturating_sub(1)).rev() {
            let one = read1();
            let current7 = read7(&mut read1);
            densities[cell] = (last7 + one + current7) / 15.0;
            last7 = current7;
        }
        let highest = self.cell_y_index(height.div_euclid(8));
        if highest >= 0 && highest as usize + 1 < densities.len() {
            let in_cell = (height as f32 + 0.5) % 8.0 / 8.0;
            let amplitude = (1.0 - in_cell) / in_cell;
            let max = calcite_math::java_max(amplitude, 1.0) * 0.25;
            densities[highest as usize + 1] = -amplitude / max;
            densities[highest as usize] = 1.0 / max;
        }
        densities
    }

    fn biome_column(&self, chunk: &dyn OldChunk, x: i32, z: i32) -> Vec<Biome> {
        let min_quart = self.area.min_y >> 2;
        (0..self.quart_count_per_column())
            .map(|index| chunk.old_biome([x, z], index + min_quart))
            .collect()
    }
}

fn read7(read1: &mut dyn FnMut() -> f32) -> f32 {
    let mut sum = 0.0f32;
    for _ in 0..7 {
        sum += read1();
    }
    sum
}
