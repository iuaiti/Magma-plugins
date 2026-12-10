mod seats;
mod tick;
mod water;

use calcite_data::entity_data_ids::{ABSTRACT_BOAT_DATA_ID_BUBBLE_TIME, ABSTRACT_BOAT_DATA_ID_PADDLE_LEFT, ABSTRACT_BOAT_DATA_ID_PADDLE_RIGHT};
use calcite_data::entity_is;
use calcite_nbt::Tag;

use calcite_protocol::play::EntityValue;

use super::data::SynchedData;
use crate::game::value_input::Input;
use super::entity::{Behavior, Entity};
use super::mob::{Held, Interacted, Interactor, Swing};
use super::riding::can_add_passenger;
use super::tick::Effect;
use super::vehicle::Cargo;
use crate::game::play::body::{Physique, Place};
use crate::physics::Aabb;

pub use seats::{BoatSeat, Rider, clamp_rider, dismount_location, escape_vector, seat};
pub use tick::{above_bubble_column, begin, cannot_be_pushed_onto, tick};
pub use water::Status;

const ABSTRACT_BOAT: &str = "AbstractBoat";
const ABSTRACT_CHEST_BOAT: &str = "AbstractChestBoat";
const RAFT: &str = "Raft";
const AIR_DRAG: f32 = 1.0;
const CHEST_RAFT: &str = "ChestRaft";
const BUBBLE_TIME: u8 = ABSTRACT_BOAT_DATA_ID_BUBBLE_TIME;
const CHEST_SIZE: usize = 27;
const PADDLES: [u8; 2] = [ABSTRACT_BOAT_DATA_ID_PADDLE_LEFT, ABSTRACT_BOAT_DATA_ID_PADDLE_RIGHT];

pub struct BoatState {
    pub raft: bool,
    pub chest: bool,
    pub controlled: bool,
    pub cargo: Option<Box<Cargo>>,
    status: Option<Status>,
    old_status: Option<Status>,
    out_of_control_ticks: f32,
    water_level: f64,
    land_friction: f32,
    pub(super) last_yd: f64,
    above_bubble_column: bool,
    bubble_down: bool,
    paddle_positions: [f32; 2],
}

impl BoatState {
    pub fn new(kind: usize) -> BoatState {
        BoatState {
            raft: entity_is(kind, RAFT) || entity_is(kind, CHEST_RAFT),
            chest: entity_is(kind, ABSTRACT_CHEST_BOAT),
            controlled: false,
            cargo: entity_is(kind, ABSTRACT_CHEST_BOAT).then(|| Box::new(Cargo::new(CHEST_SIZE))),
            status: None,
            old_status: None,
            out_of_control_ticks: 0.0,
            water_level: 0.0,
            land_friction: 0.0,
            last_yd: 0.0,
            above_bubble_column: false,
            bubble_down: false,
            paddle_positions: [0.0; 2],
        }
    }

    pub fn max_passengers(&self) -> usize {
        if self.chest { 1 } else { 2 }
    }

    pub fn under_water(&self) -> bool {
        self.status.is_some_and(Status::under_water)
    }

    pub fn out_of_control(&self) -> bool {
        self.out_of_control_ticks >= tick::TIME_TO_EJECT
    }
}

pub fn passenger_cover(boat: &Entity) -> Option<Aabb> {
    state(boat).filter(|boat| !boat.under_water()).map(|_| boat.bounding_box())
}

pub fn is_boat(kind: usize) -> bool {
    entity_is(kind, ABSTRACT_BOAT)
}

pub fn create(id: i32, kind: usize) -> Option<Entity> {
    let data = SynchedData::of_type(kind)?;
    Some(Entity::new(id, kind, Behavior::Boat(Box::new(BoatState::new(kind))), data))
}

pub fn has_enough_space_for(boat: &Entity, width: f32) -> bool {
    width < boat.size().width
}

pub fn state(entity: &Entity) -> Option<&BoatState> {
    match &entity.behavior {
        Behavior::Boat(boat) => Some(boat),
        _ => None,
    }
}

pub fn state_mut(entity: &mut Entity) -> Option<&mut BoatState> {
    match &mut entity.behavior {
        Behavior::Boat(boat) => Some(boat),
        _ => None,
    }
}

pub fn set_paddles(data: &mut SynchedData, [left, right]: [bool; 2]) {
    data.set(PADDLES[0], EntityValue::Bool(left));
    data.set(PADDLES[1], EntityValue::Bool(right));
}

pub fn load(entity: &mut Entity, input: &mut Input) {
    entity.leash = super::leash::Leash::load(input.tag);
    if let Some(cargo) = state_mut(entity).and_then(|boat| boat.cargo.as_mut()) {
        cargo.load(input);
    }
}

pub fn save(entity: &Entity, put: &mut impl FnMut(&str, Tag)) {
    if let Some(cargo) = state(entity).and_then(|boat| boat.cargo.as_ref()) {
        cargo.save(put);
    }
}

pub fn interact(entity: &Entity, player: &Interactor, aboard: bool) -> Interacted {
    let rides = state(entity).is_some_and(|boat| !boat.out_of_control()) && !player.secondary && !aboard && can_add_passenger(entity);
    if rides {
        return Interacted { swing: Some(Swing::Predicted), held: Held::Kept, effects: vec![Effect::Ride(player.uuid)] };
    }
    let chest = state(entity).is_some_and(|boat| boat.chest);
    if !chest || (can_add_passenger(entity) && !player.secondary) {
        return Interacted::pass();
    }
    Interacted { swing: Some(Swing::Predicted), held: Held::Kept, effects: vec![Effect::OpenChest(player.uuid)] }
}

pub fn physique(entity: &Entity) -> Physique {
    entity.physique(tick::GRAVITY, tick::MOVEMENT_OFFSET).dragged(AIR_DRAG).emitting_events().falling_like_boat(entity.vehicle.is_some())
}

pub fn gravity(entity: &Entity) -> f64 {
    entity.gravity(tick::GRAVITY)
}

pub fn steered_fall(entity: &mut Entity, place: &Place, context: &calcite_physics::CollisionContext, movement: [f64; 3], on_ground: bool) {
    entity.body.check_supporting_block(place, context, on_ground, Some(movement));
    let multiplier = entity.wetness.contact.fall_distance_multiplier();
    entity.body.add_fall(movement[1], multiplier);
    let delta_y = entity.body.delta[1];
    if let Some(boat) = state_mut(entity) {
        boat.last_yd = delta_y;
    }
    if entity.vehicle.is_none() && on_ground {
        entity.body.reset_fall();
    }
}

pub fn controller(entity: &Entity) -> Option<i32> {
    state(entity).and(entity.passengers.first().copied())
}
