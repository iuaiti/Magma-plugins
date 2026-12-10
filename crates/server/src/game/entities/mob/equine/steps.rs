use calcite_data::BlockState;
use calcite_random::RandomSource;

use super::super::mob_mut;
use super::{Breed, breed_of, steed_mut};
use crate::game::entities::entity::Entity;
use crate::game::play::body::Footstep;
use crate::game::sounds::sound_id;

const SNOW: &str = "minecraft:snow";
const STEP_VOLUME: f32 = 0.15;
const BREATH_VOLUME: f32 = 0.6;
const BREATH_ODDS: i32 = 10;
const GALLOP_START: i32 = 5;
const GALLOP_EVERY: i32 = 3;
const LAND_VOLUME: f32 = 0.4;
const LAND_PITCH: f32 = 1.0;
const LAND_DISTANCE: f64 = 1.0;
const STEP_WOOD: &str = "minecraft:entity.horse.step_wood";
const GALLOP: &str = "minecraft:entity.horse.gallop";
const LLAMA_STEP: &str = "minecraft:entity.llama.step";
const LLAMA_STEP_PITCH: f32 = 1.0;

fn step(sound: &str, volume: f32, pitch: f32, position: [f64; 3]) -> Footstep {
    Footstep { sound: sound_id(sound).into(), volume, pitch, position }
}

pub fn step_sounds(entity: &mut Entity, state: BlockState, above: BlockState, position: [f64; 3]) -> Vec<Footstep> {
    if breed_of(entity).camel() {
        return vec![super::camel::step_sound(breed_of(entity), state, position)];
    }
    if breed_of(entity).llama() {
        return vec![step(LLAMA_STEP, STEP_VOLUME, LLAMA_STEP_PITCH, entity.body.position)];
    }
    if state.is_liquid() {
        return Vec::new();
    }
    let sounding = if above.block().name() == SNOW { above } else { state };
    let sounds = sounding.sounds();
    let (volume, pitch) = (sounds.volume * STEP_VOLUME, sounds.pitch);
    let breed = breed_of(entity);
    let baby = mob_mut(&mut entity.behavior).baby();
    if !entity.passengers.is_empty() && breed.gallops() {
        let steed = steed_mut(entity);
        steed.gallop_counter += 1;
        let counter = steed.gallop_counter;
        if counter > GALLOP_START && counter % GALLOP_EVERY == 0 {
            return gallop(entity, breed, baby, (sounds.volume, pitch), position);
        }
        if counter <= GALLOP_START {
            return vec![step(STEP_WOOD, volume, pitch, position)];
        }
        return Vec::new();
    }
    if sounding.has_wooden_sounds() {
        return vec![step(STEP_WOOD, volume, pitch, position)];
    }
    vec![step(breed.step_sound(baby), volume, pitch, position)]
}

fn gallop(entity: &mut Entity, breed: Breed, baby: bool, (volume, pitch): (f32, f32), position: [f64; 3]) -> Vec<Footstep> {
    let mut sounds = vec![step(GALLOP, volume * STEP_VOLUME, pitch, position)];
    if let Some(breath) = breed.breath_sound(baby)
        && entity.random.next_int_bounded(BREATH_ODDS) == 0
    {
        sounds.push(step(breath, volume * BREATH_VOLUME, pitch, position));
    }
    sounds
}

pub fn land_sound(entity: &mut Entity, distance: f64) -> Option<Footstep> {
    if distance <= LAND_DISTANCE {
        return None;
    }
    let baby = mob_mut(&mut entity.behavior).baby();
    let sound = breed_of(entity).land_sound(baby);
    Some(step(sound, LAND_VOLUME, LAND_PITCH, entity.body.position))
}
