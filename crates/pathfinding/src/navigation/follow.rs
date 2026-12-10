use calcite_data::BlockState;
use calcite_physics::{BlockEntityShape, BlockGetter, ClipBlock, ClipContext, ClipFluid, CollisionContext, clip, entity_can_stand_on};

use super::{NavigationKind, NavigationLevel, NavigationMob, PathNavigation};
use crate::blocks::BlockPathTypes;
use crate::cache::PathTypeCache;
use crate::path_type::PathType;
use crate::pos::{block_of, floor};
use crate::tuning::tuning;

const NORMALIZE_EPSILON: f32 = 1.0e-5;

fn sub(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [first[0] + -second[0], first[1] + -second[1], first[2] + -second[2]]
}

fn length_sqr(vector: [f64; 3]) -> f64 {
    vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]
}

fn distance_sqr(from: [f64; 3], to: [f64; 3]) -> f64 {
    let delta = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    length_sqr(delta)
}

fn normalize(vector: [f64; 3]) -> [f64; 3] {
    let length = length_sqr(vector).sqrt();
    if length < f64::from(NORMALIZE_EPSILON) { [0.0; 3] } else { vector.map(|value| value / length) }
}

fn bottom_center([x, y, z]: [i32; 3]) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

fn closer_to_center([x, y, z]: [i32; 3], position: [f64; 3], distance: f64) -> bool {
    let delta = [f64::from(x) + 0.5 - position[0], f64::from(y) + 0.5 - position[1], f64::from(z) + 0.5 - position[2]];
    length_sqr(delta) < distance * distance
}

impl PathNavigation {
    pub fn tick<L: NavigationLevel, M: NavigationMob>(&mut self, level: &L, cache: Option<&mut PathTypeCache>, mob: &mut M) {
        if self.kind == NavigationKind::WallClimber && self.is_done() {
            self.climb_toward_target(mob);
            return;
        }
        self.tick += 1;
        if self.has_delayed_recomputation {
            self.recompute_path(level, cache, mob);
        }
        if self.is_done() {
            return;
        }
        if self.can_update_path(mob) {
            self.follow_the_path(level, mob);
        } else if let Some(path) = &self.path
            && !path.is_done()
        {
            let body = mob.path_body();
            let next = path.next_entity_pos(body.width);
            let advance = if self.kind.base() == NavigationKind::Flying {
                body.block_position() == block_of(next)
            } else {
                let position = self.temp_mob_pos(level, mob);
                position[1] > next[1] && !body.on_ground && floor(position[0]) == floor(next[0]) && floor(position[2]) == floor(next[2])
            };
            if advance {
                self.advance_path(level, mob);
            }
        }
        if let Some(path) = &self.path
            && !path.is_done()
        {
            let target = path.next_entity_pos(mob.path_body().width);
            let y = self.ground_y(level, target);
            mob.set_wanted_position([target[0], y, target[2]], self.speed_modifier);
        }
    }

    fn climb_toward_target<M: NavigationMob>(&mut self, mob: &mut M) {
        let Some(target) = self.path_to_position else {
            return;
        };
        let body = mob.path_body();
        let width = f64::from(body.width);
        let near = closer_to_center(target, body.position, width);
        let above = body.position[1] > f64::from(target[1]);
        let near_column = closer_to_center([target[0], floor(body.position[1]), target[2]], body.position, width);
        if !near && (!above || !near_column) {
            mob.set_wanted_position(target.map(f64::from), self.speed_modifier);
        } else {
            self.path_to_position = None;
        }
    }

    fn ground_y<L: NavigationLevel>(&self, level: &L, target: [f64; 3]) -> f64 {
        match self.kind.base() {
            NavigationKind::Ground | NavigationKind::WallClimber => {
                let [x, y, z] = block_of(target);
                if level.block_state(x, y - 1, z).is_air() {
                    target[1]
                } else {
                    static_floor_level(level, x, y, z)
                }
            }
            _ => target[1],
        }
    }

    pub(super) fn can_update_path(&self, mob: &impl NavigationMob) -> bool {
        match self.kind.base() {
            NavigationKind::Ground | NavigationKind::WallClimber => {
                mob.path_body().on_ground || mob.is_in_liquid() || mob.is_passenger()
            }
            NavigationKind::WaterBound { allow_breaching } => allow_breaching || mob.is_in_liquid(),
            NavigationKind::Flying => self.can_float() && mob.is_in_liquid() || !mob.is_passenger(),
            _ => true,
        }
    }

    pub(super) fn temp_mob_pos<L: NavigationLevel>(&self, level: &L, mob: &impl NavigationMob) -> [f64; 3] {
        let body = mob.path_body();
        let [x, y, z] = body.position;
        match self.kind.base() {
            NavigationKind::Ground | NavigationKind::WallClimber => [x, f64::from(self.surface_y(level, mob)), z],
            NavigationKind::Flying => body.position,
            _ => [x, y + f64::from(body.height) * 0.5, z],
        }
    }

