mod create;
mod follow;
mod surface;

use calcite_data::BlockState;

use crate::evaluator::{EvaluatorKind, NodeEvaluator};
use crate::finder::PathFinder;
use calcite_math::java_max;
use calcite_physics::BlockEntityShape;

use crate::mob::PathfinderMob;
use crate::cache::PathTypeCache;
use crate::path::Path;
use crate::path_type::PathType;
use crate::pos::floor;
use crate::tuning::tuning;
use crate::world::PathWorld;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationKind {
    Ground,
    WallClimber,
    WaterBound { allow_breaching: bool },
    Flying,
    Amphibious,
    Strider,
    Turtle,
    Frog,
    Creaking,
    Warden,
    Bee,
    BabyHappyGhast,
}

impl NavigationKind {
    pub fn base(self) -> NavigationKind {
        match self {
            NavigationKind::Strider | NavigationKind::Creaking | NavigationKind::Warden => NavigationKind::Ground,
            NavigationKind::Turtle | NavigationKind::Frog => NavigationKind::Amphibious,
            NavigationKind::Bee | NavigationKind::BabyHappyGhast => NavigationKind::Flying,
            kind => kind,
        }
    }

    fn evaluator(self) -> EvaluatorKind {
        match self {
            NavigationKind::Frog => EvaluatorKind::Frog,
            NavigationKind::Creaking => EvaluatorKind::CreakingHome,
            kind => match kind.base() {
                NavigationKind::WaterBound { allow_breaching } => EvaluatorKind::Swim { allow_breaching },
                NavigationKind::Flying => EvaluatorKind::Fly,
                NavigationKind::Amphibious => EvaluatorKind::Amphibious { prefers_shallow_swimming: false },
                _ => EvaluatorKind::Walk,
            },
        }
    }
}

pub trait NavigationMob: PathfinderMob {
    fn follow_range(&self) -> f64;

    fn speed(&self) -> f32;

    fn is_in_liquid(&self) -> bool;

    fn is_passenger(&self) -> bool;

    fn set_wanted_position(&mut self, position: [f64; 3], speed_modifier: f64);
}

pub trait NavigationLevel {
    type Region<'a>: PathWorld
    where
        Self: 'a;

    fn region(&self, from: [i32; 3], to: [i32; 3]) -> Self::Region<'_>;

    fn block_state(&self, x: i32, y: i32, z: i32) -> BlockState;

    fn min_y(&self) -> i32;

    fn max_y(&self) -> i32;

    fn game_time(&self) -> i64;

    fn has_chunk(&self, chunk_x: i32, chunk_z: i32) -> bool;

    fn can_see_sky(&self, x: i32, y: i32, z: i32) -> bool;

