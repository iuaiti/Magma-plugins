use calcite_data::damage_tags::{
    ALWAYS_KILLS_ARMOR_STANDS, BURNS_ARMOR_STANDS, BYPASSES_INVULNERABILITY, CAN_BREAK_ARMOR_STAND, IGNITES_ARMOR_STANDS, IS_EXPLOSION,
};
use calcite_data::game_rule_ids::{MOB_DROPS, MOB_GRIEFING};
use calcite_data::Block;
use calcite_items::EquipmentSlot;
use calcite_protocol::play::{self, BlockParticles};

use super::super::death::{DeathLoot, death_event};
use super::super::hurt::{Place, invulnerable_to};
use super::super::living::{health, set_health};
use super::super::{MobKind, MobState, loot_facts, mob_mut};
use super::{ARMOR_STAND, ArmorStand, BREAK_SOUND};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::entities::{ENTITY_DAMAGE, attributed_event};
use crate::game::play::DamageSource;
use crate::game::play::body::Footstep;
use crate::world::game_events::Context;

const HIT_EVENT: u8 = 32;
const WOBBLE_TICKS: i64 = 5;
const IGNITE_TICKS: i32 = 100;
const IGNITED_DAMAGE: f32 = 0.15;
const BURN_DAMAGE: f32 = 4.0;
const BROKEN_HEALTH: f32 = 0.5;
const BLOCK_PARTICLE: &str = "minecraft:block";
const PARTICLE_BLOCK: &str = "minecraft:oak_planks";
const PARTICLE_HEIGHT: f64 = 0.666_666_666_666_666_6;
const PARTICLE_COUNT: i32 = 10;
const PARTICLE_SPEED: f32 = 0.05;
const NEUTRAL: i32 = 6;
const PREVENT_EQUIPMENT_DROP: &str = "minecraft:prevent_equipment_drop";

fn stand(entity: &Entity) -> &ArmorStand {
    match &super::super::state(entity).expect("only mobs are armor stands").kind {
        MobKind::ArmorStand(stand) => stand,
        _ => unreachable!("only armor stands are hurt as armor stands"),
    }
}

fn stand_mut(entity: &mut Entity) -> &mut ArmorStand {
    match &mut mob_mut(&mut entity.behavior).kind {
        MobKind::ArmorStand(stand) => stand,
        _ => unreachable!("only armor stands are hurt as armor stands"),
    }
}

pub fn hurt(entity: &mut Entity, source: &DamageSource, place: &Place, effects: &mut Vec<Effect>) -> bool {
    if entity.removed {
        return false;
    }
    let griefing = place.world.rules.boolean(MOB_GRIEFING);
    if !griefing && source.causing.as_ref().is_some_and(|causing| causing.mob) {
        return false;
    }
    if source.is(BYPASSES_INVULNERABILITY) {
        kill(entity, source, place, effects);
        return false;
    }
    if invulnerable_to(entity, source, place) || stand(entity).invisible() || stand(entity).marker() {
        return false;
    }
    if source.is(IS_EXPLOSION) {
        broken_by_anything(entity, place, source, effects);
        kill(entity, source, place, effects);
        return false;
    }
    if source.is(IGNITES_ARMOR_STANDS) {
        if entity.on_fire() {
            cause_damage(entity, source, IGNITED_DAMAGE, place, effects);
        } else {
            super::super::ignite(entity, IGNITE_TICKS);
        }
        return false;
    }
    if source.is(BURNS_ARMOR_STANDS) && health(&entity.data) > BROKEN_HEALTH {
        cause_damage(entity, source, BURN_DAMAGE, place, effects);
        return false;
    }
    break_apart(entity, source, place, effects)
}

