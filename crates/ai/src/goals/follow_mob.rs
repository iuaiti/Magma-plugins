use std::cmp::Ordering;

use calcite_math::JavaFloat;

use crate::controls::Controlled;
use crate::flags::{Flag, Flags};
use crate::mob::{Glimpse, MobView};
use crate::selector::{Goal, adjusted_tick_delay};

const RECALC_TICKS: i32 = 10;
const LOOK_SPEED: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Followee {
    pub glimpse: Glimpse,
    pub invisible: bool,
    pub look_wanted: [f64; 3],
}

pub trait FollowerView: MobView {
    fn followable_mobs(&self, inflate: f64) -> Vec<Followee>;

    fn followee(&self, id: i32) -> Option<Followee>;
}

pub struct FollowMobGoal {
    following: Option<Followee>,
    speed_modifier: f64,
    time_to_recalc_path: i32,
    stop_distance: f32,
    old_water_cost: f32,
    area_size: f32,
}

impl FollowMobGoal {
    pub fn new(speed_modifier: f64, stop_distance: f32, area_size: f32) -> FollowMobGoal {
        FollowMobGoal { following: None, speed_modifier, time_to_recalc_path: 0, stop_distance, old_water_cost: 0.0, area_size }
    }

    fn following_now<C: FollowerView>(&self, mob: &C) -> Option<Followee> {
        let following = self.following?;
        Some(mob.followee(following.glimpse.id).unwrap_or(following))
    }

    fn recalculate<C: FollowerView>(&self, mob: &mut C, following: &Followee) {
        let [x, y, z] = mob.body().position();
        let [fx, fy, fz] = following.glimpse.position;
        let (xd, yd, zd) = (x - fx, y - fy, z - fz);
        let distance_sqr = xd * xd + yd * yd + zd * zd;
        if distance_sqr.partial_cmp(&f64::from(self.stop_distance * self.stop_distance)).is_none_or(Ordering::is_gt) {
            mob.move_to_entity(following.glimpse.id, self.speed_modifier);
            return;
        }
        mob.stop_navigation();
        if distance_sqr <= f64::from(self.stop_distance) || following.look_wanted.iter().zip([x, y, z]).all(|(wanted, axis)| wanted.java_equals(axis)) {
            let (dx, dz) = (fx - x, fz - z);
            mob.move_to([x - dx, y, z - dz], self.speed_modifier);
        }
    }
}

impl<C: FollowerView> Goal<C> for FollowMobGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Move, Flag::Look])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        let Some(visible) = mob.followable_mobs(f64::from(self.area_size)).into_iter().find(|followee| !followee.invisible) else {
            return false;
        };
        self.following = Some(visible);
        true
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        let Some(following) = self.following_now(mob) else {
            return false;
        };
        !mob.with_own_navigation(|mob| mob.navigation_done()) && mob.distance_to_sqr(following.glimpse.position) > f64::from(self.stop_distance * self.stop_distance)
    }

    fn start(&mut self, mob: &mut C) {
        self.time_to_recalc_path = 0;
        self.old_water_cost = mob.water_malus();
        mob.set_water_malus(0.0);
    }

    fn stop(&mut self, mob: &mut C) {
        self.following = None;
        mob.with_own_navigation(|mob| mob.stop_navigation());
        mob.set_water_malus(self.old_water_cost);
    }

    fn tick(&mut self, mob: &mut C) {
        let Some(following) = self.following_now(mob) else {
            return;
        };
        if mob.leashed() {
            return;
        }
        let angle = mob.body().max_head_x_rot() as f32;
        let [x, _, z] = following.glimpse.position;
        mob.controls().look.set_look_at_with([x, following.glimpse.eye_y, z], LOOK_SPEED, angle);
        self.time_to_recalc_path -= 1;
        if self.time_to_recalc_path <= 0 {
            self.time_to_recalc_path = adjusted_tick_delay(false, RECALC_TICKS);
            mob.with_own_navigation(|mob| self.recalculate(mob, &following));
        }
    }
}
