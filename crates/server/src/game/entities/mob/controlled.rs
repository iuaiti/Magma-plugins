use calcite_math::JavaFloat;
use calcite_ai::Controlled;
use calcite_data::attribute_ids::{FLYING_SPEED, STEP_HEIGHT};
use calcite_data::BlockState;

use super::living::Living;
use crate::game::play::body::Body;
use crate::physics::Dimensions;
use crate::world::World;

const DOORS: &str = "minecraft:doors";
const FENCES: &str = "minecraft:fences";
const FULL_TURN: f32 = 360.0;
const MAX_PITCH: f32 = 90.0;
const MAX_HEAD_X_ROT: i32 = 40;

pub struct MobBody<'a> {
    pub body: &'a mut Body,
    pub living: &'a mut Living,
    pub world: &'a World,
    pub level: usize,
    pub size: Dimensions,
    pub carries_mob: bool,
    pub in_liquid: bool,
    pub walks_on_powder_snow: bool,
    pub max_head_y_rot: i32,
    pub in_water: bool,
    pub eye_in_water: bool,
    pub no_gravity: Option<bool>,
    pub head_x_limit: Option<i32>,
    pub head_rot_speed: i32,
    pub keeps_x_rot: bool,
}

impl MobBody<'_> {
    pub(super) fn block(&self, position: [i32; 3]) -> BlockState {
        self.world.block_state(self.level, position)
    }
}

impl Controlled for MobBody<'_> {
    fn position(&self) -> [f64; 3] {
        self.body.position
    }

    fn old_position(&self) -> [f64; 3] {
        self.living.old_position
    }

    fn old_view_rotation(&self) -> [f32; 2] {
        [self.living.x_rot_o, self.living.y_head_rot_o]
    }

    fn eye_y(&self) -> f64 {
        self.body.position[1] + f64::from(self.size.eye_height)
    }

    fn y_rot(&self) -> f32 {
        self.body.rotation[0]
    }

    fn set_y_rot(&mut self, y_rot: f32) {
        if y_rot.is_finite() {
            self.body.rotation[0] = y_rot;
        }
    }

    fn x_rot(&self) -> f32 {
        self.body.rotation[1]
    }

    fn set_x_rot(&mut self, x_rot: f32) {
        if x_rot.is_finite() {
            self.body.rotation[1] = (x_rot % FULL_TURN).java_clamp(-MAX_PITCH, MAX_PITCH);
        }
    }

    fn y_head_rot(&self) -> f32 {
        self.body.head
    }

    fn set_y_head_rot(&mut self, y_head_rot: f32) {
        self.body.head = y_head_rot;
    }

    fn y_body_rot(&self) -> f32 {
        self.living.y_body_rot
    }

    fn set_y_body_rot(&mut self, y_body_rot: f32) {
        self.living.y_body_rot = y_body_rot;
    }

    fn movement_speed(&self) -> f64 {
        self.living.movement_speed()
    }

    fn flying_speed(&self) -> f64 {
        self.living.attributes.value(FLYING_SPEED)
    }

    fn speed(&self) -> f32 {
        self.living.speed
    }

    fn set_speed(&mut self, speed: f32) {
        self.living.speed = speed;
        self.living.zza = speed;
    }

    fn set_yya(&mut self, yya: f32) {
        self.living.yya = yya;
    }

    fn set_no_gravity(&mut self, no_gravity: bool) {
        self.no_gravity = Some(no_gravity);
    }

    fn look_control_active(&self) -> bool {
        !self.living.look_overridden
    }

    fn delta_movement(&self) -> [f64; 3] {
        self.body.delta
    }

    fn push(&mut self, delta: [f64; 3]) {
        let [x, y, z] = self.body.delta;
        self.body.delta = [x + delta[0], y + delta[1], z + delta[2]];
    }

    fn in_water(&self) -> bool {
        self.in_water
    }

    fn eye_in_water(&self) -> bool {
        self.eye_in_water
    }

    fn set_zza(&mut self, zza: f32) {
        self.living.zza = zza;
    }

    fn set_xxa(&mut self, xxa: f32) {
        self.living.xxa = xxa;
    }

    fn set_jumping(&mut self, jumping: bool) {
        self.living.jumping = jumping;
    }

    fn on_ground(&self) -> bool {
        self.body.on_ground
    }

    fn in_liquid_and_affected(&self) -> bool {
        self.in_liquid
    }

    fn width(&self) -> f32 {
        self.size.width
    }

    fn height(&self) -> f32 {
        self.size.height
    }

    fn max_up_step(&self) -> f32 {
        self.living.attributes.value(STEP_HEIGHT) as f32
    }

    fn max_head_x_rot(&self) -> i32 {
        self.head_x_limit.unwrap_or(MAX_HEAD_X_ROT)
    }

    fn carries_mob_passenger(&self) -> bool {
        self.carries_mob
    }

    fn obstacle_top(&self, block: [i32; 3]) -> Option<f64> {
        let state = self.block(block);
        let shape = calcite_physics::block_collision_shape(state, &self.world.levels[self.level], block);
        if shape.is_empty() || state.is_in_tag(DOORS) || state.is_in_tag(FENCES) {
            return None;
        }
        Some(shape.max(1))
    }

    fn max_head_y_rot(&self) -> i32 {
        self.max_head_y_rot
    }

    fn head_rot_speed(&self) -> i32 {
        self.head_rot_speed
    }

    fn resets_x_rot_on_tick(&self) -> bool {
        !self.keeps_x_rot
    }
}
