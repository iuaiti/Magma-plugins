use calcite_math::JavaFloat;
use calcite_ai::brain::mobs::camel::{SITDOWN_DURATION_TICKS, STANDUP_DURATION_TICKS, in_pose_transition};
use calcite_data::GameEvent;
use calcite_data::entity_data_ids::{CAMEL_DASH, CAMEL_LAST_POSE_CHANGE_TICK};
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;

use super::super::voice::sound_effect;
use super::super::wearing::is_saddled;
use super::super::{mob_mut, state};
use super::{Breed, Equine, equine};
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::resize::refit;
use crate::game::entities::tick::Effect;
use crate::game::entities::vibration_source;
use crate::game::entities::wire_values::{long_of, long_value};
use crate::game::play::body::Footstep;
use crate::physics::Dimensions;
use crate::world::Level;
use crate::world::game_events::Context;

pub const CAMEL: &str = "minecraft:camel";
pub const CAMEL_HUSK: &str = "minecraft:camel_husk";
pub const MAX_HEAD_Y_ROT: i32 = 30;
pub const SITTING_POSE: i32 = 10;
pub const STANDING_POSE: i32 = 0;
pub const ENTITY_ACTION: &str = "minecraft:entity_action";
pub const STAND_SOUND: &str = "stand";
pub const SIT_SOUND: &str = "sit";
const DASH_SOUND: &str = "dash";
const DASH_READY_SOUND: &str = "dash_ready";
const SADDLE_SOUND: &str = "saddle";
const STEP_SOUND: &str = "step";
const STEP_SAND_SOUND: &str = "step_sand";
const SAND_STEP_BLOCKS: &str = "minecraft:camel_sand_step_sound_blocks";
const DASH_COOLDOWN_TICKS: i32 = 55;
const DASH_MINIMUM_COOLDOWN: i32 = 50;
const DASH_READY_VOLUME: f32 = 1.0;
const DASH_READY_PITCH: f32 = 1.0;
const STEP_PITCH: f32 = 1.0;
const CAMEL_STEP_VOLUME: f32 = 1.0;
const HUSK_STEP_VOLUME: f32 = 0.4;
const LAST_POSE_TICK: &str = "LastPoseTick";
const SITTING_HEIGHT_DIFFERENCE: f32 = 1.43;
const ADULT_SITTING_EYE_HEIGHT: f32 = 0.845;
const BABY_SITTING_DIMENSIONS: Dimensions = Dimensions { width: 0.95, height: 0.425, eye_height: 0.41 };
const BABY_SCALE: f32 = 0.6;
const DRIVER_OFFSET: f32 = 0.5;
const BACK_SEAT_OFFSET: f32 = -0.7;
const ANIMAL_OFFSET: f32 = 0.2;
const REMOVED_SEAT_HEIGHT: f32 = 0.01;
const BABY_SIT_Y_OFFSET: f64 = 0.09375;
const ADULT_SIT_Y_OFFSET: f64 = 0.375;
const BOTTOM_LIFT: f32 = 0.2;
const SIT_HALF_POINT: i64 = 28;
const STAND_FRONT_HALF_POINT: i64 = 24;
const STAND_BACK_HALF_POINT: i64 = 32;
const SIT_FRONT_FLEX: f32 = 0.5;
const SIT_BACK_FLEX: f32 = 0.1;
const STAND_FRONT_FLEX: f32 = 0.6;
const STAND_BACK_FLEX: f32 = 0.35;

#[derive(Default)]
pub struct Camel {
    pub dash_cooldown: i32,
}

pub struct Seat {
    pub index: usize,
    pub animal: bool,
}

pub fn breed(entity: &Entity) -> Option<Breed> {
    equine(entity).map(|equine| equine.breed).filter(|breed| breed.camel())
}

pub fn last_pose_tick(data: &SynchedData) -> i64 {
    long_of(data.get(CAMEL_LAST_POSE_CHANGE_TICK))
}

