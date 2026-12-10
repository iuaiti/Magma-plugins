use calcite_java::mth::{DEG_TO_RAD, RAD_TO_DEG, atan2, cos, rad_to_deg, sin, wrap_degrees};
use calcite_random::RandomSource;

use crate::combat::{CombatTargeting, CombatView, Combatant};
use crate::controls::{Controlled, MoveStyle};
use crate::flags::{Flag, Flags};
use crate::mob::{body_box, boxes_intersect};
use crate::rotation::degrees_difference;
use calcite_math::java_clamp;
use crate::selector::{Goal, reduced_tick_delay};

pub const PHANTOM_START_SPEED: f32 = 0.1;
const SCAN_RANGE: f64 = 64.0;
const SCAN_REACH: [f64; 3] = [16.0, 64.0, 16.0];
const FIRST_SCAN_DELAY: i32 = 20;
const SCAN_DELAY: i32 = 60;
const FIRST_SWEEP_DELAY: i32 = 10;
const SWEEP_SECONDS: i32 = 8;
const SWEEP_SECONDS_SPREAD: i32 = 4;
const TICKS_PER_SECOND: i32 = 20;
const SWOOP_PITCH: f32 = 0.95;
const SWOOP_PITCH_SPREAD: f32 = 0.1;
const ANCHOR_ABOVE_TARGET: i32 = 20;
const ANCHOR_ABOVE_TARGET_SPREAD: i32 = 20;
const ANCHOR_ABOVE_GROUND: i32 = 10;
const ANCHOR_ABOVE_GROUND_SPREAD: i32 = 20;
const CAT_SEARCH_DELAY: i32 = 20;
const BITE_REACH: f64 = 0.2_f32 as f64;
const CIRCLE_MIN_DISTANCE: f32 = 5.0;
const CIRCLE_DISTANCE_SPREAD: f32 = 10.0;
const CIRCLE_MAX_DISTANCE: f32 = 15.0;
const CIRCLE_MIN_HEIGHT: f32 = -4.0;
const CIRCLE_HEIGHT_SPREAD: f32 = 9.0;
const CIRCLE_DROP: f32 = -4.0;
const HEIGHT_ODDS: i32 = 350;
const DISTANCE_ODDS: i32 = 250;
const ANGLE_ODDS: i32 = 450;
const CIRCLE_STEP_DEGREES: f32 = 15.0;
const PI: f32 = std::f64::consts::PI as f32;
const TOUCHING_SQR: f64 = 4.0;
const STILL: f64 = 1.0e-5_f32 as f64;
const CLIMB_SCALE: f64 = 0.7_f32 as f64;
const TURN_STEP: f32 = 4.0;
const STRAIGHT: f32 = 3.0;
const TOP_SPEED: f32 = 1.8;
const SPEED_UP: f32 = 0.005;
const TURNING_SPEED: f32 = 0.2;
const SLOW_DOWN: f32 = 0.025;
const HALF_TURN: f32 = 180.0;
const QUARTER_TURN: f32 = 90.0;
const STEERING: f64 = 0.2;
const TARGETING: CombatTargeting = CombatTargeting::new();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhantomPhase {
    #[default]
    Circle,
    Swoop,
}

pub trait PhantomView: CombatView {
    fn phase(&self) -> PhantomPhase;

    fn set_phase(&mut self, phase: PhantomPhase);

    fn anchor(&self) -> Option<[i32; 3]>;

    fn set_anchor(&mut self, anchor: [i32; 3]);

    fn move_target(&self) -> [f64; 3];

    fn set_move_target(&mut self, target: [f64; 3]);

    fn sea_level(&self) -> i32;

    fn motion_blocking_height(&self, x: i32, z: i32) -> i32;

    fn empty_block(&self, block: [i32; 3]) -> bool;

    fn play_swoop_sound(&mut self, pitch: f32);

    fn bite_event(&mut self);

    fn horizontal_collision(&self) -> bool;

    fn hurt_recently(&self) -> bool;

    fn scare_cats(&mut self) -> bool;

    fn set_delta_movement(&mut self, delta: [f64; 3]);
}

