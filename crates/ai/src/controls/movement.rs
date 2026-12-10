use calcite_java::mth::{self, DEG_TO_RAD, atan2, rad_to_deg};

use super::drowned::DrownedSteering;
use super::turtle::TurtleSteering;
use super::{Controlled, JumpControl, RIGHT_ANGLE};
use crate::rotation::rotlerp;

pub(super) const MIN_SPEED_SQR: f64 = 2.500_000_3e-7_f32 as f64;
pub(super) const MAX_TURN: f32 = 90.0;
const STRAFE_SPEED: f64 = 0.25;
const HOP_SPEED_IN_WATER: f64 = 1.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Operation {
    #[default]
    Wait,
    MoveTo,
    Strafe,
    Jumping,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MoveStyle {
    #[default]
    Walking,
    Hopping { next_jump_speed: f64, in_water: bool },
    Flying { max_turn: i32, hovers_in_place: bool },
    SmoothSwimming(SmoothSwimming),
    Fish,
    Turtle(TurtleSteering),
    Guardian { phase: i32 },
    Ghast { float_duration: i32, careful: bool, stopped: bool },
    Vex,
    Phantom { speed: f32 },
    Drowned(DrownedSteering),
    Cube(CubeSteering),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CubeSteering {
    pub y_rot: f32,
    pub jump_delay: i32,
    pub aggressive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothSwimming {
    pub max_turn_x: i32,
    pub max_turn_y: i32,
    pub in_water_speed_modifier: f32,
    pub outside_water_speed_modifier: f32,
    pub apply_gravity: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MoveControl {
    pub(super) wanted: [f64; 3],
    pub(super) speed_modifier: f64,
    strafe_forwards: f32,
    strafe_right: f32,
    strafe_walkable: Option<([i32; 3], bool)>,
    pub(super) operation: Operation,
    pub style: MoveStyle,
}

impl MoveControl {
    pub fn traced(&self) -> [f64; 3] {
        self.wanted
    }

    pub fn has_wanted(&self) -> bool {
        self.operation == Operation::MoveTo
    }

    pub fn operation(&self) -> Operation {
        self.operation
    }

    pub fn speed_modifier(&self) -> f64 {
        self.speed_modifier
    }

    pub fn wanted(&self) -> [f64; 3] {
        self.wanted
    }

    pub fn set_wanted_position(&mut self, wanted: [f64; 3], mut speed_modifier: f64) {
        if let MoveStyle::Hopping { in_water: true, .. } = self.style {
            speed_modifier = HOP_SPEED_IN_WATER;
        }
        self.wanted = wanted;
        self.speed_modifier = speed_modifier;
        if self.operation != Operation::Jumping {
            self.operation = Operation::MoveTo;
        }
        if let MoveStyle::Hopping { next_jump_speed, .. } = &mut self.style
            && speed_modifier > 0.0
        {
            *next_jump_speed = speed_modifier;
        }
    }

    pub fn next_jump_speed(&self) -> f64 {
        match self.style {
            MoveStyle::Hopping { next_jump_speed, .. } => next_jump_speed,
            _ => self.speed_modifier,
        }
    }

    pub fn set_in_water(&mut self, wet: bool) {
        if let MoveStyle::Hopping { in_water, .. } = &mut self.style {
            *in_water = wet;
        }
    }

    pub fn set_wanted_movement(&mut self, speed_modifier: f64) {
        self.speed_modifier = speed_modifier;
        self.operation = Operation::MoveTo;
    }

    pub fn strafe(&mut self, forwards: f32, right: f32) {
        self.operation = Operation::Strafe;
        self.strafe_forwards = forwards;
        self.strafe_right = right;
        self.speed_modifier = STRAFE_SPEED;
    }

    pub fn set_wait(&mut self) {
        self.operation = Operation::Wait;
    }

    pub fn strafe_block(&self, mob: &(impl Controlled + ?Sized)) -> Option<[i32; 3]> {
        (self.operation == Operation::Strafe).then(|| self.strafe_target(mob).1)
    }

    pub fn judge_strafe(&mut self, block: [i32; 3], walkable: bool) {
        self.strafe_walkable = Some((block, walkable));
    }

    fn strafe_target(&self, mob: &(impl Controlled + ?Sized)) -> (f32, [i32; 3]) {
        let speed = mob.movement_speed() as f32;
        let speed_modified = self.speed_modifier as f32 * speed;
        let mut xa = self.strafe_forwards;
        let mut za = self.strafe_right;
        let mut dist = (xa * xa + za * za).sqrt();
        if dist < 1.0 {
            dist = 1.0;
        }
        dist = speed_modified / dist;
        xa *= dist;
        za *= dist;
        let angle = f64::from(mob.y_rot() * DEG_TO_RAD);
        let (sin, cos) = (mth::sin(angle), mth::cos(angle));
        let dx = xa * cos - za * sin;
        let dz = za * cos + xa * sin;
        let [x, _, z] = mob.position();
        let block = [
            (x + f64::from(dx)).floor() as i32,
            mob.block_position()[1],
            (z + f64::from(dz)).floor() as i32,
        ];
        (speed_modified, block)
    }

    pub fn tick(&mut self, mob: &mut (impl Controlled + ?Sized), jump: &mut JumpControl, navigating: bool) {
        match self.style {
            MoveStyle::Flying { max_turn, hovers_in_place } => self.tick_flying(mob, max_turn, hovers_in_place),
            MoveStyle::SmoothSwimming(swimming) => self.tick_smooth_swimming(mob, &swimming, navigating),
            MoveStyle::Fish => self.tick_fish(mob, navigating),
            MoveStyle::Turtle(steering) => self.tick_turtle(mob, &steering, navigating),
            MoveStyle::Drowned(steering) => self.tick_drowned(mob, jump, steering, navigating),
            MoveStyle::Walking | MoveStyle::Hopping { .. } | MoveStyle::Guardian { .. } => self.tick_walking(mob, jump),
            MoveStyle::Ghast { .. } | MoveStyle::Cube(_) | MoveStyle::Vex | MoveStyle::Phantom { .. } => {}
        }
    }

    pub(super) fn tick_walking(&mut self, mob: &mut (impl Controlled + ?Sized), jump: &mut JumpControl) {
        match self.operation {
            Operation::Strafe => self.tick_strafe(mob),
            Operation::MoveTo => self.tick_move_to(mob, jump),
            Operation::Jumping => {
                mob.set_speed((self.speed_modifier * mob.movement_speed()) as f32);
                if mob.on_ground() || mob.in_liquid_and_affected() {
                    self.operation = Operation::Wait;
                }
            }
            Operation::Wait => mob.set_zza(0.0),
        }
    }

    fn tick_strafe(&mut self, mob: &mut (impl Controlled + ?Sized)) {
        let (speed_modified, block) = self.strafe_target(mob);
        let walkable = self.strafe_walkable.take().filter(|(judged, _)| *judged == block).is_none_or(|(_, walkable)| walkable);
        if !walkable {
            self.strafe_forwards = 1.0;
            self.strafe_right = 0.0;
        }
        mob.set_speed(speed_modified);
        mob.set_zza(self.strafe_forwards);
        mob.set_xxa(self.strafe_right);
        self.operation = Operation::Wait;
    }

    fn tick_move_to(&mut self, mob: &mut (impl Controlled + ?Sized), jump: &mut JumpControl) {
        self.operation = Operation::Wait;
        let [x, y, z] = mob.position();
        let xd = self.wanted[0] - x;
        let zd = self.wanted[2] - z;
        let yd = self.wanted[1] - y;
        if xd * xd + yd * yd + zd * zd < MIN_SPEED_SQR {
            mob.set_zza(0.0);
            return;
        }
        if mob.look_control_active() {
            mob.set_y_rot(rotlerp(mob.y_rot(), y_rot_towards(xd, zd), MAX_TURN));
        }
        mob.set_speed((self.speed_modifier * mob.movement_speed()) as f32);
        let block = mob.block_position();
        let climbs = yd > f64::from(mob.max_up_step()) && xd * xd + zd * zd < f64::from(mob.width().max(1.0));
        let blocked = mob.obstacle_top(block).is_some_and(|top| y < top + f64::from(block[1]));
        if climbs || blocked {
            jump.jump();
            self.operation = Operation::Jumping;
        }
    }
}

pub(super) fn y_rot_towards(xd: f64, zd: f64) -> f32 {
    rad_to_deg(atan2(zd, xd)) as f32 - RIGHT_ANGLE
}

pub(super) fn x_rot_towards(yd: f64, sd: f64) -> f32 {
    (-rad_to_deg(atan2(yd, sd))) as f32
}
