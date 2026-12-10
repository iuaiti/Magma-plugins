use crate::game::entities::entity::Entity;
use crate::game::play::body::{Physique, Place};

const FLUID_SPEED: f32 = 0.02;
const AIR_DRAG: f32 = 0.91;

pub fn travel_flying(entity: &mut Entity, place: &Place, physique: &Physique, input: [f32; 3], air_speed: f32) {
    travel_flying_at(entity, place, physique, input, [FLUID_SPEED, air_speed]);
}

pub fn travel_flying_at(entity: &mut Entity, place: &Place, physique: &Physique, input: [f32; 3], [fluid_speed, air_speed]: [f32; 2]) {
    let fluid_drag = entity.wetness.contact.drag();
    let body = &mut entity.body;
    body.move_relative(if fluid_drag.is_some() { fluid_speed } else { air_speed }, input);
    let delta = body.delta;
    body.move_by(place, physique, delta);
    let drag = f64::from(fluid_drag.unwrap_or(AIR_DRAG));
    body.delta = body.delta.map(|axis| axis * drag);
}
