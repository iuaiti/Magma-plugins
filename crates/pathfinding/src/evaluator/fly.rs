use super::Search;
use calcite_math::java_max;
use crate::path_type::PathType;
use crate::pos::floor;
use crate::tuning::tuning;
use crate::world::PathWorld;

const SOUTH: usize = 0;
const WEST: usize = 1;
const EAST: usize = 2;
const NORTH: usize = 3;
const UP: usize = 4;
const DOWN: usize = 5;
const SOUTH_UP: usize = 6;
const WEST_UP: usize = 7;
const EAST_UP: usize = 8;
const NORTH_UP: usize = 9;
const SOUTH_DOWN: usize = 10;
const WEST_DOWN: usize = 11;
const EAST_DOWN: usize = 12;
const NORTH_DOWN: usize = 13;
const NORTH_EAST: usize = 14;
const SOUTH_EAST: usize = 15;
const NORTH_WEST: usize = 16;
const SOUTH_WEST: usize = 17;

const STEPS: [([i32; 3], &[usize]); 26] = [
    ([0, 0, 1], &[]),
    ([-1, 0, 0], &[]),
    ([1, 0, 0], &[]),
    ([0, 0, -1], &[]),
    ([0, 1, 0], &[]),
    ([0, -1, 0], &[]),
    ([0, 1, 1], &[SOUTH, UP]),
    ([-1, 1, 0], &[WEST, UP]),
    ([1, 1, 0], &[EAST, UP]),
    ([0, 1, -1], &[NORTH, UP]),
    ([0, -1, 1], &[SOUTH, DOWN]),
    ([-1, -1, 0], &[WEST, DOWN]),
    ([1, -1, 0], &[EAST, DOWN]),
    ([0, -1, -1], &[NORTH, DOWN]),
    ([1, 0, -1], &[NORTH, EAST]),
    ([1, 0, 1], &[SOUTH, EAST]),
    ([-1, 0, -1], &[NORTH, WEST]),
    ([-1, 0, 1], &[SOUTH, WEST]),
    ([1, 1, -1], &[NORTH_EAST, NORTH, EAST, UP, NORTH_UP, EAST_UP]),
    ([1, 1, 1], &[SOUTH_EAST, SOUTH, EAST, UP, SOUTH_UP, EAST_UP]),
    ([-1, 1, -1], &[NORTH_WEST, NORTH, WEST, UP, NORTH_UP, WEST_UP]),
    ([-1, 1, 1], &[SOUTH_WEST, SOUTH, WEST, UP, SOUTH_UP, WEST_UP]),
    ([1, -1, -1], &[NORTH_EAST, NORTH, EAST, DOWN, NORTH_DOWN, EAST_DOWN]),
    ([1, -1, 1], &[SOUTH_EAST, SOUTH, EAST, DOWN, SOUTH_DOWN, EAST_DOWN]),
    ([-1, -1, -1], &[NORTH_WEST, NORTH, WEST, DOWN, NORTH_DOWN, WEST_DOWN]),
    ([-1, -1, 1], &[SOUTH_WEST, SOUTH, WEST, DOWN, SOUTH_DOWN, WEST_DOWN]),
];

impl<W: PathWorld> Search<'_, W> {
    pub(super) fn fly_start(&mut self, random: &mut impl FnMut(i32) -> i32) -> u32 {
        let body = self.mob.body;
        let [x, y, z] = body.position;
        let start_y = if self.eval.can_float && body.in_water {
            let mut start_y = self.mob.block[1];
            while self.blocks.is_water_block(self.block(floor(x), start_y, floor(z))) {
                start_y += 1;
            }
            start_y
        } else {
            floor(y + 0.5)
        };
        let start = [floor(x), start_y, floor(z)];
        if !self.fly_can_start_at(start) {
            let area = body.bounding_box;
            let fly = &tuning().fly;
            if area.size() >= f64::from(fly.small_mob_size) {
                let block_y = f64::from(self.mob.block[1]);
                for [corner_x, corner_z] in [
                    [area.min[0], area.min[2]],
                    [area.min[0], area.max[2]],
                    [area.max[0], area.min[2]],
                    [area.max[0], area.max[2]],
                ] {
                    let corner = [floor(corner_x), floor(block_y), floor(corner_z)];
                    if self.fly_can_start_at(corner) {
                        return self.start_node(corner);
                    }
                }
            } else {
                let padding = [0, 1, 2].map(|axis| java_max(0.0, f64::from(fly.start_box_size) - area.size_along(axis)));
                let inflated = area.inflate(padding);
                let low = inflated.min.map(floor);
                let high = inflated.max.map(floor);
                let size = [0, 1, 2].map(|axis| high[axis] - low[axis] + 1);
                for _ in 0..fly.start_candidates {
                    let candidate = [0, 1, 2].map(|axis| low[axis] + random(size[axis]));
                    if self.fly_can_start_at(candidate) {
                        return self.start_node(candidate);
                    }
                }
            }
        }
        self.start_node(start)
    }

    fn fly_can_start_at(&mut self, [x, y, z]: [i32; 3]) -> bool {
        let path_type = self.cached_type(x, y, z);
        self.malus(path_type) >= 0.0
    }

    pub(super) fn fly_neighbors(&mut self, out: &mut [u32; 32], current: u32) -> usize {
        let mut count = 0;
        let [x, y, z] = self.node(current).position();
        let mut found = [None; 26];
        for (index, ([dx, dy, dz], required)) in STEPS.into_iter().enumerate() {
            let node = self.fly_accepted_node(x + dx, y + dy, z + dz);
            found[index] = node;
            if self.is_open(node) && required.iter().all(|&side| self.has_malus(found[side])) {
                out[count] = node.expect("an open node exists");
                count += 1;
            }
        }
        count
    }

    fn fly_accepted_node(&mut self, x: i32, y: i32, z: i32) -> Option<u32> {
        let path_type = self.cached_type(x, y, z);
        let cost = self.malus(path_type);
        if cost < 0.0 {
            return None;
        }
        let id = self.get_node(x, y, z);
        let node = self.node_mut(id);
        node.path_type = path_type;
        node.cost_malus = java_max(node.cost_malus, cost);
        if path_type == PathType::Walkable {
            node.cost_malus += tuning().fly.walkable_malus;
        }
        Some(id)
    }
}