pub fn pose_tick_of(breed: Breed, data: &SynchedData) -> i64 {
    if breed.camel() { last_pose_tick(data) } else { 0 }
}

pub fn set_pose_state(data: &mut SynchedData, tick: i64, pose: i32) {
    data.set_pose(pose);
    set_last_pose_tick(data, tick);
}

pub fn finalize(entity: &mut Entity, game_time: i64) {
    set_last_pose_tick(&mut entity.data, full_stand_tick(game_time));
}

pub fn hold_ridden_rotation(entity: &mut Entity) {
    let Entity { body, behavior, .. } = entity;
    mob_mut(behavior).living.y_body_rot = body.rotation[0];
    body.head = body.rotation[0];
}

fn set_last_pose_tick(data: &mut SynchedData, tick: i64) {
    data.set(CAMEL_LAST_POSE_CHANGE_TICK, long_value(tick));
}

pub fn pose_time(tick: i64, game_time: i64) -> i64 {
    game_time.wrapping_sub(tick.wrapping_abs())
}

pub fn refuses(tick: i64, game_time: i64) -> bool {
    tick < 0 || in_pose_transition(false, pose_time(tick, game_time))
}

pub fn full_stand_tick(game_time: i64) -> i64 {
    (game_time - STANDUP_DURATION_TICKS - 1).max(0)
}

pub fn refuses_to_move(entity: &Entity, game_time: i64) -> bool {
    breed(entity).is_some() && refuses(last_pose_tick(&entity.data), game_time)
}

pub fn dimensions(adult: Dimensions, baby: bool, sitting: bool) -> Dimensions {
    match (sitting, baby) {
        (true, true) => BABY_SITTING_DIMENSIONS,
        (true, false) => Dimensions { width: adult.width, height: adult.height - SITTING_HEIGHT_DIFFERENCE, eye_height: ADULT_SITTING_EYE_HEIGHT },
        (false, true) => Breed::Camel.baby_dimensions(adult),
        (false, false) => adult,
    }
}

pub fn save(data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
    put(LAST_POSE_TICK, Tag::Long(last_pose_tick(data)));
}

pub fn load(tag: &Compound, data: &mut SynchedData) {
    let tick = tag.long(LAST_POSE_TICK).unwrap_or(0);
    if tick < 0 {
        data.set_pose(SITTING_POSE);
    }
    set_last_pose_tick(data, tick);
}

fn camel_mut(entity: &mut Entity) -> Option<&mut Camel> {
    match &mut entity.behavior {
        Behavior::Mob(mob) => match &mut mob.kind {
            super::super::MobKind::Equine(Equine { camel, breed, .. }) if breed.camel() => Some(camel),
            _ => None,
        },
        _ => None,
    }
}

fn action_event(entity: &Entity) -> Effect {
    Effect::GameEvent(GameEvent::named(ENTITY_ACTION), entity.body.position, Context::of(Some(vibration_source(entity)), None))
}

fn voiced(entity: &mut Entity, sound: u32, effects: &mut Vec<Effect>) {
    let Entity { data, behavior, random, body, .. } = entity;
    let voicing = mob_mut(behavior).voicing();
    effects.extend(sound_effect(data, random, body.position, sound, &voicing));
}

fn set_pose(entity: &mut Entity, level: &Level, pose: i32) {
    if entity.data.pose() == pose {
        return;
    }
    let old = entity.size();
    entity.data.set_pose(pose);
    refit(entity, level, old);
}

pub fn stand_up_instantly(entity: &mut Entity, level: &Level, effects: &mut Vec<Effect>) {
    set_pose(entity, level, STANDING_POSE);
    effects.push(action_event(entity));
    set_last_pose_tick(&mut entity.data, full_stand_tick(level.game_time()));
}

