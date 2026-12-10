use calcite_math::JavaFloat;
use calcite_java::mth::{self, wrap_degrees};

use super::BoatState;
use crate::game::entities::dismount::{Alighting, Dismounted, can_dismount_to};
use crate::game::entities::entity::Entity;
use crate::game::entities::riding::turned;
use crate::physics::block_floor_height;
use crate::world::World;

const CHEST_SINGLE_OFFSET: f32 = 0.15;
const FRONT_OFFSET: f32 = 0.2;
const BACK_OFFSET: f32 = -0.6;
const ANIMAL_SHIFT: f32 = 0.2;
const RAFT_RIDE_HEIGHT: f32 = 0.888_888_9;
const BOAT_RIDE_HEIGHT: f32 = 3.0;
const SIDEWAYS: [f32; 2] = [90.0, 270.0];
const MAX_PLAYER_TURN: f32 = 105.0;
const MAX_MOB_HEAD_TURN: f32 = 75.0;
const SQRT_OF_TWO: f32 = std::f32::consts::SQRT_2;
const ESCAPE_MARGIN: f32 = 1.0e-5;

#[derive(Clone, Copy)]
pub struct BoatSeat {
    pub index: usize,
    pub count: usize,
    pub animal: bool,
}

pub fn seat(vehicle: &Entity, boat: &BoatState, seat: BoatSeat) -> [f64; 3] {
    let mut offset = if boat.chest { CHEST_SINGLE_OFFSET } else { 0.0 };
    if seat.count > 1 {
        offset = if seat.index == 0 { FRONT_OFFSET } else { BACK_OFFSET };
        if seat.animal {
            offset += ANIMAL_SHIFT;
        }
    }
    let height = vehicle.size().height;
    let ride_height = if boat.raft { height * RAFT_RIDE_HEIGHT } else { height / BOAT_RIDE_HEIGHT };
    turned([0.0, f64::from(ride_height), f64::from(offset)], vehicle.body.rotation[0])
}

pub struct Rider {
    pub id: i32,
    pub animal: bool,
    pub mob: bool,
}

pub struct Clamped {
    pub y_body_rot: f32,
    pub y_rot: f32,
    pub y_head_rot: Option<f32>,
}

pub fn clamp_rider(vehicle: &Entity, boat: &BoatState, rider: &Rider, [y_rot, y_head_rot]: [f32; 2]) -> Clamped {
    let full = vehicle.passengers.len() == boat.max_passengers();
    let boat_yaw = vehicle.body.rotation[0];
    let body = if rider.animal && full { boat_yaw + SIDEWAYS[usize::from(rider.id % 2 != 0)] } else { boat_yaw };
    if rider.mob {
        let delta = wrap_degrees(body - y_head_rot);
        let target = delta.java_clamp(-MAX_MOB_HEAD_TURN, MAX_MOB_HEAD_TURN);
        return Clamped { y_body_rot: body, y_rot: body, y_head_rot: Some(y_head_rot + delta - target) };
    }
    let delta = wrap_degrees(y_rot - body);
    let target = delta.java_clamp(-MAX_PLAYER_TURN, MAX_PLAYER_TURN);
    Clamped { y_body_rot: body, y_rot: y_rot + target - delta, y_head_rot: None }
}

pub fn dismount_location<P: Copy>(world: &World, level: usize, vehicle: &Entity, rider: &Alighting<P>) -> Option<Dismounted<P>> {
    let [dx, _, dz] = escape_vector(f64::from(vehicle.size().width * SQRT_OF_TWO), f64::from(rider.size.width), rider.yaw);
    let [x, _, z] = vehicle.body.position;
    let (target_x, target_z) = (x + dx, z + dz);
    let target = [mth::floor(target_x), mth::floor(vehicle.bounding_box().max[1]), mth::floor(target_z)];
    let below = [target[0], target[1] - 1, target[2]];
    if world.levels[level].fluid(below).kind().is_water() {
        return None;
    }
    let mut targets = Vec::new();
    for block in [target, below] {
        let floor = block_floor_height(world, level, block);
        if !floor.is_infinite() && floor < 1.0 {
            targets.push([target_x, f64::from(block[1]) + floor, target_z]);
        }
    }
    for &(pose, size) in rider.poses {
        for location in &targets {
            if can_dismount_to(world, level, &rider.context, size.area(*location)) {
                return Some(Dismounted { position: *location, pose: Some(pose) });
            }
        }
    }
    None
}

pub fn escape_vector(collider_width: f64, colliding_width: f64, direction: f32) -> [f64; 3] {
    let distance = (collider_width + colliding_width + f64::from(ESCAPE_MARGIN)) / 2.0;
    let radians = f64::from(direction * mth::DEG_TO_RAD);
    let direction_x = -mth::sin(radians);
    let direction_z = mth::cos(radians);
    let scale = direction_x.abs().max(direction_z.abs());
    [f64::from(direction_x) * distance / f64::from(scale), 0.0, f64::from(direction_z) * distance / f64::from(scale)]
}