    fn follow_the_path<L: NavigationLevel, M: NavigationMob>(&mut self, level: &L, mob: &mut M) {
        let position = self.temp_mob_pos(level, mob);
        let body = mob.path_body();
        let navigation = &tuning().navigation;
        self.max_distance_to_waypoint = if body.width > navigation.waypoint_width {
            body.width / 2.0
        } else {
            navigation.waypoint_width - body.width / 2.0
        };
        let path = self.path.as_ref().expect("following needs a path");
        let [node_x, node_y, node_z] = path.next_node_pos();
        let [mob_x, mob_y, mob_z] = body.position;
        let x_distance = (mob_x - (f64::from(node_x) + 0.5)).abs();
        let y_distance = (mob_y - f64::from(node_y)).abs();
        let z_distance = (mob_z - (f64::from(node_z) + 0.5)).abs();
        let waypoint = f64::from(self.max_distance_to_waypoint);
        let close = x_distance < waypoint && z_distance < waypoint && y_distance < f64::from(self.max_vertical_distance_to_waypoint());
        if close || self.can_cut_corner(path.next_node().path_type) && self.should_target_next_node(level, mob, position) {
            self.advance_path(level, mob);
        }
        self.do_stuck_detection(level, mob, position);
    }

    fn should_target_next_node<L: NavigationLevel>(&self, level: &L, mob: &impl NavigationMob, position: [f64; 3]) -> bool {
        let navigation = &tuning().navigation;
        let path = self.path.as_ref().expect("following needs a path");
        if path.next_node_index() + 1 >= path.node_count() {
            return false;
        }
        let current = bottom_center(path.next_node_pos());
        if distance_sqr(position, current) >= navigation.corner_distance * navigation.corner_distance {
            return false;
        }
        if self.can_move_directly(level, mob, position, path.next_entity_pos(mob.path_body().width)) {
            return true;
        }
        let next = bottom_center(path.node_pos(path.next_node_index() + 1));
        let to_current = sub(current, position);
        let to_next = sub(next, position);
        let current_sqr = length_sqr(to_current);
        let next_sqr = length_sqr(to_next);
        let closer_to_next = next_sqr < current_sqr;
        let within_block = current_sqr < navigation.corner_block_distance;
        if !closer_to_next && !within_block {
            return false;
        }
        let mob_direction = normalize(to_current);
        let path_direction = normalize(to_next);
        path_direction[0] * mob_direction[0] + path_direction[1] * mob_direction[1] + path_direction[2] * mob_direction[2] < 0.0
    }

    fn do_stuck_detection<L: NavigationLevel>(&mut self, level: &L, mob: &impl NavigationMob, position: [f64; 3]) {
        let navigation = &tuning().navigation;
        let speed = mob.speed();
        if self.tick - self.last_stuck_check > navigation.stuck_check_interval {
            let effective_speed = if speed >= 1.0 { speed } else { speed * speed };
            let threshold = effective_speed * navigation.stuck_check_interval as f32 * navigation.stuck_distance_factor;
            if distance_sqr(self.last_stuck_check_pos, position) < f64::from(threshold * threshold) {
                self.is_stuck = true;
                self.stop();
            } else {
                self.is_stuck = false;
            }
            self.last_stuck_check = self.tick;
            self.last_stuck_check_pos = position;
        }
        let Some(path) = &self.path else {
            return;
        };
        if path.is_done() {
            return;
        }
        let node = path.next_node_pos();
        let time = level.game_time();
        if node == self.timeout_cached_node {
            self.timeout_timer += time - self.last_timeout_check;
        } else {
            self.timeout_cached_node = node;
            let distance = distance_sqr(position, bottom_center(node)).sqrt();
            self.timeout_limit =
                if speed > 0.0 { distance / f64::from(speed) * navigation.ticks_per_second } else { 0.0 };
        }
        if self.timeout_limit > 0.0 && self.timeout_timer as f64 > self.timeout_limit * navigation.timeout_factor {
            self.reset_stuck_timeout();
            self.stop();
        }
        self.last_timeout_check = time;
    }

    fn max_vertical_distance_to_waypoint(&self) -> f32 {
        let navigation = &tuning().navigation;
        match self.kind.base() {
            NavigationKind::WaterBound { .. } => navigation.water_vertical_waypoint_distance,
            _ => navigation.vertical_waypoint_distance,
        }
    }

    pub fn can_cut_corner(&self, path_type: PathType) -> bool {
        if self.kind == NavigationKind::Frog && path_type == PathType::WaterBorder {
            return false;
        }
        !matches!(path_type, PathType::FireInNeighbor | PathType::DamagingInNeighbor | PathType::WalkableDoor)
    }

