use calcite_data::attribute_ids::{MAX_ABSORPTION, MAX_HEALTH, MOVEMENT_SPEED};
use calcite_data::entity_data_ids::{LIVING_ENTITY_DATA_HEALTH_ID, MOB_DATA_MOB_FLAGS_ID};
use calcite_nbt::Compound;
use calcite_protocol::play::EntityValue;

use crate::game::entities::data::SynchedData;
use crate::game::play::{Effects, Swinging};
use crate::game::play::attributes::Attributes;

const INPUT_DECAY: f32 = 0.98;
const NO_AI_FLAG: u8 = 1;
const LEFT_HANDED_FLAG: u8 = 2;
const AGGRESSIVE_FLAG: u8 = 4;

#[repr(C)]
pub struct Living {
    pub y_body_rot: f32,
    pub y_body_rot_o: f32,
    pub x_rot_o: f32,
    pub y_rot_o: f32,
    pub y_head_rot_o: f32,
    pub xxa: f32,
    pub yya: f32,
    pub zza: f32,
    pub speed: f32,
    pub no_jump_delay: i32,
    pub no_action_time: i32,
    pub hurt_time: i32,
    pub death_time: i32,
    pub absorption: f32,
    pub impulse_grace_time: i32,
    pub applied_scale: f32,
    pub remove_arrow_time: i32,
    pub remove_stinger_time: i32,
    pub fall_fly_ticks: i32,
    pub jumping: bool,
    pub effects_dirty: bool,
    pub discard_friction: bool,
    pub transmit_changed: bool,
    pub experience_consumed: bool,
    pub look_overridden: bool,
    pub attributes: Attributes,
    pub effects: Effects,
    pub swinging: Swinging,
    pub impulse_impact: Option<[f64; 3]>,
    pub kept: Compound,
    pub using: Option<super::using::ItemUse>,
    pub old_position: [f64; 3],
}

impl Living {
    pub fn reset_impulse(&mut self) {
        self.impulse_grace_time = 0;
        self.impulse_impact = None;
    }

    pub fn new(kind: usize) -> Living {
        Living {
            attributes: Attributes::of_kind(kind, &[]),
            y_body_rot: 0.0,
            y_body_rot_o: 0.0,
            x_rot_o: 0.0,
            y_rot_o: 0.0,
            y_head_rot_o: 0.0,
            old_position: [0.0; 3],
            xxa: 0.0,
            yya: 0.0,
            zza: 0.0,
            speed: 0.0,
            jumping: false,
            no_jump_delay: 0,
            no_action_time: 0,
            hurt_time: 0,
            death_time: 0,
            absorption: 0.0,
            impulse_grace_time: 0,
            applied_scale: 1.0,
            impulse_impact: None,
            effects: Effects::default(),
            effects_dirty: true,
            kept: Compound::new(),
            swinging: Swinging::default(),
            remove_arrow_time: 0,
            remove_stinger_time: 0,
            using: None,
            discard_friction: false,
            transmit_changed: false,
            fall_fly_ticks: 0,
            experience_consumed: false,
            look_overridden: false,
        }
    }

    pub fn max_health(&self) -> f32 {
        self.attributes.value(MAX_HEALTH) as f32
    }

    pub fn max_absorption(&self) -> f32 {
        self.attributes.value(MAX_ABSORPTION) as f32
    }

    pub fn movement_speed(&self) -> f64 {
        self.attributes.value(MOVEMENT_SPEED)
    }

    pub fn set_absorption(&mut self, absorption: f32) {
        let max = self.max_absorption();
        self.absorption = if absorption < 0.0 { 0.0 } else { absorption.min(max) };
    }

    pub fn apply_input(&mut self) {
        self.xxa *= INPUT_DECAY;
        self.zza *= INPUT_DECAY;
    }
}

pub fn health(data: &SynchedData) -> f32 {
    match data.get(LIVING_ENTITY_DATA_HEALTH_ID) {
        EntityValue::Float(health) => *health,
        _ => 0.0,
    }
}

pub fn can_heal_naturally(data: &SynchedData, living: &Living) -> bool {
    let health = health(data);
    health > 0.0 && health < living.max_health()
}

pub fn set_health(data: &mut SynchedData, living: &Living, health: f32) {
    let max = living.max_health();
    let clamped = if health < 0.0 { 0.0 } else { health.min(max) };
    data.set(LIVING_ENTITY_DATA_HEALTH_ID, EntityValue::Float(clamped));
}

fn mob_flags(data: &SynchedData) -> u8 {
    match data.get(MOB_DATA_MOB_FLAGS_ID) {
        EntityValue::Byte(flags) => *flags,
        _ => 0,
    }
}

fn set_mob_flag(data: &mut SynchedData, flag: u8, on: bool) {
    let flags = mob_flags(data);
    let flags = if on { flags | flag } else { flags & !flag };
    data.set(MOB_DATA_MOB_FLAGS_ID, EntityValue::Byte(flags));
}

pub fn aggressive(data: &SynchedData) -> bool {
    mob_flags(data) & AGGRESSIVE_FLAG != 0
}

pub fn set_aggressive(data: &mut SynchedData, on: bool) {
    set_mob_flag(data, AGGRESSIVE_FLAG, on);
}

pub fn no_ai(data: &SynchedData) -> bool {
    mob_flags(data) & NO_AI_FLAG != 0
}

pub fn set_no_ai(data: &mut SynchedData, on: bool) {
    set_mob_flag(data, NO_AI_FLAG, on);
}

pub fn left_handed(data: &SynchedData) -> bool {
    mob_flags(data) & LEFT_HANDED_FLAG != 0
}

pub fn set_left_handed(data: &mut SynchedData, on: bool) {
    set_mob_flag(data, LEFT_HANDED_FLAG, on);
}
