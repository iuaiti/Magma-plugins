use super::super::wearing::is_saddled;
use super::{breed_of, equine, steed_of};
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

const JUMP_VOLUME: f32 = 0.4;
const JUMP_PITCH: f32 = 1.0;

pub fn controller(entity: &Entity, is_player: impl Fn(i32) -> bool) -> Option<i32> {
    equine(entity)?;
    let first = *entity.passengers.first()?;
    (is_saddled(entity) && is_player(first)).then_some(first)
}

pub fn handle_start_jump(entity: &mut Entity, amount: i32, game_time: i64) -> Vec<Effect> {
    if breed_of_camel(entity) {
        return super::camel::handle_start_jump(entity, amount, game_time);
    }
    if equine(entity).is_none() || !is_saddled(entity) || amount <= 0 {
        return Vec::new();
    }
    let Entity { data, behavior, .. } = entity;
    steed_of(behavior).set_standing(data);
    if entity.data.boolean(SILENT) {
        return Vec::new();
    }
    let source = super::super::mob_mut(&mut entity.behavior).sound_source();
    let step = Footstep { sound: (breed_of(entity).jump_sound(entity.in_water())).into(), volume: JUMP_VOLUME, pitch: JUMP_PITCH, position: entity.body.position };
    vec![Effect::Sound(step, source)]
}

fn breed_of_camel(entity: &Entity) -> bool {
    equine(entity).is_some_and(|equine| equine.breed.camel())
}
