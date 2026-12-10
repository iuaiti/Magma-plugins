use calcite_protocol::play;

use super::controlling::controlling_passenger;
use super::crossing::Crossing;
use super::entity::{Behavior, Entity};
use super::pistoned::simulated_on_both_sides;
use crate::game::{Game, Listener};
use crate::game::play::body::Place;
use crate::game::play::{Relatives, look_rotation};
use crate::messages::ConnectionId;

#[derive(Clone, Copy)]
struct Leap {
    change: [f64; 3],
    rotation: [f32; 2],
    relatives: Relatives,
}

impl Leap {
    fn carry(&self, (vehicle, [vehicle_y_rot, vehicle_x_rot]): ([f64; 3], [f32; 2]), (rider, [y_rot, x_rot]): ([f64; 3], [f32; 2])) -> Leap {
        let relatives = self.relatives;
        let [leap_y_rot, leap_x_rot] = self.rotation;
        let y_rot = leap_y_rot + if relatives.has_y_rot() { 0.0 } else { y_rot - vehicle_y_rot };
        let x_rot = leap_x_rot + if relatives.has_x_rot() { 0.0 } else { x_rot - vehicle_x_rot };
        let change = [0, 1, 2].map(|axis| self.change[axis] + if relatives.has_position(axis) { 0.0 } else { rider[axis] - vehicle[axis] });
        Leap { change, rotation: [y_rot, x_rot], relatives }
    }
}

impl Entity {
    pub fn teleport_packet(&self) -> Option<Vec<u8>> {
        simulated_on_both_sides(self).then(|| self.placed_packet())
    }

    fn placed_packet(&self) -> Vec<u8> {
        let body = &self.body;
        play::teleport_entity(self.id, body.position, body.delta, body.rotation, Relatives::NONE.bits(), body.on_ground)
    }
}

impl Game {
    pub(in crate::game) fn teleport_entity(
        &mut self,
        level: usize,
        id: i32,
        change: [f64; 3],
        rotation: [f32; 2],
        relatives: Relatives,
    ) {
        self.stop_entity_riding(level, id);
        let leap = Leap { change, rotation, relatives };
        self.teleport_carried(level, id, leap);
        self.send_teleport_transition(level, id, leap);
        self.finish_entity_teleport(level, id);
    }

    pub(in crate::game) fn finish_entity_teleport(&mut self, level: usize, id: i32) {
        let Some(entity) = self.entities[level].get(id) else {
            return;
        };
        if matches!(entity.behavior, Behavior::Item(_)) {
            self.merge_teleported_item(level, id);
        } else if super::pearls::is_pearl(entity) {
            self.place_entity_portal_ticket(level, id, None);
        }
    }

    fn teleport_carried(&mut self, level: usize, id: i32, leap: Leap) {
        let Some(vehicle) = self.entities[level].member_or_limb(id).filter(|vehicle| !vehicle.removed) else {
            return;
        };
        let placed = (vehicle.body.position, vehicle.body.rotation);
        for rider in vehicle.passengers.clone() {
            match self.entities[level].player_connection(rider) {
                Some(connection) => self.teleport_riding_player(level, connection, placed, leap),
                None => {
                    if let Some(passenger) = self.entities[level].get(rider) {
                        let carried = leap.carry(placed, (passenger.body.position, passenger.body.rotation));
                        self.teleport_carried(level, rider, carried);
                        self.finish_entity_teleport(level, rider);
                    }
                }
            }
        }
        if let Some(limb) = self.entities[level].limb_mut(id) {
            limb.body.teleport_to(leap.change, leap.rotation, leap.relatives);
            self.settle_limb(level, id);
            return;
        }
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        super::mob::stop_trading(entity);
        entity.body.teleport_to(leap.change, leap.rotation, leap.relatives);
        if let Behavior::Mob(mob) = &entity.behavior {
            let head = entity.body.head;
            mob.set_head(&mut entity.body, head);
        }
        entity.old_position = Some(entity.body.position);
        super::minecart::note_teleport(entity);
        super::tnt::note_teleport(entity);
        super::mob::settle_shulker(entity);
        if super::hanging::hanging(entity).is_some() || matches!(entity.behavior, Behavior::Knot(_) | Behavior::Cushion(_)) {
            entity.attach_at_position();
            entity.body.needs_sync = true;
        }
        self.entities[level].relocate(id);
        self.apply_tracking_changes(level);
        self.update_entity_waypoint(level, id);
    }

