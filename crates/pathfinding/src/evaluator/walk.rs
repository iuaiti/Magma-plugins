use super::Search;
use crate::blocks::PathComputationType;
use crate::java::floor_f32;
use calcite_math::java_max;
use crate::node::Node;
use crate::path_type::PathType;
use crate::pos::{ceil, floor};
use crate::tuning::tuning;
use crate::world::{Aabb, PathWorld};

pub(crate) const HORIZONTAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

pub(crate) fn clockwise(direction: usize) -> usize {
    (direction + 1) % 4
}

fn has_partial_collision(path_type: PathType) -> bool {
    matches!(path_type, PathType::Fence | PathType::DoorWoodClosed | PathType::DoorIronClosed)
}

impl<W: PathWorld> Search<'_, W> {
    pub(super) fn walk_start(&mut self) -> u32 {
        let [x, y, z] = self.mob.body.position;
        let (block_x, block_z) = (floor(x), floor(z));
        let mut start_y = self.mob.block[1];
        let mut state = self.block(block_x, start_y, block_z);
        if !self.stands_on_fluid(state) {
            if self.eval.can_float && self.mob.body.in_floatable_fluid {
                while self.blocks.has_floatable_fluid(state) {
                    start_y += 1;
                    state = self.block(block_x, start_y, block_z);
                }
                start_y -= 1;
            } else if self.mob.body.on_ground {
                start_y = floor(y + 0.5);
            } else {
                let mut probe = floor(y + 1.0);
                while probe > self.min_y {
                    start_y = probe;
                    probe -= 1;
                    let below = self.block(block_x, probe, block_z);
                    if !self.blocks.is_air(below) && !self.blocks.is_pathfindable(below, PathComputationType::Land) {
                        break;
                    }
                }
            }
        } else {
            while self.stands_on_fluid(state) {
                start_y += 1;
                state = self.block(block_x, start_y, block_z);
            }
            start_y -= 1;
        }
        let [mob_x, _, mob_z] = self.mob.block;
        if !self.can_start_at([mob_x, start_y, mob_z]) {
            let area = self.mob.body.bounding_box;
            for [corner_x, corner_z] in [
                [area.min[0], area.min[2]],
                [area.min[0], area.max[2]],
                [area.max[0], area.min[2]],
                [area.max[0], area.max[2]],
            ] {
                let corner = [floor(corner_x), start_y, floor(corner_z)];
                if self.can_start_at(corner) {
                    return self.start_node(corner);
                }
            }
        }
        self.start_node([mob_x, start_y, mob_z])
    }

    fn can_start_at(&mut self, [x, y, z]: [i32; 3]) -> bool {
        let path_type = self.cached_type(x, y, z);
        path_type != PathType::Open && self.malus(path_type) >= 0.0
    }

    pub(super) fn jump_size(&mut self, x: i32, y: i32, z: i32) -> (i32, PathType) {
        let above = self.cached_type(x, y + 1, z);
        let current = self.cached_type(x, y, z);
        let jump_size = if self.malus(above) >= 0.0 && current != PathType::Sticky {
            floor_f32(java_max(1.0, self.mob.body.max_up_step))
        } else {
            0
        };
        (jump_size, current)
    }

    pub(super) fn walk_neighbors(&mut self, out: &mut [u32; 32], current: u32) -> usize {
        let mut count = 0;
        let [x, y, z] = self.node(current).position();
        let (jump_size, current_type) = self.jump_size(x, y, z);
        let height = self.floor_level(x, y, z);
        let mut sides = [None; 4];
        for (index, [step_x, step_z]) in HORIZONTAL.into_iter().enumerate() {
            let node = self.find_accepted_node(x + step_x, y, z + step_z, jump_size, height, [step_x, step_z], current_type);
            sides[index] = node;
            if self.is_neighbor_valid(node, current) {
                out[count] = node.expect("a valid neighbor exists");
                count += 1;
            }
        }
        for (index, [step_x, step_z]) in HORIZONTAL.into_iter().enumerate() {
            let second = clockwise(index);
            if self.is_corner_valid(current, sides[index], sides[second]) {
                let [second_x, second_z] = HORIZONTAL[second];
                let diagonal = self.find_accepted_node(
                    x + step_x + second_x,
                    y,
                    z + step_z + second_z,
                    jump_size,
                    height,
                    [step_x, step_z],
                    current_type,
                );
                if self.is_diagonal_valid(diagonal) {
                    out[count] = diagonal.expect("a valid diagonal exists");
                    count += 1;
                }
            }
        }
        count
    }

    pub(super) fn is_neighbor_valid(&self, neighbor: Option<u32>, current: u32) -> bool {
        neighbor.is_some_and(|id| {
            let node = self.node(id);
            !node.closed && (node.cost_malus >= 0.0 || self.node(current).cost_malus < 0.0)
        })
    }

    fn is_corner_valid(&self, current: u32, side: Option<u32>, clockwise_side: Option<u32>) -> bool {
        let (Some(side), Some(clockwise_side)) = (side, clockwise_side) else {
            return false;
        };
        let pos_y = self.node(current).y;
        let (east_west, north_south) = (*self.node(side), *self.node(clockwise_side));
        if north_south.y > pos_y || east_west.y > pos_y {
            return false;
        }
        if east_west.path_type == PathType::WalkableDoor || north_south.path_type == PathType::WalkableDoor {
            return false;
        }
        let walk = &tuning().walk;
        let width = self.mob.body.width;
        if width > walk.wide_width && (east_west.cost_malus > 0.0 || north_south.cost_malus > 0.0) {
            return false;
        }
        let between_posts = north_south.path_type == PathType::Fence
            && east_west.path_type == PathType::Fence
            && f64::from(width) < walk.post_gap_width;
        (north_south.y < pos_y || north_south.cost_malus >= 0.0 || between_posts)
            && (east_west.y < pos_y || east_west.cost_malus >= 0.0 || between_posts)
    }

    fn is_diagonal_valid(&self, diagonal: Option<u32>) -> bool {
        diagonal.is_some_and(|id| {
            let node = self.node(id);
            !node.closed && node.path_type != PathType::WalkableDoor && node.cost_malus >= 0.0
        })
    }

    fn can_reach_without_collision(&mut self, target: u32) -> bool {
        let mut area = self.mob.body.bounding_box;
        let [mob_x, mob_y, mob_z] = self.mob.body.position;
        let node = *self.node(target);
        let delta = [
            f64::from(node.x) - mob_x + area.size_along(0) / 2.0,
            f64::from(node.y) - mob_y + area.size_along(1) / 2.0,
            f64::from(node.z) - mob_z + area.size_along(2) / 2.0,
        ];
        let length = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
        let steps = ceil(length / area.size());
        let scale = f64::from(1.0f32 / steps as f32);
        let step = delta.map(|value| value * scale);
        for _ in 0..steps.max(0) {
            area = area.moved(step);
            if self.has_collisions(&area) {
                return false;
            }
        }
        true
    }

    fn jump_height(&self) -> f64 {
        java_max(tuning().walk.jump_height, f64::from(self.mob.body.max_up_step))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn find_accepted_node(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        jump_size: i32,
        node_height: f64,
        travel: [i32; 2],
        current_type: PathType,
    ) -> Option<u32> {
        let mut best = None;
        let target_height = self.floor_level(x, y, z);
        if target_height - node_height > self.jump_height() {
            return None;
        }
        let path_type = self.cached_type(x, y, z);
        let cost = self.malus(path_type);
        if cost >= 0.0 {
            best = Some(self.node_raised_to(x, y, z, path_type, cost));
        }
        if has_partial_collision(current_type)
            && let Some(id) = best
            && self.node(id).cost_malus >= 0.0
            && !self.can_reach_without_collision(id)
        {
            best = None;
        }
        if path_type == PathType::Walkable || self.is_amphibious() && path_type == PathType::Water {
            return best;
        }
        let jump_blocked = matches!(path_type, PathType::UnpassableRail | PathType::DropDown | PathType::PowderSnow)
            || path_type == PathType::Fence && !self.eval.can_walk_over_fences;
        if best.is_none_or(|id| self.node(id).cost_malus < 0.0) && jump_size > 0 && !jump_blocked {
            best = self.try_jump_on(x, y, z, jump_size, node_height, travel, current_type);
        } else if !self.is_amphibious() && path_type == PathType::Water && !self.eval.can_float {
            best = self.try_first_non_water_below(x, y, z, best);
        } else if path_type == PathType::Open {
            best = Some(self.try_first_ground_below(x, y, z));
        } else if has_partial_collision(path_type) && best.is_none() {
            best = Some(self.closed_node(x, y, z, path_type));
        }
        best
    }

    pub(super) fn node_raised_to(&mut self, x: i32, y: i32, z: i32, path_type: PathType, cost: f32) -> u32 {
        let id = self.get_node(x, y, z);
        let node = self.node_mut(id);
        node.path_type = path_type;
        node.cost_malus = java_max(node.cost_malus, cost);
        id
    }

    fn blocked_node(&mut self, x: i32, y: i32, z: i32) -> u32 {
        let id = self.get_node(x, y, z);
        let node = self.node_mut(id);
        node.path_type = PathType::Blocked;
        node.cost_malus = -1.0;
        id
    }

    fn closed_node(&mut self, x: i32, y: i32, z: i32, path_type: PathType) -> u32 {
        let id = self.get_node(x, y, z);
        let node = self.node_mut(id);
        node.closed = true;
        node.path_type = path_type;
        node.cost_malus = path_type.default_malus();
        id
    }

    #[allow(clippy::too_many_arguments)]
    fn try_jump_on(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        jump_size: i32,
        node_height: f64,
        travel: [i32; 2],
        current_type: PathType,
    ) -> Option<u32> {
        let above = self.find_accepted_node(x, y + 1, z, jump_size - 1, node_height, travel, current_type)?;
        let walk = &tuning().walk;
        let body = self.mob.body;
        if body.width >= walk.wide_width {
            return Some(above);
        }
        let Node { x: above_x, y: above_y, z: above_z, path_type, .. } = *self.node(above);
        if path_type != PathType::Open && path_type != PathType::Walkable {
            return Some(above);
        }
        let center_x = f64::from(x - travel[0]) + 0.5;
        let center_z = f64::from(z - travel[1]) + 0.5;
        let half_width = f64::from(body.width) / 2.0;
        let floor = self.floor_level(floor(center_x), y + 1, floor(center_z));
        let above_floor = self.floor_level(above_x, above_y, above_z);
        let area = Aabb::new(
            [center_x - half_width, floor + walk.jump_floor_clearance, center_z - half_width],
            [center_x + half_width, f64::from(body.height) + above_floor - walk.jump_head_clearance, center_z + half_width],
        );
        if self.has_collisions(&area) { None } else { Some(above) }
    }

    fn try_first_non_water_below(&mut self, x: i32, mut y: i32, z: i32, mut best: Option<u32>) -> Option<u32> {
        y -= 1;
        while y > self.min_y {
            let path_type = self.cached_type(x, y, z);
            if path_type != PathType::Water {
                return best;
            }
            let cost = self.malus(path_type);
            best = Some(self.node_raised_to(x, y, z, path_type, cost));
            y -= 1;
        }
        best
    }

    fn try_first_ground_below(&mut self, x: i32, y: i32, z: i32) -> u32 {
        let mut current_y = y - 1;
        while current_y >= self.min_y {
            if y - current_y > self.mob.body.max_fall_distance {
                return self.blocked_node(x, current_y, z);
            }
            let path_type = self.cached_type(x, current_y, z);
            let cost = self.malus(path_type);
            if path_type != PathType::Open {
                if cost >= 0.0 {
                    return self.node_raised_to(x, current_y, z, path_type, cost);
                }
                return self.blocked_node(x, current_y, z);
            }
            current_y -= 1;
        }
        self.blocked_node(x, y, z)
    }
}
