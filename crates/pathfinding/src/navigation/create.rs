use super::{Kept, NavigationKind, NavigationLevel, NavigationMob, PathNavigation};
use crate::cache::PathTypeCache;
use crate::finder::SearchLimits;
use crate::path::Path;
use crate::pos::block_of;
use crate::tuning::tuning;

impl PathNavigation {
    pub fn recompute_path<L: NavigationLevel, M: NavigationMob>(&mut self, level: &L, cache: Option<&mut PathTypeCache>, mob: &mut M) {
        let cooldown = tuning().navigation.recompute_cooldown;
        if level.game_time() - self.time_last_recompute <= cooldown || !self.can_update_path(mob) {
            self.has_delayed_recomputation = true;
        } else if let Some(target) = self.target_pos {
            self.replace_path(None);
            self.path = self.create_path_to(level, cache, mob, target, self.reach_range);
            self.time_last_recompute = level.game_time();
            self.has_delayed_recomputation = false;
        }
    }

    pub fn create_path_to_point<L: NavigationLevel, M: NavigationMob>(
        &mut self,
        level: &L,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        point: [f64; 3],
        reach_range: i32,
    ) -> Option<Path> {
        self.create_path_to(level, cache, mob, block_of(point), reach_range)
    }

    pub fn create_path_to<L: NavigationLevel, M: NavigationMob>(
        &mut self,
        level: &L,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        mut target: [i32; 3],
        reach_range: i32,
    ) -> Option<Path> {
        if let NavigationKind::Ground | NavigationKind::WallClimber = self.kind.base() {
            if self.kind == NavigationKind::WallClimber {
                self.path_to_position = Some(target);
            }
            if !level.has_chunk(target[0] >> 4, target[2] >> 4) {
                return None;
            }
            if !self.can_path_to_targets_below_surface {
                target = self.surface_position(level, target);
            }
        }
        let radius_offset = tuning().navigation.position_radius;
        let max_path_length = self.max_path_length(mob);
        self.create_path_within(level, cache, mob, &[target], radius_offset, false, reach_range, max_path_length)
    }

    pub fn create_path_to_any<L: NavigationLevel, M: NavigationMob>(
        &mut self,
        level: &L,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        targets: &[[i32; 3]],
        reach_range: i32,
    ) -> Option<Path> {
        let radius_offset = tuning().navigation.position_radius;
        let max_path_length = self.max_path_length(mob);
        self.create_path_within(level, cache, mob, targets, radius_offset, false, reach_range, max_path_length)
    }

    pub fn create_path_with_length<L: NavigationLevel, M: NavigationMob>(
        &mut self,
        level: &L,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        target: [i32; 3],
        reach_range: i32,
        max_path_length: i32,
    ) -> Option<Path> {
        let radius_offset = tuning().navigation.position_radius;
        self.create_path_within(level, cache, mob, &[target], radius_offset, false, reach_range, max_path_length as f32)
    }