fn can_attack<C: PhantomView>(mob: &mut C, target: i32) -> bool {
    mob.combatant(target).is_some_and(|target| TARGETING.test(mob, &target, |_| true))
}

fn can_attack_target<C: PhantomView>(mob: &mut C) -> bool {
    mob.target().is_some_and(|target| can_attack(mob, target))
}

fn own_box<C: PhantomView>(mob: &C) -> [[f64; 3]; 2] {
    let body = mob.body();
    body_box(body.position(), [body.width(), body.height()])
}

fn inflated([low, high]: [[f64; 3]; 2], reach: [f64; 3]) -> [[f64; 3]; 2] {
    [[0, 1, 2].map(|axis| low[axis] - reach[axis]), [0, 1, 2].map(|axis| high[axis] + reach[axis])]
}

fn holds([low, high]: [[f64; 3]; 2], point: [f64; 3]) -> bool {
    (0..3).all(|axis| point[axis] >= low[axis] && point[axis] < high[axis])
}

pub struct PhantomAttackPlayerTargetGoal {
    next_scan: i32,
}

impl Default for PhantomAttackPlayerTargetGoal {
    fn default() -> PhantomAttackPlayerTargetGoal {
        PhantomAttackPlayerTargetGoal { next_scan: reduced_tick_delay(FIRST_SCAN_DELAY) }
    }
}

impl<C: PhantomView> Goal<C> for PhantomAttackPlayerTargetGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        if self.next_scan > 0 {
            self.next_scan -= 1;
            return false;
        }
        self.next_scan = reduced_tick_delay(SCAN_DELAY);
        let area = inflated(own_box(mob), SCAN_REACH);
        let scanning = TARGETING.range(SCAN_RANGE);
        let candidates: Vec<Combatant> = mob.players().iter().filter(|player| holds(area, player.glimpse.position)).map(Combatant::of_player).collect();
        let mut seen: Vec<Combatant> = candidates.into_iter().filter(|player| scanning.test(mob, player, |_| true)).collect();
        seen.sort_by(|left, right| right.glimpse.position[1].total_cmp(&left.glimpse.position[1]));
        for player in seen {
            if TARGETING.test(mob, &player, |_| true) {
                mob.set_target(Some(player.glimpse.id));
                return true;
            }
        }
        false
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        can_attack_target(mob)
    }
}

#[derive(Default)]
pub struct PhantomAttackStrategyGoal {
    next_sweep: i32,
}

impl PhantomAttackStrategyGoal {
    fn set_anchor_above_target<C: PhantomView>(mob: &mut C) {
        if mob.anchor().is_none() {
            return;
        }
        let Some(target) = mob.target().and_then(|target| mob.combatant(target)) else {
            return;
        };
        let [x, y, z] = target.block();
        let y = y + ANCHOR_ABOVE_TARGET + mob.random().next_int_bounded(ANCHOR_ABOVE_TARGET_SPREAD);
        let sea_level = mob.sea_level();
        mob.set_anchor([x, if y < sea_level { sea_level + 1 } else { y }, z]);
    }
}

impl<C: PhantomView> Goal<C> for PhantomAttackStrategyGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        can_attack_target(mob)
    }

    fn start(&mut self, mob: &mut C) {
        self.next_sweep = reduced_tick_delay(FIRST_SWEEP_DELAY);
        mob.set_phase(PhantomPhase::Circle);
        Self::set_anchor_above_target(mob);
    }

    fn stop(&mut self, mob: &mut C) {
        if let Some([x, _, z]) = mob.anchor() {
            let ground = mob.motion_blocking_height(x, z);
            let above = ANCHOR_ABOVE_GROUND + mob.random().next_int_bounded(ANCHOR_ABOVE_GROUND_SPREAD);
            mob.set_anchor([x, ground + above, z]);
        }
    }

    fn tick(&mut self, mob: &mut C) {
        if mob.phase() != PhantomPhase::Circle {
            return;
        }
        self.next_sweep -= 1;
        if self.next_sweep > 0 {
            return;
        }
        mob.set_phase(PhantomPhase::Swoop);
        Self::set_anchor_above_target(mob);
        self.next_sweep = reduced_tick_delay((SWEEP_SECONDS + mob.random().next_int_bounded(SWEEP_SECONDS_SPREAD)) * TICKS_PER_SECOND);
        let pitch = SWOOP_PITCH + mob.random().next_float() * SWOOP_PITCH_SPREAD;
        mob.play_swoop_sound(pitch);
    }
}

