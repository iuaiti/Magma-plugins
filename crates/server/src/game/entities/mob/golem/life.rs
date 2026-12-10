use calcite_data::damage_type_ids::{DROWN, ON_FIRE};
use calcite_data::game_rule_ids::MOB_GRIEFING;
use calcite_data::{Block, entity_is, entity_types, env_ids};
use calcite_random::RandomSource;

use super::super::fauna::{Temperament, update_persistent_anger};
use super::super::hurt::{Place, hurt};
use super::super::living::health;
use super::super::voice::sound_id;
use super::super::{MobKind, mob_mut, state};
use super::iron::crackiness;
use super::Golem;
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::pushing::Pushee;
use crate::game::entities::tick::Effect;
use crate::game::play::DamageSource;
use crate::game::play::body::{Footstep, Place as BodyPlace};
use crate::world::interaction::can_survive;

const SPRINT_MOTION_SQR: f32 = 2.500_000_3E-7;
const SPRINT_ONE_IN: i32 = 5;
const SNOW: &str = "minecraft:snow";
const TRAIL_OFFSET: f32 = 0.25;
const MELT_DAMAGE: f32 = 1.0;
const WATER_DAMAGE: f32 = 1.0;
const DAMAGE_SOUND: &str = "minecraft:entity.iron_golem.damage";
const ENEMY: &str = "Enemy";
const CREEPER: &str = "minecraft:creeper";
const PUSH_TARGET_ONE_IN: i32 = 20;

fn golem(entity: &Entity) -> Option<&Golem> {
    match &state(entity)?.kind {
        MobKind::Golem(golem) => Some(golem),
        _ => None,
    }
}

pub fn sprint_particle(entity: &mut Entity, place: &BodyPlace) {
    if !matches!(golem(entity), Some(Golem::Iron(_))) {
        return;
    }
    let [x, _, z] = entity.body.delta;
    if x * x + z * z <= f64::from(SPRINT_MOTION_SQR) || entity.random.next_int_bounded(SPRINT_ONE_IN) != 0 {
        return;
    }
    super::super::block_particles::particle_draws(entity, place);
}


pub fn hurt_by_water(entity: &mut Entity, place: &Place, effects: &mut Vec<Effect>) {
    if !super::super::sensitive_to_water(entity) {
        return;
    }
    if entity.in_water() || entity.in_rain(&place.world.levels[place.level]) {
        hurt(entity, &DamageSource::of(DROWN.get()), WATER_DAMAGE, place, effects);
    }
}

pub fn crack_sound(entity: &Entity, before: Option<usize>) -> Option<Effect> {
    let before = before?;
    let mob = state(entity)?;
    if crackiness_of(entity)? == before || entity.data.boolean(SILENT) {
        return None;
    }
    let step = Footstep { sound: sound_id(DAMAGE_SOUND).into(), volume: 1.0, pitch: 1.0, position: entity.body.position };
    Some(Effect::Sound(step, mob.sound_source()))
}

pub fn crackiness_of(entity: &Entity) -> Option<usize> {
    let mob = state(entity)?;
    matches!(mob.kind, MobKind::Golem(Golem::Iron(_))).then(|| crackiness(health(&entity.data) / mob.living.max_health()))
}

pub fn ai_step(entity: &mut Entity, around: &Temperament, place: &Place, effects: &mut Vec<Effect>) {
    match golem(entity) {
        Some(Golem::Iron(_)) => {
            if let MobKind::Golem(Golem::Iron(iron)) = &mut mob_mut(&mut entity.behavior).kind {
                iron.ticks.count_down();
            }
            update_persistent_anger(entity, around);
        }
        Some(Golem::Snow) => snow_ai_step(entity, place, effects),
        Some(Golem::Shulker(_) | Golem::Copper(_)) | None => {}
    }
}

fn snow_ai_step(entity: &mut Entity, place: &Place, effects: &mut Vec<Effect>) {
    let level = &place.world.levels[place.level];
    if level.attribute_flag(env_ids::SNOW_GOLEM_MELTS, entity.body.position) {
        hurt(entity, &DamageSource::of(ON_FIRE.get()), MELT_DAMAGE, place, effects);
    }
    if !place.world.rules.boolean(MOB_GRIEFING) {
        return;
    }
    let snow = Block::from_name(SNOW).expect("vanilla has snow").default_state();
    let [x, y, z] = entity.body.position;
    let mut placed: Vec<[i32; 3]> = Vec::new();
    for i in 0..4 {
        let dx = f64::from((i % 2 * 2 - 1) as f32 * TRAIL_OFFSET);
        let dz = f64::from((i / 2 % 2 * 2 - 1) as f32 * TRAIL_OFFSET);
        let block = [(x + dx).floor() as i32, y.floor() as i32, (z + dz).floor() as i32];
        let free = level.block(block).is_air() && !placed.contains(&block);
        if free && can_survive(level, snow, block).unwrap_or(false) {
            placed.push(block);
            effects.push(Effect::PlaceBlock(block, snow));
        }
    }
}

pub fn holds_breath(entity: &Entity) -> bool {
    matches!(golem(entity), Some(Golem::Iron(_)))
}

pub fn target_pushed(entity: &mut Entity, pushed: &[Pushee]) {
    if !holds_breath(entity) {
        return;
    }
    for other in pushed {
        let enemy = entity_is(other.kind, ENEMY) && entity_types()[other.kind].name != CREEPER;
        if enemy && entity.random.next_int_bounded(PUSH_TARGET_ONE_IN) == 0 {
            mob_mut(&mut entity.behavior).target = Some(other.id);
        }
    }
}