    fn teleport_riding_player(&mut self, level: usize, connection: ConnectionId, vehicle: ([f64; 3], [f32; 2]), leap: Leap) {
        let Some(peer) = self.peers.get_mut(&connection) else {
            return;
        };
        let Listener::Play(player) = &mut peer.listener else {
            return;
        };
        let carried = leap.carry(vehicle, (player.position(), player.rotation()));
        player.teleport_as_passenger(&peer.commands, carried.change, carried.rotation, carried.relatives);
        let (id, position) = (player.entity_id(), player.position());
        self.entities[level].move_player(id, position);
        self.flush_signals(connection);
    }

    fn send_teleport_transition(&mut self, level: usize, id: i32, leap: Leap) {
        let store = &self.entities[level];
        let Some(entity) = store.member_or_limb(id) else {
            return;
        };
        let peers = &self.peers;
        let hands_of = |rider: i32| {
            let connection = store.player_connection(rider)?;
            match &peers.get(&connection)?.listener {
                Listener::Play(player) => Some(player.hand_items()),
                _ => None,
            }
        };
        let controller = if matches!(entity.behavior, Behavior::Limb(_)) { None } else { controlling_passenger(entity, store, hands_of) };
        let mut riders = Vec::new();
        for &passenger in &entity.passengers {
            store.self_and_passengers(passenger, &mut riders);
        }
        let riding: Vec<(i32, ConnectionId)> =
            riders.into_iter().filter_map(|rider| store.player_connection(rider).map(|connection| (rider, connection))).collect();
        let body = &entity.body;
        for &(rider, connection) in &riding {
            let packet = if controller == Some(rider) {
                play::teleport_entity(id, leap.change, [0.0; 3], leap.rotation, leap.relatives.bits(), body.on_ground)
            } else {
                entity.placed_packet()
            };
            if let Some(peer) = peers.get(&connection) {
                crate::game::send(&peer.commands, packet);
            }
        }
        let Some(packet) = entity.teleport_packet() else {
            return;
        };
        for viewer in self.sights[level].trackers(id) {
            if riding.iter().all(|&(_, connection)| connection != *viewer)
                && let Some(peer) = peers.get(viewer)
            {
                crate::game::send(&peer.commands, packet.clone());
            }
        }
    }

    pub(in crate::game) fn teleport_riders(&mut self, level: usize, id: i32) {
        let game_time = self.shared.world.levels[level].game_time();
        let mut vehicles = vec![id];
        while let Some(vehicle) = vehicles.pop() {
            let passengers = self.entities[level].get(vehicle).map(|entity| entity.passengers.clone()).unwrap_or_default();
            for &passenger in &passengers {
                self.entities[level].position_rider(vehicle, passenger, game_time);
                self.entities[level].relocate(passenger);
            }
            vehicles.extend(passengers);
        }
        self.apply_tracking_changes(level);
    }

    pub(in crate::game) fn settle_teleported(&mut self, level: usize, id: i32) {
        let world = &self.shared.world;
        let Some(entity) = self.entities[level].member_or_limb_mut(id) else {
            return;
        };
        if !super::mob::fall_flying(entity) {
            let [x, _, z] = entity.body.delta;
            entity.body.delta = [x, 0.0, z];
            let place = Place { world, level, size: entity.size() };
            let context = entity.collision_context();
            entity.body.set_on_ground(&place, &context, true);
        }
        if let Behavior::Mob(mob) = &mut entity.behavior {
            mob.navigation.path.stop();
        }
    }

    pub(in crate::game) fn teleport_entity_across(&mut self, from: usize, id: i32, crossing: &Crossing) {
        self.stop_entity_riding(from, id);
        let Some(entity) = self.entities[from].member_or_limb(id) else {
            return;
        };
        let left = (!super::mob::fall_flying(entity)).then(|| (entity.body.clone(), entity.size(), entity.collision_context()));
        if self.move_entity_across(from, id, crossing).is_none() {
            return;
        }
        if let Some((mut body, size, context)) = left {
            let place = Place { world: &self.shared.world, level: from, size };
            body.set_on_ground(&place, &context, true);
        }
    }

    pub(in crate::game) fn entity_look_at(&mut self, level: usize, id: i32, from_eyes: bool, point: [f64; 3]) {
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        let [x, y, z] = entity.body.position;
        let eye = if from_eyes { f64::from(entity.size().eye_height) } else { 0.0 };
        let rotation = look_rotation([x, y + eye, z], point);
        entity.body.rotation = rotation;
        match &mut entity.behavior {
            Behavior::Mob(mob) => {
                mob.set_head(&mut entity.body, rotation[0]);
                let head = entity.body.head;
                let living = &mut mob.living;
                living.x_rot_o = rotation[1];
                living.y_rot_o = rotation[0];
                living.y_head_rot_o = head;
                living.y_body_rot = head;
                living.y_body_rot_o = head;
                living.look_overridden = true;
            }
            _ => entity.body.head = rotation[0],
        }
    }
}
