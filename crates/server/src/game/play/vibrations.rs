use calcite_data::{BlockState, GameEvent};

use super::PlayListener;
use super::sight::Signal;
use crate::world::game_events::{Context, Source};

pub const ITEM_INTERACT_START: &str = "minecraft:item_interact_start";
pub const ITEM_INTERACT_FINISH: &str = "minecraft:item_interact_finish";

impl PlayListener {
    pub fn vibration_source(&self) -> Source {
        Source {
            uuid: self.profile.id,
            spectator: self.is_spectator(),
            stepping_carefully: self.entity_data.shift_key_down(),
            dampens_vibrations: false,
            projectile_owner: None,
            player: Some(self.profile.id),
            last_damager: None,
            stale: false,
        }
    }

    pub(in crate::game) fn vibrate(&mut self, event: &str) {
        self.vibrate_on(GameEvent::named(event), self.position(), None);
    }

    pub(in crate::game) fn vibrate_on(&mut self, event: GameEvent, position: [f64; 3], affected: Option<BlockState>) {
        let context = Context::of(Some(self.vibration_source()), affected);
        self.signal_between_moves(Signal::GameEvent(event, position, context));
    }
}