    pub fn create_path_to_entity<L: NavigationLevel, M: NavigationMob>(
        &mut self,
        level: &L,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        entity_block: [i32; 3],
        reach_range: i32,
    ) -> Option<Path> {
        match self.kind.base() {
            NavigationKind::Ground | NavigationKind::WallClimber | NavigationKind::Flying => {
                self.create_path_to(level, cache, mob, entity_block, reach_range)
            }
            _ => {
                let radius_offset = tuning().navigation.entity_radius;
                let max_path_length = self.max_path_length(mob);
                self.create_path_within(level, cache, mob, &[entity_block], radius_offset, true, reach_range, max_path_length)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_path_within<L: NavigationLevel, M: NavigationMob>(
        &mut self,
        level: &L,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        targets: &[[i32; 3]],
        radius_offset: i32,
        above: bool,
        reach_range: i32,
        max_path_length: f32,
    ) -> Option<Path> {
        if targets.is_empty() {
            return None;
        }
        let body = mob.path_body();
        if body.position[1] < f64::from(level.min_y()) {
            return None;
        }
        if !self.can_update_path(mob) {
            return None;
        }
        if let Some(path) = &self.path
            && !path.is_done()
            && self.target_pos.is_some_and(|target| targets.contains(&target))
        {
            return Some(path.clone());
        }
        let mut from = body.block_position();
        if above {
            from[1] += 1;
        }
        let radius = (max_path_length + radius_offset as f32) as i32;
        let region = level.region(from.map(|value| value - radius), from.map(|value| value + radius));
        let limits = SearchLimits {
            max_path_length,
            reach_range,
            max_visited_nodes_multiplier: self.max_visited_nodes_multiplier,
        };
        let path = self.finder.find_path(&region, cache, mob, targets, &limits);
        if let Some(path) = &path {
            self.target_pos = Some(path.target());
            self.reach_range = reach_range;
            self.reset_stuck_timeout();
        }
        path
    }

    pub fn move_to_point<L: NavigationLevel, M: NavigationMob>(
        &mut self,
        level: &L,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        point: [f64; 3],
        reach_range: i32,
        speed_modifier: f64,
    ) -> bool {
        let path = self.create_path_to_point(level, cache, mob, point, reach_range);
        self.move_to(level, mob, path, speed_modifier)
    }

    pub fn move_to_entity<L: NavigationLevel, M: NavigationMob>(
        &mut self,
        level: &L,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        entity_block: [i32; 3],
        speed_modifier: f64,
    ) -> bool {
        if self.kind != NavigationKind::WallClimber {
            return self.move_to_entity_within(level, cache, mob, entity_block, 1, speed_modifier);
        }
        let path = self.create_path_to_entity(level, cache, mob, entity_block, 0);
        if path.is_some() {
            return self.move_to(level, mob, path, speed_modifier);
        }
        self.path_to_position = Some(entity_block);
        self.speed_modifier = speed_modifier;
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn move_to_entity_within<L: NavigationLevel, M: NavigationMob>(
        &mut self,
        level: &L,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        entity_block: [i32; 3],
        reach_range: i32,
        speed_modifier: f64,
    ) -> bool {
        let path = self.create_path_to_entity(level, cache, mob, entity_block, reach_range);
        path.is_some() && self.move_to(level, mob, path, speed_modifier)
    }

    pub fn move_to_keeping<L: NavigationLevel, M: NavigationMob>(&mut self, level: &L, mob: &mut M, path: Option<Path>, speed_modifier: f64) -> bool {
        let kept = match &path {
            None => Kept::Nothing,
            Some(path) if path.same_as(self.path.as_ref()) => Kept::Left(path.is_done()),
            Some(_) => Kept::Shared,
        };
        let moving = self.move_to(level, mob, path, speed_modifier);
        self.kept = kept;
        moving
    }

    pub fn move_to<L: NavigationLevel, M: NavigationMob>(&mut self, level: &L, mob: &mut M, path: Option<Path>, speed_modifier: f64) -> bool {
        let Some(path) = path else {
            self.replace_path(None);
            return false;
        };
        let changed = !path.same_as(self.path.as_ref());
        if changed {
            self.replace_path(Some(path));
        } else {
            self.retire(path);
        }
        if self.is_done() {
            return false;
        }
        self.trim_path(level, mob);
        if self.path.as_ref().is_none_or(|path| path.node_count() == 0) {
            return false;
        }
        self.speed_modifier = speed_modifier;
        if changed {
            self.reset_stuck_check(level, mob);
        }
        true
    }

    pub(super) fn reset_stuck_check<L: NavigationLevel>(&mut self, level: &L, mob: &impl NavigationMob) {
        self.last_stuck_check = self.tick;
        self.last_stuck_check_pos = self.temp_mob_pos(level, mob);
    }

    pub(super) fn advance_path<L: NavigationLevel>(&mut self, level: &L, mob: &impl NavigationMob) {
        if let Some(path) = &mut self.path {
            path.advance();
            self.reset_stuck_check(level, mob);
        }
    }
}
