use calcite_data::attribute_ids::{MAX_ABSORPTION, MAX_HEALTH};
use calcite_data::{BlockState, CookingKind, mob_effects, registry};
use calcite_items::{EquipmentSlot, ItemStack, Patch};
use calcite_nbt::Tag;
use calcite_protocol::configuration::ClientInformation;
use calcite_protocol::{Property, play};
use calcite_world::{SnapshotAbilities, StatKey};

use super::chatting::Followup;
use super::item_use::cooldown_group;
use super::menu::{Acting, Kind, Station, encoded};
use super::scores::Scores;
use super::{CREATIVE, PlayListener};
use crate::game::component::{self, Decoding};
use crate::game::scoreboard::Scoreboard;
use crate::game::{Shared, send};
use crate::outbox::Outbox;
use crate::plugin::bindings::generated::pumpkin::plugin::screens::Screen;
use crate::plugin::bridge::{
    AbilitiesUpdate, AttributeModifierWire, AttributeWire, PlayerEquipSlot, StatusEffectWire,
};
use crate::plugin::host_gui::screen_to_id;
use crate::world::blocks::Pos;

#[derive(Debug, Clone, Copy)]
pub(in crate::game) struct PendingPluginPlace {
    pub pos: Pos,
    pub block_placed: &'static str,
    pub block_placed_against: &'static str,
}

impl PlayListener {
    pub(in crate::game) fn statistic_value(&self, key: StatKey) -> i32 {
        self.stats.value(key)
    }

    pub(in crate::game) fn set_statistic_value(&mut self, key: StatKey, value: i32) {
        self.stats.set_value(key, value);
    }

    pub(in crate::game) fn statistics_packet(&mut self) -> Vec<u8> {
        self.stats.award_packet()
    }

    pub(in crate::game) fn client_information(&self) -> &ClientInformation {
        &self.information
    }

