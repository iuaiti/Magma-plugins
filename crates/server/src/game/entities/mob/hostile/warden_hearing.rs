use calcite_ai::brain::keys::{RECENT_PROJECTILE, TOUCH_COOLDOWN, VIBRATION_COOLDOWN};
use calcite_ai::brain::mobs::warden::set_dig_cooldown;
use calcite_ai::brain::MemoryKind;

use super::super::despawn::requires_custom_persistence;
use super::super::hearing::{Offer, offer, tick_listener};
use super::super::hurt::dead_or_dying;
use super::super::living::no_ai;
use super::super::{mob_mut, state};
use super::warden::{hidden, is_warden};
use super::warden_wrath::{Surroundings, voiced_sound, wrath_of};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::world::game_events::{Posted, VibrationInfo, containing};

const WARDEN_CAN_LISTEN: &str = "minecraft:warden_can_listen";
const TENDRIL_CLICKS: &str = "minecraft:entity.warden.tendril_clicks";
const TENDRIL_VOLUME: f32 = 5.0;
const LISTENING_VOLUME: f32 = 10.0;
const TENDRIL_EVENT: u8 = 61;
const VIBRATION_COOLDOWN_TICKS: i64 = 40;
const RECENT_PROJECTILE_TICKS: i64 = 100;
const TOUCH_COOLDOWN_TICKS: i64 = 20;
const PROJECTILE_ANGER: i32 = 10;
const PROJECTILE_ANGER_DISTANCE: f64 = 30.0;

fn closer_than(from: [f64; 3], to: [f64; 3], distance: f64) -> bool {
    (0..3).map(|axis| (from[axis] - to[axis]).powi(2)).sum::<f64>() < distance * distance
}

fn remembers(entity: &Entity, kind: MemoryKind) -> bool {
    state(entity).and_then(|mob| mob.thinker.as_deref()).is_some_and(|thinker| thinker.mind.memories.has(kind))
}

fn listen(entity: &mut Entity, sound: Option<&'static str>, effects: &mut Vec<Effect>) {
    let Some(sound) = sound else {
        return;
    };
    let position = entity.body.position;
    let Entity { data, random, .. } = entity;
    effects.extend(voiced_sound(data, random, position, sound, LISTENING_VOLUME));
}

fn can_receive(entity: &Entity, around: &Surroundings, origin: [i32; 3], posted: &Posted) -> bool {
    let quiet = !no_ai(&entity.data) && !dead_or_dying(entity) && !remembers(entity, MemoryKind::VibrationCooldown) && !hidden(entity);
    if !quiet || !around.within_border(origin) {
        return false;
    }
    let source = posted.context.source.and_then(|source| around.by_uuid(source.uuid));
    source.is_none_or(|id| !around.living(id) || around.can_target(id))
}

pub fn hear(entity: &mut Entity, around: &Surroundings, posted: &Posted) -> Option<u128> {
    if !is_warden(entity) {
        return None;
    }
    let origin = containing(posted.position);
    let level = &around.world.levels[around.level];
    let listened = Offer { posted, listenable: WARDEN_CAN_LISTEN, avoidable: true };
    offer(entity, level, &listened, |entity| can_receive(entity, around, origin, posted))
}

pub fn tick_start(entity: &mut Entity, around: Surroundings, effects: &mut Vec<Effect>) {
    if !is_warden(entity) {
        return;
    }
    if let Some(vibration) = tick_listener(entity, &around.world.levels[around.level], effects) {
        receive(entity, around, &vibration, effects);
    }
    let persistent = mob_mut(&mut entity.behavior).persistence_required || requires_custom_persistence(entity);
    if persistent && let Some(thinker) = mob_mut(&mut entity.behavior).thinker.as_deref_mut() {
        set_dig_cooldown(&mut thinker.mind.memories);
    }
}

fn receive(entity: &mut Entity, around: Surroundings, vibration: &VibrationInfo, effects: &mut Vec<Effect>) {
    if dead_or_dying(entity) {
        return;
    }
    if let Some(thinker) = mob_mut(&mut entity.behavior).thinker.as_deref_mut() {
        thinker.mind.memories.set_with_expiry(VIBRATION_COOLDOWN, (), VIBRATION_COOLDOWN_TICKS);
    }
    effects.push(Effect::EventOf(entity.id, TENDRIL_EVENT));
    let position = entity.body.position;
    {
        let Entity { data, random, .. } = &mut *entity;
        effects.extend(voiced_sound(data, random, position, TENDRIL_CLICKS, TENDRIL_VOLUME));
    }
    let mut responsible = vibration.source.and_then(|source| around.by_uuid(source.uuid));
    let owner = vibration.source.and_then(|source| source.projectile_owner).and_then(|uuid| around.by_uuid(uuid));
    let owner_position = owner.and_then(|id| around.position(id));
    let owner_targetable = owner.is_some_and(|id| around.can_target(id));
    let recent_projectile = remembers(entity, MemoryKind::RecentProjectile);
    let mut suspicious = vibration.origin();
    let mut sound = None;
    let Some(mut wrath) = wrath_of(entity, around) else {
        return;
    };
    match owner {
        Some(owner) => {
            if owner_position.is_some_and(|at| closer_than(position, at, PROJECTILE_ANGER_DISTANCE)) {
                if recent_projectile {
                    if owner_targetable && let Some(at) = owner_position {
                        suspicious = at.map(|axis| axis.floor() as i32);
                    }
                    sound = wrath.increase_default_anger_at(Some(owner));
                } else {
                    sound = wrath.increase_anger_at(Some(owner), PROJECTILE_ANGER, true);
                }
            }
            wrath.memories.set_with_expiry(RECENT_PROJECTILE, (), RECENT_PROJECTILE_TICKS);
        }
        None => {
            if let Some(damager) = vibration.source.and_then(|source| source.last_damager).and_then(|uuid| around.by_uuid(uuid)) {
                responsible = Some(damager);
            }
            sound = wrath.increase_default_anger_at(responsible);
        }
    }
    if !wrath.anger_level().angry() {
        let active = wrath.active_entity();
        if owner.is_some() || active.is_none() || active == responsible {
            wrath.disturb(suspicious);
        }
    }
    listen(entity, sound, effects);
}

pub fn touched(entity: &mut Entity, around: &Surroundings, pushed: &[i32], effects: &mut Vec<Effect>) {
    if !is_warden(entity) || no_ai(&entity.data) {
        return;
    }
    for &other in pushed {
        if remembers(entity, MemoryKind::TouchCooldown) {
            continue;
        }
        let block = around.position(other).map(|at| at.map(|axis| axis.floor() as i32));
        let Some(mut wrath) = wrath_of(entity, *around) else {
            return;
        };
        wrath.memories.set_with_expiry(TOUCH_COOLDOWN, (), TOUCH_COOLDOWN_TICKS);
        let sound = wrath.increase_default_anger_at(Some(other));
        if let Some(block) = block {
            wrath.disturb(block);
        }
        listen(entity, sound, effects);
    }
}
