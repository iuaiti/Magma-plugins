use calcite_items::ItemStack;
use wasmtime::component::{HasSelf, Linker, Resource};

use crate::messages::ConnectionId;
use crate::plugin::bindings::generated::pumpkin::plugin::common::Hand;
use crate::plugin::bindings::generated::pumpkin::plugin::inventory::{
    Host, HostInventory, HostPlayerInventory, Inventory, PlayerInventory,
};
use crate::plugin::bindings::generated::pumpkin::plugin::item_stack::ItemStack as WitItemStack;
use crate::plugin::bridge::{HostQuery, HostReply, PlayerEquipSlot};
use crate::plugin::host_server::{require_live_unit, unexpected_reply};
use crate::plugin::state::{InventoryTarget, PluginState};

pub(crate) fn register_inventory(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    crate::plugin::bindings::generated::pumpkin::plugin::inventory::add_to_linker::<_, HasSelf<_>>(
        linker,
        |state| state,
    )
}

fn normalize_item_id(item_id: &str) -> String {
    if item_id.contains(':') {
        item_id.to_owned()
    } else {
        format!("minecraft:{item_id}")
    }
}

pub(crate) fn equip_slot_from_hand(hand: Hand) -> PlayerEquipSlot {
    match hand {
        Hand::Right => PlayerEquipSlot::MainHand,
        Hand::Left => PlayerEquipSlot::OffHand,
    }
}

pub(crate) fn take_optional_item(
    state: &mut PluginState,
    item: Option<Resource<WitItemStack>>,
) -> wasmtime::Result<Option<Box<ItemStack>>> {
    match item {
        Some(handle) => {
            let stack = state.take_item_stack(handle)?;
            if stack.is_empty() {
                Ok(None)
            } else {
                Ok(Some(Box::new(stack)))
            }
        }
        None => Ok(None),
    }
}

pub(crate) fn query_inventory_get_item(
    state: &mut PluginState,
    method: &str,
    target: InventoryTarget,
    slot: u32,
) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
    match state.require_live(method, HostQuery::InventoryGetItem { target, slot })? {
        HostReply::Item(opt) => Ok(opt.map(|stack| state.push_item_stack(*stack))),
        other => Err(unexpected_reply(method, other)),
    }
}

pub(crate) fn query_inventory_set_item(
    state: &mut PluginState,
    method: &str,
    target: InventoryTarget,
    slot: u32,
    item: Option<Resource<WitItemStack>>,
) -> wasmtime::Result<()> {
    let taken = take_optional_item(state, item)?;
    require_live_unit(
        state,
        method,
        HostQuery::InventorySetItem {
            target,
            slot,
            item: taken,
        },
    )
}

pub(crate) fn query_equip_get(
    state: &mut PluginState,
    method: &str,
    conn_id: ConnectionId,
    slot: PlayerEquipSlot,
) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
    match state.require_live(method, HostQuery::PlayerGetEquip { conn_id, slot })? {
        HostReply::Item(opt) => Ok(opt.map(|stack| state.push_item_stack(*stack))),
        other => Err(unexpected_reply(method, other)),
    }
}

pub(crate) fn query_equip_set(
    state: &mut PluginState,
    method: &str,
    conn_id: ConnectionId,
    slot: PlayerEquipSlot,
    item: Option<Resource<WitItemStack>>,
) -> wasmtime::Result<()> {
    let taken = take_optional_item(state, item)?;
    require_live_unit(
        state,
        method,
        HostQuery::PlayerSetEquip {
            conn_id,
            slot,
            item: taken,
        },
    )
}

impl Host for PluginState {}

impl HostInventory for PluginState {
    fn get_size(&mut self, self_: Resource<Inventory>) -> wasmtime::Result<u32> {
        let target = self.get_inventory_target(&self_)?;
        match self.require_live("inventory.get-size", HostQuery::InventorySize(target))? {
            HostReply::U32(size) => Ok(size),
            other => Err(unexpected_reply("inventory.get-size", other)),
        }
    }

    fn is_empty(&mut self, self_: Resource<Inventory>) -> wasmtime::Result<bool> {
        let target = self.get_inventory_target(&self_)?;
        match self.require_live("inventory.is-empty", HostQuery::InventoryIsEmpty(target))? {
            HostReply::Bool(empty) => Ok(empty),
            other => Err(unexpected_reply("inventory.is-empty", other)),
        }
    }

