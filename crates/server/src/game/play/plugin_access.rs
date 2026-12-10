use calcite_data::attribute_ids::{MAX_ABSORPTION, MAX_HEALTH};
use calcite_data::BlockState;
use calcite_protocol::configuration::ClientInformation;
use calcite_protocol::play;
use calcite_world::SnapshotAbilities;

use super::PlayListener;
use crate::game::{Shared, send};
use crate::outbox::Outbox;
use crate::plugin::bridge::AbilitiesUpdate;
use crate::world::blocks::Pos;

#[derive(Debug, Clone, Copy)]
pub(in crate::game) struct PendingPluginPlace {
    pub pos: Pos,
    pub block_placed: &'static str,
    pub block_placed_against: &'static str,
}

impl PlayListener {
    pub(in crate::game) fn client_information(&self) -> &ClientInformation {
        &self.information
    }

    pub(in crate::game) fn client_brand(&self) -> &str {
        self.debug.brand().unwrap_or("vanilla")
    }

    pub(in crate::game) fn selected_hotbar_slot(&self) -> u8 {
        u8::try_from(self.inventory.selected_slot().clamp(0, 8)).unwrap_or(0)
    }

    pub(in crate::game) fn health_value(&self) -> f32 {
        self.entity_data.health()
    }

    pub(in crate::game) fn max_health_value(&self) -> f32 {
        self.attributes.value(MAX_HEALTH) as f32
    }

    pub(in crate::game) fn absorption_value(&self) -> f32 {
        self.entity_data.absorption()
    }

    pub(in crate::game) fn freeze_ticks_value(&self) -> i32 {
        self.entity_data.ticks_frozen()
    }

    pub(in crate::game) fn set_freeze_ticks_live(&mut self, ticks: i32) {
        self.entity_data.set_ticks_frozen(ticks);
    }

    pub(in crate::game) fn food_snapshot(&self) -> (u8, f32, f32) {
        (
            u8::try_from(self.food.level().clamp(0, 20)).unwrap_or(0),
            self.food.saturation(),
            self.food.exhaustion(),
        )
    }

    pub(in crate::game) fn set_food_live(
        &mut self,
        commands: &Outbox,
        level: Option<i32>,
        saturation: Option<f32>,
        exhaustion: Option<f32>,
    ) {
        if let Some(level) = level {
            self.food.set_level(level);
        }
        if let Some(saturation) = saturation {
            self.food.set_saturation(saturation);
        }
        if let Some(exhaustion) = exhaustion {
            self.food.set_exhaustion(exhaustion);
        }
        self.vitals
            .force_send_health(commands, &self.entity_data, &self.food);
    }

    pub(in crate::game) fn experience_snapshot(&self) -> (i32, f32, i32) {
        let (progress, level, _) = self.vitals.experience();
        (level, progress, self.vitals.experience_points())
    }

    pub(in crate::game) fn set_experience_progress_live(&mut self, progress: f32) {
        self.vitals.set_experience_progress(progress);
    }

    pub(in crate::game) fn force_sync_experience(&mut self, commands: &Outbox) {
        self.vitals.force_send_experience(commands);
    }

    pub(in crate::game) fn set_health_live(&mut self, commands: &Outbox, health: f32) {
        let max = self.max_health_value();
        self.entity_data.set_health(health.max(0.0).min(max));
        self.vitals
            .force_send_health(commands, &self.entity_data, &self.food);
    }

    pub(in crate::game) fn heal_live(&mut self, commands: &Outbox, amount: f32) {
        let max = self.max_health_value();
        super::vitals::heal(&mut self.entity_data, amount, max);
        self.vitals
            .force_send_health(commands, &self.entity_data, &self.food);
    }

    pub(in crate::game) fn set_max_health_live(&mut self, commands: &Outbox, max_health: f32) {
        self.attributes
            .set_base(MAX_HEALTH, f64::from(max_health.max(1.0e-4)));
        let max = self.max_health_value();
        if self.entity_data.health() > max {
            self.entity_data.set_health(max);
        }
        if let Some(packet) = self.attributes.syncable(self.entity_id) {
            send(commands, packet);
        }
        self.vitals
            .force_send_health(commands, &self.entity_data, &self.food);
    }

    pub(in crate::game) fn set_absorption_live(&mut self, absorption: f32) {
        let max = self.attributes.value(MAX_ABSORPTION) as f32;
        self.entity_data
            .set_absorption(absorption.max(0.0).min(max));
    }

    pub(in crate::game) fn abilities_snapshot(&self) -> SnapshotAbilities {
        self.abilities.snapshot()
    }

    pub(in crate::game) fn update_abilities_live(
        &mut self,
        commands: &Outbox,
        update: &AbilitiesUpdate,
    ) {
        if let Some(val) = update.invulnerable {
            self.abilities.set_invulnerable(val);
        }
        if let Some(val) = update.flying {
            self.abilities.set_flying(val);
        }
        if let Some(val) = update.allow_flying {
            self.abilities.set_may_fly(val);
        }
        if let Some(val) = update.creative {
            self.abilities.set_instabuild(val);
        }
        if let Some(val) = update.allow_modify_world {
            self.abilities.set_may_build(val);
        }
        if let Some(val) = update.fly_speed {
            self.abilities.set_flying_speed(val);
        }
        if let Some(val) = update.walk_speed {
            self.abilities.set_walking_speed(val);
        }
        send(commands, self.abilities.packet());
    }

    pub(in crate::game) fn send_transient_block_update(
        &mut self,
        commands: &Outbox,
        pos: Pos,
        state: BlockState,
    ) {
        self.send_in_order(
            commands,
            play::block_update(play::pack_position(pos), i32::from(state.id())),
        );
    }

    pub(in crate::game) fn resend_block_at(&mut self, commands: &Outbox, shared: &Shared, pos: Pos) {
        let level = &shared.world.levels[self.level];
        self.resend_block(commands, level, pos);
    }

    pub(in crate::game) fn set_pending_plugin_break(&mut self, pos: Pos) {
        self.pending_plugin_break = Some(pos);
    }

    pub(in crate::game) fn take_pending_plugin_break(&mut self) -> Option<Pos> {
        self.pending_plugin_break.take()
    }

    pub(in crate::game) fn set_approved_plugin_break(&mut self, pos: Pos, should_drop: bool) {
        self.approved_plugin_break = Some((pos, should_drop));
    }

    pub(in crate::game) fn clear_approved_plugin_break(&mut self) {
        self.approved_plugin_break = None;
    }

    pub(in crate::game) fn consume_approved_plugin_break(&mut self, pos: Pos) -> Option<bool> {
        if let Some((approved_pos, should_drop)) = self.approved_plugin_break
            && approved_pos == pos
        {
            self.approved_plugin_break = None;
            Some(should_drop)
        } else {
            None
        }
    }

    pub(in crate::game) fn set_pending_plugin_place(&mut self, place: PendingPluginPlace) {
        self.pending_plugin_place = Some(place);
    }

    pub(in crate::game) fn take_pending_plugin_place(&mut self) -> Option<PendingPluginPlace> {
        self.pending_plugin_place.take()
    }

    pub(in crate::game) fn set_approved_plugin_place(&mut self, pos: Option<Pos>) {
        self.approved_plugin_place = pos;
    }

    pub(in crate::game) fn consume_approved_plugin_place(&mut self, pos: Pos) -> bool {
        if self.approved_plugin_place == Some(pos) {
            self.approved_plugin_place = None;
            true
        } else {
            false
        }
    }
}