#[derive(Default)]
pub struct PhantomSweepAttackGoal {
    scared_of_cat: bool,
    cat_search_tick: i32,
}

impl PhantomSweepAttackGoal {
    fn swooping<C: PhantomView>(mob: &C) -> bool {
        mob.target().is_some() && mob.phase() == PhantomPhase::Swoop
    }
}

impl<C: PhantomView> Goal<C> for PhantomSweepAttackGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Move])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        Self::swooping(mob)
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        let Some(target) = mob.target().and_then(|target| mob.combatant(target)) else {
            return false;
        };
        if !target.glimpse.alive || (target.player && target.creative_or_spectator) || !Self::swooping(mob) {
            return false;
        }
        if mob.tick_count() > self.cat_search_tick {
            self.cat_search_tick = mob.tick_count() + CAT_SEARCH_DELAY;
            self.scared_of_cat = mob.scare_cats();
        }
        !self.scared_of_cat
    }

    fn stop(&mut self, mob: &mut C) {
        mob.set_target(None);
        mob.set_phase(PhantomPhase::Circle);
    }

    fn tick(&mut self, mob: &mut C) {
        let Some(target) = mob.target().and_then(|target| mob.glimpse(target)) else {
            return;
        };
        let [x, y, z] = target.position;
        mob.set_move_target([x, y + f64::from(target.size[1]) * 0.5, z]);
        let reach = inflated(own_box(mob), [BITE_REACH; 3]);
        if boxes_intersect(reach, body_box(target.position, target.size)) {
            mob.set_phase(PhantomPhase::Circle);
            if mob.line_of_sight(&target) {
                mob.hurt_target(target.id);
                mob.bite_event();
            }
        } else if mob.horizontal_collision() || mob.hurt_recently() {
            mob.set_phase(PhantomPhase::Circle);
        }
    }
}

#[derive(Default)]
pub struct PhantomCircleAroundAnchorGoal {
    angle: f32,
    distance: f32,
    height: f32,
    clockwise: f32,
}

impl PhantomCircleAroundAnchorGoal {
    fn roll_height<C: PhantomView>(mob: &mut C) -> f32 {
        CIRCLE_MIN_HEIGHT + mob.random().next_float() * CIRCLE_HEIGHT_SPREAD
    }

    fn select_next<C: PhantomView>(&mut self, mob: &mut C) {
        let anchor = match mob.anchor() {
            Some(anchor) => anchor,
            None => {
                let here = mob.body().block_position();
                mob.set_anchor(here);
                here
            }
        };
        self.angle += self.clockwise * CIRCLE_STEP_DEGREES * DEG_TO_RAD;
        let offset = [self.distance * cos(f64::from(self.angle)), CIRCLE_DROP + self.height, self.distance * sin(f64::from(self.angle))];
        mob.set_move_target([0, 1, 2].map(|axis| f64::from(anchor[axis]) + f64::from(offset[axis])));
    }

    fn touching_target<C: PhantomView>(mob: &C) -> bool {
        mob.distance_to_sqr(mob.move_target()) < TOUCHING_SQR
    }
}

