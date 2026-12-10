use calcite_java::mth;
use calcite_protocol::play;
use calcite_random::RandomSource;

use super::super::tick::alive;
use super::super::{MobKind, mob_mut};
use super::Fauna;
use super::wolf::SOUND_VOLUME;
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::entities::game_event;
use crate::game::play::body::Footstep;
use crate::game::sounds::{NEUTRAL, sound_id};

const SHAKE_EVENT: u8 = 8;
const STOP_SHAKING_EVENT: u8 = 56;
const SHAKE_SOUND: &str = "minecraft:entity.wolf.shake";
const ENTITY_ACTION: &str = "minecraft:entity_action";
const SHAKE_STEP: f32 = 0.05;
const SHAKE_END: f32 = 2.0;
const SPLASH_START: f32 = 0.4;
const SPLASH_PEAK: f32 = 7.0;
const PITCH_SPREAD: f32 = 0.2;

#[derive(Default)]
pub struct Shake {
    pub wet: bool,
    pub shaking: bool,
    pub anim: f32,
    pub anim_o: f32,
}

impl Shake {
    pub fn cancel(&mut self) {
        self.shaking = false;
        self.anim = 0.0;
        self.anim_o = 0.0;
    }

    pub fn start(&mut self) {
        self.shaking = true;
        self.anim = 0.0;
        self.anim_o = 0.0;
    }

    pub fn dry(&mut self) {
        self.wet = false;
        self.cancel();
    }
}

fn shake_of(entity: &mut Entity) -> Option<&mut Shake> {
    let Behavior::Mob(mob) = &mut entity.behavior else {
        return None;
    };
    match &mut mob.kind {
        MobKind::Fauna(Fauna::Wolf(wolf)) => Some(&mut wolf.shake),
    _ => None,
    }
}

pub fn start_shaking(entity: &mut Entity, effects: &mut Vec<Effect>) {
    let on_ground = entity.body.on_ground;
    let navigating = !mob_mut(&mut entity.behavior).navigation.path.is_done();
    let id = entity.id;
    let Some(shake) = shake_of(entity) else {
        return;
    };
    if shake.wet && !shake.shaking && !navigating && on_ground {
        shake.start();
        effects.push(Effect::ToTrackers(play::entity_event(id, SHAKE_EVENT)));
    }
}

pub fn tick(entity: &mut Entity, wet_now: bool, effects: &mut Vec<Effect>) {
    if !alive(entity) {
        return;
    }
    let id = entity.id;
    let Some(shake) = shake_of(entity) else {
        return;
    };
    if wet_now {
        shake.wet = true;
        if shake.shaking {
            shake.cancel();
            effects.push(Effect::ToTrackers(play::entity_event(id, STOP_SHAKING_EVENT)));
        }
        return;
    }
    if !shake.shaking {
        return;
    }
    let starts = shake.anim == 0.0;
    if starts {
        shake_sound(entity, effects);
        effects.push(game_event(entity, ENTITY_ACTION));
    }
    let Some(shake) = shake_of(entity) else {
        return;
    };
    shake.anim_o = shake.anim;
    shake.anim += SHAKE_STEP;
    if shake.anim_o >= SHAKE_END {
        shake.dry();
    }
    if shake.anim > SPLASH_START {
        let splashes = (mth::sin(f64::from((shake.anim - SPLASH_START) * std::f32::consts::PI)) * SPLASH_PEAK) as i32;
        for _ in 0..splashes {
            entity.random.next_float();
            entity.random.next_float();
        }
    }
}

fn shake_sound(entity: &mut Entity, effects: &mut Vec<Effect>) {
    let pitch = (entity.random.next_float() - entity.random.next_float()) * PITCH_SPREAD + 1.0;
    if entity.data.boolean(SILENT) {
        return;
    }
    let sound = Footstep { sound: sound_id(SHAKE_SOUND).into(), volume: SOUND_VOLUME, pitch, position: entity.body.position };
    effects.push(Effect::Sound(sound, NEUTRAL));
}
