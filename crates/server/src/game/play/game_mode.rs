use crate::outbox::Outbox;
use calcite_protocol::play;


use super::{CREATIVE, PlayListener, SPECTATOR};
use crate::game::{Shared, send};
use crate::physics::{Mover, collide, no_collision_for};

const CHANGE_GAME_MODE: u8 = 3;
const GROUND_RANGE: f64 = 1.0;

impl PlayListener {
    pub fn change_game_mode(&mut self, game_mode: u8, commands: &Outbox, shared: &Shared) -> bool {
        if game_mode == self.game_mode {
            return false;
        }
        self.stir();
        self.carried.set_previous_game_type(self.game_mode);
        self.game_mode = game_mode;
        self.abilities.update_for(game_mode);
        if self.abilities.flying() && game_mode != SPECTATOR && self.in_range_of_ground(shared) {
            self.abilities.request_flying(false);
        }
        self.update_abilities(commands);
        if game_mode == CREATIVE {
            self.reset_impulse();
        }
        true
    }

    fn in_range_of_ground(&self, shared: &Shared) -> bool {
        let area = self.bounding_box(shared);
        let context = self.collision_context();
        if !no_collision_for(&shared.world, self.level, area, &context) {
            return false;
        }
        let mover = Mover { world: &shared.world, level: self.level, area, on_ground: false, max_up_step: 0.0, support: None, others: &[], context: &context };
        let fall = collide(&mover, [0.0, -GROUND_RANGE, 0.0])[1];
        -fall < GROUND_RANGE
    }

    pub fn announce_game_mode(&self, commands: &Outbox) {
        send(commands, play::game_event(CHANGE_GAME_MODE, f32::from(self.game_mode)));
    }

    pub(super) fn update_abilities(&mut self, commands: &Outbox) {
        send(commands, self.abilities.packet());
        let look = crate::game::effect_rules::effect_look(&self.effects);
        self.entity_data.update_invisibility(self.game_mode == SPECTATOR, self.effects.is_empty(), look);
    }

    pub fn finish_game_mode_change(&mut self, commands: &Outbox) {
        self.update_abilities(commands);
        if self.game_mode == SPECTATOR {
            self.stop_using_item();
        }
        self.entity_data.mark_effects_dirty();
    }
}