impl<C: PhantomView> Goal<C> for PhantomCircleAroundAnchorGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Move])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        mob.target().is_none() || mob.phase() == PhantomPhase::Circle
    }

    fn start(&mut self, mob: &mut C) {
        self.distance = CIRCLE_MIN_DISTANCE + mob.random().next_float() * CIRCLE_DISTANCE_SPREAD;
        self.height = Self::roll_height(mob);
        self.clockwise = if mob.random().next_boolean() { 1.0 } else { -1.0 };
        self.select_next(mob);
    }

    fn tick(&mut self, mob: &mut C) {
        if mob.random().next_int_bounded(reduced_tick_delay(HEIGHT_ODDS)) == 0 {
            self.height = Self::roll_height(mob);
        }
        if mob.random().next_int_bounded(reduced_tick_delay(DISTANCE_ODDS)) == 0 {
            self.distance += 1.0;
            if self.distance > CIRCLE_MAX_DISTANCE {
                self.distance = CIRCLE_MIN_DISTANCE;
                self.clockwise = -self.clockwise;
            }
        }
        if mob.random().next_int_bounded(reduced_tick_delay(ANGLE_ODDS)) == 0 {
            self.angle = mob.random().next_float() * 2.0 * PI;
            self.select_next(mob);
        }
        if Self::touching_target(mob) {
            self.select_next(mob);
        }
        let [x, y, z] = mob.body().block_position();
        if mob.move_target()[1] < mob.body().position()[1] && !mob.empty_block([x, y - 1, z]) {
            self.height = self.height.max(1.0);
            self.select_next(mob);
        }
        if mob.move_target()[1] > mob.body().position()[1] && !mob.empty_block([x, y + 1, z]) {
            self.height = self.height.min(-1.0);
            self.select_next(mob);
        }
    }
}

fn approach(current: f32, target: f32, step: f32) -> f32 {
    let step = step.abs();
    if current < target { java_clamp(current + step, current, target) } else { java_clamp(current - step, target, current) }
}

fn approach_degrees(current: f32, target: f32, step: f32) -> f32 {
    approach(current, current + degrees_difference(current, target), step)
}

pub fn phantom_flight<C: PhantomView>(mob: &mut C) {
    let MoveStyle::Phantom { mut speed } = mob.controls().movement.style else {
        return;
    };
    if mob.horizontal_collision() {
        let body = mob.parts().0;
        let turned = body.y_rot() + HALF_TURN;
        body.set_y_rot(turned);
        speed = PHANTOM_START_SPEED;
    }
    let position = mob.body().position();
    let target = mob.move_target();
    let [mut tdx, tdy, mut tdz] = [0, 1, 2].map(|axis| target[axis] - position[axis]);
    let flat = (tdx * tdx + tdz * tdz).sqrt();
    if flat.abs() > STILL {
        let scale = 1.0 - (tdy * CLIMB_SCALE).abs() / flat;
        tdx *= scale;
        tdz *= scale;
        let flat = (tdx * tdx + tdz * tdz).sqrt();
        let full = (tdx * tdx + tdz * tdz + tdy * tdy).sqrt();
        let previous = mob.body().y_rot();
        let heading = wrap_degrees(atan2(tdz, tdx) as f32 * RAD_TO_DEG);
        let facing = wrap_degrees(previous + QUARTER_TURN);
        let y_rot = approach_degrees(facing, heading, TURN_STEP) - QUARTER_TURN;
        speed = if degrees_difference(previous, y_rot).abs() < STRAIGHT {
            approach(speed, TOP_SPEED, SPEED_UP * (TOP_SPEED / speed))
        } else {
            approach(speed, TURNING_SPEED, SLOW_DOWN)
        };
        let x_rot = (-rad_to_deg(atan2(-tdy, flat))) as f32;
        let body = mob.parts().0;
        body.set_y_rot(y_rot);
        body.set_y_body_rot(y_rot);
        body.set_x_rot(x_rot);
        let move_angle = y_rot + QUARTER_TURN;
        let wanted = [
            f64::from(speed * cos(f64::from(move_angle * DEG_TO_RAD))) * (tdx / full).abs(),
            f64::from(speed * sin(f64::from(x_rot * DEG_TO_RAD))) * (tdy / full).abs(),
            f64::from(speed * sin(f64::from(move_angle * DEG_TO_RAD))) * (tdz / full).abs(),
        ];
        let movement = mob.body().delta_movement();
        mob.set_delta_movement([0, 1, 2].map(|axis| movement[axis] + (wanted[axis] - movement[axis]) * STEERING));
    }
    mob.controls().movement.style = MoveStyle::Phantom { speed };
}