    fn get_item(
        &mut self,
        self_: Resource<Inventory>,
        slot: u32,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let target = self.get_inventory_target(&self_)?;
        query_inventory_get_item(self, "inventory.get-item", target, slot)
    }

    fn set_item(
        &mut self,
        self_: Resource<Inventory>,
        slot: u32,
        item: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        let target = self.get_inventory_target(&self_)?;
        query_inventory_set_item(self, "inventory.set-item", target, slot, item)
    }

    fn remove_item(
        &mut self,
        self_: Resource<Inventory>,
        slot: u32,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let target = self.get_inventory_target(&self_)?;
        match self.require_live(
            "inventory.remove-item",
            HostQuery::InventoryRemoveItem { target, slot },
        )? {
            HostReply::Item(opt) => Ok(opt.map(|stack| self.push_item_stack(*stack))),
            other => Err(unexpected_reply("inventory.remove-item", other)),
        }
    }

    fn clear(&mut self, self_: Resource<Inventory>) -> wasmtime::Result<()> {
        let target = self.get_inventory_target(&self_)?;
        require_live_unit(self, "inventory.clear", HostQuery::InventoryClear(target))
    }

    fn get_all_items(
        &mut self,
        self_: Resource<Inventory>,
    ) -> wasmtime::Result<Vec<Option<Resource<WitItemStack>>>> {
        let target = self.get_inventory_target(&self_)?;
        match self.require_live(
            "inventory.get-all-items",
            HostQuery::InventoryGetAll(target),
        )? {
            HostReply::Items(items) => Ok(items
                .into_iter()
                .map(|opt| opt.map(|stack| self.push_item_stack(stack)))
                .collect()),
            other => Err(unexpected_reply("inventory.get-all-items", other)),
        }
    }

    fn set_all_items(
        &mut self,
        self_: Resource<Inventory>,
        items: Vec<Option<Resource<WitItemStack>>>,
    ) -> wasmtime::Result<()> {
        let target = self.get_inventory_target(&self_)?;
        let mut decoded = Vec::with_capacity(items.len());
        for opt in items {
            decoded.push(match opt {
                Some(handle) => {
                    let stack = self.take_item_stack(handle)?;
                    (!stack.is_empty()).then_some(stack)
                }
                None => None,
            });
        }
        require_live_unit(
            self,
            "inventory.set-all-items",
            HostQuery::InventorySetAll {
                target,
                items: decoded,
            },
        )
    }

    fn count_item(&mut self, self_: Resource<Inventory>, item_id: String) -> wasmtime::Result<u32> {
        let target = self.get_inventory_target(&self_)?;
        match self.require_live(
            "inventory.count-item",
            HostQuery::InventoryCountItem {
                target,
                item_id: normalize_item_id(&item_id),
            },
        )? {
            HostReply::U32(count) => Ok(count),
            other => Err(unexpected_reply("inventory.count-item", other)),
        }
    }

    fn contains_item(
        &mut self,
        self_: Resource<Inventory>,
        item_id: String,
    ) -> wasmtime::Result<bool> {
        let target = self.get_inventory_target(&self_)?;
        match self.require_live(
            "inventory.contains-item",
            HostQuery::InventoryContainsItem {
                target,
                item_id: normalize_item_id(&item_id),
            },
        )? {
            HostReply::Bool(found) => Ok(found),
            other => Err(unexpected_reply("inventory.contains-item", other)),
        }
    }

    fn drop(&mut self, rep: Resource<Inventory>) -> wasmtime::Result<()> {
        let _ = self.inventories.remove(rep.rep());
        Ok(())
    }
}

