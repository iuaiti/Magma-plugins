use calcite_math::JavaFloat;
use calcite_data::game_rule_ids::PLAYERS_NETHER_PORTAL_DEFAULT_DELAY;
use calcite_java::double_to_string;
use calcite_physics::CollisionContext;
use calcite_java::mth::wrap_degrees;
use calcite_protocol::Component;
use calcite_protocol::play::MovePlayer;

use super::super::body::{Landing, Physique, Place};
use super::super::relative::Relatives;
use super::{Moved, Movement, Situation, Step, Stride};
use crate::game::translatable;
use crate::physics::{Aabb, Walker, collides_with_anything_new, length_squared, no_collision_for, no_entity_collision};

const Y: usize = 1;
const MAX_HORIZONTAL: f64 = 3.0e7;
const MAX_VERTICAL: f64 = 2.0e7;
const MAX_PACKETS_PER_TICK: i32 = 5;
const METERS_PER_PACKET: f32 = 100.0;
const GLIDING_METERS_PER_PACKET: f32 = 300.0;
const WRONG_MOVEMENT: f64 = 0.0625;
const KNOWN_MOVEMENT: f32 = 1.0e-5;
const SLEEPING_DRIFT: f64 = 1.0;
const CREATIVE: u8 = 1;
pub(super) const SPECTATOR: u8 = 3;

impl Movement {
    pub fn accept_teleport(
        &mut self,
        situation: &Situation,
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
    ) -> Result<Step, Component> {
        if id != self.awaiting_teleport {
            return Ok(Step::Moved(Moved::Stayed));
        }
        let Some(awaiting) = self.awaiting_position.filter(|_| !invalid(position, rotation)) else {
            return Err(invalid_movement());
        };
        let current = self.body.rotation;
        self.body.snap_to(awaiting, current);
        self.last_good = awaiting;
        self.changing_dimension = false;
        self.awaiting_position = None;
        Ok(self.change_position(situation, position, rotation, false, false))
    }

    pub fn handle(&mut self, situation: &Situation, request: &MovePlayer) -> Result<Step, Component> {
        if invalid(
            request.position.unwrap_or([0.0; 3]),
            request.rotation.unwrap_or([0.0; 2]),
        ) {
            return Err(invalid_movement());
        }
        if request.position.is_some() {
            if self.received_position_this_tick {
                return Err(invalid_movement());
            }
            self.received_position_this_tick = true;
        }
        if self.won_game {
            return Ok(Step::Moved(Moved::Stayed));
        }
        if self.tick_count == 0 {
            self.reset_position();
        }
        if !self.client_loaded() {
            return Ok(Step::Moved(Moved::Stayed));
        }
        let rotation = request.rotation.unwrap_or(self.body.rotation);
        if self.update_awaiting_teleport(situation) {
            self.body
                .snap_rotation([wrap_degrees(rotation[0]), wrap_degrees(rotation[1])]);
            return Ok(Step::Moved(Moved::Stayed));
        }
        let position = request.position.unwrap_or(self.body.position);
        Ok(self.change_position(
            situation,
            position,
            rotation,
            request.on_ground,
            request.horizontal_collision,
        ))
    }

    fn change_position(
        &mut self,
        situation: &Situation,
        [x, y, z]: [f64; 3],
        [y_rot, x_rot]: [f32; 2],
        on_ground: bool,
        horizontal_collision: bool,
    ) -> Step {
        let target = [
            x.java_clamp(-MAX_HORIZONTAL, MAX_HORIZONTAL),
            y.java_clamp(-MAX_VERTICAL, MAX_VERTICAL),
            z.java_clamp(-MAX_HORIZONTAL, MAX_HORIZONTAL),
        ];
        let target_rotation = [wrap_degrees(y_rot), wrap_degrees(x_rot)];
        if situation.passenger {
            let position = self.body.position;
            self.body.snap_to(position, target_rotation);
            return Step::Moved(Moved::Accepted { active: false, delta: [0.0; 3] });
        }
        let from_first = difference(target, self.first_good);
        if situation.sleeping {
            if length_squared(from_first) > SLEEPING_DRIFT {
                let position = self.body.position;
                self.teleport(situation.commands, position, target_rotation, Relatives::NONE);
            }
            return Step::Moved(Moved::Stayed);
        }
        if situation.runs_normally && self.moved_too_quickly(situation, from_first) {
            let (position, rotation) = (self.body.position, self.body.rotation);
            self.teleport(situation.commands, position, rotation, Relatives::NONE);
            return Step::Moved(Moved::Stayed);
        }
        let stride = Stride { target, rotation: target_rotation, on_ground, horizontal_collision };
        if self.body.on_ground && !on_ground && difference(target, self.last_good)[Y] > 0.0 {
            self.body.jump_from_ground(&situation.place, &situation.physique);
            return Step::Jumped(stride);
        }
        Step::Moved(self.stride(situation, &stride))
    }

