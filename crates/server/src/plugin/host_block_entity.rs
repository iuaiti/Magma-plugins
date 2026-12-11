use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    block_entity::{
        self, BannerBlockEntity, BarrelBlockEntity, BeaconBlockEntity, BedBlockEntity,
        BeehiveBlockEntity, BellBlockEntity, BlastingFurnaceBlockEntity, BlockEntity,
        BlockEntityType, BrewingStandBlockEntity, BrushableBlockBlockEntity,
        CalibratedSculkSensorBlockEntity, CampfireBlockEntity, ChestBlockEntity,
        ChiseledBookshelfBlockEntity, CommandBlockEntity, ComparatorBlockEntity,
        ConduitBlockEntity, ContainerBlockEntity, CopperGolemStatueBlockEntity, CrafterBlockEntity,
        CreakingHeartBlockEntity, DaylightDetectorBlockEntity, DecoratedPotBlockEntity,
        DispenserBlockEntity, DropperBlockEntity, DyeColor, EnchantingTableBlockEntity,
        EndGatewayBlockEntity, EndPortalBlockEntity, EnderChestBlockEntity, FurnaceBlockEntity,
        HangingSignBlockEntity, HopperBlockEntity, Host, HostBannerBlockEntity,
        HostBarrelBlockEntity, HostBeaconBlockEntity, HostBedBlockEntity, HostBeehiveBlockEntity,
        HostBellBlockEntity, HostBlastingFurnaceBlockEntity, HostBlockEntity,
        HostBrewingStandBlockEntity, HostBrushableBlockBlockEntity,
        HostCalibratedSculkSensorBlockEntity, HostCampfireBlockEntity, HostChestBlockEntity,
        HostChiseledBookshelfBlockEntity, HostCommandBlockEntity, HostComparatorBlockEntity,
        HostConduitBlockEntity, HostContainerBlockEntity, HostCopperGolemStatueBlockEntity,
        HostCrafterBlockEntity, HostCreakingHeartBlockEntity, HostDaylightDetectorBlockEntity,
        HostDecoratedPotBlockEntity, HostDispenserBlockEntity, HostDropperBlockEntity,
        HostEnchantingTableBlockEntity, HostEndGatewayBlockEntity, HostEndPortalBlockEntity,
        HostEnderChestBlockEntity, HostFurnaceBlockEntity, HostHangingSignBlockEntity,
        HostHopperBlockEntity, HostJigsawBlockEntity, HostJukeboxBlockEntity,
        HostLecternBlockEntity, HostMapBlockEntity, HostMobSpawnerBlockEntity,
        HostPistonBlockEntity, HostPotentSulfurBlockEntity, HostSculkCatalystBlockEntity,
        HostSculkSensorBlockEntity, HostSculkShriekerBlockEntity, HostShelfBlockEntity,
        HostShulkerBoxBlockEntity, HostSignBlockEntity, HostSkullBlockEntity,
        HostSmokerBlockEntity, HostStructureBlockBlockEntity, HostTestBlockBlockEntity,
        HostTestInstanceBlockBlockEntity, HostTrappedChestBlockEntity, HostTrialSpawnerBlockEntity,
        HostVaultBlockEntity, JigsawBlockEntity, JukeboxBlockEntity, LecternBlockEntity,
        MapBlockEntity, MobSpawnerBlockEntity, PistonBlockEntity, PotentSulfurBlockEntity,
        SculkCatalystBlockEntity, SculkSensorBlockEntity, SculkShriekerBlockEntity,
        ShelfBlockEntity, ShulkerBoxBlockEntity, SignBlockEntity, SignText, SkullBlockEntity,
        SmokerBlockEntity, StructureBlockBlockEntity, TestBlockBlockEntity,
        TestInstanceBlockBlockEntity, TrappedChestBlockEntity, TrialSpawnerBlockEntity,
        VaultBlockEntity,
    },
    common::{BlockPos, NbtTree},
    inventory::Inventory,
    item_stack::ItemStack,
};
use crate::plugin::bridge::{
    BlockEntityMutation, BlockEntitySnapshot, CommandBlockSnapshot, FurnaceSnapshot, HostQuery,
    HostReply, JigsawSnapshot, SignSnapshot, SignTextWire, StructureBlockSnapshot,
};
use crate::plugin::host_world::{stored_nbt_from_wit, unexpected_reply, wit_nbt_from_stored};
use crate::plugin::state::{BlockEntityHandle, InventoryTarget, PluginState};

pub(crate) fn register_block_entity(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    block_entity::add_to_linker::<_, HasSelf<_>>(linker, |state| state)
}

impl Host for PluginState {}

fn dye_color_to_u8(color: DyeColor) -> u8 {
    match color {
        DyeColor::White => 0,
        DyeColor::Orange => 1,
        DyeColor::Magenta => 2,
        DyeColor::LightBlue => 3,
        DyeColor::Yellow => 4,
        DyeColor::Lime => 5,
        DyeColor::Pink => 6,
        DyeColor::Gray => 7,
        DyeColor::LightGray => 8,
        DyeColor::Cyan => 9,
        DyeColor::Purple => 10,
        DyeColor::Blue => 11,
        DyeColor::Brown => 12,
        DyeColor::Green => 13,
        DyeColor::Red => 14,
        DyeColor::Black => 15,
    }
}

fn dye_color_from_u8(color: u8) -> DyeColor {
    match color {
        1 => DyeColor::Orange,
        2 => DyeColor::Magenta,
        3 => DyeColor::LightBlue,
        4 => DyeColor::Yellow,
        5 => DyeColor::Lime,
        6 => DyeColor::Pink,
        7 => DyeColor::Gray,
        8 => DyeColor::LightGray,
        9 => DyeColor::Cyan,
        10 => DyeColor::Purple,
        11 => DyeColor::Blue,
        12 => DyeColor::Brown,
        13 => DyeColor::Green,
        14 => DyeColor::Red,
        15 => DyeColor::Black,
        _ => DyeColor::White,
    }
}

fn sign_text_to_wit(wire: SignTextWire) -> SignText {
    SignText {
        messages: wire.messages,
        color: dye_color_from_u8(wire.color),
        has_glowing_text: wire.has_glowing_text,
    }
}

fn sign_text_from_wit(text: SignText) -> SignTextWire {
    SignTextWire {
        messages: text.messages,
        color: dye_color_to_u8(text.color),
        has_glowing_text: text.has_glowing_text,
    }
}

