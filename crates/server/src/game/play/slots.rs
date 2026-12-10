use crate::outbox::Outbox;
use calcite_data::entity_type_id;
use calcite_items::{Equippable, EquipmentSlot, ItemStack};
use calcite_loot::{SlotItems, empty_slot};
use calcite_protocol::play::Sound;
use calcite_random::RandomSource;



use super::{PlayListener, SPECTATOR, held_equip_sound};
use crate::game::Shared;
use crate::game::entities::slot_items::EQUIPMENT;
use crate::game::sounds::{PLAYERS, PlacedSound};

const PLAYER: &str = "minecraft:player";
const EQUIP: &str = "minecraft:equip";
const UNEQUIP: &str = "minecraft:unequip";
const CURSOR: i32 = 499;
const FIRST_CRAFTING: i32 = 500;
const LAST_CRAFTING: i32 = 503;
const LAST_MAIN: i32 = 35;
const FIRST_ENDER_CHEST: i32 = 200;
const LAST_ENDER_CHEST: i32 = 226;
const EQUIP_VOLUME: f32 = 1.0;
const EQUIP_PITCH: f32 = 1.0;

pub(super) fn equippable_in_player_slot(stack: &ItemStack, slot: EquipmentSlot) -> bool {
    let player = entity_type_id(PLAYER).expect("vanilla has players") as u32;
    match stack.equippable() {
        Some(equippable) => equippable.slot == slot && equippable.can_be_equipped_by(player),
        None => slot == EquipmentSlot::MainHand,
    }
}

#[derive(Clone, Copy)]
enum PlayerSlot {
    Cursor,
    Crafting(usize),
    Main(usize),
    EnderChest(usize),
    Equipment(EquipmentSlot),
}

pub enum SlotWrite {
    Rejected,
    Written(Option<PlacedSound>),
}

fn player_slot(slot: i32) -> Option<PlayerSlot> {
    Some(match slot {
        CURSOR => PlayerSlot::Cursor,
        FIRST_CRAFTING..=LAST_CRAFTING => PlayerSlot::Crafting((slot - FIRST_CRAFTING) as usize),
        0..=LAST_MAIN => PlayerSlot::Main(slot as usize),
        FIRST_ENDER_CHEST..=LAST_ENDER_CHEST => PlayerSlot::EnderChest((slot - FIRST_ENDER_CHEST) as usize),
        _ => PlayerSlot::Equipment(EQUIPMENT.iter().find(|(id, _)| *id == slot)?.1),
    })
}

pub(super) fn equipment_slot_for(stack: &ItemStack) -> EquipmentSlot {
    stack.equippable().map_or(EquipmentSlot::MainHand, |equippable| equippable.slot)
}

impl PlayListener {
    pub fn slot_item(&self, slot: i32) -> Option<Option<&ItemStack>> {
        Some(match player_slot(slot)? {
            PlayerSlot::Cursor => self.menus.carried(),
            PlayerSlot::Crafting(index) => self.menus.craft_item(index),
            PlayerSlot::Main(index) => self.inventory.get(index),
            PlayerSlot::EnderChest(index) => self.carried.ender_item(index),
            PlayerSlot::Equipment(equipment) => self.inventory.item_by_slot(equipment),
        })
    }

    pub fn slot_items(&self) -> SlotItems {
        let main = 0..=LAST_MAIN;
        let ender = FIRST_ENDER_CHEST..=LAST_ENDER_CHEST;
        let crafting = FIRST_CRAFTING..=LAST_CRAFTING;
        let equipment = EQUIPMENT.iter().map(|(slot, _)| *slot);
        let slots = main.chain(equipment).chain(ender).chain([CURSOR]).chain(crafting);
        SlotItems::new(slots.filter_map(|slot| Some((slot, self.slot_item(slot)?.cloned().unwrap_or_else(empty_slot)))).collect())
    }

    pub fn set_slot_item(
        &mut self,
        slot: i32,
        stack: Option<ItemStack>,
        commands: &Outbox,
        shared: &Shared,
    ) -> SlotWrite {
        let Some(target) = player_slot(slot) else {
            return SlotWrite::Rejected;
        };
        let stack = stack.filter(|stack| !stack.is_empty());
        match target {
            PlayerSlot::Cursor => self.menus.set_carried(stack),
            PlayerSlot::Crafting(index) => {
                self.menus.set_craft_item(index, stack);
                self.crafting_changed(commands, shared);
                self.crafting_changed(commands, shared);
            }
            PlayerSlot::Main(index) => self.inventory.set(index, stack),
            PlayerSlot::EnderChest(index) => self.carried.set_ender_item(index, stack),
            PlayerSlot::Equipment(equipment) => return self.equip(equipment, stack),
        }
        SlotWrite::Written(None)
    }