    pub fn stride(&mut self, situation: &Situation, stride: &Stride) -> Moved {
        let Stride { target, rotation: target_rotation, on_ground, horizontal_collision } = *stride;
        let (place, physique) = (&situation.place, &situation.physique);
        let start = self.body.position;
        let old_area = self.body.area(place.size);
        let step = difference(target, self.last_good);
        let moved_upwards = step[Y] > 0.0;
        let stands_on_something = self.body.vertical_collision_below;
        self.body.move_by(place, physique, step);
        if on_ground && !stands_on_something {
            self.force_send_support_blocks(situation);
        }
        let mut miss = difference(target, self.body.position);
        miss[Y] = 0.0;
        let spectator = situation.game_mode == SPECTATOR;
        let fail = !self.changing_dimension
            && length_squared(miss) > WRONG_MOVEMENT
            && situation.game_mode != CREATIVE
            && !spectator
            && !situation.impulse_grace;
        if fail {
            situation.journal.warn(format!("{} moved wrongly!", situation.name));
        }
        let context = self.body.collision_context(physique);
        let accepted = spectator
            || (!fail || !(no_collision_for(place.world, place.level, old_area, &context) && no_entity_collision(&old_area, &self.body.colliders)))
                && !self.collides_with_anything_new(place, physique, &old_area, target);
        if !accepted {
            self.teleport(situation.commands, start, target_rotation, Relatives::NONE);
            let back = difference(self.body.position, start);
            self.landing = self.check_fall(situation, back, on_ground);
            self.body.remove_latest_movement();
            return Moved::Stayed;
        }
        self.body.snap_to(target, target_rotation);
        self.client_is_floating = self.floats(situation, step[Y], stands_on_something);
        let client_delta = difference(self.body.position, start);
        self.body
            .set_on_ground_with_movement(place, &self.body.collision_context(&situation.physique), on_ground, horizontal_collision, client_delta);
        self.landing = self.check_fall(situation, client_delta, on_ground);
        if moved_upwards && self.landing.is_none() {
            self.body.reset_fall();
        }
        self.last_good = self.body.position;
        self.note_known_movement(client_delta);
        Moved::Accepted {
            active: length_squared(client_delta) > f64::from(KNOWN_MOVEMENT),
            delta: client_delta,
        }
    }

    fn moved_too_quickly(&mut self, situation: &Situation, from_first: [f64; 3]) -> bool {
        self.received_move_packets += 1;
        let mut packets = self.received_move_packets - self.known_move_packets;
        if packets > MAX_PACKETS_PER_TICK {
            packets = 1;
        }
        let gliding = situation.physique.fall_flying();
        if self.changing_dimension || !situation.movement_check || gliding && !situation.elytra_movement_check {
            return false;
        }
        let expected = length_squared(self.body.delta);
        let meters = if gliding { GLIDING_METERS_PER_PACKET } else { METERS_PER_PACKET };
        let allowed = f64::from(meters * packets as f32);
        if length_squared(from_first) - expected <= allowed {
            return false;
        }
        let [dx, dy, dz] = from_first.map(double_to_string);
        situation.journal.warn(format!("{} moved too quickly! {dx},{dy},{dz}", situation.name));
        true
    }

    fn check_fall(&mut self, situation: &Situation, movement: [f64; 3], on_ground: bool) -> Option<Landing> {
        let context = self.body.collision_context(&situation.physique);
        if movement[Y] < 0.0 {
            self.reset_fall_on_crossing(situation, &context, movement);
        }
        if self.body.touching_unloaded_chunk(&situation.place) {
            return None;
        }
        let multiplier = self.wetness.contact.fall_distance_multiplier();
        self.body.check_fall(&situation.place, &context, movement, on_ground, multiplier)
    }

    fn reset_fall_on_crossing(&mut self, situation: &Situation, context: &CollisionContext, movement: [f64; 3]) {
        let place = &situation.place;
        let to = self.body.position;
        let from = difference(to, movement);
        let walker = Walker { world: place.world, level: place.level, size: place.size, context };
        let instant_nether_portals = place.world.rules.int(PLAYERS_NETHER_PORTAL_DEFAULT_DELAY) == 0;
        let crossing = walker.crossing((from, to), instant_nether_portals);
        if crossing.resets_fall {
            self.body.reset_fall();
        }
        for kind in crossing.fluids {
            self.wetness.contact.visited_during_movement(kind);
        }
    }

    fn collides_with_anything_new(&self, place: &Place, physique: &Physique, old_area: &Aabb, target: [f64; 3]) -> bool {
        let new_area = self.body.area(place.size).moved(difference(target, self.body.position));
        let context = self.body.pre_move_context(physique, old_area.min[Y]);
        collides_with_anything_new(place.world, place.level, &self.body.colliders, (old_area, &new_area), &context)
    }
}

pub(in crate::game::play) fn invalid(position: [f64; 3], rotation: [f32; 2]) -> bool {
    position.iter().any(|value| value.is_nan()) || rotation.iter().any(|value| !value.is_finite())
}

fn invalid_movement() -> Component {
    translatable("multiplayer.disconnect.invalid_player_movement")
}

fn difference(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|axis| first[axis] - second[axis])
}