fn require_be_snap(
    state: &PluginState,
    method: &str,
    rep: u32,
) -> wasmtime::Result<BlockEntitySnapshot> {
    let handle = state.get_block_entity_handle(rep)?.clone();
    match state.require_live(
        method,
        HostQuery::GetBlockEntity {
            level: handle.level_index,
            pos: handle.pos,
        },
    )? {
        HostReply::BlockEntity(Some(snap)) => Ok(*snap),
        HostReply::BlockEntity(None) => Err(wasmtime::format_err!(
            "{method}: block entity no longer exists"
        )),
        other => Err(unexpected_reply(method, other)),
    }
}

fn mutate_be(
    state: &PluginState,
    method: &str,
    rep: u32,
    mutation: BlockEntityMutation,
) -> wasmtime::Result<()> {
    let handle = state.get_block_entity_handle(rep)?.clone();
    state.require_unit(
        method,
        HostQuery::MutateBlockEntity {
            level: handle.level_index,
            pos: handle.pos,
            mutation: Box::new(mutation),
        },
    )
}

fn alloc_handle(state: &mut PluginState, handle: BlockEntityHandle) -> u32 {
    state.insert_block_entity_handle(handle)
}

pub(crate) fn block_entity_type_from_snapshot(
    state: &mut PluginState,
    snap: BlockEntitySnapshot,
) -> BlockEntityType {
    let handle = BlockEntityHandle {
        level_index: snap.level_index,
        pos: snap.pos,
        kind: snap.kind.clone(),
    };
    let rep = alloc_handle(state, handle);
    match snap.kind.as_str() {
        "minecraft:command_block" => BlockEntityType::CommandBlockEntity(Resource::new_own(rep)),
        "minecraft:sign" => BlockEntityType::SignBlockEntity(Resource::new_own(rep)),
        "minecraft:hanging_sign" => BlockEntityType::HangingSignBlockEntity(Resource::new_own(rep)),
        "minecraft:jukebox" => BlockEntityType::JukeboxBlockEntity(Resource::new_own(rep)),
        "minecraft:chest" => BlockEntityType::ChestBlockEntity(Resource::new_own(rep)),
        "minecraft:trapped_chest" => {
            BlockEntityType::TrappedChestBlockEntity(Resource::new_own(rep))
        }
        "minecraft:mob_spawner" => BlockEntityType::MobSpawnerBlockEntity(Resource::new_own(rep)),
        "minecraft:map" => BlockEntityType::MapBlockEntity(Resource::new_own(rep)),
        "minecraft:banner" => BlockEntityType::BannerBlockEntity(Resource::new_own(rep)),
        "minecraft:barrel" => BlockEntityType::BarrelBlockEntity(Resource::new_own(rep)),
        "minecraft:beacon" => BlockEntityType::BeaconBlockEntity(Resource::new_own(rep)),
        "minecraft:bed" => BlockEntityType::BedBlockEntity(Resource::new_own(rep)),
        "minecraft:beehive" => BlockEntityType::BeehiveBlockEntity(Resource::new_own(rep)),
        "minecraft:bell" => BlockEntityType::BellBlockEntity(Resource::new_own(rep)),
        "minecraft:blast_furnace" => {
            BlockEntityType::BlastingFurnaceBlockEntity(Resource::new_own(rep))
        }
        "minecraft:brewing_stand" => {
            BlockEntityType::BrewingStandBlockEntity(Resource::new_own(rep))
        }
        "minecraft:brushable_block" => {
            BlockEntityType::BrushableBlockBlockEntity(Resource::new_own(rep))
        }
        "minecraft:calibrated_sculk_sensor" => {
            BlockEntityType::CalibratedSculkSensorBlockEntity(Resource::new_own(rep))
        }
        "minecraft:campfire" => BlockEntityType::CampfireBlockEntity(Resource::new_own(rep)),
        "minecraft:chiseled_bookshelf" => {
            BlockEntityType::ChiseledBookshelfBlockEntity(Resource::new_own(rep))
        }
        "minecraft:comparator" => BlockEntityType::ComparatorBlockEntity(Resource::new_own(rep)),
        "minecraft:conduit" => BlockEntityType::ConduitBlockEntity(Resource::new_own(rep)),
        "minecraft:copper_golem_statue" => {
            BlockEntityType::CopperGolemStatueBlockEntity(Resource::new_own(rep))
        }
        "minecraft:crafter" => BlockEntityType::CrafterBlockEntity(Resource::new_own(rep)),
        "minecraft:creaking_heart" => {
            BlockEntityType::CreakingHeartBlockEntity(Resource::new_own(rep))
        }
        "minecraft:daylight_detector" => {
            BlockEntityType::DaylightDetectorBlockEntity(Resource::new_own(rep))
        }
        "minecraft:decorated_pot" => {
            BlockEntityType::DecoratedPotBlockEntity(Resource::new_own(rep))
        }
        "minecraft:dispenser" => BlockEntityType::DispenserBlockEntity(Resource::new_own(rep)),
        "minecraft:dropper" => BlockEntityType::DropperBlockEntity(Resource::new_own(rep)),
        "minecraft:enchanting_table" => {
            BlockEntityType::EnchantingTableBlockEntity(Resource::new_own(rep))
        }
        "minecraft:end_gateway" => BlockEntityType::EndGatewayBlockEntity(Resource::new_own(rep)),
        "minecraft:end_portal" => BlockEntityType::EndPortalBlockEntity(Resource::new_own(rep)),
        "minecraft:ender_chest" => BlockEntityType::EnderChestBlockEntity(Resource::new_own(rep)),
        "minecraft:furnace" => BlockEntityType::FurnaceBlockEntity(Resource::new_own(rep)),
        "minecraft:hopper" => BlockEntityType::HopperBlockEntity(Resource::new_own(rep)),
        "minecraft:jigsaw" => BlockEntityType::JigsawBlockEntity(Resource::new_own(rep)),
        "minecraft:lectern" => BlockEntityType::LecternBlockEntity(Resource::new_own(rep)),
        "minecraft:piston" => BlockEntityType::PistonBlockEntity(Resource::new_own(rep)),
        "minecraft:potent_sulfur" => {
            BlockEntityType::PotentSulfurBlockEntity(Resource::new_own(rep))
        }
        "minecraft:sculk_catalyst" => {
            BlockEntityType::SculkCatalystBlockEntity(Resource::new_own(rep))
        }
        "minecraft:sculk_sensor" => BlockEntityType::SculkSensorBlockEntity(Resource::new_own(rep)),
        "minecraft:sculk_shrieker" => {
            BlockEntityType::SculkShriekerBlockEntity(Resource::new_own(rep))
        }
        "minecraft:shelf" => BlockEntityType::ShelfBlockEntity(Resource::new_own(rep)),
        "minecraft:shulker_box" => BlockEntityType::ShulkerBoxBlockEntity(Resource::new_own(rep)),
        "minecraft:skull" => BlockEntityType::SkullBlockEntity(Resource::new_own(rep)),
        "minecraft:smoker" => BlockEntityType::SmokerBlockEntity(Resource::new_own(rep)),
        "minecraft:structure_block" => {
            BlockEntityType::StructureBlockBlockEntity(Resource::new_own(rep))
        }
        "minecraft:test_block" => BlockEntityType::TestBlockBlockEntity(Resource::new_own(rep)),
        "minecraft:test_instance_block" => {
            BlockEntityType::TestInstanceBlockBlockEntity(Resource::new_own(rep))
        }
        "minecraft:trial_spawner" => {
            BlockEntityType::TrialSpawnerBlockEntity(Resource::new_own(rep))
        }
        "minecraft:vault" => BlockEntityType::VaultBlockEntity(Resource::new_own(rep)),
        _ => BlockEntityType::ContainerBlockEntity(Resource::new_own(rep)),
    }
}