fn break_apart(entity: &mut Entity, source: &DamageSource, place: &Place, effects: &mut Vec<Effect>) -> bool {
    let always_kills = source.is(ALWAYS_KILLS_ARMOR_STANDS);
    if !source.is(CAN_BREAK_ARMOR_STAND) && !always_kills {
        return false;
    }
    if source.causing.as_ref().is_some_and(|causing| causing.player && !causing.may_build) {
        return false;
    }
    if source.is_creative_player() {
        effects.push(broken_sound(entity));
        effects.push(breaking_particles(entity));
        kill(entity, source, place, effects);
        return true;
    }
    let time = place.world.levels[place.level].game_time();
    if time - stand(entity).last_hit > WOBBLE_TICKS && !always_kills {
        effects.push(Effect::ToTrackers(play::entity_event(entity.id, HIT_EVENT)));
        effects.push(attributed_event(entity, ENTITY_DAMAGE, source));
        stand_mut(entity).last_hit = time;
    } else {
        effects.push(Effect::Pop(entity.body.block_position(), entity.named_item(ARMOR_STAND)));
        broken_by_anything(entity, place, source, effects);
        effects.push(breaking_particles(entity));
        kill(entity, source, place, effects);
    }
    true
}

fn cause_damage(entity: &mut Entity, source: &DamageSource, damage: f32, place: &Place, effects: &mut Vec<Effect>) {
    let left = health(&entity.data) - damage;
    if left <= BROKEN_HEALTH {
        broken_by_anything(entity, place, source, effects);
        kill(entity, source, place, effects);
        return;
    }
    let Entity { data, behavior, .. } = entity;
    set_health(data, &mob_mut(behavior).living, left);
    effects.push(attributed_event(entity, ENTITY_DAMAGE, source));
}


fn kill(entity: &mut Entity, source: &DamageSource, place: &Place, effects: &mut Vec<Effect>) {
    entity.removed = true;
    effects.push(Effect::Discard);
    let mut died = death_event(entity, None, place).0;
    if let Effect::GameEvent(_, _, Context { source: Some(killed), .. }) = &mut died {
        killed.last_damager = source.causing.as_ref().map(|causing| causing.uuid);
    }
    effects.push(died);
}

fn broken_sound(entity: &Entity) -> Effect {
    let sound = super::super::voice::sound_id(BREAK_SOUND);
    Effect::Sound(Footstep { sound: sound.into(), volume: 1.0, pitch: 1.0, position: entity.body.position }, NEUTRAL)
}

fn breaking_particles(entity: &Entity) -> Effect {
    let size = entity.size();
    let [x, y, z] = entity.body.position;
    let position = [x, y + f64::from(size.height) * PARTICLE_HEIGHT, z];
    let particle = calcite_data::particle_id(BLOCK_PARTICLE);
    let state = Block::from_name(PARTICLE_BLOCK).expect("vanilla has oak planks").default_state();
    let packet = play::block_particles(&BlockParticles {
        particle,
        state: i32::from(state.id()),
        position,
        spread: [size.width / 4.0, size.height / 4.0, size.width / 4.0],
        speed: PARTICLE_SPEED,
        count: PARTICLE_COUNT,
    });
    Effect::Nearby(packet, position)
}

fn broken_by_anything(entity: &mut Entity, place: &Place, source: &DamageSource, effects: &mut Vec<Effect>) {
    effects.push(broken_sound(entity));
    if place.world.rules.boolean(MOB_DROPS) && !stand(entity).small() {
        effects.push(Effect::Loot(Box::new(death_loot(entity, source, &place.world.levels[place.level]))));
    }
    let [x, y, z] = entity.body.block_position();
    let above = [x, y + 1, z];
    for slot in EquipmentSlot::VALUES {
        let MobState { equipment, .. } = mob_mut(&mut entity.behavior);
        let Some(stack) = equipment.set(slot, None) else {
            continue;
        };
        if !stack.is_empty() && !stack.has_enchantment_effect(PREVENT_EQUIPMENT_DROP) {
            effects.push(Effect::Pop(above, stack));
        }
    }
}

fn death_loot(entity: &Entity, source: &DamageSource, level: &crate::world::Level) -> DeathLoot {
    DeathLoot {
        table: entity.definition().loot_table.expect("armor stands have a loot table").to_owned(),
        seed: 0,
        position: entity.body.position,
        this: loot_facts(entity, level),
        attacker: source.causing.as_ref().map(|causing| causing.uuid),
        direct_attacker: source.direct.as_ref().map(|direct| direct.uuid),
        attacking_player: None,
        damage_type: source.kind,
    }
}
