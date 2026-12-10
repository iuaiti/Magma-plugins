use super::archery::look_at_rotation;
use super::random_pos::land_pos_away;
use crate::combat::CombatView;
use crate::controls::Controlled;
use crate::flags::{Flag, Flags};
use crate::hands::{Hand, ItemHands};
use crate::mob::Glimpse;
use crate::selector::{Goal, reduced_tick_delay};

const MIN_REPOSITION_DISTANCE: f64 = 6.0;
const MAX_REPOSITION_DISTANCE: f64 = 7.0;
const MIN_COOLDOWN_DISTANCE: f64 = 9.0;
const MAX_COOLDOWN_DISTANCE: f64 = 11.0;
const FLEEING_TICKS: i32 = 100;
const AWAY_VERTICAL: i32 = 7;
const MOUNTED_DISTANCE: f64 = 2.0;
const LOOK_SPEED: f32 = 30.0;

pub trait SpearUserView: CombatView + ItemHands {
    fn kinetic_use_duration(&self) -> Option<i32>;

    fn charge_speed_modifier(&self) -> f32;

    fn is_passenger(&self) -> bool;
}

struct SpearUseState {
    engage_time: i32,
    fleeing_time: i32,
    away: Option<[f64; 3]>,
    done: bool,
}

impl SpearUseState {
    fn new() -> SpearUseState {
        SpearUseState {
            engage_time: -1,
            fleeing_time: -1,
            away: None,
            done: false,
        }
    }

    fn tick_and_check_engagement(&mut self) -> bool {
        if self.engage_time <= 0 {
            return false;
        }
        self.engage_time -= 1;
        self.engage_time == 0
    }

    fn tick_and_check_fleeing(&mut self) -> bool {
        if self.fleeing_time <= 0 {
            return false;
        }
        self.fleeing_time += 1;
        if f64::from(self.fleeing_time) > f64::from(reduced_tick_delay(FLEEING_TICKS)) {
            self.done = true;
            return true;
        }
        false
    }
}

pub struct SpearUseGoal {
    state: Option<SpearUseState>,
    speed_when_charging: f64,
    speed_when_repositioning: f64,
    approach_distance_sq: f32,
    target_in_range_radius_sq: f32,
}

impl SpearUseGoal {
    pub fn new(speed_when_charging: f64, speed_when_repositioning: f64, approach_distance: f32, target_in_range_radius: f32) -> SpearUseGoal {
        SpearUseGoal {
            state: None,
            speed_when_charging,
            speed_when_repositioning,
            approach_distance_sq: approach_distance * approach_distance,
            target_in_range_radius_sq: target_in_range_radius * target_in_range_radius,
        }
    }

    fn able_to_attack<C: SpearUserView>(mob: &C) -> bool {
        mob.target().is_some() && mob.kinetic_use_duration().is_some()
    }

    fn look_at<C: SpearUserView>(mob: &mut C, target: &Glimpse) {
        let (body, controls) = mob.parts();
        let [y_rot, x_rot] = look_at_rotation(body.position(), body.eye_y(), target, [body.y_rot(), body.x_rot()], LOOK_SPEED);
        body.set_x_rot(x_rot);
        body.set_y_rot(y_rot);
        controls.look.set_look_at_with([target.position[0], target.eye_y, target.position[2]], LOOK_SPEED, LOOK_SPEED);
    }

    fn engage<C: SpearUserView>(state: &mut SpearUseState, mob: &mut C) {
        state.engage_time = reduced_tick_delay(mob.kinetic_use_duration().unwrap_or(0));
        mob.start_using_item(Hand::Main);
    }

    fn reposition<C: SpearUserView>(&self, state: &mut SpearUseState, mob: &mut C, target: &Glimpse, distance_sqr: f64, speed: f64) {
        let mount = if mob.is_passenger() { MOUNTED_DISTANCE } else { 0.0 };
        if let Some(away) = state.away {
            mob.move_to(away, speed * self.speed_when_repositioning);
            if mob.navigation_done() {
                if state.fleeing_time > 0 {
                    state.done = true;
                    return;
                }
                state.away = None;
            }
            return;
        }
        mob.move_to_entity(target.id, speed * self.speed_when_charging);
        if distance_sqr < f64::from(self.target_in_range_radius_sq) || mob.navigation_done() {
            let distance = distance_sqr.sqrt();
            let bounds = [MIN_REPOSITION_DISTANCE + mount - distance, MAX_REPOSITION_DISTANCE + mount - distance];
            state.away = land_pos_away(mob, bounds, AWAY_VERTICAL, target.position);
        }
    }
}

impl<C: SpearUserView> Goal<C> for SpearUseGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Move, Flag::Look])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        SpearUseGoal::able_to_attack(mob) && !mob.using_item()
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        self.state.as_ref().is_some_and(|state| !state.done) && SpearUseGoal::able_to_attack(mob)
    }

    fn start(&mut self, mob: &mut C) {
        mob.set_aggressive(true);
        self.state = Some(SpearUseState::new());
    }

    fn stop(&mut self, mob: &mut C) {
        mob.stop_navigation();
        mob.set_aggressive(false);
        self.state = None;
        mob.stop_using_item();
    }

    fn tick(&mut self, mob: &mut C) {
        let Some(mut state) = self.state.take() else {
            return;
        };
        let Some(target) = mob.target().and_then(|id| mob.glimpse(id)) else {
            self.state = Some(state);
            return;
        };
        let distance_sqr = mob.distance_to_sqr(target.position);
        let speed = f64::from(mob.charge_speed_modifier());
        let mount = if mob.is_passenger() { MOUNTED_DISTANCE } else { 0.0 };
        SpearUseGoal::look_at(mob, &target);
        if state.engage_time < 0 {
            if distance_sqr > f64::from(self.approach_distance_sq) {
                mob.move_to_entity(target.id, speed * self.speed_when_repositioning);
                self.state = Some(state);
                return;
            }
            SpearUseGoal::engage(&mut state, mob);
        }
        if state.tick_and_check_engagement() {
            mob.stop_using_item();
            let distance = distance_sqr.sqrt();
            let bounds = [
                calcite_math::java_max(0.0, MIN_COOLDOWN_DISTANCE + mount - distance),
                calcite_math::java_max(1.0, MAX_COOLDOWN_DISTANCE + mount - distance),
            ];
            state.away = land_pos_away(mob, bounds, AWAY_VERTICAL, target.position);
            state.fleeing_time = 1;
        }
        if !state.tick_and_check_fleeing() {
            self.reposition(&mut state, mob, &target, distance_sqr, speed);
        }
        self.state = Some(state);
    }
}