impl HostBlockEntity for PluginState {
    fn resource_location(&mut self, self_: Resource<BlockEntity>) -> wasmtime::Result<String> {
        Ok(self.get_block_entity_handle(self_.rep())?.kind.clone())
    }

    fn get_position(&mut self, self_: Resource<BlockEntity>) -> wasmtime::Result<BlockPos> {
        let pos = self.get_block_entity_handle(self_.rep())?.pos;
        Ok(BlockPos {
            x: pos[0],
            y: pos[1],
            z: pos[2],
        })
    }

    fn get_id(&mut self, self_: Resource<BlockEntity>) -> wasmtime::Result<u32> {
        Ok(require_be_snap(self, "block-entity.get-id", self_.rep())?.id)
    }

    fn is_dirty(&mut self, self_: Resource<BlockEntity>) -> wasmtime::Result<bool> {
        Ok(require_be_snap(self, "block-entity.is-dirty", self_.rep())?.is_dirty)
    }

    fn clear_dirty(&mut self, self_: Resource<BlockEntity>) -> wasmtime::Result<()> {
        mutate_be(
            self,
            "block-entity.clear-dirty",
            self_.rep(),
            BlockEntityMutation::ClearDirty,
        )
    }

    fn set_custom_data(
        &mut self,
        self_: Resource<BlockEntity>,
        namespace: String,
        key: String,
        value: NbtTree,
    ) -> wasmtime::Result<()> {
        let value = Box::new(stored_nbt_from_wit(value)?);
        mutate_be(
            self,
            "block-entity.set-custom-data",
            self_.rep(),
            BlockEntityMutation::SetCustomData {
                namespace,
                key,
                value,
            },
        )
    }

