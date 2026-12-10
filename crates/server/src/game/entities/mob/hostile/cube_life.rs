use calcite_data::attribute_ids::ATTACK_DAMAGE;
use calcite_random::RandomSource;

use super::super::ageable::baby_start_age;
use super::super::living::{no_ai, set_health};
use super::super::spawn::{Circumstances, finalize_mob};
use super::super::{MobKind, MobState};
use super::Hostile;
use super::cube::{ATTACK_SOUND, Cube, SIZE};
use super::super::voice::sound_id;
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::body::{Footstep, Physique, Place};

const Y: usize = 1;
const SPLASH_CHANCE: i32 = 20;
const SEAT_SINK_PER_SIZE: f64 = 0.015625;
const BABY_SCALE: f32 = 0.5;
const ATTACK_VOLUME: f32 = 1.0;
const LANDING_DRAWS_PER_WIDTH: f32 = 16.0;
const PITCH_SPREAD: f32 = 0.2;
const SQUISH_PITCH_DIVISOR: f32 = 0.8;
const SPLIT_LIFT: f64 = 0.5;
const FULL_TURN: f32 = 360.0;
const SPLIT_COUNT_MIN: i32 = 2;
const SPLIT_COUNT_SPREAD: i32 = 3;
const SULFUR_SPLIT_COUNT: i32 = 2;
const SULFUR_BABY_SIZE: i32 = 1;
const SULFUR_ADULT_SIZE: i32 = 2;

pub fn cube_of(mob: &MobState) -> Option<&Cube> {
    match &mob.kind {
        MobKind::Hostile(Hostile::Cube(cube)) => Some(cube),
        _ => None,
    }
}

fn cube(entity: &Entity) -> Option<&Cube> {
    super::super::state(entity).and_then(cube_of)
}

pub fn cube_size(mob: &MobState) -> Option<i32> {
    cube_of(mob).map(Cube::size)
}

pub fn is_cube(entity: &Entity) -> bool {
    cube(entity).is_some()
}

pub fn set_size(entity: &mut Entity, size: i32, update_health: bool, effects: &mut Vec<Effect>) {
    let in_water = entity.in_water();
    let Entity { data, behavior, body, random, kind, .. } = entity;
    let Behavior::Mob(mob) = behavior else {
        return;
    };
    let MobKind::Hostile(Hostile::Cube(cube)) = &mut mob.kind else {
        return;
    };
    let changed = cube.set_size(size, data, &mut mob.living.attributes);
    let mut splash = false;
    if changed {
        body.rotation[0] = body.head;
        mob.living.y_body_rot = body.head;
        splash = in_water && random.next_int_bounded(SPLASH_CHANCE) == 0;
    }
    if update_health {
        let max = mob.living.max_health();
        set_health(data, &mob.living, max);
    }
    if let Some(sulfur) = cube.sulfur_mut()
        && update_health
        && size == 1
        && sulfur.ageable.age >= 0
    {
        sulfur.ageable.set_age(data, baby_start_age(*kind));
    }
    if splash {
        entity.water_splash(effects);
    }
}

pub fn seat(entity: &Entity) -> Option<[f64; 3]> {
    let mob = super::super::state(entity)?;
    let age_scale = if mob.baby() { BABY_SCALE } else { 1.0 };
    let sink = SEAT_SINK_PER_SIZE * f64::from(cube_size(mob)?) * f64::from(mob.scale() * age_scale);
    Some([0.0, f64::from(entity.size().height) - sink, 0.0])
}

pub fn before_merge(entity: &Entity) -> Option<(i32, bool)> {
    let mob = super::super::state(entity)?;
    Some((cube_size(mob)?, mob.baby()))
}

pub fn after_merge(entity: &mut Entity, (size, was_baby): (i32, bool), effects: &mut Vec<Effect>) {
    if cube(entity).is_some_and(|cube| cube.size() != size) && entity.in_water() && entity.random.next_int_bounded(SPLASH_CHANCE) == 0 {
        entity.water_splash(effects);
    }
    super::sulfur_life::follow_age(entity, was_baby, effects);
}

pub fn finalize_cube(entity: &mut Entity, spawn: &Circumstances, random: &mut impl RandomSource) -> bool {
    if !is_cube(entity) || super::is_sulfur_cube(entity) {
        return false;
    }
    finalize_mob(entity, random);
    let size = Cube::spawn_size(random, spawn.hazard.special());
    let mut effects = Vec::new();
    set_size(entity, size, true, &mut effects);
    true
}

