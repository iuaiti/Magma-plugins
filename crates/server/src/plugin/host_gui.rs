use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::gui::{Gui, Host, HostGui};
use crate::plugin::bindings::generated::pumpkin::plugin::inventory::Inventory;
use crate::plugin::bindings::generated::pumpkin::plugin::item_stack::ItemStack as WitItemStack;
use crate::plugin::bindings::generated::pumpkin::plugin::screens::Screen;
use crate::plugin::bindings::generated::pumpkin::plugin::text::TextComponent;
use crate::plugin::bridge::{GuiSnapshot, HostQuery, HostReply};
use crate::plugin::host_inventory::{query_inventory_get_item, query_inventory_set_item};
use crate::plugin::host_server::{require_live_unit, unexpected_reply};
use crate::plugin::host_text::PluginText;
use crate::plugin::state::{InventoryTarget, PluginState};

pub(crate) fn register_gui(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    crate::plugin::bindings::generated::pumpkin::plugin::gui::add_to_linker::<_, HasSelf<_>>(
        linker,
        |state| state,
    )
}

pub(crate) fn screen_to_id(screen: Screen) -> u8 {
    match screen {
        Screen::Generic9x1 => 0,
        Screen::Generic9x2 => 1,
        Screen::Generic9x3 => 2,
        Screen::Generic9x4 => 3,
        Screen::Generic9x5 => 4,
        Screen::Generic9x6 => 5,
        Screen::Generic3x3 => 6,
        Screen::Crafter3x3 => 7,
        Screen::Anvil => 8,
        Screen::Beacon => 9,
        Screen::BlastFurnace => 10,
        Screen::BrewingStand => 11,
        Screen::Crafting => 12,
        Screen::Enchantment => 13,
        Screen::Furnace => 14,
        Screen::Grindstone => 15,
        Screen::Hopper => 16,
        Screen::Lectern => 17,
        Screen::Loom => 18,
        Screen::Merchant => 19,
        Screen::ShulkerBox => 20,
        Screen::Smithing => 21,
        Screen::Smoker => 22,
        Screen::CartographyTable => 23,
        Screen::Stonecutter => 24,
    }
}

pub(crate) fn screen_from_id(id: u8) -> Screen {
    match id {
        0 => Screen::Generic9x1,
        1 => Screen::Generic9x2,
        2 => Screen::Generic9x3,
        3 => Screen::Generic9x4,
        4 => Screen::Generic9x5,
        5 => Screen::Generic9x6,
        6 => Screen::Generic3x3,
        7 => Screen::Crafter3x3,
        8 => Screen::Anvil,
        9 => Screen::Beacon,
        10 => Screen::BlastFurnace,
        11 => Screen::BrewingStand,
        12 => Screen::Crafting,
        13 => Screen::Enchantment,
        14 => Screen::Furnace,
        15 => Screen::Grindstone,
        16 => Screen::Hopper,
        17 => Screen::Lectern,
        18 => Screen::Loom,
        19 => Screen::Merchant,
        20 => Screen::ShulkerBox,
        21 => Screen::Smithing,
        22 => Screen::Smoker,
        23 => Screen::CartographyTable,
        24 => Screen::Stonecutter,
        _ => Screen::Generic9x3,
    }
}

pub(crate) fn screen_slot_count(screen_id: u8) -> usize {
    match screen_from_id(screen_id) {
        Screen::Generic9x1 => 9,
        Screen::Generic9x2 => 18,
        Screen::Generic9x3 | Screen::ShulkerBox => 27,
        Screen::Generic9x4 => 36,
        Screen::Generic9x5 => 45,
        Screen::Generic9x6 => 54,
        Screen::Generic3x3 | Screen::Crafter3x3 => 9,
        Screen::Anvil
        | Screen::BlastFurnace
        | Screen::Furnace
        | Screen::Grindstone
        | Screen::Merchant
        | Screen::Smoker
        | Screen::CartographyTable => 3,
        Screen::Beacon | Screen::Lectern => 1,
        Screen::BrewingStand | Screen::Hopper => 5,
        Screen::Crafting => 10,
        Screen::Enchantment | Screen::Stonecutter => 2,
        Screen::Loom | Screen::Smithing => 4,
    }
}