    fn get_custom_data(
        &mut self,
        self_: Resource<BlockEntity>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<Option<NbtTree>> {
        let handle = self.get_block_entity_handle(self_.rep())?.clone();
        match self.require_live(
            "block-entity.get-custom-data",
            HostQuery::BlockEntityGetCustomData {
                level: handle.level_index,
                pos: handle.pos,
                namespace,
                key,
            },
        )? {
            HostReply::CustomData(opt) => Ok(opt.map(|tree| wit_nbt_from_stored(*tree))),
            other => Err(unexpected_reply("block-entity.get-custom-data", other)),
        }
    }

    fn remove_custom_data(
        &mut self,
        self_: Resource<BlockEntity>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<()> {
        mutate_be(
            self,
            "block-entity.remove-custom-data",
            self_.rep(),
            BlockEntityMutation::RemoveCustomData { namespace, key },
        )
    }

    fn has_custom_data(
        &mut self,
        self_: Resource<BlockEntity>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<bool> {
        let handle = self.get_block_entity_handle(self_.rep())?.clone();
        self.require_bool(
            "block-entity.has-custom-data",
            HostQuery::BlockEntityHasCustomData {
                level: handle.level_index,
                pos: handle.pos,
                namespace,
                key,
            },
        )
    }

    fn drop(&mut self, rep: Resource<BlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

fn be_inventory_target(
    state: &PluginState,
    res: &Resource<ContainerBlockEntity>,
) -> wasmtime::Result<InventoryTarget> {
    let h = state.get_block_entity_handle(res.rep())?;
    Ok(InventoryTarget::BlockEntity {
        level_index: h.level_index,
        pos: h.pos,
    })
}

impl HostContainerBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<ContainerBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_inventory(
        &mut self,
        self_: Resource<ContainerBlockEntity>,
    ) -> wasmtime::Result<Resource<Inventory>> {
        let target = be_inventory_target(self, &self_)?;
        Ok(self.push_inventory(target))
    }

    fn get_size(&mut self, self_: Resource<ContainerBlockEntity>) -> wasmtime::Result<u32> {
        let target = be_inventory_target(self, &self_)?;
        match self.require_live(
            "container-block-entity.get-size",
            HostQuery::InventorySize(target),
        )? {
            HostReply::U32(size) => Ok(size),
            other => Err(unexpected_reply("container-block-entity.get-size", other)),
        }
    }

    fn is_empty(&mut self, self_: Resource<ContainerBlockEntity>) -> wasmtime::Result<bool> {
        let target = be_inventory_target(self, &self_)?;
        self.require_bool(
            "container-block-entity.is-empty",
            HostQuery::InventoryIsEmpty(target),
        )
    }

    fn get_stack(
        &mut self,
        self_: Resource<ContainerBlockEntity>,
        slot: u32,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        let target = be_inventory_target(self, &self_)?;
        match self.require_live(
            "container-block-entity.get-stack",
            HostQuery::InventoryGetItem { target, slot },
        )? {
            HostReply::Item(opt) => Ok(opt.map(|item| self.push_item_stack(*item))),
            other => Err(unexpected_reply("container-block-entity.get-stack", other)),
        }
    }

    fn set_stack(
        &mut self,
        self_: Resource<ContainerBlockEntity>,
        slot: u32,
        stack: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        let item = match stack {
            Some(res) => Some(Box::new(self.take_item_stack(res)?)),
            None => None,
        };
        let target = be_inventory_target(self, &self_)?;
        self.require_unit(
            "container-block-entity.set-stack",
            HostQuery::InventorySetItem { target, slot, item },
        )
    }

    fn remove_stack(
        &mut self,
        self_: Resource<ContainerBlockEntity>,
        slot: u32,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        let target = be_inventory_target(self, &self_)?;
        match self.require_live(
            "container-block-entity.remove-stack",
            HostQuery::InventoryRemoveItem { target, slot },
        )? {
            HostReply::Item(opt) => Ok(opt.map(|item| self.push_item_stack(*item))),
            other => Err(unexpected_reply(
                "container-block-entity.remove-stack",
                other,
            )),
        }
    }

    fn clear(&mut self, self_: Resource<ContainerBlockEntity>) -> wasmtime::Result<()> {
        let target = be_inventory_target(self, &self_)?;
        self.require_unit(
            "container-block-entity.clear",
            HostQuery::InventoryClear(target),
        )
    }

    fn drop(&mut self, rep: Resource<ContainerBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

macro_rules! impl_simple_be {
    ($trait_name:ident, $res_ty:ident) => {
        impl $trait_name for PluginState {
            fn get_block_entity(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<Resource<BlockEntity>> {
                let h = self.get_block_entity_handle(self_.rep())?.clone();
                Ok(Resource::new_own(alloc_handle(self, h)))
            }

            fn drop(&mut self, rep: Resource<$res_ty>) -> wasmtime::Result<()> {
                self.remove_block_entity_handle(rep.rep());
                Ok(())
            }
        }
    };
}

macro_rules! impl_container_be {
    ($trait_name:ident, $res_ty:ident) => {
        impl $trait_name for PluginState {
            fn get_block_entity(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<Resource<BlockEntity>> {
                let h = self.get_block_entity_handle(self_.rep())?.clone();
                Ok(Resource::new_own(alloc_handle(self, h)))
            }

            fn get_container(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
                let h = self.get_block_entity_handle(self_.rep())?.clone();
                Ok(Resource::new_own(alloc_handle(self, h)))
            }

            fn drop(&mut self, rep: Resource<$res_ty>) -> wasmtime::Result<()> {
                self.remove_block_entity_handle(rep.rep());
                Ok(())
            }
        }
    };
}

macro_rules! impl_viewer_container_be {
    ($trait_name:ident, $res_ty:ident, $method_prefix:expr) => {
        impl $trait_name for PluginState {
            fn get_block_entity(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<Resource<BlockEntity>> {
                let h = self.get_block_entity_handle(self_.rep())?.clone();
                Ok(Resource::new_own(alloc_handle(self, h)))
            }

            fn get_container(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
                let h = self.get_block_entity_handle(self_.rep())?.clone();
                Ok(Resource::new_own(alloc_handle(self, h)))
            }

            fn viewer_count(&mut self, self_: Resource<$res_ty>) -> wasmtime::Result<u32> {
                Ok(require_be_snap(self, $method_prefix, self_.rep())?.viewer_count)
            }

            fn drop(&mut self, rep: Resource<$res_ty>) -> wasmtime::Result<()> {
                self.remove_block_entity_handle(rep.rep());
                Ok(())
            }
        }
    };
}

macro_rules! impl_sign_be {
    ($trait_name:ident, $res_ty:ident, $prefix:expr) => {
        impl $trait_name for PluginState {
            fn get_block_entity(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<Resource<BlockEntity>> {
                let h = self.get_block_entity_handle(self_.rep())?.clone();
                Ok(Resource::new_own(alloc_handle(self, h)))
            }

            fn get_front_text(&mut self, self_: Resource<$res_ty>) -> wasmtime::Result<SignText> {
                let snap = require_be_snap(self, concat!($prefix, ".get-front-text"), self_.rep())?;
                let SignSnapshot { front, .. } = snap.sign.unwrap_or_else(default_sign_snapshot);
                Ok(sign_text_to_wit(front))
            }

            fn set_front_text(
                &mut self,
                self_: Resource<$res_ty>,
                text: SignText,
            ) -> wasmtime::Result<()> {
                mutate_be(
                    self,
                    concat!($prefix, ".set-front-text"),
                    self_.rep(),
                    BlockEntityMutation::SetSignText {
                        front: true,
                        text: sign_text_from_wit(text),
                    },
                )
            }

            fn get_back_text(&mut self, self_: Resource<$res_ty>) -> wasmtime::Result<SignText> {
                let snap = require_be_snap(self, concat!($prefix, ".get-back-text"), self_.rep())?;
                let SignSnapshot { back, .. } = snap.sign.unwrap_or_else(default_sign_snapshot);
                Ok(sign_text_to_wit(back))
            }

            fn set_back_text(
                &mut self,
                self_: Resource<$res_ty>,
                text: SignText,
            ) -> wasmtime::Result<()> {
                mutate_be(
                    self,
                    concat!($prefix, ".set-back-text"),
                    self_.rep(),
                    BlockEntityMutation::SetSignText {
                        front: false,
                        text: sign_text_from_wit(text),
                    },
                )
            }

            fn is_waxed(&mut self, self_: Resource<$res_ty>) -> wasmtime::Result<bool> {
                let snap = require_be_snap(self, concat!($prefix, ".is-waxed"), self_.rep())?;
                Ok(snap.sign.is_some_and(|s| s.waxed))
            }

            fn set_waxed(&mut self, self_: Resource<$res_ty>, waxed: bool) -> wasmtime::Result<()> {
                mutate_be(
                    self,
                    concat!($prefix, ".set-waxed"),
                    self_.rep(),
                    BlockEntityMutation::SetSignWaxed(waxed),
                )
            }

            fn drop(&mut self, rep: Resource<$res_ty>) -> wasmtime::Result<()> {
                self.remove_block_entity_handle(rep.rep());
                Ok(())
            }
        }
    };
}

macro_rules! impl_furnace_be {
    ($trait_name:ident, $res_ty:ident, $prefix:expr) => {
        impl $trait_name for PluginState {
            fn get_block_entity(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<Resource<BlockEntity>> {
                let h = self.get_block_entity_handle(self_.rep())?.clone();
                Ok(Resource::new_own(alloc_handle(self, h)))
            }

            fn get_container(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
                let h = self.get_block_entity_handle(self_.rep())?.clone();
                Ok(Resource::new_own(alloc_handle(self, h)))
            }

            fn get_cooking_time_spent(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<u16> {
                Ok(furnace_snap(
                    self,
                    concat!($prefix, ".get-cooking-time-spent"),
                    self_.rep(),
                )?
                .cooking_time_spent)
            }

            fn get_cooking_total_time(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<u16> {
                Ok(furnace_snap(
                    self,
                    concat!($prefix, ".get-cooking-total-time"),
                    self_.rep(),
                )?
                .cooking_total_time)
            }

            fn get_lit_time_remaining(
                &mut self,
                self_: Resource<$res_ty>,
            ) -> wasmtime::Result<u16> {
                Ok(furnace_snap(
                    self,
                    concat!($prefix, ".get-lit-time-remaining"),
                    self_.rep(),
                )?
                .lit_time_remaining)
            }

            fn get_lit_total_time(&mut self, self_: Resource<$res_ty>) -> wasmtime::Result<u16> {
                Ok(
                    furnace_snap(self, concat!($prefix, ".get-lit-total-time"), self_.rep())?
                        .lit_total_time,
                )
            }

            fn is_burning(&mut self, self_: Resource<$res_ty>) -> wasmtime::Result<bool> {
                Ok(furnace_snap(self, concat!($prefix, ".is-burning"), self_.rep())?.is_burning)
            }

            fn drop(&mut self, rep: Resource<$res_ty>) -> wasmtime::Result<()> {
                self.remove_block_entity_handle(rep.rep());
                Ok(())
            }
        }
    };
}

fn default_sign_snapshot() -> SignSnapshot {
    let empty = || SignTextWire {
        messages: vec![String::new(); 4],
        color: 15,
        has_glowing_text: false,
    };
    SignSnapshot {
        front: empty(),
        back: empty(),
        waxed: false,
    }
}

fn furnace_snap(state: &PluginState, method: &str, rep: u32) -> wasmtime::Result<FurnaceSnapshot> {
    Ok(require_be_snap(state, method, rep)?
        .furnace
        .unwrap_or(FurnaceSnapshot {
            cooking_time_spent: 0,
            cooking_total_time: 0,
            lit_time_remaining: 0,
            lit_total_time: 0,
            is_burning: false,
        }))
}

fn command_snap(
    state: &PluginState,
    method: &str,
    rep: u32,
) -> wasmtime::Result<CommandBlockSnapshot> {
    Ok(require_be_snap(state, method, rep)?
        .command_block
        .unwrap_or(CommandBlockSnapshot {
            last_output: String::new(),
            track_output: false,
            success_count: 0,
            command: String::new(),
            auto: false,
            condition_met: false,
            powered: false,
        }))
}

fn jigsaw_snap(state: &PluginState, method: &str, rep: u32) -> wasmtime::Result<JigsawSnapshot> {
    Ok(require_be_snap(state, method, rep)?
        .jigsaw
        .unwrap_or(JigsawSnapshot {
            name: String::new(),
            target: String::new(),
            pool: String::new(),
            final_state: String::new(),
            selection_priority: 0,
            placement_priority: 0,
        }))
}

fn structure_snap(
    state: &PluginState,
    method: &str,
    rep: u32,
) -> wasmtime::Result<StructureBlockSnapshot> {
    Ok(require_be_snap(state, method, rep)?
        .structure
        .unwrap_or(StructureBlockSnapshot {
            name: String::new(),
            author: String::new(),
            mode: "SAVE".to_owned(),
            integrity: 1.0,
            seed: 0,
        }))
}

impl_simple_be!(HostBedBlockEntity, BedBlockEntity);
impl_simple_be!(HostBrushableBlockBlockEntity, BrushableBlockBlockEntity);
impl_simple_be!(
    HostCalibratedSculkSensorBlockEntity,
    CalibratedSculkSensorBlockEntity
);
impl_simple_be!(HostConduitBlockEntity, ConduitBlockEntity);
impl_simple_be!(
    HostCopperGolemStatueBlockEntity,
    CopperGolemStatueBlockEntity
);
impl_simple_be!(HostDaylightDetectorBlockEntity, DaylightDetectorBlockEntity);
impl_simple_be!(HostDecoratedPotBlockEntity, DecoratedPotBlockEntity);
impl_simple_be!(HostEnchantingTableBlockEntity, EnchantingTableBlockEntity);
impl_simple_be!(HostEndPortalBlockEntity, EndPortalBlockEntity);
impl_simple_be!(HostPotentSulfurBlockEntity, PotentSulfurBlockEntity);
impl_simple_be!(HostSculkCatalystBlockEntity, SculkCatalystBlockEntity);
impl_simple_be!(HostSculkSensorBlockEntity, SculkSensorBlockEntity);
impl_simple_be!(HostTestBlockBlockEntity, TestBlockBlockEntity);
impl_simple_be!(
    HostTestInstanceBlockBlockEntity,
    TestInstanceBlockBlockEntity
);
impl_simple_be!(HostTrialSpawnerBlockEntity, TrialSpawnerBlockEntity);
impl_simple_be!(HostVaultBlockEntity, VaultBlockEntity);

impl_container_be!(HostCampfireBlockEntity, CampfireBlockEntity);
impl_container_be!(HostDispenserBlockEntity, DispenserBlockEntity);
impl_container_be!(HostDropperBlockEntity, DropperBlockEntity);
impl_container_be!(HostShelfBlockEntity, ShelfBlockEntity);

impl_viewer_container_be!(
    HostChestBlockEntity,
    ChestBlockEntity,
    "chest-block-entity.viewer-count"
);
impl_viewer_container_be!(
    HostTrappedChestBlockEntity,
    TrappedChestBlockEntity,
    "trapped-chest-block-entity.viewer-count"
);
impl_viewer_container_be!(
    HostBarrelBlockEntity,
    BarrelBlockEntity,
    "barrel-block-entity.viewer-count"
);
impl_viewer_container_be!(
    HostShulkerBoxBlockEntity,
    ShulkerBoxBlockEntity,
    "shulker-box-block-entity.viewer-count"
);

impl_sign_be!(HostSignBlockEntity, SignBlockEntity, "sign-block-entity");
impl_sign_be!(
    HostHangingSignBlockEntity,
    HangingSignBlockEntity,
    "hanging-sign-block-entity"
);

impl_furnace_be!(
    HostFurnaceBlockEntity,
    FurnaceBlockEntity,
    "furnace-block-entity"
);
impl_furnace_be!(
    HostBlastingFurnaceBlockEntity,
    BlastingFurnaceBlockEntity,
    "blasting-furnace-block-entity"
);
impl_furnace_be!(
    HostSmokerBlockEntity,
    SmokerBlockEntity,
    "smoker-block-entity"
);

impl HostCommandBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<CommandBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn last_output(&mut self, self_: Resource<CommandBlockEntity>) -> wasmtime::Result<String> {
        Ok(command_snap(self, "command-block-entity.last-output", self_.rep())?.last_output)
    }

    fn track_output(&mut self, self_: Resource<CommandBlockEntity>) -> wasmtime::Result<bool> {
        Ok(command_snap(self, "command-block-entity.track-output", self_.rep())?.track_output)
    }

    fn success_count(&mut self, self_: Resource<CommandBlockEntity>) -> wasmtime::Result<u32> {
        Ok(command_snap(self, "command-block-entity.success-count", self_.rep())?.success_count)
    }

    fn command(&mut self, self_: Resource<CommandBlockEntity>) -> wasmtime::Result<String> {
        Ok(command_snap(self, "command-block-entity.command", self_.rep())?.command)
    }

    fn auto(&mut self, self_: Resource<CommandBlockEntity>) -> wasmtime::Result<bool> {
        Ok(command_snap(self, "command-block-entity.auto", self_.rep())?.auto)
    }

    fn condition_met(&mut self, self_: Resource<CommandBlockEntity>) -> wasmtime::Result<bool> {
        Ok(command_snap(self, "command-block-entity.condition-met", self_.rep())?.condition_met)
    }

    fn powered(&mut self, self_: Resource<CommandBlockEntity>) -> wasmtime::Result<bool> {
        Ok(command_snap(self, "command-block-entity.powered", self_.rep())?.powered)
    }

    fn drop(&mut self, rep: Resource<CommandBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostJukeboxBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<JukeboxBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_container(
        &mut self,
        self_: Resource<JukeboxBlockEntity>,
    ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn is_playing(&mut self, self_: Resource<JukeboxBlockEntity>) -> wasmtime::Result<bool> {
        Ok(
            require_be_snap(self, "jukebox-block-entity.is-playing", self_.rep())?
                .jukebox_playing
                .unwrap_or(false),
        )
    }

    fn stop_playing(&mut self, self_: Resource<JukeboxBlockEntity>) -> wasmtime::Result<()> {
        mutate_be(
            self,
            "jukebox-block-entity.stop-playing",
            self_.rep(),
            BlockEntityMutation::JukeboxStopPlaying,
        )
    }

    fn start_playing(
        &mut self,
        self_: Resource<JukeboxBlockEntity>,
        length_in_ticks: u64,
    ) -> wasmtime::Result<()> {
        mutate_be(
            self,
            "jukebox-block-entity.start-playing",
            self_.rep(),
            BlockEntityMutation::JukeboxStartPlaying(length_in_ticks),
        )
    }

    fn drop(&mut self, rep: Resource<JukeboxBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostMobSpawnerBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<MobSpawnerBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_spawn_count(&mut self, self_: Resource<MobSpawnerBlockEntity>) -> wasmtime::Result<i32> {
        Ok(require_be_snap(
            self,
            "mob-spawner-block-entity.get-spawn-count",
            self_.rep(),
        )?
        .spawner
        .map_or(4, |s| s.0))
    }

    fn get_spawn_range(&mut self, self_: Resource<MobSpawnerBlockEntity>) -> wasmtime::Result<i32> {
        Ok(require_be_snap(
            self,
            "mob-spawner-block-entity.get-spawn-range",
            self_.rep(),
        )?
        .spawner
        .map_or(4, |s| s.1))
    }

    fn get_delay(&mut self, self_: Resource<MobSpawnerBlockEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_be_snap(self, "mob-spawner-block-entity.get-delay", self_.rep())?
                .spawner
                .map_or(20, |s| s.2),
        )
    }

    fn drop(&mut self, rep: Resource<MobSpawnerBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostMapBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<MapBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_map_id(&mut self, self_: Resource<MapBlockEntity>) -> wasmtime::Result<i32> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        match self.require_live(
            "map-block-entity.get-map-id",
            HostQuery::BlockEntityMapGet {
                level: h.level_index,
                pos: h.pos,
            },
        )? {
            HostReply::MapData((id, _)) => Ok(id),
            other => Err(unexpected_reply("map-block-entity.get-map-id", other)),
        }
    }

    fn set_map_id(&mut self, self_: Resource<MapBlockEntity>, map_id: i32) -> wasmtime::Result<()> {
        mutate_be(
            self,
            "map-block-entity.set-map-id",
            self_.rep(),
            BlockEntityMutation::SetMapId(map_id),
        )
    }

    fn get_colors(&mut self, self_: Resource<MapBlockEntity>) -> wasmtime::Result<Vec<u8>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        match self.require_live(
            "map-block-entity.get-colors",
            HostQuery::BlockEntityMapGet {
                level: h.level_index,
                pos: h.pos,
            },
        )? {
            HostReply::MapData((_, colors)) => Ok(colors),
            other => Err(unexpected_reply("map-block-entity.get-colors", other)),
        }
    }

    fn set_colors(
        &mut self,
        self_: Resource<MapBlockEntity>,
        colors: Vec<u8>,
    ) -> wasmtime::Result<()> {
        mutate_be(
            self,
            "map-block-entity.set-colors",
            self_.rep(),
            BlockEntityMutation::SetMapColors(colors),
        )
    }

    fn set_pixel(
        &mut self,
        self_: Resource<MapBlockEntity>,
        x: u32,
        y: u32,
        color: u8,
    ) -> wasmtime::Result<()> {
        mutate_be(
            self,
            "map-block-entity.set-pixel",
            self_.rep(),
            BlockEntityMutation::SetMapPixel { x, y, color },
        )
    }

    fn get_pixel(
        &mut self,
        self_: Resource<MapBlockEntity>,
        x: u32,
        y: u32,
    ) -> wasmtime::Result<u8> {
        let colors = self.get_colors(self_)?;
        let idx = (y as usize).saturating_mul(128).saturating_add(x as usize);
        Ok(colors.get(idx).copied().unwrap_or(0))
    }

    fn update(&mut self, self_: Resource<MapBlockEntity>) -> wasmtime::Result<()> {
        mutate_be(
            self,
            "map-block-entity.update",
            self_.rep(),
            BlockEntityMutation::ClearDirty,
        )
    }

    fn stream_frame(
        &mut self,
        self_: Resource<MapBlockEntity>,
        frame_data: Vec<u8>,
    ) -> wasmtime::Result<()> {
        mutate_be(
            self,
            "map-block-entity.stream-frame",
            self_.rep(),
            BlockEntityMutation::SetMapColors(frame_data),
        )
    }

    fn drop(&mut self, rep: Resource<MapBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostBannerBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<BannerBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_custom_name(
        &mut self,
        self_: Resource<BannerBlockEntity>,
    ) -> wasmtime::Result<Option<String>> {
        Ok(
            require_be_snap(self, "banner-block-entity.get-custom-name", self_.rep())?
                .banner_custom_name,
        )
    }

    fn drop(&mut self, rep: Resource<BannerBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostBeaconBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<BeaconBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_container(
        &mut self,
        self_: Resource<BeaconBlockEntity>,
    ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_primary_effect(&mut self, self_: Resource<BeaconBlockEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_be_snap(self, "beacon-block-entity.get-primary-effect", self_.rep())?
                .beacon
                .map_or(-1, |b| b.0),
        )
    }

    fn get_secondary_effect(
        &mut self,
        self_: Resource<BeaconBlockEntity>,
    ) -> wasmtime::Result<i32> {
        Ok(require_be_snap(
            self,
            "beacon-block-entity.get-secondary-effect",
            self_.rep(),
        )?
        .beacon
        .map_or(-1, |b| b.1))
    }

    fn get_levels(&mut self, self_: Resource<BeaconBlockEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_be_snap(self, "beacon-block-entity.get-levels", self_.rep())?
                .beacon
                .map_or(0, |b| b.2),
        )
    }

    fn drop(&mut self, rep: Resource<BeaconBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostBeehiveBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<BeehiveBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_bee_count(&mut self, self_: Resource<BeehiveBlockEntity>) -> wasmtime::Result<u32> {
        Ok(
            require_be_snap(self, "beehive-block-entity.get-bee-count", self_.rep())?
                .bee_count
                .unwrap_or(0),
        )
    }

    fn drop(&mut self, rep: Resource<BeehiveBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostBellBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<BellBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn is_ringing(&mut self, self_: Resource<BellBlockEntity>) -> wasmtime::Result<bool> {
        Ok(
            require_be_snap(self, "bell-block-entity.is-ringing", self_.rep())?
                .bell
                .is_some_and(|b| b.0),
        )
    }

    fn get_ring_ticks(&mut self, self_: Resource<BellBlockEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_be_snap(self, "bell-block-entity.get-ring-ticks", self_.rep())?
                .bell
                .map_or(0, |b| b.1),
        )
    }

    fn drop(&mut self, rep: Resource<BellBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostBrewingStandBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<BrewingStandBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_container(
        &mut self,
        self_: Resource<BrewingStandBlockEntity>,
    ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_brew_time(&mut self, self_: Resource<BrewingStandBlockEntity>) -> wasmtime::Result<i32> {
        Ok(require_be_snap(
            self,
            "brewing-stand-block-entity.get-brew-time",
            self_.rep(),
        )?
        .brewing
        .map_or(0, |b| b.0))
    }

    fn get_fuel(&mut self, self_: Resource<BrewingStandBlockEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_be_snap(self, "brewing-stand-block-entity.get-fuel", self_.rep())?
                .brewing
                .map_or(0, |b| b.1),
        )
    }

    fn drop(&mut self, rep: Resource<BrewingStandBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostChiseledBookshelfBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<ChiseledBookshelfBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_container(
        &mut self,
        self_: Resource<ChiseledBookshelfBlockEntity>,
    ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_last_interacted_slot(
        &mut self,
        self_: Resource<ChiseledBookshelfBlockEntity>,
    ) -> wasmtime::Result<i8> {
        Ok(require_be_snap(
            self,
            "chiseled-bookshelf-block-entity.get-last-interacted-slot",
            self_.rep(),
        )?
        .bookshelf_last_slot
        .unwrap_or(-1))
    }

    fn drop(&mut self, rep: Resource<ChiseledBookshelfBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostComparatorBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<ComparatorBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_output_signal(
        &mut self,
        self_: Resource<ComparatorBlockEntity>,
    ) -> wasmtime::Result<u8> {
        Ok(require_be_snap(
            self,
            "comparator-block-entity.get-output-signal",
            self_.rep(),
        )?
        .comparator_output
        .unwrap_or(0))
    }

    fn drop(&mut self, rep: Resource<ComparatorBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostCrafterBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<CrafterBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_container(
        &mut self,
        self_: Resource<CrafterBlockEntity>,
    ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_crafting_ticks_remaining(
        &mut self,
        self_: Resource<CrafterBlockEntity>,
    ) -> wasmtime::Result<i32> {
        Ok(require_be_snap(
            self,
            "crafter-block-entity.get-crafting-ticks-remaining",
            self_.rep(),
        )?
        .crafter
        .map_or(0, |c| c.0))
    }

    fn is_triggered(&mut self, self_: Resource<CrafterBlockEntity>) -> wasmtime::Result<bool> {
        Ok(
            require_be_snap(self, "crafter-block-entity.is-triggered", self_.rep())?
                .crafter
                .is_some_and(|c| c.1),
        )
    }

    fn drop(&mut self, rep: Resource<CrafterBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostCreakingHeartBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<CreakingHeartBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_creaking_uuid(
        &mut self,
        self_: Resource<CreakingHeartBlockEntity>,
    ) -> wasmtime::Result<Option<String>> {
        Ok(require_be_snap(
            self,
            "creaking-heart-block-entity.get-creaking-uuid",
            self_.rep(),
        )?
        .creaking_uuid)
    }

    fn drop(&mut self, rep: Resource<CreakingHeartBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostEndGatewayBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<EndGatewayBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_age(&mut self, self_: Resource<EndGatewayBlockEntity>) -> wasmtime::Result<i64> {
        Ok(
            require_be_snap(self, "end-gateway-block-entity.get-age", self_.rep())?
                .gateway
                .map_or(0, |g| g.0),
        )
    }

    fn is_exact_teleport(
        &mut self,
        self_: Resource<EndGatewayBlockEntity>,
    ) -> wasmtime::Result<bool> {
        Ok(require_be_snap(
            self,
            "end-gateway-block-entity.is-exact-teleport",
            self_.rep(),
        )?
        .gateway
        .is_some_and(|g| g.1))
    }

    fn drop(&mut self, rep: Resource<EndGatewayBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostEnderChestBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<EnderChestBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn viewer_count(&mut self, self_: Resource<EnderChestBlockEntity>) -> wasmtime::Result<u32> {
        Ok(
            require_be_snap(self, "ender-chest-block-entity.viewer-count", self_.rep())?
                .viewer_count,
        )
    }

    fn drop(&mut self, rep: Resource<EnderChestBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostHopperBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<HopperBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_container(
        &mut self,
        self_: Resource<HopperBlockEntity>,
    ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_cooldown(&mut self, self_: Resource<HopperBlockEntity>) -> wasmtime::Result<i32> {
        Ok(
            require_be_snap(self, "hopper-block-entity.get-cooldown", self_.rep())?
                .hopper_cooldown
                .unwrap_or(-1),
        )
    }

    fn drop(&mut self, rep: Resource<HopperBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostJigsawBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<JigsawBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_name(&mut self, self_: Resource<JigsawBlockEntity>) -> wasmtime::Result<String> {
        Ok(jigsaw_snap(self, "jigsaw-block-entity.get-name", self_.rep())?.name)
    }

    fn get_target(&mut self, self_: Resource<JigsawBlockEntity>) -> wasmtime::Result<String> {
        Ok(jigsaw_snap(self, "jigsaw-block-entity.get-target", self_.rep())?.target)
    }

    fn get_pool(&mut self, self_: Resource<JigsawBlockEntity>) -> wasmtime::Result<String> {
        Ok(jigsaw_snap(self, "jigsaw-block-entity.get-pool", self_.rep())?.pool)
    }

    fn get_final_state(&mut self, self_: Resource<JigsawBlockEntity>) -> wasmtime::Result<String> {
        Ok(jigsaw_snap(self, "jigsaw-block-entity.get-final-state", self_.rep())?.final_state)
    }

    fn get_selection_priority(
        &mut self,
        self_: Resource<JigsawBlockEntity>,
    ) -> wasmtime::Result<i32> {
        Ok(jigsaw_snap(
            self,
            "jigsaw-block-entity.get-selection-priority",
            self_.rep(),
        )?
        .selection_priority)
    }

    fn get_placement_priority(
        &mut self,
        self_: Resource<JigsawBlockEntity>,
    ) -> wasmtime::Result<i32> {
        Ok(jigsaw_snap(
            self,
            "jigsaw-block-entity.get-placement-priority",
            self_.rep(),
        )?
        .placement_priority)
    }

    fn drop(&mut self, rep: Resource<JigsawBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostLecternBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<LecternBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_container(
        &mut self,
        self_: Resource<LecternBlockEntity>,
    ) -> wasmtime::Result<Resource<ContainerBlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_page(&mut self, self_: Resource<LecternBlockEntity>) -> wasmtime::Result<u32> {
        Ok(
            require_be_snap(self, "lectern-block-entity.get-page", self_.rep())?
                .lectern_page
                .unwrap_or(0),
        )
    }

    fn drop(&mut self, rep: Resource<LecternBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostPistonBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<PistonBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_progress(&mut self, self_: Resource<PistonBlockEntity>) -> wasmtime::Result<f32> {
        Ok(
            require_be_snap(self, "piston-block-entity.get-progress", self_.rep())?
                .piston
                .map_or(0.0, |p| p.0),
        )
    }

    fn is_extending(&mut self, self_: Resource<PistonBlockEntity>) -> wasmtime::Result<bool> {
        Ok(
            require_be_snap(self, "piston-block-entity.is-extending", self_.rep())?
                .piston
                .is_some_and(|p| p.1),
        )
    }

    fn is_source(&mut self, self_: Resource<PistonBlockEntity>) -> wasmtime::Result<bool> {
        Ok(
            require_be_snap(self, "piston-block-entity.is-source", self_.rep())?
                .piston
                .is_some_and(|p| p.2),
        )
    }

    fn drop(&mut self, rep: Resource<PistonBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostSculkShriekerBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<SculkShriekerBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_warning_level(
        &mut self,
        self_: Resource<SculkShriekerBlockEntity>,
    ) -> wasmtime::Result<i32> {
        Ok(require_be_snap(
            self,
            "sculk-shrieker-block-entity.get-warning-level",
            self_.rep(),
        )?
        .sculk_warning_level
        .unwrap_or(0))
    }

    fn drop(&mut self, rep: Resource<SculkShriekerBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostSkullBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<SkullBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_note_block_sound(
        &mut self,
        self_: Resource<SkullBlockEntity>,
    ) -> wasmtime::Result<Option<String>> {
        Ok(
            require_be_snap(self, "skull-block-entity.get-note-block-sound", self_.rep())?
                .skull_note_sound,
        )
    }

    fn drop(&mut self, rep: Resource<SkullBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}

impl HostStructureBlockBlockEntity for PluginState {
    fn get_block_entity(
        &mut self,
        self_: Resource<StructureBlockBlockEntity>,
    ) -> wasmtime::Result<Resource<BlockEntity>> {
        let h = self.get_block_entity_handle(self_.rep())?.clone();
        Ok(Resource::new_own(alloc_handle(self, h)))
    }

    fn get_name(&mut self, self_: Resource<StructureBlockBlockEntity>) -> wasmtime::Result<String> {
        Ok(structure_snap(self, "structure-block-block-entity.get-name", self_.rep())?.name)
    }

    fn get_author(
        &mut self,
        self_: Resource<StructureBlockBlockEntity>,
    ) -> wasmtime::Result<String> {
        Ok(structure_snap(self, "structure-block-block-entity.get-author", self_.rep())?.author)
    }

    fn get_mode(&mut self, self_: Resource<StructureBlockBlockEntity>) -> wasmtime::Result<String> {
        Ok(structure_snap(self, "structure-block-block-entity.get-mode", self_.rep())?.mode)
    }

    fn get_integrity(
        &mut self,
        self_: Resource<StructureBlockBlockEntity>,
    ) -> wasmtime::Result<f32> {
        Ok(structure_snap(
            self,
            "structure-block-block-entity.get-integrity",
            self_.rep(),
        )?
        .integrity)
    }

    fn get_seed(&mut self, self_: Resource<StructureBlockBlockEntity>) -> wasmtime::Result<i64> {
        Ok(structure_snap(self, "structure-block-block-entity.get-seed", self_.rep())?.seed)
    }

    fn drop(&mut self, rep: Resource<StructureBlockBlockEntity>) -> wasmtime::Result<()> {
        self.remove_block_entity_handle(rep.rep());
        Ok(())
    }
}