impl HostPlayerInventory for PluginState {
    fn as_inventory(
        &mut self,
        self_: Resource<PlayerInventory>,
    ) -> wasmtime::Result<Resource<Inventory>> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        Ok(self.push_inventory(InventoryTarget::PlayerMain(conn_id)))
    }

    fn get_item_in_hand(
        &mut self,
        self_: Resource<PlayerInventory>,
        hand: Hand,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_get(
            self,
            "player-inventory.get-item-in-hand",
            conn_id,
            equip_slot_from_hand(hand),
        )
    }

    fn set_item_in_hand(
        &mut self,
        self_: Resource<PlayerInventory>,
        hand: Hand,
        item: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_set(
            self,
            "player-inventory.set-item-in-hand",
            conn_id,
            equip_slot_from_hand(hand),
            item,
        )
    }

    fn get_selected_slot(&mut self, self_: Resource<PlayerInventory>) -> wasmtime::Result<u8> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        match self.require_live(
            "player-inventory.get-selected-slot",
            HostQuery::PlayerGetState(conn_id),
        )? {
            HostReply::PlayerState(Some(state)) => Ok(state.selected_slot),
            HostReply::PlayerState(None) => Err(wasmtime::format_err!(
                "player-inventory.get-selected-slot: player offline"
            )),
            other => Err(unexpected_reply(
                "player-inventory.get-selected-slot",
                other,
            )),
        }
    }

    fn set_selected_slot(
        &mut self,
        self_: Resource<PlayerInventory>,
        slot: u8,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        require_live_unit(
            self,
            "player-inventory.set-selected-slot",
            HostQuery::PlayerSetSelectedSlot { conn_id, slot },
        )
    }

    fn get_helmet(
        &mut self,
        self_: Resource<PlayerInventory>,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_get(
            self,
            "player-inventory.get-helmet",
            conn_id,
            PlayerEquipSlot::Helmet,
        )
    }

    fn set_helmet(
        &mut self,
        self_: Resource<PlayerInventory>,
        item: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_set(
            self,
            "player-inventory.set-helmet",
            conn_id,
            PlayerEquipSlot::Helmet,
            item,
        )
    }

    fn get_chestplate(
        &mut self,
        self_: Resource<PlayerInventory>,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_get(
            self,
            "player-inventory.get-chestplate",
            conn_id,
            PlayerEquipSlot::Chestplate,
        )
    }

    fn set_chestplate(
        &mut self,
        self_: Resource<PlayerInventory>,
        item: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_set(
            self,
            "player-inventory.set-chestplate",
            conn_id,
            PlayerEquipSlot::Chestplate,
            item,
        )
    }

    fn get_leggings(
        &mut self,
        self_: Resource<PlayerInventory>,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_get(
            self,
            "player-inventory.get-leggings",
            conn_id,
            PlayerEquipSlot::Leggings,
        )
    }

    fn set_leggings(
        &mut self,
        self_: Resource<PlayerInventory>,
        item: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_set(
            self,
            "player-inventory.set-leggings",
            conn_id,
            PlayerEquipSlot::Leggings,
            item,
        )
    }

    fn get_boots(
        &mut self,
        self_: Resource<PlayerInventory>,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_get(
            self,
            "player-inventory.get-boots",
            conn_id,
            PlayerEquipSlot::Boots,
        )
    }

    fn set_boots(
        &mut self,
        self_: Resource<PlayerInventory>,
        item: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_set(
            self,
            "player-inventory.set-boots",
            conn_id,
            PlayerEquipSlot::Boots,
            item,
        )
    }

    fn get_off_hand(
        &mut self,
        self_: Resource<PlayerInventory>,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_get(
            self,
            "player-inventory.get-off-hand",
            conn_id,
            PlayerEquipSlot::OffHand,
        )
    }

    fn set_off_hand(
        &mut self,
        self_: Resource<PlayerInventory>,
        item: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        query_equip_set(
            self,
            "player-inventory.set-off-hand",
            conn_id,
            PlayerEquipSlot::OffHand,
            item,
        )
    }

    fn clear_armor(&mut self, self_: Resource<PlayerInventory>) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        require_live_unit(
            self,
            "player-inventory.clear-armor",
            HostQuery::PlayerClearArmor(conn_id),
        )
    }

    fn clear_main(&mut self, self_: Resource<PlayerInventory>) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        require_live_unit(
            self,
            "player-inventory.clear-main",
            HostQuery::InventoryClear(InventoryTarget::PlayerMain(conn_id)),
        )
    }

    fn clear_all(&mut self, self_: Resource<PlayerInventory>) -> wasmtime::Result<()> {
        let conn_id = self.get_player_inventory_conn(&self_)?;
        require_live_unit(
            self,
            "player-inventory.clear-all",
            HostQuery::PlayerClearAllInventory(conn_id),
        )
    }

    fn drop(&mut self, rep: Resource<PlayerInventory>) -> wasmtime::Result<()> {
        let _ = self.player_inventories.remove(rep.rep());
        Ok(())
    }
}