pub fn size_sulfur_spawn(entity: &mut Entity) {
    let Some(baby) = super::super::state(entity).filter(|_| super::is_sulfur_cube(entity)).map(MobState::baby) else {
        return;
    };
    let size = if baby { SULFUR_BABY_SIZE } else { SULFUR_ADULT_SIZE };
    let mut effects = Vec::new();
    set_size(entity, size, true, &mut effects);
}

pub fn land(entity: &mut Entity, effects: &mut Vec<Effect>) {
    let on_ground = entity.body.on_ground;
    let width = entity.size().width;
    let silent = entity.data.boolean(SILENT);
    let position = entity.body.position;
    let swallowed = super::sulfur_swallowed(entity);
    let Entity { behavior, random, .. } = entity;
    let Behavior::Mob(mob) = behavior else {
        return;
    };
    let source = mob.sound_source();
    let MobKind::Hostile(Hostile::Cube(cube)) = &mut mob.kind else {
        return;
    };
    if on_ground && !cube.was_on_ground {
        let span = width * 2.0;
        let mut drawn = 0;
        while (drawn as f32) < span * LANDING_DRAWS_PER_WIDTH {
            random.next_float();
            random.next_float();
            drawn += 1;
        }
        let pitch = ((random.next_float() - random.next_float()) * PITCH_SPREAD + 1.0) / SQUISH_PITCH_DIVISOR;
        if !silent {
            let step = Footstep { sound: cube.squish_sound(swallowed).into(), volume: cube.sound_volume(), pitch, position };
            effects.push(Effect::Sound(step, source));
        }
    }
    cube.was_on_ground = on_ground;
}

pub fn jump_from_ground(entity: &mut Entity, place: &Place, physique: &Physique) -> bool {
    let Some(cube) = cube(entity) else {
        return false;
    };
    let power = cube.ground_jump(entity.body.jump_power(place, physique, 1.0));
    entity.body.delta[Y] = f64::from(power);
    entity.body.needs_sync = true;
    true
}

pub fn jump_in_lava(entity: &mut Entity) -> bool {
    let Some(power) = cube(entity).and_then(Cube::lava_jump) else {
        return false;
    };
    entity.body.delta[Y] = f64::from(power);
    entity.body.needs_sync = true;
    true
}

pub fn deals_damage(entity: &Entity) -> bool {
    cube(entity).is_some_and(|cube| cube.deals_damage(!no_ai(&entity.data)))
}

pub fn attack_sound(entity: &mut Entity) -> Option<Effect> {
    let silent = entity.data.boolean(SILENT);
    let position = entity.body.position;
    let source = super::super::state(entity)?.sound_source();
    is_cube(entity).then_some(())?;
    let pitch = (entity.random.next_float() - entity.random.next_float()) * PITCH_SPREAD + 1.0;
    let step = Footstep { sound: sound_id(ATTACK_SOUND).into(), volume: ATTACK_VOLUME, pitch, position };
    (!silent).then_some(Effect::Sound(step, source))
}

pub fn attack_damage(entity: &Entity) -> Option<f32> {
    let mob = super::super::state(entity)?;
    Some(cube_of(mob)?.attack_damage(mob.living.attributes.value(ATTACK_DAMAGE)))
}

pub struct Split {
    pub half: i32,
    pub offsets: Vec<[f64; 2]>,
}

pub fn split(entity: &mut Entity) -> Option<Split> {
    if !is_cube(entity) || !super::super::hurt::dead_or_dying(entity) {
        return None;
    }
    let size = entity.data.int(SIZE);
    if size <= 1 {
        return None;
    }
    let offset = entity.size().width / 2.0;
    let count = match super::sulfur_life::sulfur(entity) {
        Some(sulfur) if sulfur.primed() => 0,
        Some(_) => SULFUR_SPLIT_COUNT,
        None => SPLIT_COUNT_MIN + entity.random.next_int_bounded(SPLIT_COUNT_SPREAD),
    };
    let offsets = (0..count)
        .map(|index| {
            let xd = ((index % 2) as f32 - 0.5) * offset;
            let zd = ((index / 2) as f32 - 0.5) * offset;
            [f64::from(xd), f64::from(zd)]
        })
        .collect();
    Some(Split { half: size / 2, offsets })
}

pub fn place_split(parent: &mut Entity, child: &mut Entity, half: i32, [xd, zd]: [f64; 2], effects: &mut Vec<Effect>) {
    set_size(child, half, true, effects);
    let [x, y, z] = parent.body.position;
    let yaw = parent.random.next_float() * FULL_TURN;
    child.body.rotation = [yaw, 0.0];
    child.snap_to([x + xd, y + SPLIT_LIFT, z + zd]);
    super::sulfur_life::make_baby(child);
}