pub fn stand_up(entity: &mut Entity, level: &Level, effects: &mut Vec<Effect>) {
    let Some(breed) = breed(entity).filter(|_| last_pose_tick(&entity.data) < 0) else {
        return;
    };
    voiced(entity, breed.own_sound(STAND_SOUND), effects);
    set_pose(entity, level, STANDING_POSE);
    effects.push(action_event(entity));
    set_last_pose_tick(&mut entity.data, level.game_time());
}

fn can_change_pose(entity: &Entity, level: &Level) -> bool {
    let Some(mob) = state(entity) else {
        return false;
    };
    let target = dimensions(entity.type_size(), mob.baby(), last_pose_tick(&entity.data) >= 0);
    crate::physics::no_collision_in(level, entity.body.area(target), crate::physics::Fluids::Pass)
}

pub fn on_elastic_leash_pull(entity: &mut Entity, level: &Level, effects: &mut Vec<Effect>) {
    if breed(entity).is_none() {
        return;
    }
    let tick = last_pose_tick(&entity.data);
    let settled = !in_pose_transition(tick < 0, pose_time(tick, level.game_time()));
    if tick < 0 && settled && can_change_pose(entity, level) {
        stand_up(entity, level, effects);
    }
}

fn set_dashing(entity: &mut Entity, dashing: bool) {
    if entity.data.boolean(CAMEL_DASH) == dashing {
        return;
    }
    entity.data.set(CAMEL_DASH, EntityValue::Bool(dashing));
    let first_tick = entity.first_tick;
    if let Some(camel) = camel_mut(entity).filter(|camel| !first_tick && camel.dash_cooldown == 0) {
        camel.dash_cooldown = DASH_COOLDOWN_TICKS;
    }
}

pub fn handle_start_jump(entity: &mut Entity, amount: i32, game_time: i64) -> Vec<Effect> {
    let Some(breed) = breed(entity) else {
        return Vec::new();
    };
    if !is_saddled(entity) || amount <= 0 || refuses(last_pose_tick(&entity.data), game_time) {
        return Vec::new();
    }
    let mut effects = Vec::new();
    voiced(entity, breed.own_sound(DASH_SOUND), &mut effects);
    effects.push(action_event(entity));
    set_dashing(entity, true);
    effects
}

pub fn tick(entity: &mut Entity, level: &Level, effects: &mut Vec<Effect>) {
    let Some(breed) = breed(entity) else {
        return;
    };
    let cooldown = camel_mut(entity).map_or(0, |camel| camel.dash_cooldown);
    let settled = entity.body.on_ground || entity.in_water() || entity.in_lava() || entity.vehicle.is_some();
    if entity.data.boolean(CAMEL_DASH) && cooldown < DASH_MINIMUM_COOLDOWN && settled {
        set_dashing(entity, false);
    }
    let position = entity.body.position;
    let silent = entity.data.boolean(SILENT);
    let source = mob_mut(&mut entity.behavior).sound_source();
    if let Some(camel) = camel_mut(entity).filter(|camel| camel.dash_cooldown > 0) {
        camel.dash_cooldown -= 1;
        if camel.dash_cooldown == 0 && !silent {
            let ready = Footstep { sound: breed.own_sound(DASH_READY_SOUND).into(), volume: DASH_READY_VOLUME, pitch: DASH_READY_PITCH, position };
            effects.push(Effect::Sound(ready, source));
        }
    }
    let tick = last_pose_tick(&entity.data);
    if refuses(tick, level.game_time()) {
        let Entity { body, behavior, .. } = entity;
        let y_body_rot = mob_mut(behavior).living.y_body_rot;
        body.head = super::super::armadillo_view::clamped_head(body.head, y_body_rot, MAX_HEAD_Y_ROT as f32);
    }
    if tick < 0 && entity.in_water() {
        stand_up_instantly(entity, level, effects);
    }
}

pub fn hurt(entity: &mut Entity, level: &Level, effects: &mut Vec<Effect>) {
    if breed(entity).is_some() {
        stand_up_instantly(entity, level, effects);
    }
}