    fn block_entity_shape(&self, _pos: [i32; 3]) -> Option<BlockEntityShape> {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kept {
    Nothing,
    Shared,
    Left(bool),
}

#[repr(C)]
pub struct PathNavigation {
    kind: NavigationKind,
    kept: Kept,
    has_delayed_recomputation: bool,
    is_stuck: bool,
    avoid_sun: bool,
    can_path_to_targets_below_surface: bool,
    travelling: bool,
    tick: i32,
    last_stuck_check: i32,
    max_distance_to_waypoint: f32,
    reach_range: i32,
    max_visited_nodes_multiplier: f32,
    required_path_length: f32,
    path: Option<Path>,
    speed_modifier: f64,
    time_last_recompute: i64,
    timeout_timer: i64,
    last_timeout_check: i64,
    timeout_limit: f64,
    last_stuck_check_pos: [f64; 3],
    timeout_cached_node: [i32; 3],
    target_pos: Option<[i32; 3]>,
    path_to_position: Option<[i32; 3]>,
    remembered: Option<u64>,
    frozen: Option<Path>,
    finder: PathFinder,
}

impl PathNavigation {
    pub fn new(kind: NavigationKind, follow_range_base: f64) -> PathNavigation {
        let navigation = &tuning().navigation;
        let mut evaluator = NodeEvaluator::new(kind.evaluator());
        if let NavigationKind::WaterBound { .. } = kind {
            evaluator.set_can_pass_doors(false);
        }
        let max_visited_nodes = floor(follow_range_base * f64::from(navigation.nodes_per_block));
        let mut finder = PathFinder::new(evaluator, max_visited_nodes);
        finder.set_xz_distance(kind == NavigationKind::Warden);
        PathNavigation {
            kind,
            finder,
            path: None,
            kept: Kept::Nothing,
            remembered: None,
            frozen: None,
            speed_modifier: 0.0,
            tick: 0,
            last_stuck_check: 0,
            last_stuck_check_pos: [0.0; 3],
            timeout_cached_node: [0; 3],
            timeout_timer: 0,
            last_timeout_check: 0,
            timeout_limit: 0.0,
            max_distance_to_waypoint: navigation.waypoint_distance,
            has_delayed_recomputation: false,
            time_last_recompute: 0,
            target_pos: None,
            reach_range: 0,
            max_visited_nodes_multiplier: 1.0,
            is_stuck: false,
            required_path_length: navigation.required_path_length,
            avoid_sun: false,
            can_path_to_targets_below_surface: false,
            path_to_position: None,
            travelling: false,
        }
    }

    pub fn set_travelling(&mut self, travelling: bool) {
        self.travelling = travelling;
    }

    pub fn kind(&self) -> NavigationKind {
        self.kind
    }

    pub fn evaluator(&self) -> &NodeEvaluator {
        self.finder.evaluator()
    }

    pub fn evaluator_mut(&mut self) -> &mut NodeEvaluator {
        self.finder.evaluator_mut()
    }

    pub fn path_type_at<L: NavigationLevel>(&mut self, level: &L, cache: Option<&mut PathTypeCache>, mob: &mut impl NavigationMob, block: [i32; 3]) -> PathType {
        let reach = mob.path_body().width.ceil() as i32 + 1;
        let region = level.region(block.map(|value| value - reach), block.map(|value| value + reach));
        self.finder.evaluator_mut().path_type(&region, cache, mob, block)
    }

    pub fn update_pathfinder_max_visited_nodes(&mut self, mob: &impl NavigationMob) {
        self.update_max_visited_nodes_for(mob.follow_range());
    }

    fn update_max_visited_nodes_for(&mut self, follow_range: f64) {
        let nodes = self.max_path_length_for(follow_range) * tuning().navigation.nodes_per_block as f32;
        self.finder.set_max_visited_nodes(floor(f64::from(nodes)));
    }

    pub fn set_required_path_length(&mut self, length: f32, mob: &impl NavigationMob) {
        self.set_required_path_length_for(length, mob.follow_range());
    }

    pub fn set_required_path_length_for(&mut self, length: f32, follow_range: f64) {
        self.required_path_length = length;
        self.update_max_visited_nodes_for(follow_range);
    }

    fn max_path_length(&self, mob: &impl NavigationMob) -> f32 {
        self.max_path_length_for(mob.follow_range())
    }

    fn max_path_length_for(&self, follow_range: f64) -> f32 {
        java_max(follow_range as f32, self.required_path_length)
    }

    pub fn reset_max_visited_nodes_multiplier(&mut self) {
        self.max_visited_nodes_multiplier = 1.0;
    }

    pub fn set_max_visited_nodes_multiplier(&mut self, multiplier: f32) {
        self.max_visited_nodes_multiplier = multiplier;
    }

    pub fn target_pos(&self) -> Option<[i32; 3]> {
        self.target_pos
    }

    pub fn set_speed_modifier(&mut self, speed_modifier: f64) {
        self.speed_modifier = speed_modifier;
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_ref()
    }

    pub fn path_mut(&mut self) -> Option<&mut Path> {
        self.path.as_mut()
    }

    pub fn is_done(&self) -> bool {
        self.path.as_ref().is_none_or(Path::is_done)
    }

    pub fn is_in_progress(&self) -> bool {
        !self.is_done()
    }

    pub fn stop(&mut self) {
        self.replace_path(None);
    }

    fn replace_path(&mut self, path: Option<Path>) {
        if self.kept == Kept::Shared {
            self.kept = Kept::Left(self.is_done());
        }
        if let Some(old) = std::mem::replace(&mut self.path, path) {
            self.retire(old);
        }
    }

    fn retire(&mut self, path: Path) {
        if self.remembered == Some(path.id()) {
            self.frozen = Some(path);
        }
    }

    pub fn remember(&mut self, id: Option<u64>) {
        if self.frozen.as_ref().map(Path::id) != id {
            self.frozen = None;
        }
        self.remembered = id;
    }

    pub fn remembered_path(&self) -> Option<&Path> {
        let id = self.remembered?;
        self.path.as_ref().filter(|path| path.id() == id).or_else(|| self.frozen.as_ref().filter(|path| path.id() == id))
    }

    pub fn kept_path_done(&self) -> bool {
        match self.kept {
            Kept::Nothing => true,
            Kept::Shared => self.is_done(),
            Kept::Left(done) => done,
        }
    }

    pub fn is_stuck(&self) -> bool {
        self.is_stuck
    }

    pub fn max_distance_to_waypoint(&self) -> f32 {
        self.max_distance_to_waypoint
    }

    pub fn stuck_countdown(&self) -> i32 {
        (tuning().navigation.stuck_check_interval - (self.tick - self.last_stuck_check)).max(0)
    }

    pub fn set_can_float(&mut self, value: bool) {
        if !matches!(self.kind.base(), NavigationKind::WaterBound { .. } | NavigationKind::Amphibious) {
            self.evaluator_mut().set_can_float(value);
        }
    }

    pub fn can_float(&self) -> bool {
        self.evaluator().can_float()
    }

    pub fn set_can_open_doors(&mut self, value: bool) {
        self.evaluator_mut().set_can_open_doors(value);
    }

    pub fn set_can_walk_over_fences(&mut self, value: bool) {
        self.evaluator_mut().set_can_walk_over_fences(value);
    }

    pub fn set_avoid_sun(&mut self, value: bool) {
        self.avoid_sun = value;
    }

    pub fn set_can_path_to_targets_below_surface(&mut self, value: bool) {
        self.can_path_to_targets_below_surface = value;
    }

    pub fn can_navigate_ground(&self) -> bool {
        matches!(self.kind.base(), NavigationKind::Ground | NavigationKind::WallClimber | NavigationKind::Amphibious)
    }

    pub(super) fn reset_stuck_timeout(&mut self) {
        self.timeout_cached_node = [0; 3];
        self.timeout_timer = 0;
        self.timeout_limit = 0.0;
        self.is_stuck = false;
    }
}