    pub fn replace_slot_item(&mut self, slot: i32, stack: Option<ItemStack>) {
        let stack = stack.filter(|stack| !stack.is_empty());
        match player_slot(slot) {
            Some(PlayerSlot::Cursor) => self.menus.set_carried(stack),
            Some(PlayerSlot::Crafting(index)) => self.menus.set_craft_item(index, stack),
            Some(PlayerSlot::Main(index)) => self.inventory.set(index, stack),
            Some(PlayerSlot::EnderChest(index)) => self.carried.set_ender_item(index, stack),
            Some(PlayerSlot::Equipment(equipment)) => {
                self.inventory.set_item_by_slot(equipment, stack);
            }
            None => {}
        }
    }

    fn equip(&mut self, slot: EquipmentSlot, stack: Option<ItemStack>) -> SlotWrite {
        let validated = !matches!(slot, EquipmentSlot::Head | EquipmentSlot::MainHand | EquipmentSlot::OffHand);
        if validated && stack.as_ref().is_some_and(|stack| equipment_slot_for(stack) != slot) {
            return SlotWrite::Rejected;
        }
        let old = self.inventory.item_by_slot(slot).cloned();
        let sound = self.equip_changed_sound(slot, old.as_ref(), stack.as_ref());
        self.inventory.set_item_by_slot(slot, stack);
        SlotWrite::Written(sound)
    }

    pub fn can_equip_with_dispenser(&self, stack: &ItemStack) -> bool {
        stack.equippable().filter(|equippable| equippable.dispensable).is_some_and(|equippable| !self.is_spectator() && self.takes_into_empty_slot(&equippable))
    }

    pub fn can_equip_on_interact(&self, stack: &ItemStack) -> bool {
        stack.equippable().filter(|equippable| equippable.equip_on_interact).is_some_and(|equippable| self.takes_into_empty_slot(&equippable))
    }

    fn takes_into_empty_slot(&self, equippable: &Equippable) -> bool {
        let player = entity_type_id(PLAYER).expect("vanilla has players") as u32;
        self.is_alive() && equippable.can_be_equipped_by(player) && self.inventory.item_by_slot(equippable.slot).is_none_or(ItemStack::is_empty)
    }

    pub fn equip_with_dispenser(&mut self, stack: ItemStack) -> Option<PlacedSound> {
        let slot = stack.equippable().map_or(EquipmentSlot::MainHand, |equippable| equippable.slot);
        let old = self.inventory.set_item_by_slot(slot, Some(stack.clone()));
        self.equip_changed_sound(slot, old.as_ref(), Some(&stack))
    }

    pub(super) fn equip_changed_sound(
        &mut self,
        slot: EquipmentSlot,
        old: Option<&ItemStack>,
        new: Option<&ItemStack>,
    ) -> Option<PlacedSound> {
        let changed = match (old, new) {
            (Some(old), Some(new)) => !old.same_item_same_components(new),
            (old, new) => old.is_some() != new.is_some(),
        };
        if !changed || self.game_mode == SPECTATOR {
            return None;
        }
        let sound = new.and_then(|new| self.equip_sound(slot, new));
        if matches!(slot, EquipmentSlot::Head | EquipmentSlot::Chest | EquipmentSlot::Legs | EquipmentSlot::Feet) {
            let equipped = new.is_some_and(|new| new.equippable().is_some());
            self.vibrate(if equipped { EQUIP } else { UNEQUIP });
        }
        sound
    }

    fn equip_sound(&mut self, slot: EquipmentSlot, stack: &ItemStack) -> Option<PlacedSound> {
        let equippable = stack.equippable().filter(|equippable| equippable.slot == slot && !self.entity_data.silent())?;
        let held = held_equip_sound(equippable.sound?);
        let sound = Sound {
            source: PLAYERS,
            position: self.position(),
            volume: EQUIP_VOLUME,
            pitch: EQUIP_PITCH,
            seed: self.random.next_long(),
        };
        let (packet, range) = held.packet(&sound);
        Some(PlacedSound {
            range,
            level: self.level_index(),
            position: sound.position,
            volume: EQUIP_VOLUME,
            packet,
        })
    }
}
