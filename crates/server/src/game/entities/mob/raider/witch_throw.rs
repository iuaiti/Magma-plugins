use calcite_random::RandomSource;

use super::super::golem::Lob;
use super::super::voice::sound_id;
use super::super::mob_mut;
use super::witch::{drinking, potion_stack};
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::projectile::throw_of;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

const SPLASH_POTION: &str = "minecraft:splash_potion";
const THROW_SOUND: &str = "minecraft:entity.witch.throw";
const TARGET_EYE_DROP: f32 = 1.1;
const LIFT_PER_DISTANCE: f64 = 0.2;
const THROW_DROP: f32 = 0.1;
const NEAR_POWER: f32 = 0.45;
const FAR_POWER: f32 = 0.75;
const NEAR_DISTANCE: f64 = 2.0;
const UNCERTAINTY: f32 = 8.0;
const RAIDER_LOW_HEALTH: f32 = 4.0;
const SLOWNESS_DISTANCE: f64 = 8.0;
const POISON_HEALTH: f32 = 8.0;
const WEAKNESS_DISTANCE: f64 = 3.0;
const WEAKNESS_CHANCE: f32 = 0.25;
const PITCH_BASE: f32 = 0.8;
const PITCH_SPREAD: f32 = 0.4;

pub struct PotionThrow {
    pub position: [f64; 3],
    pub delta: [f64; 3],
    pub eye_y: f64,
    pub health: f32,
    pub raider: bool,
    pub slowed: bool,
    pub poisoned: bool,
    pub weakened: bool,
}

fn chosen_potion(target: &PotionThrow, distance: f64, random: &mut impl RandomSource) -> &'static str {
    if target.raider {
        return if target.health <= RAIDER_LOW_HEALTH { "minecraft:healing" } else { "minecraft:regeneration" };
    }
    if distance >= SLOWNESS_DISTANCE && !target.slowed {
        return "minecraft:slowness";
    }
    if target.health >= POISON_HEALTH && !target.poisoned {
        return "minecraft:poison";
    }
    if distance <= WEAKNESS_DISTANCE && !target.weakened && random.next_float() < WEAKNESS_CHANCE {
        return "minecraft:weakness";
    }
    "minecraft:harming"
}

pub fn throw_potion(entity: &mut Entity, target: &PotionThrow, effects: &mut Vec<Effect>) -> Option<Lob> {
    if drinking(&entity.data) {
        return None;
    }
    let [x, y, z] = entity.body.position;
    let xd = target.position[0] + target.delta[0] - x;
    let yd = target.eye_y - f64::from(TARGET_EYE_DROP) - y;
    let zd = target.position[2] + target.delta[2] - z;
    let distance = (xd * xd + zd * zd).sqrt();
    let potion = chosen_potion(target, distance, &mut entity.random);
    if target.raider {
        mob_mut(&mut entity.behavior).target = None;
    }
    let stack = potion_stack(SPLASH_POTION, potion);
    let kind = throw_of(stack.item).expect("splash potions are thrown").entity;
    let position = [x, y + f64::from(entity.size().eye_height) - f64::from(THROW_DROP), z];
    let power = if distance <= NEAR_DISTANCE { NEAR_POWER } else { FAR_POWER };
    let lob = Lob { entity: kind, stack: Some(stack), position, direction: [xd, yd + distance * LIFT_PER_DISTANCE, zd], power, uncertainty: UNCERTAINTY };
    if !entity.data.boolean(SILENT) {
        let pitch = PITCH_BASE + entity.random.next_float() * PITCH_SPREAD;
        let step = Footstep { sound: sound_id(THROW_SOUND).into(), volume: 1.0, pitch, position: entity.body.position };
        effects.push(Effect::Sound(step, mob_mut(&mut entity.behavior).sound_source()));
    }
    Some(lob)
}
