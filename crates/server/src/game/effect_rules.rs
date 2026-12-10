use calcite_data::effect_ids::{GLOWING, INVISIBILITY};
use calcite_data::{EffectKind, MobEffectDefinition, mob_effects};
use calcite_protocol::play::{self, EffectUpdate, Particle};

use super::play::attributes::Attributes;
use super::play::{EffectInstance, Effects};

pub const UPDATE_INTERVAL: i32 = 600;
const HEAL_BASE: i32 = 4;
const HARM_BASE: i32 = 6;
const ABSORPTION_PER_LEVEL: f32 = 4.0;
const INSTANT_ROUNDING: f64 = 0.5;
const RESISTANCE_STEP: i32 = 5;
const RESISTANCE_BASE: i32 = 25;
const RESISTANCE_DIVIDER: f32 = 25.0;
const ENTITY_TYPES: &str = "minecraft:entity_type";
const INVERTED_HEALING_AND_HARM: &str = "minecraft:inverted_healing_and_harm";

pub struct EffectLook {
    pub particles: Vec<Particle>,
    pub ambient: bool,
    pub invisible: bool,
    pub glowing: bool,
}

pub fn effect_look(effects: &Effects) -> EffectLook {
    let particles = effects
        .iter()
        .filter(|instance| instance.visible)
        .map(|instance| {
            let definition = &mob_effects()[instance.effect];
            let color = if instance.ambient { definition.ambient_color } else { definition.plain_color };
            Particle {
                kind: definition.particle,
                color: definition.colored.then_some(color),
            }
        })
        .collect();
    EffectLook {
        particles,
        ambient: effects.all_ambient(),
        invisible: effects.has(INVISIBILITY),
        glowing: effects.has(GLOWING),
    }
}

fn interval_applies(base: i32, tick_count: i32, amplifier: i32) -> bool {
    let interval = base.wrapping_shr(amplifier as u32);
    interval <= 0 || tick_count % interval == 0
}

pub fn should_apply(definition: &MobEffectDefinition, tick_count: i32, amplifier: i32) -> bool {
    match definition.kind {
        EffectKind::Regeneration => interval_applies(50, tick_count, amplifier),
        EffectKind::Poison => interval_applies(25, tick_count, amplifier),
        EffectKind::Wither => interval_applies(40, tick_count, amplifier),
        EffectKind::Hunger | EffectKind::Absorption | EffectKind::BadOmen | EffectKind::Freezing => true,
        EffectKind::RaidOmen => tick_count == 1,
        EffectKind::Heal | EffectKind::Harm | EffectKind::Saturation => tick_count >= 1,
        _ => false,
    }
}

pub fn tick_time(instance: &EffectInstance, age: i32) -> i32 {
    if instance.is_infinite() { age } else { instance.duration }
}

pub fn update_packet(entity_id: i32, instance: &EffectInstance, blend: bool) -> Vec<u8> {
    play::update_mob_effect(&EffectUpdate {
        entity_id,
        effect: instance.effect as i32,
        amplifier: instance.amplifier,
        duration: instance.duration,
        flags: instance.flags(blend),
    })
}

pub fn add_modifiers(attributes: &mut Attributes, effect: usize, amplifier: i32) {
    for modifier in mob_effects()[effect].modifiers {
        attributes.remove_modifier(modifier.attribute, modifier.id);
        let amount = modifier.amount * f64::from(amplifier + 1);
        attributes.add_permanent_modifier(modifier.attribute, modifier.id, amount, modifier.operation);
    }
}

pub fn remove_modifiers(attributes: &mut Attributes, effect: usize) {
    for modifier in mob_effects()[effect].modifiers {
        attributes.remove_modifier(modifier.attribute, modifier.id);
    }
}

pub fn heals(effect: EffectKind, kind: usize) -> bool {
    (effect == EffectKind::Harm) == calcite_data::tagged(ENTITY_TYPES, INVERTED_HEALING_AND_HARM, kind as u32)
}

pub fn heal_amount(amplifier: i32) -> f32 {
    HEAL_BASE.wrapping_shl(amplifier as u32).max(0) as f32
}

pub fn harm_amount(amplifier: i32) -> f32 {
    HARM_BASE.wrapping_shl(amplifier as u32) as f32
}

pub fn instant_heal_amount(amplifier: i32, scale: f64) -> f32 {
    (scale * f64::from(HEAL_BASE.wrapping_shl(amplifier as u32)) + INSTANT_ROUNDING) as i32 as f32
}

pub fn instant_harm_amount(amplifier: i32, scale: f64) -> f32 {
    (scale * f64::from(HARM_BASE.wrapping_shl(amplifier as u32)) + INSTANT_ROUNDING) as i32 as f32
}

pub fn started_absorption(absorption: f32, amplifier: i32) -> f32 {
    absorption.max(ABSORPTION_PER_LEVEL * (1 + amplifier) as f32)
}

pub fn damage_after_resistance(damage: f32, amplifier: i32) -> f32 {
    let absorb = RESISTANCE_BASE - (amplifier + 1) * RESISTANCE_STEP;
    (damage * absorb as f32 / RESISTANCE_DIVIDER).max(0.0)
}
