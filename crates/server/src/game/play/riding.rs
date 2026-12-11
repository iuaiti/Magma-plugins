use crate::outbox::Outbox;
use calcite_data::{entity_is, entity_type_id, entity_types};
use calcite_protocol::play;


use calcite_protocol::play::Sound;
use calcite_random::RandomSource;

use super::PlayListener;
use super::body::Footstep;
use super::sight::Signal;
use super::pose::Pose;
use super::relative::Relatives;
use super::scores::Scores;
use super::stats::Custom;
use crate::game::entities::mob::happy_ghast_goggles_on_leaving;
use crate::game::entities::{Alighting, Dismounted, Entities, turned};
use crate::game::sounds::{NEUTRAL, range};
use crate::game::mounting::{alight, dismount};
use crate::game::{Shared, send};
use crate::physics::Dimensions;

const PLAYER: &str = "minecraft:player";
const ENTITY_DISMOUNT: &str = "minecraft:entity_dismount";
const PIG: &str = "Pig";
const ABSTRACT_BOAT: &str = "AbstractBoat";
const ABSTRACT_MINECART: &str = "AbstractMinecart";
const ABSTRACT_HORSE: &str = "AbstractHorse";
const STRIDER: &str = "Strider";
const HAPPY_GHAST: &str = "HappyGhast";
const ABSTRACT_NAUTILUS: &str = "AbstractNautilus";
const DISMOUNT_POSES: [Pose; 3] = [Pose::Standing, Pose::Crouching, Pose::Swimming];
const CENTIMETERS: f32 = 100.0;

pub struct Boarding<'a> {
    pub vehicle: i32,
    pub seat: [f64; 3],
    pub effects: &'a [Vec<u8>],
    pub passengers: Vec<u8>,
}

impl PlayListener {
    pub fn vehicle(&self) -> Option<i32> {
        self.vehicle
    }

    pub fn stand_up_for_riding(&mut self) {
        self.set_pose(Pose::Standing);
    }

    pub fn board(&mut self, boarding: &Boarding, commands: &Outbox) {
        self.stir();
        self.vehicle = Some(boarding.vehicle);
        self.movement.body.set_position(boarding.seat);
        let position = self.movement.body.position;
        self.movement.teleport(commands, position, [0.0; 2], Relatives::ROTATION);
        for packet in boarding.effects {
            send(commands, packet.clone());
        }
        send(commands, boarding.passengers.clone());
    }

    pub fn alight(&mut self, effects: &[i32], passengers: Vec<u8>, commands: &Outbox) -> Option<i32> {
        let vehicle = self.vehicle.take()?;
        self.stir();
        self.movement.set_vehicle_movement(None);
        for effect in effects {
            send(commands, play::remove_mob_effect(vehicle, *effect));
        }
        send(commands, passengers);
        Some(vehicle)
    }

