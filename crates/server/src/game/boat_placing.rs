use calcite_data::{ItemUseRule, item_interaction};
use calcite_items::ItemStack;
use calcite_java::mth::wrap_degrees;
use calcite_protocol::play::UseItemRequest;

use super::Game;
use super::entities::hanging::horizontal_index;
use super::entities::pushing::pushable;
use super::entities::{Behavior, Entity, collidable, create_entity, pickable};
use super::spawn_eggs::egg_type;
use super::play::EntityRoom;
use super::play::body::view_vector;
use crate::messages::ConnectionId;
use crate::world::dispensing::{Outcome, Source};

const PICK_RANGE: f64 = 5.0;
const PLACE_RANGE: f64 = 8.0;
const PLACE_MARGIN: f64 = 2.0;
const DISPENSER_LIP: f64 = 0.5625;
const DISPENSED_RISE: f32 = 1.125;
const QUARTER_TURN: f32 = 90.0;

impl Game {
    pub(super) fn boat_room(&self, origin: ConnectionId, request: &UseItemRequest) -> EntityRoom {
        let Some(player) = self.player(origin) else {
            return EntityRoom::default();
        };
        if item_interaction(player.held_in(request.hand).item).use_rule != ItemUseRule::Boat {
            return EntityRoom::default();
        }
        let level = player.level_index();
        let view = view_vector(wrap_degrees(request.pitch), wrap_degrees(request.yaw));
        let own = player.bounding_box(&self.shared);
        let picking = own.expand_towards(view.map(|axis| axis * PICK_RANGE)).inflate([1.0; 3]);
        let placing = own.expand_towards(view.map(|axis| axis * PLACE_RANGE)).inflate([PLACE_MARGIN; 3]);
        let store = &self.entities[level];
        let mut room = EntityRoom::default();
        for (connection, other) in self.in_game().filter(|(_, other)| other.level_index() == level && other.is_alive() && !other.is_spectator()) {
            let area = other.bounding_box(&self.shared);
            if connection != origin && area.intersects(&picking) {
                room.pickables.push(area);
            }
            if area.intersects(&placing) && other.pushable(&self.shared) {
                room.blockers.push(area);
            }
        }
        room.pickables.extend(store.search(&picking).into_iter().filter_map(|id| store.get(id)).filter(|entity| pickable(entity)).map(Entity::bounding_box));
        room.pickables.extend(store.limbs().map(Entity::bounding_box).filter(|area| area.intersects(&picking)));
        room.blockers.extend(
            store.search(&placing).into_iter().filter_map(|id| store.get(id)).filter(|entity| pushable(entity, &self.shared.world, level) || collidable(entity)).map(Entity::bounding_box),
        );
        room
    }
}

impl Game {
    pub(in crate::game) fn dispense_boat(&mut self, level: usize, source: Source, stack: &mut ItemStack) -> Outcome {
        let Some(kind) = egg_type(stack) else {
            return Outcome::Failure;
        };
        let world = &self.shared.world.levels[level];
        let front = source.target();
        let below = [front[0], front[1] - 1, front[2]];
        let lift = if world.fluid(front).kind().is_water() {
            1.0
        } else if world.block(front).is_air() && world.fluid(below).kind().is_water() {
            0.0
        } else {
            return Outcome::Failure;
        };
        let Some(mut boat) = create_entity(kind, self.shared.next_entity_id()).filter(|boat| matches!(boat.behavior, Behavior::Boat(_))) else {
            return Outcome::Failure;
        };
        let step = source.facing.offset().map(f64::from);
        let outside = DISPENSER_LIP + f64::from(boat.definition().width) / 2.0;
        let center = source.pos.map(|axis| f64::from(axis) + 0.5);
        boat.body.position = [center[0] + step[0] * outside, center[1] + step[1] * f64::from(DISPENSED_RISE) + lift, center[2] + step[2] * outside];
        boat.apply_stack_config(stack);
        boat.body.rotation[0] = (horizontal_index(source.facing) & 3) as f32 * QUARTER_TURN;
        self.add_with_uuid(level, boat);
        stack.count -= 1;
        Outcome::Success
    }
}