pub(crate) fn screen_menu_registry_name(screen_id: u8) -> &'static str {
    match screen_from_id(screen_id) {
        Screen::Generic9x1 => "minecraft:generic_9x1",
        Screen::Generic9x2 => "minecraft:generic_9x2",
        Screen::Generic9x3 => "minecraft:generic_9x3",
        Screen::Generic9x4 => "minecraft:generic_9x4",
        Screen::Generic9x5 => "minecraft:generic_9x5",
        Screen::Generic9x6 => "minecraft:generic_9x6",
        Screen::Generic3x3 => "minecraft:generic_3x3",
        Screen::Crafter3x3 => "minecraft:crafter_3x3",
        Screen::Anvil => "minecraft:anvil",
        Screen::Beacon => "minecraft:beacon",
        Screen::BlastFurnace => "minecraft:blast_furnace",
        Screen::BrewingStand => "minecraft:brewing_stand",
        Screen::Crafting => "minecraft:crafting",
        Screen::Enchantment => "minecraft:enchantment",
        Screen::Furnace => "minecraft:furnace",
        Screen::Grindstone => "minecraft:grindstone",
        Screen::Hopper => "minecraft:hopper",
        Screen::Lectern => "minecraft:lectern",
        Screen::Loom => "minecraft:loom",
        Screen::Merchant => "minecraft:merchant",
        Screen::ShulkerBox => "minecraft:shulker_box",
        Screen::Smithing => "minecraft:smithing",
        Screen::Smoker => "minecraft:smoker",
        Screen::CartographyTable => "minecraft:cartography_table",
        Screen::Stonecutter => "minecraft:stonecutter",
    }
}

pub(crate) fn screen_wit_name(screen_id: u8) -> &'static str {
    match screen_from_id(screen_id) {
        Screen::Generic9x1 => "generic-9x1",
        Screen::Generic9x2 => "generic-9x2",
        Screen::Generic9x3 => "generic-9x3",
        Screen::Generic9x4 => "generic-9x4",
        Screen::Generic9x5 => "generic-9x5",
        Screen::Generic9x6 => "generic-9x6",
        Screen::Generic3x3 => "generic-3x3",
        Screen::Crafter3x3 => "crafter-3x3",
        Screen::Anvil => "anvil",
        Screen::Beacon => "beacon",
        Screen::BlastFurnace => "blast-furnace",
        Screen::BrewingStand => "brewing-stand",
        Screen::Crafting => "crafting",
        Screen::Enchantment => "enchantment",
        Screen::Furnace => "furnace",
        Screen::Grindstone => "grindstone",
        Screen::Hopper => "hopper",
        Screen::Lectern => "lectern",
        Screen::Loom => "loom",
        Screen::Merchant => "merchant",
        Screen::ShulkerBox => "shulker-box",
        Screen::Smithing => "smithing",
        Screen::Smoker => "smoker",
        Screen::CartographyTable => "cartography-table",
        Screen::Stonecutter => "stonecutter",
    }
}

fn require_gui_snapshot(
    state: &PluginState,
    method: &str,
    gui: &Resource<Gui>,
) -> wasmtime::Result<GuiSnapshot> {
    let gui_id = state.get_gui_id(gui)?;
    match state.require_live(method, HostQuery::GuiGet(gui_id))? {
        HostReply::Gui(Some(snapshot)) => Ok(*snapshot),
        HostReply::Gui(None) => Err(wasmtime::format_err!("{method}: unknown gui {gui_id}")),
        other => Err(unexpected_reply(method, other)),
    }
}

impl Host for PluginState {}

