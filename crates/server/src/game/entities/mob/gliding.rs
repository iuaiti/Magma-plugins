use calcite_data::damage_type_ids::FLY_INTO_WALL;
use calcite_data::effect_ids::LEVITATION;
use calcite_items::EquipmentSlot;
use calcite_random::RandomSource;

use super::falling::fall_voice_of;
use super::hurt::{Place, hurt};
use super::voice::sound_id;
use super::{mob_mut, state};
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::Entity;
use crate::game::entities::game_event;
use crate::game::entities::tick::Effect;
use crate::game::fall_rules::BIG_FALL_DAMAGE;
use crate::game::play::body::Footstep;
use crate::game::play::{DamageSource, can_glide_using};

const FALL_FLYING_FLAG: u8 = 7;
const WEAR_INTERVAL: i32 = 10;
const WEAR_EVERY: i32 = 2;
const ELYTRA_GLIDE: &str = "minecraft:elytra_glide";
const WALL_VOLUME: f32 = 1.0;
const WALL_PITCH: f32 = 1.0;

pub fn gliding(data: &SynchedData) -> bool {
    data.flag(FALL_FLYING_FLAG)
}

pub fn fall_flying(entity: &Entity) -> bool {
    state(entity).is_some() && gliding(&entity.data)
}

pub fn set_gliding(data: &mut SynchedData, gliding: bool) {
    data.set_flag(FALL_FLYING_FLAG, gliding);
}

fn gliders(entity: &Entity) -> Vec<EquipmentSlot> {
    let mob = state(entity).expect("only mobs glide as mobs");
    EquipmentSlot::VALUES.into_iter().filter(|&slot| mob.equipment.get(slot).is_some_and(|stack| can_glide_using(stack, slot))).collect()
}

fn can_glide(entity: &Entity) -> bool {
    let levitating = state(entity).is_some_and(|mob| mob.living.effects.has(LEVITATION));
    !entity.body.on_ground && entity.vehicle.is_none() && !levitating && !gliders(entity).is_empty()
}

pub fn update_fall_flying(entity: &mut Entity, place: &Place, effects: &mut Vec<Effect>) {
    if !gliding(&entity.data) {
        return;
    }
    entity.body.cap_gliding_fall();
    if !can_glide(entity) {
        set_gliding(&mut entity.data, false);
        return;
    }
    let ticks = mob_mut(&mut entity.behavior).living.fall_fly_ticks + 1;
    if ticks % WEAR_INTERVAL != 0 {
        return;
    }
    if (ticks / WEAR_INTERVAL) % WEAR_EVERY == 0 {
        let gliders = gliders(entity);
        let slot = gliders[entity.random.next_int_bounded(gliders.len() as i32) as usize];
        let level = &place.world.levels[place.level];
        level.random.draw_shared(|random| super::wear::hurt_and_break(entity, (slot, 1), (level, random), effects));
    }
    effects.push(game_event(entity, ELYTRA_GLIDE));
}

pub fn hit_wall(entity: &mut Entity, place: &Place, effects: &mut Vec<Effect>) {
    let Some(damage) = entity.body.take_wall_impact() else {
        return;
    };
    if !entity.data.boolean(SILENT) {
        let voice = fall_voice_of(entity, damage as i32 > BIG_FALL_DAMAGE);
        let source = state(entity).expect("only mobs glide as mobs").sound_source();
        effects.push(Effect::Sound(Footstep { sound: sound_id(voice).into(), volume: WALL_VOLUME, pitch: WALL_PITCH, position: entity.body.position }, source));
    }
    hurt(entity, &DamageSource::of(FLY_INTO_WALL.get()), damage, place, effects);
}

pub fn count_fall_flying(entity: &mut Entity) {
    let gliding = gliding(&entity.data);
    let living = &mut mob_mut(&mut entity.behavior).living;
    living.fall_fly_ticks = if gliding { living.fall_fly_ticks + 1 } else { 0 };
}
