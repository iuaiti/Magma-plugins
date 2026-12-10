use calcite_data::attribute_ids::KNOCKBACK_RESISTANCE;
use calcite_items::ItemStack;
use calcite_random::RandomSource;

use super::hurt::{Place, knock_back};
use super::using::{flags, is_using};
use super::{mob_mut, state, throw_push};
use crate::game::entities::HeldStep;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::item_use::use_duration;
use crate::game::play::{DamageSource, HeldSound, Rebound, ShieldSound, angle_to, held_sound, rebound, shove_from, zero_damage_blocked};

const BLOCK_VOLUME: f32 = 1.0;

pub(super) struct Blocked {
    pub amount: f32,
    pub sound: Option<HeldSound>,
}

fn blocking_with(entity: &Entity) -> Option<ItemStack> {
    let use_of = state(entity)?.living.using.as_ref().filter(|_| is_using(flags(&entity.data)))?;
    let blocking = use_of.item.attack_blocking()?;
    (use_duration(&use_of.item) - use_of.remaining >= blocking.block_delay_ticks()).then(|| use_of.item.clone())
}

pub(super) fn apply_item_blocking(entity: &mut Entity, source: &DamageSource, damage: f32, place: &Place, effects: &mut Vec<Effect>) -> Option<Blocked> {
    let stack = blocking_with(entity)?;
    let blocking = stack.attack_blocking()?;
    if blocking.bypassed_by(source.kind as u32) || source.direct.as_ref().is_some_and(|direct| direct.pierces) {
        return None;
    }
    let angle = angle_to(source.source_position(), entity.body.position, entity.body.head);
    if damage <= 0.0 {
        return zero_damage_blocked(source, &blocking, angle).map(|sound| Blocked { amount: 0.0, sound });
    }
    let amount = blocking.blocked_damage(source.kind as u32, damage, angle)?;
    match rebound(source, damage, amount) {
        Some(Rebound::Ravager(ravager)) => effects.push(Effect::BlockedRavager(ravager)),
        Some(Rebound::Thrown(power, from)) => thrown_by(entity, power, from, place),
        Some(Rebound::Shoved(from)) => {
            let push = shove_from(from, entity.body.position);
            knock_back(entity, source, push, (damage, false), effects);
        }
        None => {}
    }
    Some(Blocked { amount, sound: blocking.block_sound.map(held_sound) })
}

fn thrown_by(entity: &mut Entity, power: f64, from: [f64; 3], place: &Place) {
    let power = power - mob_mut(&mut entity.behavior).living.attributes.value(KNOCKBACK_RESISTANCE);
    let to = entity.body.position;
    if let Some(push) = place.world.levels[place.level].random.draw_shared(|random| throw_push(random, power, from, to)) {
        entity.body.push(push);
        entity.sync_velocity = true;
    }
}

pub(super) fn blocked_sound(entity: &Entity, sound: HeldSound, place: &Place) -> Effect {
    let pitch = ShieldSound::pitch(place.world.levels[place.level].random.draw_shared(|random| random.next_float()));
    let source = state(entity).expect("only mobs block as mobs").sound_source();
    HeldStep { sound, volume: BLOCK_VOLUME, pitch, position: entity.body.position }.effect(source)
}