    fn can_move_directly<L: NavigationLevel>(&self, level: &L, mob: &impl NavigationMob, from: [f64; 3], to: [f64; 3]) -> bool {
        let fluid = match self.kind.base() {
            NavigationKind::Ground | NavigationKind::WallClimber => return false,
            NavigationKind::Amphibious if !mob.is_in_liquid() => return false,
            NavigationKind::Flying if self.kind != NavigationKind::BabyHappyGhast => ClipFluid::Any,
            _ => ClipFluid::None,
        };
        let body = mob.path_body();
        let to = [to[0], to[1] + f64::from(body.height) * 0.5, to[2]];
        let collision = body.collision_context();
        let context = ClipContext { from, to, block: ClipBlock::Collider, fluid, collision: &collision };
        clip(&LevelBlocks(level), &context).miss
    }

    pub(super) fn trim_path<L: NavigationLevel>(&mut self, level: &L, mob: &impl NavigationMob) {
        let blocks = BlockPathTypes::current();
        let Some(path) = self.path.as_mut() else {
            return;
        };
        for index in 0..path.node_count() {
            let node = *path.node(index);
            let next = (index + 1 < path.node_count()).then(|| *path.node(index + 1));
            if blocks.is_cauldron(level.block_state(node.x, node.y, node.z)) {
                path.replace_node(index, node.moved_to(node.x, node.y + 1, node.z));
                if let Some(next) = next
                    && node.y >= next.y
                {
                    path.replace_node(index + 1, node.moved_to(next.x, node.y + 1, next.z));
                }
            }
        }
        if !matches!(self.kind.base(), NavigationKind::Ground | NavigationKind::WallClimber) || !self.avoid_sun {
            return;
        }
        let [x, y, z] = mob.path_body().position;
        let [mob_x, mob_y, mob_z] = block_of([x, y + 0.5, z]);
        if level.can_see_sky(mob_x, mob_y, mob_z) {
            return;
        }
        let path = self.path.as_mut().expect("the path is checked above");
        if let Some(index) = (0..path.node_count()).find(|&index| {
            let node = path.node(index);
            level.can_see_sky(node.x, node.y, node.z)
        }) {
            path.truncate_nodes(index);
        }
    }

    pub fn is_stable_destination<L: NavigationLevel>(&self, level: &L, context: &CollisionContext, [x, y, z]: [i32; 3]) -> bool {
        let blocks = BlockPathTypes::current();
        match self.kind {
            NavigationKind::Strider if blocks.is_lava_block(level.block_state(x, y, z)) => return true,
            NavigationKind::Turtle if self.travelling => return blocks.is_water_block(level.block_state(x, y, z)),
            NavigationKind::Bee => return !level.block_state(x, y - 1, z).is_air(),
            _ => {}
        }
        match self.kind.base() {
            NavigationKind::Ground | NavigationKind::WallClimber => level.block_state(x, y - 1, z).is_solid_render(),
            NavigationKind::WaterBound { .. } => !level.block_state(x, y, z).is_solid_render(),
            NavigationKind::Flying => entity_can_stand_on(level.block_state(x, y, z), &LevelBlocks(level), [x, y, z], context),
            _ => !level.block_state(x, y - 1, z).is_air(),
        }
    }

    pub fn should_recompute_path(&self, mob: &impl NavigationMob, position: [i32; 3]) -> bool {
        self.should_recompute_path_from(mob.path_body().position, position)
    }

    pub fn has_open_path(&self) -> bool {
        self.path.as_ref().is_some_and(|path| path.end_node().is_some() && !path.is_done())
    }

    pub fn should_recompute_path_from(&self, [x, y, z]: [f64; 3], position: [i32; 3]) -> bool {
        if self.has_delayed_recomputation {
            return false;
        }
        let Some(path) = &self.path else {
            return false;
        };
        let Some(end) = path.end_node().filter(|_| !path.is_done()) else {
            return false;
        };
        let middle = [(f64::from(end.x) + x) / 2.0, (f64::from(end.y) + y) / 2.0, (f64::from(end.z) + z) / 2.0];
        closer_to_center(position, middle, (path.node_count() - path.next_node_index()) as f64)
    }
}

fn static_floor_level<L: NavigationLevel>(level: &L, x: i32, y: i32, z: i32) -> f64 {
    let below = y - 1;
    f64::from(below) + BlockPathTypes::current().collision_top(level.block_state(x, below, z), &LevelBlocks(level), [x, below, z]).unwrap_or(0.0)
}

struct LevelBlocks<'a, L: NavigationLevel>(&'a L);

impl<L: NavigationLevel> BlockGetter for LevelBlocks<'_, L> {
    fn block_state(&self, [x, y, z]: [i32; 3]) -> BlockState {
        self.0.block_state(x, y, z)
    }

    fn block_entity_shape(&self, pos: [i32; 3]) -> Option<BlockEntityShape> {
        self.0.block_entity_shape(pos)
    }
}
