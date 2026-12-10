mod body;
mod drowned;
mod flying;
mod guardian;
mod jump;
mod look;
mod movement;
mod shulker_look;
mod swimming;
mod turtle;

pub use body::BodyRotationControl;
pub use drowned::DrownedSteering;
pub use jump::JumpControl;
pub use look::{LookControl, LookStyle};
pub use movement::{CubeSteering, MoveControl, MoveStyle, Operation, SmoothSwimming};
pub use turtle::TurtleSteering;

pub(crate) const RIGHT_ANGLE: f32 = 90.0;

pub trait Controlled {
    fn position(&self) -> [f64; 3];

    fn old_position(&self) -> [f64; 3];

    fn old_view_rotation(&self) -> [f32; 2];

    fn eye_y(&self) -> f64;

    fn y_rot(&self) -> f32;

    fn set_y_rot(&mut self, y_rot: f32);

    fn x_rot(&self) -> f32;

    fn set_x_rot(&mut self, x_rot: f32);

    fn y_head_rot(&self) -> f32;

    fn set_y_head_rot(&mut self, y_head_rot: f32);

    fn y_body_rot(&self) -> f32;

    fn set_y_body_rot(&mut self, y_body_rot: f32);

    fn movement_speed(&self) -> f64;

    fn flying_speed(&self) -> f64;

    fn speed(&self) -> f32;

    fn set_speed(&mut self, speed: f32);

    fn set_zza(&mut self, zza: f32);

    fn set_xxa(&mut self, xxa: f32);

    fn set_yya(&mut self, yya: f32);

    fn set_no_gravity(&mut self, no_gravity: bool);

    fn look_control_active(&self) -> bool {
        true
    }

    fn delta_movement(&self) -> [f64; 3];

    fn push(&mut self, delta: [f64; 3]);

    fn in_water(&self) -> bool;

    fn eye_in_water(&self) -> bool;

    fn set_jumping(&mut self, jumping: bool);

    fn on_ground(&self) -> bool;

    fn in_liquid_and_affected(&self) -> bool;

    fn width(&self) -> f32;

    fn height(&self) -> f32;

    fn max_up_step(&self) -> f32;

    fn max_head_x_rot(&self) -> i32 {
        40
    }

    fn max_head_y_rot(&self) -> i32 {
        75
    }

    fn head_rot_speed(&self) -> i32 {
        10
    }

    fn resets_x_rot_on_tick(&self) -> bool {
        true
    }

    fn carries_mob_passenger(&self) -> bool;

    fn obstacle_top(&self, block: [i32; 3]) -> Option<f64>;

    fn block_position(&self) -> [i32; 3] {
        self.position().map(|value| value.floor() as i32)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub look: LookControl,
    pub movement: MoveControl,
    pub jump: JumpControl,
    pub body: BodyRotationControl,
    pub held: bool,
    pub moving: bool,
    pub move_paused: bool,
    pub look_paused: bool,
    pub frozen: bool,
}

impl Controls {
    pub fn tick(&mut self, mob: &mut (impl Controlled + ?Sized), navigating: bool) {
        if self.frozen {
            mob.set_jumping(false);
            return;
        }
        if !self.held {
            match self.movement.style {
                _ if self.move_paused => {}
                MoveStyle::Guardian { phase } => self.moving = self.movement.tick_guardian(mob, &mut self.look, (phase, navigating)),
                _ => self.movement.tick(mob, &mut self.jump, navigating),
            }
            if !self.look_paused && mob.look_control_active() {
                self.look.tick(mob, navigating);
            }
        }
        self.jump.tick(mob);
    }
}
