use crate::outbox::Outbox;
use calcite_protocol::play;

use super::PlayListener;
use crate::game::commands::{Commands, enabled_features};
use crate::game::send;

const PERMISSION_EVENT_BASE: u8 = 24;

pub fn send_permission_level(commands: &Outbox, entity_id: i32, level: u8, registry: &Commands) {
    send(commands, play::entity_event(entity_id, PERMISSION_EVENT_BASE + level));
    send(commands, play::commands(&registry.command_tree_packet(level, enabled_features())));
}

impl PlayListener {
    pub fn send_permission_level(&self, commands: &Outbox, level: u8, registry: &Commands) {
        send_permission_level(commands, self.entity_id, level, registry);
    }
}