    pub fn alighting<'a>(&self, shared: &Shared, poses: &'a mut Vec<(Pose, Dimensions)>) -> Alighting<'a, Pose> {
        let scale = self.attributes.scale();
        poses.extend(DISMOUNT_POSES.map(|pose| (pose, pose.dimensions(&shared.settings.play.poses, scale))));
        Alighting {
            position: self.movement.body.position,
            yaw: self.movement.body.rotation[0],
            size: self.dimensions(shared),
            poses,
            right_handed: self.entity_data.right_handed(),
            context: self.collision_context(),
        }
    }

    pub fn leave_for_teleport(&mut self, shared: &Shared, commands: &Outbox) {
        let Some(leaving) = self.store_facts.leaving.take().filter(|leaving| self.vehicle == Some(leaving.vehicle)) else {
            return;
        };
        self.sound_goggles(leaving.goggles.as_ref(), shared, commands);
        self.vibrate_on(calcite_data::GameEvent::named(ENTITY_DISMOUNT), leaving.vehicle_at, None);
        if self.alight(&leaving.effects, leaving.passengers, commands).is_some() {
            self.dismount_to(&leaving.dismounted, commands);
            self.signal(Signal::LeftVehicle(leaving.vehicle));
        }
    }

    pub fn leave_vehicle_in_tick(&mut self, store: &mut Entities, shared: &Shared, commands: &Outbox) {
        let goggles = self.goggles_on_leaving(store);
        self.sound_goggles(goggles.as_ref(), shared, commands);
        if let Some(vehicle) = dismount(store, shared, self, commands) {
            self.signal(Signal::LeftVehicle(vehicle));
        }
    }

    fn goggles_on_leaving(&self, store: &Entities) -> Option<Footstep> {
        let carrier = self.vehicle.and_then(|vehicle| store.get(vehicle))?;
        happy_ghast_goggles_on_leaving(carrier, self.entity_id)
    }

    fn sound_goggles(&mut self, goggles: Option<&Footstep>, shared: &Shared, commands: &Outbox) {
        let Some(step) = goggles else {
            return;
        };
        let seed = shared.world.levels[self.level_index()].sound_seeds.borrow_mut().next_long();
        let sound = Sound { source: NEUTRAL, position: step.position, volume: step.volume, pitch: step.pitch, seed };
        let (packet, fixed) = crate::game::sounds::event_packet(step.sound, &sound);
        send(commands, packet.clone());
        self.signal(Signal::Nearby { position: step.position, range: f64::from(fixed.unwrap_or_else(|| range(step.volume))), packet });
    }

    pub fn stop_riding_removed(&mut self, store: &mut Entities, shared: &Shared, commands: &Outbox) {
        let goggles = self.goggles_on_leaving(store);
        self.sound_goggles(goggles.as_ref(), shared, commands);
        if let Some(vehicle) = alight(store, self, commands) {
            let position = self.movement.body.position;
            self.dismount_to(&Dismounted { position, pose: None }, commands);
            self.signal(Signal::LeftVehicle(vehicle));
        }
    }

    pub fn take_seat(&mut self, seat: [f64; 3]) {
        self.stir();
        self.movement.body.set_position(seat);
    }

    pub fn dismount_to(&mut self, dismounted: &Dismounted<Pose>, commands: &Outbox) {
        self.stir();
        if let Some(pose) = dismounted.pose {
            self.set_pose(pose);
        }
        let relatives = Relatives::DELTA.union(Relatives::ROTATION);
        self.movement.teleport(commands, dismounted.position, [0.0; 2], relatives);
    }

    pub fn vehicle_hold(&self) -> [f64; 3] {
        let player = entity_type_id(PLAYER).expect("the player is an entity type");
        let scale = f64::from(self.attributes.scale());
        let [x, y, z] = entity_types()[player].vehicle[0];
        turned([x * scale, y * scale, z * scale], self.movement.body.rotation[0])
    }

    pub fn turn_in_vehicle(&mut self, y_rot: f32) {
        self.movement.body.rotation[0] = y_rot;
    }

    pub fn face_mount(&mut self, rotation: [f32; 2]) {
        self.movement.body.face(rotation);
    }

    pub fn snap_rotation_in_vehicle(&mut self, rotation: [f32; 2]) {
        self.movement.body.snap_rotation(rotation);
    }

    pub fn motion(&self) -> [f64; 3] {
        self.movement.body.delta
    }

    pub fn start_ride_tick(&mut self) {
        self.movement.body.delta = [0.0; 3];
    }

    pub fn finish_ride_tick(&mut self, seat: Option<[f64; 3]>, start: [f64; 3], vehicle_type: Option<usize>, commands: &Outbox, scores: &mut Scores) {
        self.stir();
        if let Some(seat) = seat {
            self.movement.body.set_position(seat);
        }
        self.movement.body.reset_fall();
        if self.vehicle.is_none() {
            return;
        }
        let moved: [f64; 3] = std::array::from_fn(|axis| self.movement.body.position[axis] - start[axis]);
        if moved == [0.0; 3] {
            return;
        }
        let distance = ((moved[0] * moved[0] + moved[1] * moved[1] + moved[2] * moved[2]).sqrt() as f32 * CENTIMETERS).round() as i32;
        if let Some(stat) = vehicle_type.and_then(riding_stat) {
            self.award_stat(stat, distance, commands, scores);
        }
    }
}

fn riding_stat(vehicle_type: usize) -> Option<Custom> {
    [(ABSTRACT_MINECART, Custom::MinecartOneCm), (ABSTRACT_BOAT, Custom::BoatOneCm), (PIG, Custom::PigOneCm), (ABSTRACT_HORSE, Custom::HorseOneCm), (STRIDER, Custom::StriderOneCm), (HAPPY_GHAST, Custom::HappyGhastOneCm), (ABSTRACT_NAUTILUS, Custom::NautilusOneCm)]
        .into_iter()
        .find_map(|(class, stat)| entity_is(vehicle_type, class).then_some(stat))
}