    pub(in crate::game) fn client_brand(&self) -> &str {
        self.debug.brand().unwrap_or("vanilla")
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

    pub(in crate::game) fn exp_to_level(&self) -> i32 {
        self.vitals.experience_needed()
    }

    pub(in crate::game) fn swing_hand_live(&mut self, commands: &Outbox, offhand: bool) {
        let hand = if offhand {
            super::swing::OFF_HAND
        } else {
            super::swing::MAIN_HAND
        };
        self.swing(commands, hand, super::swing::SwingAnimation::DEFAULT);
    }

    pub(in crate::game) fn send_health_live(&mut self, commands: &Outbox) {
        self.vitals
            .force_send_health(commands, &self.entity_data, &self.food);
    }

    pub(in crate::game) fn last_death_location(&self) -> Option<(String, [i32; 3])> {
        self.combat
            .last_death
            .as_ref()
            .map(|place| (place.dimension.clone(), place.position))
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

    pub(in crate::game) fn resend_block_at(
        &mut self,
        commands: &Outbox,
        shared: &Shared,
        pos: Pos,
    ) {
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

    pub(in crate::game) fn effects_snapshot(&self) -> Vec<StatusEffectWire> {
        let defs = mob_effects();
        self.effects
            .iter()
            .filter_map(|instance| {
                let def = defs.get(instance.effect)?;
                Some(StatusEffectWire {
                    effect_name: def.name.to_owned(),
                    duration: if instance.duration < 0 {
                        u32::MAX
                    } else {
                        instance.duration as u32
                    },
                    amplifier: u8::try_from(instance.amplifier.clamp(0, 255)).unwrap_or(0),
                    ambient: instance.ambient,
                    show_particles: instance.visible,
                    show_icon: instance.show_icon,
                })
            })
            .collect()
    }

    pub(in crate::game) fn effect_snapshot(&self, effect: usize) -> Option<StatusEffectWire> {
        let instance = self.effects.get(effect)?;
        let def = mob_effects().get(instance.effect)?;
        Some(StatusEffectWire {
            effect_name: def.name.to_owned(),
            duration: if instance.duration < 0 {
                u32::MAX
            } else {
                instance.duration as u32
            },
            amplifier: u8::try_from(instance.amplifier.clamp(0, 255)).unwrap_or(0),
            ambient: instance.ambient,
            show_particles: instance.visible,
            show_icon: instance.show_icon,
        })
    }

    pub(in crate::game) fn set_respawn_location_live(&mut self, dimension: String, pos: [i32; 3]) {
        let spawn = super::respawn::respawn_data(dimension, pos, [0.0, 0.0]);
        self.carried.set_respawn(&spawn, true);
    }

    pub(in crate::game) fn set_respawn_location_full_live(
        &mut self,
        dimension: String,
        pos: [i32; 3],
        yaw: f32,
        pitch: f32,
        forced: bool,
    ) {
        let spawn = super::respawn::respawn_data(dimension, pos, [yaw, pitch]);
        self.carried.set_respawn(&spawn, forced);
    }

    pub(in crate::game) fn clear_respawn_location_live(&mut self) {
        self.carried.clear_respawn();
    }

    pub(in crate::game) fn respawn_full_snapshot(&self) -> Option<(String, [i32; 3], f32, f32)> {
        self.respawn_config()
            .map(|cfg| (cfg.dimension, cfg.position, cfg.yaw, cfg.pitch))
    }

    pub(in crate::game) fn respawn_location_snapshot(&self) -> Option<[f64; 3]> {
        self.respawn_config().map(|cfg| cfg.position.map(f64::from))
    }

    pub(in crate::game) fn set_velocity_live(&mut self, commands: &Outbox, velocity: [f64; 3]) {
        self.movement.body.delta = velocity;
        send(commands, play::set_entity_motion(self.entity_id, velocity));
    }

    pub(in crate::game) fn apply_knockback_live(
        &mut self,
        commands: &Outbox,
        strength: f64,
        x: f64,
        z: f64,
    ) {
        let len_sq = x * x + z * z;
        if strength <= 0.0 || !strength.is_finite() || !len_sq.is_finite() {
            return;
        }
        let scale = if len_sq > 1.0e-12 {
            strength / len_sq.sqrt()
        } else {
            0.0
        };
        let mut delta = self.movement.body.delta;
        delta[0] = delta[0] * 0.5 - x * scale;
        delta[1] = (delta[1] * 0.5 + strength).min(0.4);
        delta[2] = delta[2] * 0.5 - z * scale;
        self.movement.body.delta = delta;
        send(commands, play::set_entity_motion(self.entity_id, delta));
    }

    pub(in crate::game) fn send_initial_server_links_if_any(
        &self,
        commands: &Outbox,
        links: Option<&[crate::plugin::bridge::ServerLinkWire]>,
    ) {
        let Some(links) = links else {
            return;
        };
        let encoded: Vec<(play::ServerLinkLabel<'_>, &str)> = links
            .iter()
            .map(|entry| {
                let label = match (&entry.known_id, &entry.custom_label) {
                    (Some(id), _) => play::ServerLinkLabel::Known(*id),
                    (None, Some(tag)) => play::ServerLinkLabel::Custom(tag),
                    (None, None) => play::ServerLinkLabel::Known(0),
                };
                (label, entry.url.as_str())
            })
            .collect();
        if let Ok(packet) = play::server_links(&encoded) {
            send(commands, packet);
        }
    }

    pub(in crate::game) fn sync_equipment_live(&mut self, commands: &Outbox) -> Vec<Vec<u8>> {
        let detected =
            self.equipment
                .detect_changes(self.entity_id, &self.inventory, &mut self.attributes);
        if let Some(attr_packet) = self.attributes.syncable(self.entity_id) {
            send(commands, attr_packet);
        }
        detected.packets
    }

    pub(in crate::game) fn inventory_slot(&self, slot: usize) -> Option<ItemStack> {
        (slot < 36)
            .then(|| self.inventory.get(slot).filter(|s| !s.is_empty()).cloned())
            .flatten()
    }

    fn finish_inventory_edit(&mut self, commands: &Outbox, shared: &Shared) -> Vec<Vec<u8>> {
        self.send_all_inventory_data(commands, shared);
        self.sync_equipment_live(commands)
    }

    pub(in crate::game) fn set_inventory_slot_raw(
        &mut self,
        slot: usize,
        stack: Option<ItemStack>,
    ) {
        if slot < 36 {
            self.inventory.set(slot, stack.filter(|s| !s.is_empty()));
        }
    }

    pub(in crate::game) fn set_inventory_slot_live(
        &mut self,
        commands: &Outbox,
        shared: &Shared,
        slot: usize,
        stack: Option<ItemStack>,
    ) -> Vec<Vec<u8>> {
        if slot >= 36 {
            return Vec::new();
        }
        self.set_inventory_slot_raw(slot, stack);
        self.finish_inventory_edit(commands, shared)
    }

    fn equip_slot_to_calcite(slot: PlayerEquipSlot) -> EquipmentSlot {
        match slot {
            PlayerEquipSlot::MainHand => EquipmentSlot::MainHand,
            PlayerEquipSlot::OffHand => EquipmentSlot::OffHand,
            PlayerEquipSlot::Helmet => EquipmentSlot::Head,
            PlayerEquipSlot::Chestplate => EquipmentSlot::Chest,
            PlayerEquipSlot::Leggings => EquipmentSlot::Legs,
            PlayerEquipSlot::Boots => EquipmentSlot::Feet,
        }
    }

    pub(in crate::game) fn equip_slot(&self, slot: PlayerEquipSlot) -> Option<ItemStack> {
        self.inventory
            .item_by_slot(Self::equip_slot_to_calcite(slot))
            .filter(|s| !s.is_empty())
            .cloned()
    }

    pub(in crate::game) fn set_equip_slot_live(
        &mut self,
        commands: &Outbox,
        shared: &Shared,
        slot: PlayerEquipSlot,
        stack: Option<ItemStack>,
    ) -> Vec<Vec<u8>> {
        let eq_slot = Self::equip_slot_to_calcite(slot);
        self.inventory
            .set_item_by_slot(eq_slot, stack.filter(|s| !s.is_empty()));
        self.finish_inventory_edit(commands, shared)
    }

    pub(in crate::game) fn set_selected_slot_live(
        &mut self,
        commands: &Outbox,
        slot: u8,
    ) -> Vec<Vec<u8>> {
        if !self.inventory.select(i16::from(slot)) {
            return Vec::new();
        }
        send(commands, play::set_held_slot(i32::from(slot)));
        self.sync_equipment_live(commands)
    }

    pub(in crate::game) fn send_held_slot_packet(&self, commands: &Outbox) {
        send(
            commands,
            play::set_held_slot(self.inventory.selected_slot()),
        );
    }

    pub(in crate::game) fn clear_main_inventory_live(
        &mut self,
        commands: &Outbox,
        shared: &Shared,
    ) -> Vec<Vec<u8>> {
        for slot in 0..36 {
            self.inventory.set(slot, None);
        }
        self.finish_inventory_edit(commands, shared)
    }

    pub(in crate::game) fn clear_armor_live(
        &mut self,
        commands: &Outbox,
        shared: &Shared,
    ) -> Vec<Vec<u8>> {
        for slot in [
            EquipmentSlot::Head,
            EquipmentSlot::Chest,
            EquipmentSlot::Legs,
            EquipmentSlot::Feet,
        ] {
            self.inventory.set_item_by_slot(slot, None);
        }
        self.finish_inventory_edit(commands, shared)
    }

    pub(in crate::game) fn clear_all_inventory_live(
        &mut self,
        commands: &Outbox,
        shared: &Shared,
    ) -> Vec<Vec<u8>> {
        for slot in 0..self.inventory.size() {
            self.inventory.set(slot, None);
        }
        self.finish_inventory_edit(commands, shared)
    }

    pub(in crate::game) fn ender_items_snapshot(&self) -> Vec<Option<ItemStack>> {
        self.carried
            .ender_items()
            .iter()
            .map(|opt| opt.as_ref().filter(|s| !s.is_empty()).cloned())
            .collect()
    }

    pub(in crate::game) fn ender_item_at(&self, slot: usize) -> Option<ItemStack> {
        self.carried
            .ender_items()
            .get(slot)
            .and_then(|opt| opt.as_ref())
            .filter(|s| !s.is_empty())
            .cloned()
    }

    pub(in crate::game) fn set_ender_item_at(&mut self, slot: usize, stack: Option<ItemStack>) {
        if slot < self.carried.ender_items().len() {
            self.carried
                .set_ender_item(slot, stack.filter(|s| !s.is_empty()));
        }
    }

    pub(in crate::game) fn clear_ender_items(&mut self) {
        let len = self.carried.ender_items().len();
        for slot in 0..len {
            self.carried.set_ender_item(slot, None);
        }
    }

    pub(in crate::game) fn next_plugin_container_id(&mut self) -> i32 {
        self.menus.next_counter()
    }

    pub(in crate::game) fn close_vanilla_menu_for_plugin(
        &mut self,
        commands: &Outbox,
        shared: &mut Shared,
        board: &mut Scoreboard,
    ) -> (Vec<Followup>, Vec<Vec<u8>>) {
        let mut followups = Vec::new();
        let mut others = Vec::new();
        if self.menus.open_kind().is_some() {
            let mut scores = Scores {
                board,
                to_others: &mut others,
            };
            let mut acting = Acting::new(commands, false, shared, &mut scores, self.level);
            self.close_menu(&mut acting);
            acting.finish(&mut followups);
        }
        (followups, others)
    }

    pub(in crate::game) fn place_back_for_plugin(
        &mut self,
        commands: &Outbox,
        shared: &Shared,
        mut stack: ItemStack,
    ) -> Option<ItemStack> {
        if stack.is_empty() {
            return None;
        }
        let infinite = self.game_mode == CREATIVE;
        for slot in self.inventory.place_back(&mut stack, infinite) {
            let item = encoded(self.inventory.get(slot));
            send(commands, play::set_player_inventory(slot as i32, &item));
        }
        self.send_all_inventory_data(commands, shared);
        (!stack.is_empty()).then_some(stack)
    }

    pub(in crate::game) fn is_sneaking(&self) -> bool {
        self.entity_data.shift_key_down()
    }

    pub(in crate::game) fn is_sprinting(&self) -> bool {
        self.entity_data.sprinting()
    }

    pub(in crate::game) fn is_flying(&self) -> bool {
        self.abilities.flying()
    }

    pub(in crate::game) fn is_invisible(&self) -> bool {
        self.entity_data.invisible()
    }

    pub(in crate::game) fn is_on_ground(&self) -> bool {
        self.movement.body.on_ground
    }

    pub(in crate::game) fn sync_all_inventory(&mut self, commands: &Outbox, shared: &Shared) {
        self.send_all_inventory_data(commands, shared);
    }

    pub(in crate::game) fn abilities_packet(&self) -> Vec<u8> {
        self.abilities.packet()
    }

    pub(in crate::game) fn open_vanilla_screen_id(&self) -> Option<u8> {
        let kind = self.menus.open_kind()?;
        let screen = match kind {
            Kind::Inventory | Kind::HopperCart(_) | Kind::Mount { .. } => return None,
            Kind::Crafting(_) => Screen::Crafting,
            Kind::Chest { rows, .. } => match rows {
                1 => Screen::Generic9x1,
                2 => Screen::Generic9x2,
                3 => Screen::Generic9x3,
                4 => Screen::Generic9x4,
                5 => Screen::Generic9x5,
                _ => Screen::Generic9x6,
            },
            Kind::ShulkerBox(_) => Screen::ShulkerBox,
            Kind::Dispenser(_) => Screen::Generic3x3,
            Kind::Hopper(_) => Screen::Hopper,
            Kind::Brewing(_) => Screen::BrewingStand,
            Kind::Furnace { cooking, .. } => match cooking {
                CookingKind::Blasting => Screen::BlastFurnace,
                CookingKind::Smoking => Screen::Smoker,
                CookingKind::Smelting | CookingKind::Campfire => Screen::Furnace,
            },
            Kind::Station { station, .. } => match station {
                Station::Stonecutter => Screen::Stonecutter,
                Station::Loom => Screen::Loom,
                Station::Cartography => Screen::CartographyTable,
                Station::Smithing => Screen::Smithing,
                Station::Grindstone => Screen::Grindstone,
                Station::Anvil => Screen::Anvil,
                Station::Enchanting => Screen::Enchantment,
                Station::Beacon => Screen::Beacon,
            },
            Kind::Lectern(_) => Screen::Lectern,
            Kind::Crafter(_) => Screen::Crafter3x3,
            Kind::Merchant(_) => Screen::Merchant,
        };
        Some(screen_to_id(screen))
    }

    pub(in crate::game) fn entity_custom_name_tag(&self) -> Option<Tag> {
        self.entity_data.custom_name().map(component::encode)
    }

    pub(in crate::game) fn set_entity_custom_name(&mut self, tag: &Tag) {
        let parsed = component::decode(&Decoding::new(), tag).into_result().ok();
        self.entity_data.set_custom_name(parsed);
    }

    pub(in crate::game) fn entity_custom_name_visible(&self) -> bool {
        self.entity_data.custom_name_visible()
    }

    pub(in crate::game) fn set_entity_custom_name_visible(&mut self, visible: bool) {
        self.entity_data.set_custom_name_visible(visible);
    }

    pub(in crate::game) fn entity_glowing(&self) -> bool {
        self.entity_data.glowing()
    }

    pub(in crate::game) fn set_entity_glowing(&mut self, glowing: bool) {
        self.entity_data.set_glowing(glowing);
    }

    pub(in crate::game) fn set_entity_invisible(&mut self, invisible: bool) {
        self.entity_data.set_invisible(invisible);
    }

    pub(in crate::game) fn set_entity_silent(&mut self, silent: bool) {
        self.entity_data.set_silent(silent);
    }

    pub(in crate::game) fn entity_no_gravity(&self) -> bool {
        self.entity_data.no_gravity()
    }

    pub(in crate::game) fn set_entity_no_gravity(&mut self, no_gravity: bool) {
        self.entity_data.set_no_gravity(no_gravity);
    }

    pub(in crate::game) fn entity_invulnerable(&self) -> bool {
        self.abilities.invulnerable()
    }

    pub(in crate::game) fn set_entity_invulnerable(&mut self, invulnerable: bool) {
        self.abilities.set_invulnerable(invulnerable);
    }

    pub(in crate::game) fn entity_has_visual_fire(&self) -> bool {
        self.timers.has_visual_fire()
    }

    pub(in crate::game) fn set_entity_visual_fire(&mut self, visual_fire: bool) {
        self.timers.set_visual_fire(visual_fire);
        self.entity_data
            .set_on_fire(self.timers.fire > 0 || self.timers.has_visual_fire());
    }

    pub(in crate::game) fn set_entity_on_fire(&mut self, on_fire: bool) {
        self.timers.fire = if on_fire { self.timers.fire.max(20) } else { 0 };
        self.entity_data
            .set_on_fire(self.timers.fire > 0 || self.timers.has_visual_fire());
    }

    pub(in crate::game) fn set_entity_fire_ticks(&mut self, ticks: i32) {
        self.timers.fire = ticks;
        self.entity_data
            .set_on_fire(ticks > 0 || self.timers.has_visual_fire());
    }

    pub(in crate::game) fn set_entity_fall_distance(&mut self, dist: f32) {
        self.movement.body.fall_distance = f64::from(dist);
    }

    pub(in crate::game) fn entity_portal_cooldown(&self) -> u32 {
        u32::try_from(self.timers.portal_cooldown.max(0)).unwrap_or(0)
    }

    pub(in crate::game) fn set_entity_portal_cooldown(&mut self, cooldown: u32) {
        self.timers.portal_cooldown = i32::try_from(cooldown).unwrap_or(i32::MAX);
    }

    pub(in crate::game) fn entity_ticks_lived(&self) -> i32 {
        self.timers.age as i32
    }

    pub(in crate::game) fn set_entity_ticks_lived(&mut self, ticks: i32) {
        self.timers.age = u32::try_from(ticks.max(0)).unwrap_or(0);
    }

    pub(in crate::game) fn entity_air(&self) -> i32 {
        self.entity_data.air()
    }

    pub(in crate::game) fn set_entity_air(&mut self, air: i32) {
        self.entity_data.set_air(air);
    }

    pub(in crate::game) fn entity_pose_id(&self) -> i32 {
        self.entity_data.pose().id()
    }

    pub(in crate::game) fn entity_in_water(&self) -> bool {
        self.movement.wetness.in_water()
    }

    pub(in crate::game) fn entity_in_lava(&self) -> bool {
        self.movement.wetness.in_lava()
    }

    pub(in crate::game) fn set_entity_sneaking(&mut self, sneaking: bool) {
        self.entity_data.set_shift_key_down(sneaking);
    }

    pub(in crate::game) fn set_entity_sprinting(&mut self, commands: &Outbox, sprinting: bool) {
        self.entity_data.set_sprinting_flag(sprinting);
        self.attributes.set_sprinting(sprinting, 0.3);
        if let Some(packet) = self.attributes.syncable(self.entity_id) {
            send(commands, packet);
        }
    }

    pub(in crate::game) fn set_entity_swimming(&mut self, swimming: bool) {
        self.entity_data.set_swimming(swimming);
    }

    pub(in crate::game) fn set_entity_fall_flying(&mut self, fall_flying: bool) {
        self.entity_data.set_fall_flying(fall_flying);
    }

    pub(in crate::game) fn set_entity_rotation(&mut self, yaw: f32, pitch: f32) {
        self.movement
            .body
            .force_rotation([yaw, pitch.clamp(-90.0, 90.0)], super::Relatives::NONE);
        self.movement.body.head = yaw;
    }

    pub(in crate::game) fn attribute_wire(&self, name: &str) -> Option<AttributeWire> {
        let id = registry("minecraft:attribute")?.id_of(name)?;
        if !self.attributes.has_attribute(id) {
            return None;
        }
        let modifiers = self
            .attributes
            .plugin_modifiers(id)
            .into_iter()
            .map(|(id, amount, operation)| AttributeModifierWire {
                id,
                amount,
                operation,
            })
            .collect();
        Some(AttributeWire {
            value: self.attributes.value(id),
            base: self.attributes.base(id),
            modifiers,
        })
    }

    pub(in crate::game) fn sync_attributes_live(&mut self, commands: &Outbox) {
        if let Some(packet) = self.attributes.syncable(self.entity_id) {
            send(commands, packet);
        }
    }

    pub(in crate::game) fn skin_property(&self) -> Option<(String, Option<String>)> {
        self.profile
            .properties
            .iter()
            .find(|prop| prop.name == "textures")
            .map(|prop| (prop.value.clone(), prop.signature.clone()))
    }

    pub(in crate::game) fn set_skin_property(&mut self, value: String, signature: Option<String>) {
        if let Some(existing) = self
            .profile
            .properties
            .iter_mut()
            .find(|prop| prop.name == "textures")
        {
            existing.value = value;
            existing.signature = signature;
        } else {
            self.profile.properties.push(Property {
                name: "textures".to_owned(),
                value,
                signature,
            });
        }
    }

    pub(in crate::game) fn set_skin_parts_live(&mut self, parts: u8) {
        self.information.model_customisation = parts;
        self.entity_data.set_skin_parts(parts);
    }

    pub(in crate::game) fn set_cooldown_group_live(
        &mut self,
        commands: &Outbox,
        group: String,
        ticks: i32,
    ) {
        let packet = self.item_use.set_cooldown_group(group, ticks);
        send(commands, packet);
    }

    pub(in crate::game) fn cooldown_remaining_ticks(&self, group: &str) -> i32 {
        self.item_use.cooldown_remaining_ticks(group)
    }

    pub(in crate::game) fn cooldown_progress(&self, group: &str) -> f32 {
        self.item_use.cooldown_progress(group)
    }

    pub(in crate::game) fn item_cooldown_group(item_id: &str) -> String {
        let normalized = if item_id.contains(':') {
            item_id.to_owned()
        } else {
            format!("minecraft:{item_id}")
        };
        if let Some(id) = registry("minecraft:item").and_then(|r| r.id_of(&normalized)) {
            let stack = ItemStack::new(id as u32, 1, Patch::default());
            return cooldown_group(&stack);
        }
        normalized
    }

    pub(in crate::game) fn set_item_cooldown_live(
        &mut self,
        commands: &Outbox,
        item_id: &str,
        ticks: i32,
    ) {
        let group = Self::item_cooldown_group(item_id);
        self.set_cooldown_group_live(commands, group, ticks);
    }

    pub(in crate::game) fn item_cooldown_remaining_ticks(&self, item_id: &str) -> i32 {
        let group = Self::item_cooldown_group(item_id);
        self.cooldown_remaining_ticks(&group)
    }

    pub(in crate::game) fn pack_dirty_entity_data_packet(&mut self) -> Option<Vec<u8>> {
        let values = self.entity_data.pack_dirty();
        (!values.is_empty()).then(|| play::set_entity_data(self.entity_id, &values))
    }

    pub(in crate::game) fn set_attribute_base(
        &mut self,
        commands: &Outbox,
        name: &str,
        value: f64,
    ) -> bool {
        let Some(id) = registry("minecraft:attribute").and_then(|r| r.id_of(name)) else {
            return false;
        };
        if !self.attributes.has_attribute(id) {
            return false;
        }
        self.attributes.set_base(id, value);
        self.sync_attributes_live(commands);
        true
    }

    pub(in crate::game) fn add_attribute_modifier(
        &mut self,
        commands: &Outbox,
        attr_name: &str,
        modifier_id: &str,
        amount: f64,
        operation: u8,
    ) -> bool {
        let Some(id) = registry("minecraft:attribute").and_then(|r| r.id_of(attr_name)) else {
            return false;
        };
        if !self.attributes.has_attribute(id) {
            return false;
        }
        self.attributes
            .add_or_update_transient_modifier(id, modifier_id, amount, operation);
        self.sync_attributes_live(commands);
        true
    }

    pub(in crate::game) fn remove_attribute_modifier(
        &mut self,
        commands: &Outbox,
        attr_name: &str,
        modifier_id: &str,
    ) -> bool {
        let Some(id) = registry("minecraft:attribute").and_then(|r| r.id_of(attr_name)) else {
            return false;
        };
        if !self.attributes.remove_modifier(id, modifier_id) {
            return false;
        }
        self.sync_attributes_live(commands);
        true
    }

    pub(in crate::game) fn reset_attribute(&mut self, commands: &Outbox, name: &str) -> bool {
        let Some(id) = registry("minecraft:attribute").and_then(|r| r.id_of(name)) else {
            return false;
        };
        if !self.attributes.plugin_reset_attribute(id) {
            return false;
        }
        self.sync_attributes_live(commands);
        true
    }

    pub(in crate::game) fn reset_all_attributes(&mut self, commands: &Outbox) {
        self.attributes.plugin_reset_all();
        self.sync_attributes_live(commands);
    }

    pub(in crate::game) fn entity_fire_ticks(&self) -> i32 {
        self.timers.fire
    }

    pub(in crate::game) fn entity_on_fire(&self) -> bool {
        self.timers.fire > 0 || self.timers.has_visual_fire()
    }

    pub(in crate::game) fn entity_swimming(&self) -> bool {
        self.entity_data.swimming()
    }

    pub(in crate::game) fn entity_fall_flying(&self) -> bool {
        self.entity_data.fall_flying()
    }

    pub(in crate::game) fn send_system_message_tag(&self, commands: &Outbox, tag: &Tag) {
        if let Ok(packet) = play::checked_system_chat(tag, false) {
            send(commands, packet);
        }
    }

    fn equip_slot_from_u8(slot: u8) -> EquipmentSlot {
        match slot {
            0 => EquipmentSlot::MainHand,
            1 => EquipmentSlot::OffHand,
            2 => EquipmentSlot::Feet,
            3 => EquipmentSlot::Legs,
            4 => EquipmentSlot::Chest,
            5 => EquipmentSlot::Head,
            6 => EquipmentSlot::Body,
            _ => EquipmentSlot::Saddle,
        }
    }

    pub(in crate::game) fn living_equip_slot(&self, slot: u8) -> Option<ItemStack> {
        self.inventory
            .item_by_slot(Self::equip_slot_from_u8(slot))
            .filter(|s| !s.is_empty())
            .cloned()
    }

    pub(in crate::game) fn set_living_equip_slot_live(
        &mut self,
        commands: &Outbox,
        shared: &Shared,
        slot: u8,
        stack: Option<ItemStack>,
    ) -> Vec<Vec<u8>> {
        let eq_slot = Self::equip_slot_from_u8(slot);
        self.inventory
            .set_item_by_slot(eq_slot, stack.filter(|s| !s.is_empty()));
        self.finish_inventory_edit(commands, shared)
    }

    pub(in crate::game) fn clear_living_equipment_live(
        &mut self,
        commands: &Outbox,
        shared: &Shared,
    ) -> Vec<Vec<u8>> {
        for slot in EquipmentSlot::VALUES {
            self.inventory.set_item_by_slot(slot, None);
        }
        self.finish_inventory_edit(commands, shared)
    }
}
