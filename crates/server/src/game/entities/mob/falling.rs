use calcite_data::attribute_ids::{FALL_DAMAGE_MULTIPLIER, SAFE_FALL_DISTANCE};
use calcite_data::GameEvent;

use super::hurt::{FALL_DAMAGE_IMMUNE, Place, hurt, in_entity_tag};
use super::voice::sound_id;
use super::{mob_mut, state};
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::entities::game_event_on;
use crate::game::fall_rules::{BIG_FALL_DAMAGE, HIT_GROUND, Impact, block_fall_sound, block_fall_sound_pos, fall_damage, fall_on, fall_particles, hit_ground_state};
use crate::game::play::body::{Footstep, Landing};
use crate::game::play::DamageSource;

const SMALL_FALL: &str = "minecraft:entity.generic.small_fall";
const BIG_FALL: &str = "minecraft:entity.generic.big_fall";
const HOSTILE_SMALL_FALL: &str = "minecraft:entity.hostile.small_fall";
const HOSTILE_BIG_FALL: &str = "minecraft:entity.hostile.big_fall";
const FALL_VOLUME: f32 = 1.0;
const FALL_PITCH: f32 = 1.0;
const SMASH_LIFT: f32 = 0.01;
const IMPULSE_GRACE: i32 = 40;

pub struct RiderFall {
    pub rider: i32,
    pub impact: Impact,
}

pub fn land(entity: &mut Entity, landing: &Landing, place: &Place, effects: &mut Vec<Effect>) {
    let later = entity.body.swap_last_climbable(landing.climbed);
    fall_on_landing(entity, landing, place, effects);
    entity.body.swap_last_climbable(later);
}

fn fall_on_landing(entity: &mut Entity, landing: &Landing, place: &Place, effects: &mut Vec<Effect>) {
    let block = place.world.block_state(place.level, landing.pos);
    let safe = mob_mut(&mut entity.behavior).living.attributes.value(SAFE_FALL_DISTANCE);
    if landing.distance > 0.0 {
        effects.push(Effect::ChangedBlock);
        if let Some(particles) = fall_particles(landing.distance, safe, block, landing.pos, entity.body.position) {
            effects.push(Effect::Nearby(particles.packet, particles.position));
        }
        entity.body.fall_distance = landing.distance;
        let fall = fall_on(block, landing.distance, false);
        super::fall_on::fall_on_block(entity, fall, landing.pos, place, effects);
        let affected = hit_ground_state(place.world, place.level, entity.body.support(), block);
        effects.push(game_event_on(entity, GameEvent::named(HIT_GROUND), entity.body.position, Some(affected)));
    }
    entity.body.reset_fall();
}

pub fn smash_lift(entity: &mut Entity, position: [f64; 3]) {
    entity.body.delta[1] = f64::from(SMASH_LIFT);
    let living = &mut mob_mut(&mut entity.behavior).living;
    let impact = living.impulse_impact.filter(|impact| impact[1] <= position[1]).unwrap_or(position);
    living.impulse_grace_time = living.impulse_grace_time.max(IMPULSE_GRACE);
    living.impulse_impact = Some(impact);
}

fn distance_past_impulse(entity: &mut Entity, distance: f64) -> f64 {
    let y = entity.body.position[1];
    let living = &mut mob_mut(&mut entity.behavior).living;
    let Some(impact) = living.impulse_impact else {
        return distance;
    };
    let effective = distance.min(impact[1] - y);
    if effective <= 0.0 || living.impulse_grace_time == 0 {
        living.reset_impulse();
    }
    effective
}

pub fn cause_fall_damage(entity: &mut Entity, fallen: &Impact, place: &Place, effects: &mut Vec<Effect>) -> bool {
    if super::equine::equine(entity).is_some() {
        return super::equine::cause_fall_damage(entity, fallen, place, effects);
    }
    if super::hostile::is_breeze(entity) && super::hostile::breeze_lands_loudly(fallen.distance) && !entity.data.boolean(SILENT) {
        let source = state(entity).expect("only mobs fall as mobs").sound_source();
        let step = Footstep { sound: sound_id(super::hostile::BREEZE_LAND_SOUND).into(), volume: FALL_VOLUME, pitch: FALL_PITCH, position: entity.body.position };
        effects.push(Effect::Sound(step, source));
    }
    let impact = &Impact { distance: distance_past_impulse(entity, fallen.distance), ..*fallen };
    if in_entity_tag(entity.kind, FALL_DAMAGE_IMMUNE) {
        return false;
    }
    for rider in entity.passengers.clone() {
        effects.push(Effect::RiderFall(Box::new(RiderFall { rider, impact: *impact })));
    }
    let mob = mob_mut(&mut entity.behavior);
    let attributes = &mob.living.attributes;
    let reduction = match mob.kind {
        super::MobKind::Goat(_) => super::goat::FALL_DAMAGE_REDUCTION,
        super::MobKind::Frog(_) => super::frog::FALL_DAMAGE_REDUCTION,
        _ => 0,
    };
    let damage = fall_damage(impact.distance, impact.modifier, attributes.value(SAFE_FALL_DISTANCE), attributes.value(FALL_DAMAGE_MULTIPLIER)) - reduction;
    if damage > 0 {
        mob_mut(&mut entity.behavior).living.reset_impulse();
        play_fall_sounds(entity, damage, place, effects);
        hurt(entity, &DamageSource::of(impact.source), damage as f32, place, effects);
    }
    super::hostile::fell(entity, fallen.distance);
    damage > 0
}

fn play_fall_sounds(entity: &Entity, damage: i32, place: &Place, effects: &mut Vec<Effect>) {
    if entity.data.boolean(SILENT) {
        return;
    }
    let source = state(entity).expect("only mobs fall as mobs").sound_source();
    let position = entity.body.position;
    let voice = fall_voice_of(entity, damage > BIG_FALL_DAMAGE);
    effects.push(Effect::Sound(Footstep { sound: sound_id(voice).into(), volume: FALL_VOLUME, pitch: FALL_PITCH, position }, source));
    play_block_fall_sound(entity, place, effects);
}

pub fn play_block_fall_sound(entity: &Entity, place: &Place, effects: &mut Vec<Effect>) {
    if entity.data.boolean(SILENT) {
        return;
    }
    let source = state(entity).expect("only mobs fall as mobs").sound_source();
    let position = entity.body.position;
    let below = block_fall_sound_pos(position);
    if let Some(sound) = block_fall_sound(place.world.block_state(place.level, below)) {
        effects.push(Effect::Sound(Footstep { sound: sound.event, volume: sound.volume, pitch: sound.pitch, position }, source));
    }
}

pub fn fall_damage_of(entity: &mut Entity, impact: &Impact) -> i32 {
    let attributes = &mob_mut(&mut entity.behavior).living.attributes;
    fall_damage(impact.distance, impact.modifier, attributes.value(SAFE_FALL_DISTANCE), attributes.value(FALL_DAMAGE_MULTIPLIER))
}

pub fn fall_voice_of(entity: &Entity, big: bool) -> &'static str {
    let mob = state(entity).expect("only mobs fall as mobs");
    match mob.kind {
        super::MobKind::ArmorStand(_) => super::armor_stand::FALL_SOUND,
        _ => fall_voice(mob.kind.monster(), big),
    }
}

fn fall_voice(monster: bool, big: bool) -> &'static str {
    match (monster, big) {
        (true, true) => HOSTILE_BIG_FALL,
        (true, false) => HOSTILE_SMALL_FALL,
        (false, true) => BIG_FALL,
        (false, false) => SMALL_FALL,
    }
}