pub fn travel_input(entity: &mut Entity, game_time: i64, input: [f32; 3]) -> [f32; 3] {
    if !refuses_to_move(entity, game_time) || !entity.body.on_ground {
        return input;
    }
    entity.body.delta = [0.0, entity.body.delta[1], 0.0];
    [0.0, input[1], 0.0]
}

pub fn equip_sound(breed: Breed) -> u32 {
    breed.own_sound(SADDLE_SOUND)
}

pub fn step_sound(breed: Breed, state: calcite_data::BlockState, position: [f64; 3]) -> Footstep {
    let name = if state.is_in_tag(SAND_STEP_BLOCKS) { STEP_SAND_SOUND } else { STEP_SOUND };
    let volume = if breed == Breed::CamelHusk { HUSK_STEP_VOLUME } else { CAMEL_STEP_VOLUME };
    Footstep { sound: breed.own_sound(name).into(), volume, pitch: STEP_PITCH, position }
}

fn lerp(delta: f32, start: f32, end: f32) -> f32 {
    start + delta * (end - start)
}

fn body_anchor_y(front: bool, baby: bool, height: f32, scale: f32, (tick, game_time): (i64, i64)) -> f64 {
    let age_sit_y_offset = if baby { BABY_SIT_Y_OFFSET } else { ADULT_SIT_Y_OFFSET };
    let mut base = f64::from(height) - age_sit_y_offset;
    let difference = scale * SITTING_HEIGHT_DIFFERENCE;
    let drop = difference - scale * BOTTOM_LIFT;
    let bottom = difference - drop;
    let sitting = tick < 0;
    let time = pose_time(tick, game_time);
    let transition = in_pose_transition(sitting, time);
    if transition {
        let duration = if sitting { SITDOWN_DURATION_TICKS } else { STANDUP_DURATION_TICKS };
        let (half, flex_offset) = match (sitting, front) {
            (true, true) => (SIT_HALF_POINT, SIT_FRONT_FLEX),
            (true, false) => (SIT_HALF_POINT, SIT_BACK_FLEX),
            (false, true) => (STAND_FRONT_HALF_POINT, STAND_FRONT_FLEX),
            (false, false) => (STAND_BACK_HALF_POINT, STAND_BACK_FLEX),
        };
        let time = (time as f32).java_clamp(0.0, duration as f32);
        let first = time < half as f32;
        let part = if first { time / half as f32 } else { (time - half as f32) / (duration - half) as f32 };
        let flex = difference - flex_offset * drop;
        let moved = match (sitting, first) {
            (true, true) => lerp(part, difference, flex),
            (true, false) => lerp(part, flex, bottom),
            (false, true) => lerp(part, bottom - difference, bottom - flex),
            (false, false) => lerp(part, bottom - flex, 0.0),
        };
        base += f64::from(moved);
    }
    if sitting && !transition {
        base += f64::from(bottom);
    }
    base
}

pub fn rider_seat(carrier: &Entity, seat: &Seat, game_time: i64) -> Option<[f64; 3]> {
    breed(carrier)?;
    let mob = state(carrier)?;
    let baby = mob.baby();
    let scale = mob.living.attributes.scale() * if baby { BABY_SCALE } else { 1.0 };
    let driver = seat.index == 0;
    let height = if carrier.removed {
        REMOVED_SEAT_HEIGHT
    } else {
        body_anchor_y(driver, baby, carrier.size().height, scale, (last_pose_tick(&carrier.data), game_time)) as f32
    };
    let mut offset = DRIVER_OFFSET;
    if carrier.passengers.len() > 1 {
        if !driver {
            offset = BACK_SEAT_OFFSET;
        }
        if seat.animal {
            offset += ANIMAL_OFFSET;
        }
    }
    Some(crate::game::entities::turned([0.0, f64::from(height), f64::from(offset * scale)], carrier.body.rotation[0]))
}
