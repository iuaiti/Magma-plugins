mod goals;

use calcite_java::mth::{atan2, rad_to_deg};
use calcite_random::RandomSource;

pub use goals::{HopperAvoidGoal, HopperPanicGoal, RaidGardenGoal};

use crate::controls::{Controlled, Operation, RIGHT_ANGLE};
use crate::goals::AvoiderView;
use crate::mob::AnimalView;

const JUMP_DURATION: i32 = 15;
const CARROT_TICK_SPREAD: i32 = 3;
const SLOW_LANDING_DELAY: i32 = 10;
const FAST_LANDING_DELAY: i32 = 3;
const FAST_SPEED: f64 = 2.2;
const POUNCE_DISTANCE_SQR: f64 = 16.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hops {
    pub jump_ticks: i32,
    pub jump_duration: i32,
    pub was_on_ground: bool,
    pub jump_delay_ticks: i32,
    pub more_carrot_ticks: i32,
    pub can_jump: bool,
    pub evil: bool,
}

impl Hops {
    pub fn wants_more_food(&self) -> bool {
        self.more_carrot_ticks <= 0
    }

    pub fn count_jump(&mut self) -> bool {
        if self.jump_ticks != self.jump_duration {
            self.jump_ticks += 1;
            return false;
        }
        if self.jump_duration == 0 {
            return false;
        }
        self.jump_ticks = 0;
        self.jump_duration = 0;
        true
    }
}

pub trait HopperView: AnimalView + AvoiderView {
    fn hops(&mut self) -> &mut Hops;

    fn hops_ref(&self) -> &Hops;

    fn jumping(&self) -> bool;

    fn next_path_position(&self) -> Option<[f64; 3]>;

    fn jump_sound(&mut self);

    fn mob_griefing(&self) -> bool;

    fn supports_crops(&self, block: [i32; 3]) -> bool;

    fn carrot_age(&self, block: [i32; 3]) -> Option<i32>;

    fn ripe_carrot(&self, block: [i32; 3]) -> bool;

    fn raid_carrot(&mut self, block: [i32; 3], age: i32);
}

pub fn set_speed_modifier<C: HopperView>(mob: &mut C, speed: f64) {
    mob.set_navigation_speed(speed);
    let movement = &mut mob.controls().movement;
    let wanted = movement.wanted();
    movement.set_wanted_position(wanted, speed);
}

fn set_jumping<C: HopperView>(mob: &mut C, jumping: bool) {
    mob.parts().0.set_jumping(jumping);
    if jumping {
        mob.jump_sound();
    }
}

fn start_jumping<C: HopperView>(mob: &mut C) {
    set_jumping(mob, true);
    let hops = mob.hops();
    hops.jump_duration = JUMP_DURATION;
    hops.jump_ticks = 0;
}

fn face_point<C: HopperView>(mob: &mut C, [x, _, z]: [f64; 3]) {
    let [own_x, _, own_z] = mob.body().position();
    let y_rot = rad_to_deg(atan2(z - own_z, x - own_x)) as f32 - RIGHT_ANGLE;
    mob.parts().0.set_y_rot(y_rot);
}

pub fn custom_server_ai_step<C: HopperView>(mob: &mut C) {
    if mob.hops_ref().jump_delay_ticks > 0 {
        mob.hops().jump_delay_ticks -= 1;
    }
    if mob.hops_ref().more_carrot_ticks > 0 {
        let eaten = mob.random().next_int_bounded(CARROT_TICK_SPREAD);
        let hops = mob.hops();
        hops.more_carrot_ticks = (hops.more_carrot_ticks - eaten).max(0);
    }
    if mob.body().on_ground() {
        if !mob.hops_ref().was_on_ground {
            set_jumping(mob, false);
            let delay = if mob.controls().movement.speed_modifier() < FAST_SPEED { SLOW_LANDING_DELAY } else { FAST_LANDING_DELAY };
            let hops = mob.hops();
            hops.jump_delay_ticks = delay;
            hops.can_jump = false;
        }
        if mob.hops_ref().evil && mob.hops_ref().jump_delay_ticks == 0 {
            pounce(mob);
        }
        if !mob.controls().jump.wants_jump() {
            if mob.controls().movement.has_wanted() && mob.hops_ref().jump_delay_ticks == 0 {
                let wanted = mob.controls().movement.wanted();
                let position = mob.next_path_position().unwrap_or(wanted);
                face_point(mob, position);
                start_jumping(mob);
            }
        } else if !mob.hops_ref().can_jump {
            mob.hops().can_jump = true;
        }
    }
    let on_ground = mob.body().on_ground();
    mob.hops().was_on_ground = on_ground;
}

fn pounce<C: HopperView>(mob: &mut C) {
    let Some(target) = mob.target().and_then(|id| mob.glimpse(id)) else {
        return;
    };
    if mob.distance_to_sqr(target.position) >= POUNCE_DISTANCE_SQR {
        return;
    }
    face_point(mob, target.position);
    let movement = &mut mob.controls().movement;
    let speed = movement.speed_modifier();
    movement.set_wanted_position(target.position, speed);
    start_jumping(mob);
    mob.hops().was_on_ground = true;
}

pub fn tick_controls<C: HopperView>(mob: &mut C, navigating: bool) {
    let resting = mob.body().on_ground() && !mob.jumping() && !mob.controls().jump.wants_jump();
    let movement = mob.controls().movement;
    if resting {
        set_speed_modifier(mob, 0.0);
    } else if movement.has_wanted() || movement.operation() == Operation::Jumping {
        set_speed_modifier(mob, movement.next_jump_speed());
    }
    let (body, controls) = mob.parts();
    controls.movement.tick(body, &mut controls.jump, navigating);
    if body.look_control_active() {
        controls.look.tick(body, navigating);
    }
    if mob.controls().jump.take_jump() {
        start_jumping(mob);
    }
}
