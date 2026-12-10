use calcite_data::GameEvent;
use calcite_protocol::play;
use calcite_random::RandomSource;

use super::super::PlayListener;
use super::super::interaction::within;
use super::super::relative::Relatives;
use super::super::sight::Signal;
use super::Stage;
use super::sounds::registered;
use crate::game::random_teleport::{
    ATTEMPTS, DIRECTIONAL_PARTICLES, Destination, Hard, NOT_TELEPORTED_TO, TELEPORT_EVENT, block_pos, find_landing, pack_difference, random_target,
};
use crate::game::send;
use crate::game::sounds::PLAYERS;
use crate::world::interaction::has_tag;

const TELEPORT_SOUND: &str = "minecraft:item.chorus_fruit.teleport";
const EVENT_RANGE: f64 = 64.0;
const TELEPORT_GAME_EVENT: &str = "minecraft:teleport";

impl PlayListener {
    pub(super) fn teleport_randomly<'b>(&mut self, diameter: f32, directional: bool, context: &mut impl Stage<'b>) {
        for _ in 0..ATTEMPTS {
            let draw = [self.random.next_double(), self.random.next_double(), self.random.next_double()];
            let target = random_target(&context.shared().world.levels[self.level], self.movement.body.position, draw, diameter);
            if self.vehicle.is_some() {
                context.stop_riding(self);
            }
            let old = self.movement.body.position;
            if self.random_teleport(target, context) {
                self.vibrate_on(GameEvent::named(TELEPORT_GAME_EVENT), old, None);
                if !self.silent() {
                    let sound = registered(TELEPORT_SOUND);
                    self.sound_for_all(sound, PLAYERS, 1.0, 1.0, context);
                }
                if directional {
                    let origin = block_pos(old);
                    let data = pack_difference(origin, block_pos(self.movement.body.position));
                    self.level_event_nearby(DIRECTIONAL_PARTICLES, origin, data, context);
                }
                self.movement.body.reset_fall();
                self.reset_impulse();
                return;
            }
        }
    }

    fn random_teleport<'b>(&mut self, target: [f64; 3], context: &mut impl Stage<'b>) -> bool {
        let shared = context.shared();
        let hard = context.entities().map_or(Hard::Boxes(&self.store_facts.hard_colliders), Hard::Store);
        let destination = Destination { world: &shared.world, level: self.level, size: self.dimensions(shared), hard };
        let Some(target) = find_landing(&destination, target, |state| has_tag(state, NOT_TELEPORTED_TO)) else {
            return false;
        };
        let rotation = Relatives::ROTATION.union(Relatives::direction([true; 3]));
        self.teleport(shared, context.commands(), target, [0.0, 0.0], rotation);
        let event = play::entity_event(self.entity_id, TELEPORT_EVENT);
        send(context.commands(), event.clone());
        self.signal(Signal::ToTrackers(event));
        true
    }

    fn level_event_nearby<'b>(&mut self, kind: i32, pos: [i32; 3], data: i32, context: &mut impl Stage<'b>) {
        let packet = play::level_event(kind, play::pack_position(pos), data, false);
        let position = pos.map(f64::from);
        if within(self.movement.body.position, position, EVENT_RANGE) {
            send(context.commands(), packet.clone());
        }
        self.signal(Signal::Nearby {
            position,
            range: EVENT_RANGE,
            packet,
        });
    }
}