impl HostGui for PluginState {
    fn new(
        &mut self,
        type_: Screen,
        title: Resource<TextComponent>,
    ) -> wasmtime::Result<Resource<Gui>> {
        let title_tag = self.take_text(title)?.to_nbt();
        match self.require_live(
            "gui.new",
            HostQuery::GuiCreate {
                screen_id: screen_to_id(type_),
                title: title_tag,
            },
        )? {
            HostReply::U64(gui_id) => Ok(self.push_gui(gui_id)),
            other => Err(unexpected_reply("gui.new", other)),
        }
    }

    fn get_inventory(&mut self, self_: Resource<Gui>) -> wasmtime::Result<Resource<Inventory>> {
        let gui_id = self.get_gui_id(&self_)?;
        Ok(self.push_inventory(InventoryTarget::Gui(gui_id)))
    }

    fn set_item(
        &mut self,
        self_: Resource<Gui>,
        slot: u32,
        item: Resource<WitItemStack>,
    ) -> wasmtime::Result<()> {
        let gui_id = self.get_gui_id(&self_)?;
        query_inventory_set_item(
            self,
            "gui.set-item",
            InventoryTarget::Gui(gui_id),
            slot,
            Some(item),
        )
    }

    fn get_item(
        &mut self,
        self_: Resource<Gui>,
        slot: u32,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let gui_id = self.get_gui_id(&self_)?;
        query_inventory_get_item(self, "gui.get-item", InventoryTarget::Gui(gui_id), slot)
    }

    fn get_type(&mut self, self_: Resource<Gui>) -> wasmtime::Result<Screen> {
        let snapshot = require_gui_snapshot(self, "gui.get-type", &self_)?;
        Ok(screen_from_id(snapshot.screen_id))
    }

    fn get_title(&mut self, self_: Resource<Gui>) -> wasmtime::Result<Resource<TextComponent>> {
        let snapshot = require_gui_snapshot(self, "gui.get-title", &self_)?;
        Ok(self.push_text(PluginText::from_nbt_tag(snapshot.title)))
    }

    fn get_size(&mut self, self_: Resource<Gui>) -> wasmtime::Result<u32> {
        let snapshot = require_gui_snapshot(self, "gui.get-size", &self_)?;
        Ok(snapshot.size)
    }

    fn clear_items(&mut self, self_: Resource<Gui>) -> wasmtime::Result<()> {
        let gui_id = self.get_gui_id(&self_)?;
        require_live_unit(
            self,
            "gui.clear-items",
            HostQuery::InventoryClear(InventoryTarget::Gui(gui_id)),
        )
    }

    fn set_allow_grab_items(&mut self, self_: Resource<Gui>, allow: bool) -> wasmtime::Result<()> {
        let gui_id = self.get_gui_id(&self_)?;
        require_live_unit(
            self,
            "gui.set-allow-grab-items",
            HostQuery::GuiSetAllowGrab { gui_id, allow },
        )
    }

    fn get_allow_grab_items(&mut self, self_: Resource<Gui>) -> wasmtime::Result<bool> {
        let snapshot = require_gui_snapshot(self, "gui.get-allow-grab-items", &self_)?;
        Ok(snapshot.allow_grab)
    }

    fn set_allow_put_items(&mut self, self_: Resource<Gui>, allow: bool) -> wasmtime::Result<()> {
        let gui_id = self.get_gui_id(&self_)?;
        require_live_unit(
            self,
            "gui.set-allow-put-items",
            HostQuery::GuiSetAllowPut { gui_id, allow },
        )
    }

    fn get_allow_put_items(&mut self, self_: Resource<Gui>) -> wasmtime::Result<bool> {
        let snapshot = require_gui_snapshot(self, "gui.get-allow-put-items", &self_)?;
        Ok(snapshot.allow_put)
    }

    fn drop(&mut self, rep: Resource<Gui>) -> wasmtime::Result<()> {
        let _ = self.guis.remove(rep.rep());
        Ok(())
    }
}
