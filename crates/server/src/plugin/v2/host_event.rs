#![forbid(unsafe_code)]
#![deny(clippy::all)]

use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    common::ClickType as V1ClickType,
    event::EventType as V1EventType,
    java_packets::{
        CCustomPayload as V1CCustomPayload, ClientboundPacket as V1JavaClientboundPacket,
        ConfigCPluginMessage as V1ConfigCPluginMessage,
        ConfigSPluginMessage as V1ConfigSPluginMessage, SCustomPayload as V1SCustomPayload,
        ServerboundPacket as V1JavaServerboundPacket,
    },
};
use crate::plugin::bridge::HostQuery;
use crate::plugin::bridge::HostReply;
use crate::plugin::dynamic_event::{InteractActionKind, PluginEvent};
use crate::plugin::host_server::unsupported;
use crate::plugin::host_text::PluginText;
use crate::plugin::state::{PlayerSnapshot, PluginState, WorldHandle};
use crate::plugin::v2::bindings::generated::pumpkin::plugin::{
    common::{BlockPos, ClickType, Hand},
    event::{
        self, AreaEffectCloudApplyEvent, ArrowBodyCountChangeEvent, AsyncPlayerChatEvent,
        AsyncPlayerPreLoginEvent, AsyncStructureGenerateEvent, AsyncStructureSpawnEvent,
        BatToggleSleepEvent, BedrockConnectionPacketReceivedEvent,
        BedrockConnectionPacketSentEvent, BedrockFormResponseEvent, BellResonateEvent,
        BellRingEvent, BlockBreakEvent, BlockBrushEvent, BlockBurnEvent, BlockCanBuildEvent,
        BlockCookEvent, BlockDamageAbortEvent, BlockDamageEvent, BlockDestroyEvent,
        BlockDispenseArmorEvent, BlockDispenseEvent, BlockDispenseLootEvent, BlockDropItemEvent,
        BlockExpEvent, BlockExplodeEvent, BlockFadeEvent, BlockFertilizeEvent, BlockFormEvent,
        BlockFromToEvent, BlockGrowEvent, BlockIgniteEvent, BlockMultiPlaceEvent,
        BlockPhysicsEvent, BlockPistonExtendEvent, BlockPistonRetractEvent, BlockPlaceEvent,
        BlockReceiveGameEvent, BlockRedstoneEvent, BlockShearEntityEvent, BlockSpreadEvent,
        BrewEvent, BrewingStandFuelEvent, BrewingStartEvent, CampfireStartEvent,
        CauldronLevelChangeEvent, ChunkLoadEvent, ChunkPopulateEvent, ChunkSaveEvent,
        ChunkSendEvent, ChunkUnloadEvent, ClientboundPacket, CraftItemEvent, CrafterCraftEvent,
        CreatureSpawnEvent, CreeperPowerEvent, DialogClearEvent, DialogClickActionEvent,
        DialogShowEvent, EnchantItemEvent, EnderDragonChangePhaseEvent, EntitiesLoadEvent,
        EntitiesUnloadEvent, EntityAirChangeEvent, EntityBlockFormEvent, EntityBreakDoorEvent,
        EntityBreedEvent, EntityChangeBlockEvent, EntityCombustByBlockEvent,
        EntityCombustByEntityEvent, EntityCombustEvent, EntityDamageByBlockEvent,
        EntityDamageByEntityEvent, EntityDamageEvent, EntityDeathEvent, EntityDismountEvent,
        EntityDropItemEvent, EntityDyeEvent, EntityEnterBlockEvent, EntityEnterLoveModeEvent,
        EntityExhaustionEvent, EntityExplodeEvent, EntityInteractEvent,
        EntityKnockbackByEntityEvent, EntityKnockbackEvent, EntityMountEvent,
        EntityPickupItemEvent, EntityPlaceEvent, EntityPortalEnterEvent, EntityPortalEvent,
        EntityPortalExitEvent, EntityPoseChangeEvent, EntityPotionEffectEvent,
        EntityRegainHealthEvent, EntityRemoveEvent, EntityResurrectEvent, EntityShootBowEvent,
        EntitySpawnEvent, EntitySpellCastEvent, EntityTameEvent, EntityTargetBlockEvent,
        EntityTargetEvent, EntityTargetLivingEntityEvent, EntityTeleportEvent,
        EntityToggleGlideEvent, EntityToggleSitEvent, EntityToggleSwimEvent, EntityTransformEvent,
        EntityUnleashEvent, Event, EventType as V2EventType, ExpBottleEvent, ExplosionPrimeEvent,
        FireworkExplodeEvent, FluidLevelChangeEvent, FoodLevelChangeEvent, FurnaceBurnEvent,
        FurnaceExtractEvent, FurnaceSmeltEvent, FurnaceStartSmeltEvent, GenericGameEvent,
        HangingBreakByEntityEvent, HangingBreakEvent, HangingPlaceEvent,
        HopperInventorySearchEvent, HorseJumpEvent, Host, HostEvent, InteractAction,
        InventoryBlockStartEvent, InventoryClickEvent, InventoryCloseEvent, InventoryCreativeEvent,
        InventoryDragEvent, InventoryInteractEvent, InventoryMoveItemEvent, InventoryOpenEvent,
        InventoryPickupItemEvent, ItemDespawnEvent, ItemMergeEvent, ItemSpawnEvent,
        JavaConnectionPacketReceivedEvent, JavaConnectionPacketSentEvent, LeavesDecayEvent,
        LightningStrikeEvent, LingeringPotionSplashEvent, LootGenerateEvent, MapInitializeEvent,
        MoistureChangeEvent, NotePlayEvent, PacketReceivedEvent, PacketSentEvent, PigZapEvent,
        PigZombieAngerEvent, PiglinBarterEvent, PlayerAdvancementDoneEvent, PlayerAnimationEvent,
        PlayerArmorStandManipulateEvent, PlayerBedEnterEvent, PlayerBedLeaveEvent,
        PlayerBucketEmptyEvent, PlayerBucketEntityEvent, PlayerBucketFillEvent,
        PlayerChangeWorldEvent, PlayerChangedMainHandEvent, PlayerChangedWorldEvent,
        PlayerChannelEvent, PlayerChatEvent, PlayerCommandPreprocessEvent, PlayerCommandSendEvent,
        PlayerCustomPayloadEvent, PlayerDeathEvent, PlayerDropItemEvent, PlayerEditBookEvent,
        PlayerEggThrowEvent, PlayerElytraBoostEvent, PlayerExpChangeEvent,
        PlayerExpCooldownChangeEvent, PlayerFishEvent, PlayerGamemodeChangeEvent,
        PlayerHarvestBlockEvent, PlayerHideEntityEvent, PlayerInputEvent,
        PlayerInteractAtEntityEvent, PlayerInteractEntityEvent, PlayerInteractEvent,
        PlayerInteractUnknownEntityEvent, PlayerItemBreakEvent, PlayerItemConsumeEvent,
        PlayerItemDamageEvent, PlayerItemHeldEvent, PlayerItemMendEvent, PlayerJoinEvent,
        PlayerKickEvent, PlayerLeashEntityEvent, PlayerLeaveEvent, PlayerLevelChangeEvent,
        PlayerLinksSendEvent, PlayerLocaleChangeEvent, PlayerLoginEvent, PlayerMoveEvent,
        PlayerNameEntityEvent, PlayerOpenSignEvent, PlayerPermissionCheckEvent,
        PlayerPickupArrowEvent, PlayerPortalEvent, PlayerPreLoginEvent, PlayerRecipeBookClickEvent,
        PlayerRecipeBookSettingsChangeEvent, PlayerRecipeDiscoverEvent, PlayerRegisterChannelEvent,
        PlayerResourcePackStatusEvent, PlayerRespawnEvent, PlayerRiptideEvent,
        PlayerShearEntityEvent, PlayerShowEntityEvent, PlayerSpawnChangeEvent,
        PlayerSpawnLocationEvent, PlayerStatisticIncrementEvent, PlayerSwapHandsEvent,
        PlayerTakeLecternBookEvent, PlayerTeleportEvent, PlayerToggleFlightEvent,
        PlayerToggleSneakEvent, PlayerToggleSprintEvent, PlayerTransferEvent,
        PlayerUnleashEntityEvent, PlayerUnregisterChannelEvent, PlayerVelocityEvent,
        PluginDisableEvent, PluginEnableEvent, PortalCreateEvent, PotionSplashEvent,
        PrepareAnvilEvent, PrepareGrindstoneEvent, PrepareInventoryResultEvent,
        PrepareItemCraftEvent, PrepareItemEnchantEvent, PrepareSmithingEvent, ProjectileHitEvent,
        ProjectileLaunchEvent, RaidFinishEvent, RaidSpawnWaveEvent, RaidStopEvent,
        RaidTriggerEvent, RawPacket, SculkBloomEvent, ServerBroadcastEvent, ServerCommandEvent,
        ServerListPingAddress, ServerListPingEvent, ServerLoadEvent, ServerTickEndEvent,
        ServerTickStartEvent, ServerboundPacket, ServiceRegisterEvent, ServiceUnregisterEvent,
        SheepDyeWoolEvent, SheepRegrowWoolEvent, SignChangeEvent, SlimeSplitEvent, SmithItemEvent,
        SpawnChangeEvent, SpawnerSpawnEvent, SpongeAbsorbEvent, StriderTemperatureChangeEvent,
        StructureGrowEvent, TabCompleteEvent, ThunderChangeEvent, TimeSkipEvent, TntPrimeEvent,
        TradeSelectEvent, TrialSpawnerSpawnEvent, VaultDisplayItemEvent,
        VehicleBlockCollisionEvent, VehicleCollisionEvent, VehicleCreateEvent, VehicleDamageEvent,
        VehicleDestroyEvent, VehicleEnterEvent, VehicleEntityCollisionEvent, VehicleExitEvent,
        VehicleMoveEvent, VehicleUpdateEvent, VillagerAcquireTradeEvent, VillagerCareerChangeEvent,
        VillagerReplenishTradeEvent, VillagerReputationChangeEvent, WardenAngerChangeEvent,
        WeatherChangeEvent, WorldInitEvent, WorldLoadEvent, WorldSaveEvent, WorldUnloadEvent,
    },
    item_stack::ItemStack as WitItemStack,
    java_packets::{
        CCustomPayload as V2CCustomPayload, ClientboundPacket as V2JavaClientboundPacket,
        ConfigCPluginMessage as V2ConfigCPluginMessage,
        ConfigSPluginMessage as V2ConfigSPluginMessage, SCustomPayload as V2SCustomPayload,
        ServerboundPacket as V2JavaServerboundPacket,
    },
    player::Player,
    screens::Screen,
    world::World,
};
use crate::plugin::v2::host_core::{push_v2_text, take_v2_text};
use crate::plugin::v2::host_server::{
    game_mode_from_v2, game_mode_to_v2, push_v2_player, take_v2_player,
};

pub(crate) fn register_event_v2(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    event::add_to_linker::<_, HasSelf<PluginState>>(linker, |state| state)
}

pub(crate) fn v2_event_type_to_v1(ty: V2EventType) -> Option<V1EventType> {
    Some(match ty {
        V2EventType::ServerTickStart => V1EventType::ServerTickStartEvent,
        V2EventType::ServerTickEnd => V1EventType::ServerTickEndEvent,
        V2EventType::PlayerJoin => V1EventType::PlayerJoinEvent,
        V2EventType::PlayerLeave => V1EventType::PlayerLeaveEvent,
        V2EventType::PlayerChat => V1EventType::PlayerChatEvent,
        V2EventType::PlayerCommandPreprocess => V1EventType::PlayerCommandSendEvent,
        V2EventType::PlayerMove => V1EventType::PlayerMoveEvent,
        V2EventType::PlayerTeleport => V1EventType::PlayerTeleportEvent,
        V2EventType::PlayerGamemodeChange => V1EventType::PlayerGamemodeChangeEvent,
        V2EventType::BlockBreak => V1EventType::BlockBreakEvent,
        V2EventType::BlockPlace => V1EventType::BlockPlaceEvent,
        V2EventType::ServerCommand => V1EventType::ServerCommandEvent,
        V2EventType::ServerBroadcast => V1EventType::ServerBroadcastEvent,
        V2EventType::ServerListPing => V1EventType::ServerListPingEvent,
        V2EventType::InventoryClick => V1EventType::InventoryClickEvent,
        V2EventType::InventoryOpen => V1EventType::InventoryOpenEvent,
        V2EventType::InventoryClose => V1EventType::InventoryCloseEvent,
        V2EventType::PlayerItemHeld => V1EventType::PlayerItemHeldEvent,
        V2EventType::PlayerDropItem => V1EventType::PlayerDropItemEvent,
        V2EventType::PlayerSwapHands => V1EventType::PlayerSwapHandsEvent,
        V2EventType::PlayerInteract => V1EventType::PlayerInteractEvent,
        V2EventType::PlayerToggleSneak => V1EventType::PlayerToggleSneakEvent,
        V2EventType::PlayerToggleSprint => V1EventType::PlayerToggleSprintEvent,
        V2EventType::PlayerToggleFlight => V1EventType::PlayerToggleFlightEvent,
        V2EventType::PlayerResourcePackStatus => V1EventType::PlayerResourcePackStatusEvent,
        V2EventType::PlayerCustomPayload => V1EventType::PlayerCustomPayloadEvent,
        V2EventType::PlayerHideEntity => V1EventType::PlayerHideEntityEvent,
        V2EventType::PlayerShowEntity => V1EventType::PlayerShowEntityEvent,
        V2EventType::PacketReceived => V1EventType::PacketReceivedEvent,
        V2EventType::PacketSent => V1EventType::PacketSentEvent,
        _ => return None,
    })
}

fn push_player_world_v2(
    state: &mut PluginState,
    player: Option<&PlayerSnapshot>,
) -> Resource<World> {
    if let Some(p) = player
        && let Some(HostReply::PlayerState(Some(live))) =
            state.query_live(HostQuery::PlayerGetState(p.conn_id))
    {
        return Resource::new_own(state.worlds.insert(WorldHandle {
            level_index: live.level_index,
            name: live.world_name,
        }));
    }
    let fallback = match state.query_live(HostQuery::GetAllWorlds) {
        Some(HostReply::Worlds(mut worlds)) if !worlds.is_empty() => {
            let first = worlds.swap_remove(0);
            WorldHandle {
                level_index: first.level_index,
                name: first.name,
            }
        }
        _ => WorldHandle {
            level_index: 0,
            name: "minecraft:overworld".to_owned(),
        },
    };
    Resource::new_own(state.worlds.insert(fallback))
}

fn screen_from_id_v2(id: u8) -> Screen {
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
        25 => Screen::Jukebox,
        _ => Screen::Generic9x3,
    }
}

fn screen_to_id_v2(screen: Screen) -> u8 {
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
        Screen::Jukebox => 25,
    }
}

fn click_type_to_v2(click: V1ClickType) -> ClickType {
    match click {
        V1ClickType::Left => ClickType::Left,
        V1ClickType::Right => ClickType::Right,
        V1ClickType::ShiftLeft => ClickType::ShiftLeft,
        V1ClickType::ShiftRight => ClickType::ShiftRight,
        V1ClickType::Middle => ClickType::Middle,
        V1ClickType::Drop => ClickType::Drop,
        V1ClickType::ControlDrop => ClickType::ControlDrop,
        V1ClickType::DoubleClick => ClickType::DoubleClick,
        V1ClickType::NumberKey => ClickType::NumberKey,
        V1ClickType::Unknown => ClickType::Unknown,
    }
}

fn click_type_from_v2(click: ClickType) -> V1ClickType {
    match click {
        ClickType::Left => V1ClickType::Left,
        ClickType::Right => V1ClickType::Right,
        ClickType::ShiftLeft => V1ClickType::ShiftLeft,
        ClickType::ShiftRight => V1ClickType::ShiftRight,
        ClickType::Middle => V1ClickType::Middle,
        ClickType::Drop => V1ClickType::Drop,
        ClickType::ControlDrop => V1ClickType::ControlDrop,
        ClickType::DoubleClick => V1ClickType::DoubleClick,
        ClickType::NumberKey => V1ClickType::NumberKey,
        ClickType::Unknown => V1ClickType::Unknown,
    }
}

fn interact_action_to_v2(action: InteractActionKind) -> InteractAction {
    match action {
        InteractActionKind::LeftClickBlock => InteractAction::LeftClickBlock,
        InteractActionKind::LeftClickAir => InteractAction::LeftClickAir,
        InteractActionKind::RightClickAir => InteractAction::RightClickAir,
        InteractActionKind::RightClickBlock => InteractAction::RightClickBlock,
    }
}

fn interact_action_from_v2(action: InteractAction) -> InteractActionKind {
    match action {
        InteractAction::LeftClickBlock => InteractActionKind::LeftClickBlock,
        InteractAction::LeftClickAir => InteractActionKind::LeftClickAir,
        InteractAction::RightClickAir => InteractActionKind::RightClickAir,
        InteractAction::RightClickBlock => InteractActionKind::RightClickBlock,
    }
}

fn push_opt_v2_item(
    state: &mut PluginState,
    item: Option<&calcite_items::ItemStack>,
) -> Option<Resource<WitItemStack>> {
    item.filter(|s| !s.is_empty())
        .map(|s| Resource::new_own(state.item_stacks.insert(s.clone())))
}

fn take_opt_v2_item(
    state: &mut PluginState,
    item: Option<Resource<WitItemStack>>,
) -> wasmtime::Result<Option<calcite_items::ItemStack>> {
    match item {
        Some(handle) => {
            let stack = state
                .item_stacks
                .remove(handle.rep())
                .ok_or_else(|| wasmtime::format_err!("stale item-stack handle"))?;
            if stack.is_empty() {
                Ok(None)
            } else {
                Ok(Some(stack))
            }
        }
        None => Ok(None),
    }
}

fn serverbound_packet_to_v2(
    packet: &V1JavaServerboundPacket,
    custom_payload: &Option<(String, Vec<u8>)>,
) -> ServerboundPacket {
    if let Some((channel, data)) = custom_payload {
        return ServerboundPacket::Java(V2JavaServerboundPacket::SCustomPayload(
            V2SCustomPayload {
                channel: channel.clone(),
                data: data.clone(),
            },
        ));
    }
    match packet {
        V1JavaServerboundPacket::SCustomPayload(cp) => {
            ServerboundPacket::Java(V2JavaServerboundPacket::SCustomPayload(V2SCustomPayload {
                channel: cp.channel.clone(),
                data: cp.data.clone(),
            }))
        }
        V1JavaServerboundPacket::ConfigSPluginMessage(cp) => ServerboundPacket::Java(
            V2JavaServerboundPacket::ConfigSPluginMessage(V2ConfigSPluginMessage {
                channel: cp.channel.clone(),
                data: cp.data.clone(),
            }),
        ),
        _ => ServerboundPacket::Unknown,
    }
}

fn serverbound_packet_from_v2(
    packet: ServerboundPacket,
) -> (V1JavaServerboundPacket, Option<(String, Vec<u8>)>) {
    match packet {
        ServerboundPacket::Java(V2JavaServerboundPacket::SCustomPayload(cp)) => (
            V1JavaServerboundPacket::SCustomPayload(V1SCustomPayload {
                channel: cp.channel.clone(),
                data: cp.data.clone(),
            }),
            Some((cp.channel, cp.data)),
        ),
        ServerboundPacket::Java(V2JavaServerboundPacket::ConfigSPluginMessage(cp)) => (
            V1JavaServerboundPacket::ConfigSPluginMessage(V1ConfigSPluginMessage {
                channel: cp.channel.clone(),
                data: cp.data.clone(),
            }),
            Some((cp.channel, cp.data)),
        ),
        _ => (V1JavaServerboundPacket::Unknown, None),
    }
}

fn clientbound_packet_to_v2(
    packet: &V1JavaClientboundPacket,
    custom_payload: &Option<(String, Vec<u8>)>,
) -> ClientboundPacket {
    if let Some((channel, data)) = custom_payload {
        return ClientboundPacket::Java(V2JavaClientboundPacket::CCustomPayload(
            V2CCustomPayload {
                channel: channel.clone(),
                data: data.clone(),
            },
        ));
    }
    match packet {
        V1JavaClientboundPacket::CCustomPayload(cp) => {
            ClientboundPacket::Java(V2JavaClientboundPacket::CCustomPayload(V2CCustomPayload {
                channel: cp.channel.clone(),
                data: cp.data.clone(),
            }))
        }
        V1JavaClientboundPacket::ConfigCPluginMessage(cp) => ClientboundPacket::Java(
            V2JavaClientboundPacket::ConfigCPluginMessage(V2ConfigCPluginMessage {
                channel: cp.channel.clone(),
                data: cp.data.clone(),
            }),
        ),
        _ => ClientboundPacket::Unknown,
    }
}

fn clientbound_packet_from_v2(
    packet: ClientboundPacket,
) -> (V1JavaClientboundPacket, Option<(String, Vec<u8>)>) {
    match packet {
        ClientboundPacket::Java(V2JavaClientboundPacket::CCustomPayload(cp)) => (
            V1JavaClientboundPacket::CCustomPayload(V1CCustomPayload {
                channel: cp.channel.clone(),
                data: cp.data.clone(),
            }),
            Some((cp.channel, cp.data)),
        ),
        ClientboundPacket::Java(V2JavaClientboundPacket::ConfigCPluginMessage(cp)) => (
            V1JavaClientboundPacket::ConfigCPluginMessage(V1ConfigCPluginMessage {
                channel: cp.channel.clone(),
                data: cp.data.clone(),
            }),
            Some((cp.channel, cp.data)),
        ),
        _ => (V1JavaClientboundPacket::Unknown, None),
    }
}

macro_rules! unsupported_event_pairs {
    ($(($get_fn:ident, $set_fn:ident, $record_ty:ty, $wit_name:literal),)*) => {
        $(
            fn $get_fn(&mut self, self_: Resource<Event>) -> wasmtime::Result<Result<$record_ty, ()>> {
                let _ = self.get_v2_event(self_.rep())?;
                Err(unsupported(concat!("event.get-", $wit_name)))
            }

            fn $set_fn(
                &mut self,
                self_: Resource<Event>,
                _data: $record_ty,
            ) -> wasmtime::Result<Result<(), ()>> {
                let _ = self.get_v2_event(self_.rep())?;
                Err(unsupported(concat!("event.set-", $wit_name)))
            }
        )*
    };
}

impl Host for PluginState {}

impl HostEvent for PluginState {
    fn get_server_tick_start(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<ServerTickStartEvent, ()>> {
        let PluginEvent::ServerTickStart { tick } = self.get_v2_event(self_.rep())?.event else {
            return Ok(Err(()));
        };
        Ok(Ok(ServerTickStartEvent { tick }))
    }

    fn set_server_tick_start(
        &mut self,
        self_: Resource<Event>,
        data: ServerTickStartEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::ServerTickStart { tick } = &mut slot.event else {
            return Ok(Err(()));
        };
        *tick = data.tick;
        Ok(Ok(()))
    }

    fn get_server_tick_end(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<ServerTickEndEvent, ()>> {
        let PluginEvent::ServerTickEnd {
            tick,
            duration_nanos,
        } = self.get_v2_event(self_.rep())?.event
        else {
            return Ok(Err(()));
        };
        Ok(Ok(ServerTickEndEvent {
            tick,
            duration_nanos,
        }))
    }

    fn set_server_tick_end(
        &mut self,
        self_: Resource<Event>,
        data: ServerTickEndEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::ServerTickEnd {
            tick,
            duration_nanos,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *tick = data.tick;
        *duration_nanos = data.duration_nanos;
        Ok(Ok(()))
    }

    fn get_player_join(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerJoinEvent, ()>> {
        let (p, msg, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerJoin {
                player,
                join_message,
                cancelled,
            } => (player.clone(), join_message.clone(), *cancelled),
            _ => return Ok(Err(())),
        };
        let player = push_v2_player(self, p);
        let join_message = push_v2_text(self, PluginText::from_nbt_tag(msg));
        Ok(Ok(PlayerJoinEvent {
            player,
            join_message,
            cancelled: c,
        }))
    }

    fn set_player_join(
        &mut self,
        self_: Resource<Event>,
        data: PlayerJoinEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let new_msg = take_v2_text(self, data.join_message)?.to_nbt();
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerJoin {
            player,
            join_message,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *join_message = new_msg;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_leave(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerLeaveEvent, ()>> {
        let (p, msg, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerLeave {
                player,
                leave_message,
                cancelled,
            } => (player.clone(), leave_message.clone(), *cancelled),
            _ => return Ok(Err(())),
        };
        let player = push_v2_player(self, p);
        let leave_message = push_v2_text(self, PluginText::from_nbt_tag(msg));
        Ok(Ok(PlayerLeaveEvent {
            player,
            leave_message,
            cancelled: c,
        }))
    }

    fn set_player_leave(
        &mut self,
        self_: Resource<Event>,
        data: PlayerLeaveEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let new_msg = take_v2_text(self, data.leave_message)?.to_nbt();
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerLeave {
            player,
            leave_message,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *leave_message = new_msg;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_chat(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerChatEvent, ()>> {
        let (p, msg, recips, sig, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerChat {
                player,
                message,
                recipients,
                signature,
                cancelled,
            } => (
                player.clone(),
                message.clone(),
                recipients.clone(),
                signature.clone(),
                *cancelled,
            ),
            _ => return Ok(Err(())),
        };
        let player = push_v2_player(self, p);
        let recipients = recips
            .into_iter()
            .map(|r| push_v2_player(self, r))
            .collect();
        Ok(Ok(PlayerChatEvent {
            player,
            message: msg,
            recipients,
            signature: sig,
            cancelled: c,
        }))
    }

    fn set_player_chat(
        &mut self,
        self_: Resource<Event>,
        data: PlayerChatEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let mut new_recips = Vec::with_capacity(data.recipients.len());
        for recip in data.recipients {
            new_recips.push(take_v2_player(self, recip)?);
        }
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerChat {
            player,
            message,
            recipients,
            signature,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *message = data.message;
        *recipients = new_recips;
        *signature = data.signature;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_command_preprocess(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerCommandPreprocessEvent, ()>> {
        let (p, cmd, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerCommandSend {
                player,
                command,
                cancelled,
            } => (player.clone(), command.clone(), *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerCommandPreprocessEvent {
            player: push_v2_player(self, p),
            command: cmd,
            cancelled: c,
        }))
    }

    fn set_player_command_preprocess(
        &mut self,
        self_: Resource<Event>,
        data: PlayerCommandPreprocessEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerCommandSend {
            player,
            command,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *command = data.command;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_move(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerMoveEvent, ()>> {
        let (p, from, to, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerMove {
                player,
                from_position,
                to_position,
                cancelled,
            } => (player.clone(), *from_position, *to_position, *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerMoveEvent {
            player: push_v2_player(self, p),
            from_position: from,
            to_position: to,
            cancelled: c,
        }))
    }

    fn set_player_move(
        &mut self,
        self_: Resource<Event>,
        data: PlayerMoveEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerMove {
            player,
            from_position,
            to_position,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *from_position = data.from_position;
        *to_position = data.to_position;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_teleport(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerTeleportEvent, ()>> {
        let (p, from, to, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerTeleport {
                player,
                from_position,
                to_position,
                cancelled,
            } => (player.clone(), *from_position, *to_position, *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerTeleportEvent {
            player: push_v2_player(self, p),
            from_position: from,
            to_position: to,
            cancelled: c,
        }))
    }

    fn set_player_teleport(
        &mut self,
        self_: Resource<Event>,
        data: PlayerTeleportEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerTeleport {
            player,
            from_position,
            to_position,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *from_position = data.from_position;
        *to_position = data.to_position;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_gamemode_change(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerGamemodeChangeEvent, ()>> {
        let (p, prev, new, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerGamemodeChange {
                player,
                previous_gamemode,
                new_gamemode,
                cancelled,
            } => (
                player.clone(),
                *previous_gamemode,
                *new_gamemode,
                *cancelled,
            ),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerGamemodeChangeEvent {
            player: push_v2_player(self, p),
            previous_gamemode: game_mode_from_v2(prev),
            new_gamemode: game_mode_from_v2(new),
            cancelled: c,
        }))
    }

    fn set_player_gamemode_change(
        &mut self,
        self_: Resource<Event>,
        data: PlayerGamemodeChangeEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerGamemodeChange {
            player,
            previous_gamemode,
            new_gamemode,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *previous_gamemode = game_mode_to_v2(data.previous_gamemode);
        *new_gamemode = game_mode_to_v2(data.new_gamemode);
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_block_break(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<BlockBreakEvent, ()>> {
        let (p, block, pos, exp, should_drop, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::BlockBreak {
                player,
                block,
                block_pos,
                exp,
                should_drop,
                cancelled,
            } => (
                player.clone(),
                block.clone(),
                *block_pos,
                *exp,
                *should_drop,
                *cancelled,
            ),
            _ => return Ok(Err(())),
        };
        let target_world = push_player_world_v2(self, p.as_ref());
        let player = p.map(|snap| push_v2_player(self, snap));
        Ok(Ok(BlockBreakEvent {
            target_world,
            player,
            block,
            block_pos: BlockPos {
                x: pos[0],
                y: pos[1],
                z: pos[2],
            },
            exp,
            should_drop,
            cancelled: c,
        }))
    }

    fn set_block_break(
        &mut self,
        self_: Resource<Event>,
        data: BlockBreakEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let _ = self.worlds.remove(data.target_world.rep());
        let new_player = data.player.map(|p| take_v2_player(self, p)).transpose()?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::BlockBreak {
            player,
            block,
            block_pos,
            exp,
            should_drop,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *block = data.block;
        *block_pos = [data.block_pos.x, data.block_pos.y, data.block_pos.z];
        *exp = data.exp;
        *should_drop = data.should_drop;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_block_place(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<BlockPlaceEvent, ()>> {
        let (p, placed, against, pos, can_build, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::BlockPlace {
                player,
                block_placed,
                block_placed_against,
                block_pos,
                can_build,
                cancelled,
            } => (
                player.clone(),
                block_placed.clone(),
                block_placed_against.clone(),
                *block_pos,
                *can_build,
                *cancelled,
            ),
            _ => return Ok(Err(())),
        };
        Ok(Ok(BlockPlaceEvent {
            player: push_v2_player(self, p),
            block_placed: placed,
            block_placed_against: against,
            block_pos: BlockPos {
                x: pos[0],
                y: pos[1],
                z: pos[2],
            },
            can_build,
            cancelled: c,
        }))
    }

    fn set_block_place(
        &mut self,
        self_: Resource<Event>,
        data: BlockPlaceEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::BlockPlace {
            player,
            block_placed,
            block_placed_against,
            block_pos,
            can_build,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *block_placed = data.block_placed;
        *block_placed_against = data.block_placed_against;
        *block_pos = [data.block_pos.x, data.block_pos.y, data.block_pos.z];
        *can_build = data.can_build;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_server_command(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<ServerCommandEvent, ()>> {
        let PluginEvent::ServerCommand { command, cancelled } =
            &self.get_v2_event(self_.rep())?.event
        else {
            return Ok(Err(()));
        };
        Ok(Ok(ServerCommandEvent {
            command: command.clone(),
            cancelled: *cancelled,
        }))
    }

    fn set_server_command(
        &mut self,
        self_: Resource<Event>,
        data: ServerCommandEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::ServerCommand { command, cancelled } = &mut slot.event else {
            return Ok(Err(()));
        };
        *command = data.command;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_server_broadcast(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<ServerBroadcastEvent, ()>> {
        let (msg, snd, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::ServerBroadcast {
                message,
                sender,
                cancelled,
            } => (message.clone(), sender.clone(), *cancelled),
            _ => return Ok(Err(())),
        };
        let message = push_v2_text(self, PluginText::from_nbt_tag(msg));
        let sender = push_v2_text(self, PluginText::from_nbt_tag(snd));
        Ok(Ok(ServerBroadcastEvent {
            message,
            sender,
            cancelled: c,
        }))
    }

    fn set_server_broadcast(
        &mut self,
        self_: Resource<Event>,
        data: ServerBroadcastEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_msg = take_v2_text(self, data.message)?.to_nbt();
        let new_sender = take_v2_text(self, data.sender)?.to_nbt();
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::ServerBroadcast {
            message,
            sender,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *message = new_msg;
        *sender = new_sender;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_server_list_ping(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<ServerListPingEvent, ()>> {
        let (hostname, host, port, motd, max_players, num_players, favicon) =
            match &self.get_v2_event(self_.rep())?.event {
                PluginEvent::ServerListPing {
                    hostname,
                    address_host,
                    address_port,
                    motd,
                    max_players,
                    num_players,
                    favicon,
                } => (
                    hostname.clone(),
                    address_host.clone(),
                    *address_port,
                    motd.clone(),
                    *max_players,
                    *num_players,
                    favicon.clone(),
                ),
                _ => return Ok(Err(())),
            };
        let motd = push_v2_text(self, PluginText::from_nbt_tag(motd));
        Ok(Ok(ServerListPingEvent {
            hostname,
            address: ServerListPingAddress { host, port },
            motd,
            max_players,
            num_players,
            favicon,
        }))
    }

    fn set_server_list_ping(
        &mut self,
        self_: Resource<Event>,
        data: ServerListPingEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_motd = take_v2_text(self, data.motd)?.to_nbt();
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::ServerListPing {
            hostname,
            address_host,
            address_port,
            motd,
            max_players,
            num_players,
            favicon,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *hostname = data.hostname;
        *address_host = data.address.host;
        *address_port = data.address.port;
        *motd = new_motd;
        *max_players = data.max_players;
        *num_players = data.num_players;
        *favicon = data.favicon;
        Ok(Ok(()))
    }

    fn get_inventory_click(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<InventoryClickEvent, ()>> {
        let (p, win, click, slot_idx, raw, clicked, cursor, hotbar, c) =
            match &self.get_v2_event(self_.rep())?.event {
                PluginEvent::InventoryClick {
                    player,
                    window_type,
                    click_type,
                    slot,
                    raw_slot,
                    clicked_item,
                    cursor,
                    hotbar_button,
                    cancelled,
                } => (
                    player.clone(),
                    *window_type,
                    *click_type,
                    *slot,
                    *raw_slot,
                    clicked_item.clone(),
                    cursor.clone(),
                    *hotbar_button,
                    *cancelled,
                ),
                _ => return Ok(Err(())),
            };
        let player = push_v2_player(self, p);
        let clicked_item = push_opt_v2_item(self, clicked.as_ref());
        let cursor = push_opt_v2_item(self, cursor.as_ref());
        Ok(Ok(InventoryClickEvent {
            player,
            window_type: win.map(screen_from_id_v2),
            click_type: click_type_to_v2(click),
            slot: slot_idx,
            raw_slot: raw,
            clicked_item,
            cursor,
            hotbar_button: hotbar,
            cancelled: c,
        }))
    }

    fn set_inventory_click(
        &mut self,
        self_: Resource<Event>,
        data: InventoryClickEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let new_clicked = take_opt_v2_item(self, data.clicked_item)?;
        let new_cursor = take_opt_v2_item(self, data.cursor)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::InventoryClick {
            player,
            window_type,
            click_type,
            slot: slot_idx,
            raw_slot,
            clicked_item,
            cursor,
            hotbar_button,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *window_type = data.window_type.map(screen_to_id_v2);
        *click_type = click_type_from_v2(data.click_type);
        *slot_idx = data.slot;
        *raw_slot = data.raw_slot;
        *clicked_item = new_clicked;
        *cursor = new_cursor;
        *hotbar_button = data.hotbar_button;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_inventory_open(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<InventoryOpenEvent, ()>> {
        let (p, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::InventoryOpen { player, cancelled } => (player.clone(), *cancelled),
            _ => return Ok(Err(())),
        };
        let target_world = push_player_world_v2(self, Some(&p));
        let player = push_v2_player(self, p);
        Ok(Ok(InventoryOpenEvent {
            target_world,
            player,
            block_pos: None,
            window_type: None,
            cancelled: c,
        }))
    }

    fn set_inventory_open(
        &mut self,
        self_: Resource<Event>,
        data: InventoryOpenEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let _ = self.worlds.remove(data.target_world.rep());
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::InventoryOpen { player, cancelled } = &mut slot.event else {
            return Ok(Err(()));
        };
        *player = new_player;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_inventory_close(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<InventoryCloseEvent, ()>> {
        let (p, win) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::InventoryClose {
                player,
                window_type,
            } => (player.clone(), *window_type),
            _ => return Ok(Err(())),
        };
        Ok(Ok(InventoryCloseEvent {
            player: push_v2_player(self, p),
            window_type: win.map(screen_from_id_v2),
        }))
    }

    fn set_inventory_close(
        &mut self,
        self_: Resource<Event>,
        data: InventoryCloseEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::InventoryClose {
            player,
            window_type,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *window_type = data.window_type.map(screen_to_id_v2);
        Ok(Ok(()))
    }

    fn get_player_item_held(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerItemHeldEvent, ()>> {
        let (p, prev, new, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerItemHeld {
                player,
                previous_slot,
                new_slot,
                cancelled,
            } => (player.clone(), *previous_slot, *new_slot, *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerItemHeldEvent {
            player: push_v2_player(self, p),
            previous_slot: prev,
            new_slot: new,
            cancelled: c,
        }))
    }

    fn set_player_item_held(
        &mut self,
        self_: Resource<Event>,
        data: PlayerItemHeldEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerItemHeld {
            player,
            previous_slot,
            new_slot,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *previous_slot = data.previous_slot;
        *new_slot = data.new_slot;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_drop_item(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerDropItemEvent, ()>> {
        let (p, item_name, count, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerDropItem {
                player,
                item_name,
                count,
                cancelled,
            } => (player.clone(), item_name.clone(), *count, *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerDropItemEvent {
            player: push_v2_player(self, p),
            item_name,
            count,
            cancelled: c,
        }))
    }

    fn set_player_drop_item(
        &mut self,
        self_: Resource<Event>,
        data: PlayerDropItemEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerDropItem {
            player,
            item_name,
            count,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *item_name = data.item_name;
        *count = data.count;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_swap_hands(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerSwapHandsEvent, ()>> {
        let (p, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerSwapHands { player, cancelled } => (player.clone(), *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerSwapHandsEvent {
            player: push_v2_player(self, p),
            cancelled: c,
        }))
    }

    fn set_player_swap_hands(
        &mut self,
        self_: Resource<Event>,
        data: PlayerSwapHandsEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerSwapHands { player, cancelled } = &mut slot.event else {
            return Ok(Err(()));
        };
        *player = new_player;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_interact(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerInteractEvent, ()>> {
        let (p, action, pos, block, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerInteract {
                player,
                action,
                clicked_pos,
                block,
                cancelled,
            } => (
                player.clone(),
                *action,
                *clicked_pos,
                block.clone(),
                *cancelled,
            ),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerInteractEvent {
            player: push_v2_player(self, p),
            action: interact_action_to_v2(action),
            clicked_pos: pos.map(|[x, y, z]| BlockPos { x, y, z }),
            clicked_face: None,
            hand: Hand::Right,
            block,
            cancelled: c,
        }))
    }

    fn set_player_interact(
        &mut self,
        self_: Resource<Event>,
        data: PlayerInteractEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerInteract {
            player,
            action,
            clicked_pos,
            block,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *action = interact_action_from_v2(data.action);
        *clicked_pos = data.clicked_pos.map(|bp| [bp.x, bp.y, bp.z]);
        *block = data.block;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_toggle_sneak(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerToggleSneakEvent, ()>> {
        let (p, sneaking, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerToggleSneak {
                player,
                is_sneaking,
                cancelled,
            } => (player.clone(), *is_sneaking, *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerToggleSneakEvent {
            player: push_v2_player(self, p),
            is_sneaking: sneaking,
            cancelled: c,
        }))
    }

    fn set_player_toggle_sneak(
        &mut self,
        self_: Resource<Event>,
        data: PlayerToggleSneakEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerToggleSneak {
            player,
            is_sneaking,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *is_sneaking = data.is_sneaking;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_toggle_sprint(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerToggleSprintEvent, ()>> {
        let (p, sprinting, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerToggleSprint {
                player,
                is_sprinting,
                cancelled,
            } => (player.clone(), *is_sprinting, *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerToggleSprintEvent {
            player: push_v2_player(self, p),
            is_sprinting: sprinting,
            cancelled: c,
        }))
    }

    fn set_player_toggle_sprint(
        &mut self,
        self_: Resource<Event>,
        data: PlayerToggleSprintEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerToggleSprint {
            player,
            is_sprinting,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *is_sprinting = data.is_sprinting;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_toggle_flight(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerToggleFlightEvent, ()>> {
        let (p, flying, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerToggleFlight {
                player,
                is_flying,
                cancelled,
            } => (player.clone(), *is_flying, *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerToggleFlightEvent {
            player: push_v2_player(self, p),
            is_flying: flying,
            cancelled: c,
        }))
    }

    fn set_player_toggle_flight(
        &mut self,
        self_: Resource<Event>,
        data: PlayerToggleFlightEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerToggleFlight {
            player,
            is_flying,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *is_flying = data.is_flying;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_resource_pack_status(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerResourcePackStatusEvent, ()>> {
        let (p, pack_id, status, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerResourcePackStatus {
                player,
                pack_id,
                status,
                cancelled,
            } => (player.clone(), pack_id.clone(), status.clone(), *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerResourcePackStatusEvent {
            player: push_v2_player(self, p),
            pack_id,
            status,
            cancelled: c,
        }))
    }

    fn set_player_resource_pack_status(
        &mut self,
        self_: Resource<Event>,
        data: PlayerResourcePackStatusEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerResourcePackStatus {
            player,
            pack_id,
            status,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *pack_id = data.pack_id;
        *status = data.status;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_custom_payload(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerCustomPayloadEvent, ()>> {
        let (p, ch, data_bytes) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerCustomPayload {
                player,
                channel,
                data,
            } => (player.clone(), channel.clone(), data.clone()),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerCustomPayloadEvent {
            player: push_v2_player(self, p),
            channel: ch,
            data: data_bytes,
        }))
    }

    fn set_player_custom_payload(
        &mut self,
        self_: Resource<Event>,
        data: PlayerCustomPayloadEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerCustomPayload {
            player,
            channel,
            data: data_buf,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *channel = data.channel;
        *data_buf = data.data;
        Ok(Ok(()))
    }

    fn get_player_hide_entity(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerHideEntityEvent, ()>> {
        let (p, entity_id, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerHideEntity {
                player,
                entity_id,
                cancelled,
            } => (player.clone(), *entity_id, *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerHideEntityEvent {
            player: push_v2_player(self, p),
            entity_id,
            cancelled: c,
        }))
    }

    fn set_player_hide_entity(
        &mut self,
        self_: Resource<Event>,
        data: PlayerHideEntityEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerHideEntity {
            player,
            entity_id,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *entity_id = data.entity_id;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_player_show_entity(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PlayerShowEntityEvent, ()>> {
        let (p, entity_id, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PlayerShowEntity {
                player,
                entity_id,
                cancelled,
            } => (player.clone(), *entity_id, *cancelled),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PlayerShowEntityEvent {
            player: push_v2_player(self, p),
            entity_id,
            cancelled: c,
        }))
    }

    fn set_player_show_entity(
        &mut self,
        self_: Resource<Event>,
        data: PlayerShowEntityEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PlayerShowEntity {
            player,
            entity_id,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *entity_id = data.entity_id;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_packet_received(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PacketReceivedEvent, ()>> {
        let (p, packet, packet_id, raw_payload, c) = match &self.get_v2_event(self_.rep())?.event {
            PluginEvent::PacketReceived {
                player,
                packet,
                packet_id,
                raw_payload,
                custom_payload,
                cancelled,
            } => (
                player.clone(),
                serverbound_packet_to_v2(packet, custom_payload),
                *packet_id,
                raw_payload.clone(),
                *cancelled,
            ),
            _ => return Ok(Err(())),
        };
        Ok(Ok(PacketReceivedEvent {
            player: push_v2_player(self, p),
            packet,
            packet_id,
            raw_payload,
            cancelled: c,
        }))
    }

    fn set_packet_received(
        &mut self,
        self_: Resource<Event>,
        data: PacketReceivedEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let (new_pkt, new_cp) = serverbound_packet_from_v2(data.packet);
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PacketReceived {
            player,
            packet,
            packet_id,
            raw_payload,
            custom_payload,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *packet = new_pkt;
        *packet_id = data.packet_id;
        *raw_payload = data.raw_payload;
        *custom_payload = new_cp;
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    fn get_packet_sent(
        &mut self,
        self_: Resource<Event>,
    ) -> wasmtime::Result<Result<PacketSentEvent, ()>> {
        let (p, packet, packet_id, raw_payload, extras, c) =
            match &self.get_v2_event(self_.rep())?.event {
                PluginEvent::PacketSent {
                    player,
                    packet,
                    packet_id,
                    raw_payload,
                    custom_payload,
                    extra_packets,
                    cancelled,
                } => (
                    player.clone(),
                    clientbound_packet_to_v2(packet, custom_payload),
                    *packet_id,
                    raw_payload.clone(),
                    extra_packets
                        .iter()
                        .map(|(id, payload)| RawPacket {
                            packet_id: *id,
                            payload: payload.clone(),
                        })
                        .collect(),
                    *cancelled,
                ),
                _ => return Ok(Err(())),
            };
        Ok(Ok(PacketSentEvent {
            player: push_v2_player(self, p),
            packet,
            packet_id,
            raw_payload,
            extra_packets: extras,
            cancelled: c,
        }))
    }

    fn set_packet_sent(
        &mut self,
        self_: Resource<Event>,
        data: PacketSentEvent,
    ) -> wasmtime::Result<Result<(), ()>> {
        let new_player = take_v2_player(self, data.player)?;
        let (new_pkt, new_cp) = clientbound_packet_from_v2(data.packet);
        let slot = self.get_v2_event_mut(self_.rep())?;
        if !slot.mutable {
            return Ok(Err(()));
        }
        let PluginEvent::PacketSent {
            player,
            packet,
            packet_id,
            raw_payload,
            custom_payload,
            extra_packets,
            cancelled,
        } = &mut slot.event
        else {
            return Ok(Err(()));
        };
        *player = new_player;
        *packet = new_pkt;
        *packet_id = data.packet_id;
        *raw_payload = data.raw_payload;
        *custom_payload = new_cp;
        *extra_packets = data
            .extra_packets
            .into_iter()
            .map(|rp| (rp.packet_id, rp.payload))
            .collect();
        *cancelled = data.cancelled;
        Ok(Ok(()))
    }

    unsupported_event_pairs!(
        (
            get_player_transfer,
            set_player_transfer,
            PlayerTransferEvent,
            "player-transfer"
        ),
        (
            get_player_login,
            set_player_login,
            PlayerLoginEvent,
            "player-login"
        ),
        (
            get_player_command_send,
            set_player_command_send,
            PlayerCommandSendEvent,
            "player-command-send"
        ),
        (
            get_player_permission_check,
            set_player_permission_check,
            PlayerPermissionCheckEvent,
            "player-permission-check"
        ),
        (
            get_player_change_world,
            set_player_change_world,
            PlayerChangeWorldEvent,
            "player-change-world"
        ),
        (
            get_player_respawn,
            set_player_respawn,
            PlayerRespawnEvent,
            "player-respawn"
        ),
        (
            get_player_exp_change,
            set_player_exp_change,
            PlayerExpChangeEvent,
            "player-exp-change"
        ),
        (
            get_player_changed_main_hand,
            set_player_changed_main_hand,
            PlayerChangedMainHandEvent,
            "player-changed-main-hand"
        ),
        (
            get_player_fish,
            set_player_fish,
            PlayerFishEvent,
            "player-fish"
        ),
        (
            get_player_egg_throw,
            set_player_egg_throw,
            PlayerEggThrowEvent,
            "player-egg-throw"
        ),
        (
            get_player_interact_unknown_entity,
            set_player_interact_unknown_entity,
            PlayerInteractUnknownEntityEvent,
            "player-interact-unknown-entity"
        ),
        (
            get_player_interact_entity,
            set_player_interact_entity,
            PlayerInteractEntityEvent,
            "player-interact-entity"
        ),
        (
            get_block_redstone,
            set_block_redstone,
            BlockRedstoneEvent,
            "block-redstone"
        ),
        (get_block_burn, set_block_burn, BlockBurnEvent, "block-burn"),
        (
            get_block_destroy,
            set_block_destroy,
            BlockDestroyEvent,
            "block-destroy"
        ),
        (
            get_block_can_build,
            set_block_can_build,
            BlockCanBuildEvent,
            "block-can-build"
        ),
        (get_block_grow, set_block_grow, BlockGrowEvent, "block-grow"),
        (
            get_dialog_click_action,
            set_dialog_click_action,
            DialogClickActionEvent,
            "dialog-click-action"
        ),
        (
            get_dialog_show,
            set_dialog_show,
            DialogShowEvent,
            "dialog-show"
        ),
        (
            get_dialog_clear,
            set_dialog_clear,
            DialogClearEvent,
            "dialog-clear"
        ),
        (
            get_bedrock_form_response,
            set_bedrock_form_response,
            BedrockFormResponseEvent,
            "bedrock-form-response"
        ),
        (
            get_server_load,
            set_server_load,
            ServerLoadEvent,
            "server-load"
        ),
        (
            get_spawn_change,
            set_spawn_change,
            SpawnChangeEvent,
            "spawn-change"
        ),
        (
            get_tab_complete,
            set_tab_complete,
            TabCompleteEvent,
            "tab-complete"
        ),
        (
            get_plugin_enable,
            set_plugin_enable,
            PluginEnableEvent,
            "plugin-enable"
        ),
        (
            get_plugin_disable,
            set_plugin_disable,
            PluginDisableEvent,
            "plugin-disable"
        ),
        (
            get_service_register,
            set_service_register,
            ServiceRegisterEvent,
            "service-register"
        ),
        (
            get_service_unregister,
            set_service_unregister,
            ServiceUnregisterEvent,
            "service-unregister"
        ),
        (
            get_java_connection_packet_received,
            set_java_connection_packet_received,
            JavaConnectionPacketReceivedEvent,
            "java-connection-packet-received"
        ),
        (
            get_java_connection_packet_sent,
            set_java_connection_packet_sent,
            JavaConnectionPacketSentEvent,
            "java-connection-packet-sent"
        ),
        (
            get_bedrock_connection_packet_received,
            set_bedrock_connection_packet_received,
            BedrockConnectionPacketReceivedEvent,
            "bedrock-connection-packet-received"
        ),
        (
            get_bedrock_connection_packet_sent,
            set_bedrock_connection_packet_sent,
            BedrockConnectionPacketSentEvent,
            "bedrock-connection-packet-sent"
        ),
        (get_chunk_load, set_chunk_load, ChunkLoadEvent, "chunk-load"),
        (get_chunk_save, set_chunk_save, ChunkSaveEvent, "chunk-save"),
        (get_chunk_send, set_chunk_send, ChunkSendEvent, "chunk-send"),
        (
            get_entity_damage,
            set_entity_damage,
            EntityDamageEvent,
            "entity-damage"
        ),
        (
            get_entity_death,
            set_entity_death,
            EntityDeathEvent,
            "entity-death"
        ),
        (
            get_player_death,
            set_player_death,
            PlayerDeathEvent,
            "player-death"
        ),
        (
            get_entity_spawn,
            set_entity_spawn,
            EntitySpawnEvent,
            "entity-spawn"
        ),
        (
            get_entity_combust,
            set_entity_combust,
            EntityCombustEvent,
            "entity-combust"
        ),
        (
            get_entity_regain_health,
            set_entity_regain_health,
            EntityRegainHealthEvent,
            "entity-regain-health"
        ),
        (
            get_entity_air_change,
            set_entity_air_change,
            EntityAirChangeEvent,
            "entity-air-change"
        ),
        (
            get_entity_breed,
            set_entity_breed,
            EntityBreedEvent,
            "entity-breed"
        ),
        (
            get_entity_dismount,
            set_entity_dismount,
            EntityDismountEvent,
            "entity-dismount"
        ),
        (get_entity_dye, set_entity_dye, EntityDyeEvent, "entity-dye"),
        (
            get_entity_enter_love_mode,
            set_entity_enter_love_mode,
            EntityEnterLoveModeEvent,
            "entity-enter-love-mode"
        ),
        (
            get_entity_explode,
            set_entity_explode,
            EntityExplodeEvent,
            "entity-explode"
        ),
        (
            get_entity_mount,
            set_entity_mount,
            EntityMountEvent,
            "entity-mount"
        ),
        (
            get_entity_pickup_item,
            set_entity_pickup_item,
            EntityPickupItemEvent,
            "entity-pickup-item"
        ),
        (
            get_entity_portal,
            set_entity_portal,
            EntityPortalEvent,
            "entity-portal"
        ),
        (
            get_entity_resurrect,
            set_entity_resurrect,
            EntityResurrectEvent,
            "entity-resurrect"
        ),
        (
            get_entity_shoot_bow,
            set_entity_shoot_bow,
            EntityShootBowEvent,
            "entity-shoot-bow"
        ),
        (
            get_entity_tame,
            set_entity_tame,
            EntityTameEvent,
            "entity-tame"
        ),
        (
            get_entity_target,
            set_entity_target,
            EntityTargetEvent,
            "entity-target"
        ),
        (
            get_entity_teleport,
            set_entity_teleport,
            EntityTeleportEvent,
            "entity-teleport"
        ),
        (
            get_entity_toggle_glide,
            set_entity_toggle_glide,
            EntityToggleGlideEvent,
            "entity-toggle-glide"
        ),
        (
            get_entity_transform,
            set_entity_transform,
            EntityTransformEvent,
            "entity-transform"
        ),
        (
            get_player_item_consume,
            set_player_item_consume,
            PlayerItemConsumeEvent,
            "player-item-consume"
        ),
        (
            get_player_item_damage,
            set_player_item_damage,
            PlayerItemDamageEvent,
            "player-item-damage"
        ),
        (
            get_player_bed_enter,
            set_player_bed_enter,
            PlayerBedEnterEvent,
            "player-bed-enter"
        ),
        (
            get_player_bed_leave,
            set_player_bed_leave,
            PlayerBedLeaveEvent,
            "player-bed-leave"
        ),
        (
            get_player_bucket_empty,
            set_player_bucket_empty,
            PlayerBucketEmptyEvent,
            "player-bucket-empty"
        ),
        (
            get_player_bucket_fill,
            set_player_bucket_fill,
            PlayerBucketFillEvent,
            "player-bucket-fill"
        ),
        (
            get_block_damage,
            set_block_damage,
            BlockDamageEvent,
            "block-damage"
        ),
        (
            get_block_ignite,
            set_block_ignite,
            BlockIgniteEvent,
            "block-ignite"
        ),
        (
            get_block_from_to,
            set_block_from_to,
            BlockFromToEvent,
            "block-from-to"
        ),
        (get_block_form, set_block_form, BlockFormEvent, "block-form"),
        (get_block_fade, set_block_fade, BlockFadeEvent, "block-fade"),
        (
            get_block_dispense,
            set_block_dispense,
            BlockDispenseEvent,
            "block-dispense"
        ),
        (
            get_block_explode,
            set_block_explode,
            BlockExplodeEvent,
            "block-explode"
        ),
        (
            get_block_physics,
            set_block_physics,
            BlockPhysicsEvent,
            "block-physics"
        ),
        (
            get_block_piston_extend,
            set_block_piston_extend,
            BlockPistonExtendEvent,
            "block-piston-extend"
        ),
        (
            get_block_piston_retract,
            set_block_piston_retract,
            BlockPistonRetractEvent,
            "block-piston-retract"
        ),
        (get_note_play, set_note_play, NotePlayEvent, "note-play"),
        (
            get_sign_change,
            set_sign_change,
            SignChangeEvent,
            "sign-change"
        ),
        (
            get_sponge_absorb,
            set_sponge_absorb,
            SpongeAbsorbEvent,
            "sponge-absorb"
        ),
        (get_tnt_prime, set_tnt_prime, TntPrimeEvent, "tnt-prime"),
        (
            get_weather_change,
            set_weather_change,
            WeatherChangeEvent,
            "weather-change"
        ),
        (
            get_thunder_change,
            set_thunder_change,
            ThunderChangeEvent,
            "thunder-change"
        ),
        (get_world_load, set_world_load, WorldLoadEvent, "world-load"),
        (
            get_world_unload,
            set_world_unload,
            WorldUnloadEvent,
            "world-unload"
        ),
        (
            get_async_structure_generate,
            set_async_structure_generate,
            AsyncStructureGenerateEvent,
            "async-structure-generate"
        ),
        (
            get_async_structure_spawn,
            set_async_structure_spawn,
            AsyncStructureSpawnEvent,
            "async-structure-spawn"
        ),
        (
            get_chunk_populate,
            set_chunk_populate,
            ChunkPopulateEvent,
            "chunk-populate"
        ),
        (
            get_chunk_unload,
            set_chunk_unload,
            ChunkUnloadEvent,
            "chunk-unload"
        ),
        (
            get_entities_load,
            set_entities_load,
            EntitiesLoadEvent,
            "entities-load"
        ),
        (
            get_entities_unload,
            set_entities_unload,
            EntitiesUnloadEvent,
            "entities-unload"
        ),
        (
            get_generic_game,
            set_generic_game,
            GenericGameEvent,
            "generic-game"
        ),
        (
            get_loot_generate,
            set_loot_generate,
            LootGenerateEvent,
            "loot-generate"
        ),
        (
            get_portal_create,
            set_portal_create,
            PortalCreateEvent,
            "portal-create"
        ),
        (
            get_structure_grow,
            set_structure_grow,
            StructureGrowEvent,
            "structure-grow"
        ),
        (get_time_skip, set_time_skip, TimeSkipEvent, "time-skip"),
        (get_world_init, set_world_init, WorldInitEvent, "world-init"),
        (get_world_save, set_world_save, WorldSaveEvent, "world-save"),
        (
            get_inventory_drag,
            set_inventory_drag,
            InventoryDragEvent,
            "inventory-drag"
        ),
        (get_craft_item, set_craft_item, CraftItemEvent, "craft-item"),
        (
            get_furnace_smelt,
            set_furnace_smelt,
            FurnaceSmeltEvent,
            "furnace-smelt"
        ),
        (get_brew, set_brew, BrewEvent, "brew"),
        (
            get_brewing_stand_fuel,
            set_brewing_stand_fuel,
            BrewingStandFuelEvent,
            "brewing-stand-fuel"
        ),
        (
            get_furnace_burn,
            set_furnace_burn,
            FurnaceBurnEvent,
            "furnace-burn"
        ),
        (
            get_furnace_extract,
            set_furnace_extract,
            FurnaceExtractEvent,
            "furnace-extract"
        ),
        (
            get_furnace_start_smelt,
            set_furnace_start_smelt,
            FurnaceStartSmeltEvent,
            "furnace-start-smelt"
        ),
        (
            get_hopper_inventory_search,
            set_hopper_inventory_search,
            HopperInventorySearchEvent,
            "hopper-inventory-search"
        ),
        (
            get_inventory_creative,
            set_inventory_creative,
            InventoryCreativeEvent,
            "inventory-creative"
        ),
        (
            get_inventory_interact,
            set_inventory_interact,
            InventoryInteractEvent,
            "inventory-interact"
        ),
        (
            get_inventory_move_item,
            set_inventory_move_item,
            InventoryMoveItemEvent,
            "inventory-move-item"
        ),
        (
            get_inventory_pickup_item,
            set_inventory_pickup_item,
            InventoryPickupItemEvent,
            "inventory-pickup-item"
        ),
        (
            get_prepare_anvil,
            set_prepare_anvil,
            PrepareAnvilEvent,
            "prepare-anvil"
        ),
        (
            get_prepare_grindstone,
            set_prepare_grindstone,
            PrepareGrindstoneEvent,
            "prepare-grindstone"
        ),
        (
            get_prepare_inventory_result,
            set_prepare_inventory_result,
            PrepareInventoryResultEvent,
            "prepare-inventory-result"
        ),
        (
            get_prepare_item_craft,
            set_prepare_item_craft,
            PrepareItemCraftEvent,
            "prepare-item-craft"
        ),
        (
            get_prepare_smithing,
            set_prepare_smithing,
            PrepareSmithingEvent,
            "prepare-smithing"
        ),
        (get_smith_item, set_smith_item, SmithItemEvent, "smith-item"),
        (
            get_trade_select,
            set_trade_select,
            TradeSelectEvent,
            "trade-select"
        ),
        (
            get_vehicle_block_collision,
            set_vehicle_block_collision,
            VehicleBlockCollisionEvent,
            "vehicle-block-collision"
        ),
        (
            get_vehicle_collision,
            set_vehicle_collision,
            VehicleCollisionEvent,
            "vehicle-collision"
        ),
        (
            get_vehicle_create,
            set_vehicle_create,
            VehicleCreateEvent,
            "vehicle-create"
        ),
        (
            get_vehicle_damage,
            set_vehicle_damage,
            VehicleDamageEvent,
            "vehicle-damage"
        ),
        (
            get_vehicle_destroy,
            set_vehicle_destroy,
            VehicleDestroyEvent,
            "vehicle-destroy"
        ),
        (
            get_vehicle_enter,
            set_vehicle_enter,
            VehicleEnterEvent,
            "vehicle-enter"
        ),
        (
            get_vehicle_entity_collision,
            set_vehicle_entity_collision,
            VehicleEntityCollisionEvent,
            "vehicle-entity-collision"
        ),
        (
            get_vehicle_exit,
            set_vehicle_exit,
            VehicleExitEvent,
            "vehicle-exit"
        ),
        (
            get_vehicle_move,
            set_vehicle_move,
            VehicleMoveEvent,
            "vehicle-move"
        ),
        (
            get_vehicle_update,
            set_vehicle_update,
            VehicleUpdateEvent,
            "vehicle-update"
        ),
        (
            get_prepare_item_enchant,
            set_prepare_item_enchant,
            PrepareItemEnchantEvent,
            "prepare-item-enchant"
        ),
        (
            get_enchant_item,
            set_enchant_item,
            EnchantItemEvent,
            "enchant-item"
        ),
        (
            get_map_initialize,
            set_map_initialize,
            MapInitializeEvent,
            "map-initialize"
        ),
        (
            get_hanging_break,
            set_hanging_break,
            HangingBreakEvent,
            "hanging-break"
        ),
        (
            get_hanging_break_by_entity,
            set_hanging_break_by_entity,
            HangingBreakByEntityEvent,
            "hanging-break-by-entity"
        ),
        (
            get_hanging_place,
            set_hanging_place,
            HangingPlaceEvent,
            "hanging-place"
        ),
        (
            get_bell_resonate,
            set_bell_resonate,
            BellResonateEvent,
            "bell-resonate"
        ),
        (get_bell_ring, set_bell_ring, BellRingEvent, "bell-ring"),
        (
            get_block_brush,
            set_block_brush,
            BlockBrushEvent,
            "block-brush"
        ),
        (get_block_cook, set_block_cook, BlockCookEvent, "block-cook"),
        (
            get_block_damage_abort,
            set_block_damage_abort,
            BlockDamageAbortEvent,
            "block-damage-abort"
        ),
        (
            get_block_dispense_armor,
            set_block_dispense_armor,
            BlockDispenseArmorEvent,
            "block-dispense-armor"
        ),
        (
            get_block_dispense_loot,
            set_block_dispense_loot,
            BlockDispenseLootEvent,
            "block-dispense-loot"
        ),
        (
            get_block_drop_item,
            set_block_drop_item,
            BlockDropItemEvent,
            "block-drop-item"
        ),
        (get_block_exp, set_block_exp, BlockExpEvent, "block-exp"),
        (
            get_block_fertilize,
            set_block_fertilize,
            BlockFertilizeEvent,
            "block-fertilize"
        ),
        (
            get_block_multi_place,
            set_block_multi_place,
            BlockMultiPlaceEvent,
            "block-multi-place"
        ),
        (
            get_block_receive_game,
            set_block_receive_game,
            BlockReceiveGameEvent,
            "block-receive-game"
        ),
        (
            get_block_shear_entity,
            set_block_shear_entity,
            BlockShearEntityEvent,
            "block-shear-entity"
        ),
        (
            get_block_spread,
            set_block_spread,
            BlockSpreadEvent,
            "block-spread"
        ),
        (
            get_brewing_start,
            set_brewing_start,
            BrewingStartEvent,
            "brewing-start"
        ),
        (
            get_campfire_start,
            set_campfire_start,
            CampfireStartEvent,
            "campfire-start"
        ),
        (
            get_cauldron_level_change,
            set_cauldron_level_change,
            CauldronLevelChangeEvent,
            "cauldron-level-change"
        ),
        (
            get_crafter_craft,
            set_crafter_craft,
            CrafterCraftEvent,
            "crafter-craft"
        ),
        (
            get_entity_block_form,
            set_entity_block_form,
            EntityBlockFormEvent,
            "entity-block-form"
        ),
        (
            get_fluid_level_change,
            set_fluid_level_change,
            FluidLevelChangeEvent,
            "fluid-level-change"
        ),
        (
            get_inventory_block_start,
            set_inventory_block_start,
            InventoryBlockStartEvent,
            "inventory-block-start"
        ),
        (
            get_leaves_decay,
            set_leaves_decay,
            LeavesDecayEvent,
            "leaves-decay"
        ),
        (
            get_moisture_change,
            set_moisture_change,
            MoistureChangeEvent,
            "moisture-change"
        ),
        (
            get_sculk_bloom,
            set_sculk_bloom,
            SculkBloomEvent,
            "sculk-bloom"
        ),
        (
            get_vault_display_item,
            set_vault_display_item,
            VaultDisplayItemEvent,
            "vault-display-item"
        ),
        (
            get_creature_spawn,
            set_creature_spawn,
            CreatureSpawnEvent,
            "creature-spawn"
        ),
        (
            get_ender_dragon_change_phase,
            set_ender_dragon_change_phase,
            EnderDragonChangePhaseEvent,
            "ender-dragon-change-phase"
        ),
        (
            get_entity_break_door,
            set_entity_break_door,
            EntityBreakDoorEvent,
            "entity-break-door"
        ),
        (
            get_entity_change_block,
            set_entity_change_block,
            EntityChangeBlockEvent,
            "entity-change-block"
        ),
        (
            get_entity_damage_by_block,
            set_entity_damage_by_block,
            EntityDamageByBlockEvent,
            "entity-damage-by-block"
        ),
        (
            get_entity_damage_by_entity,
            set_entity_damage_by_entity,
            EntityDamageByEntityEvent,
            "entity-damage-by-entity"
        ),
        (
            get_entity_drop_item,
            set_entity_drop_item,
            EntityDropItemEvent,
            "entity-drop-item"
        ),
        (
            get_entity_enter_block,
            set_entity_enter_block,
            EntityEnterBlockEvent,
            "entity-enter-block"
        ),
        (
            get_entity_exhaustion,
            set_entity_exhaustion,
            EntityExhaustionEvent,
            "entity-exhaustion"
        ),
        (
            get_entity_interact,
            set_entity_interact,
            EntityInteractEvent,
            "entity-interact"
        ),
        (
            get_entity_knockback,
            set_entity_knockback,
            EntityKnockbackEvent,
            "entity-knockback"
        ),
        (
            get_entity_place,
            set_entity_place,
            EntityPlaceEvent,
            "entity-place"
        ),
        (
            get_entity_pose_change,
            set_entity_pose_change,
            EntityPoseChangeEvent,
            "entity-pose-change"
        ),
        (
            get_entity_potion_effect,
            set_entity_potion_effect,
            EntityPotionEffectEvent,
            "entity-potion-effect"
        ),
        (
            get_entity_spell_cast,
            set_entity_spell_cast,
            EntitySpellCastEvent,
            "entity-spell-cast"
        ),
        (
            get_entity_target_living_entity,
            set_entity_target_living_entity,
            EntityTargetLivingEntityEvent,
            "entity-target-living-entity"
        ),
        (
            get_entity_toggle_sit,
            set_entity_toggle_sit,
            EntityToggleSitEvent,
            "entity-toggle-sit"
        ),
        (
            get_entity_toggle_swim,
            set_entity_toggle_swim,
            EntityToggleSwimEvent,
            "entity-toggle-swim"
        ),
        (
            get_explosion_prime,
            set_explosion_prime,
            ExplosionPrimeEvent,
            "explosion-prime"
        ),
        (
            get_firework_explode,
            set_firework_explode,
            FireworkExplodeEvent,
            "firework-explode"
        ),
        (
            get_food_level_change,
            set_food_level_change,
            FoodLevelChangeEvent,
            "food-level-change"
        ),
        (
            get_item_despawn,
            set_item_despawn,
            ItemDespawnEvent,
            "item-despawn"
        ),
        (get_item_merge, set_item_merge, ItemMergeEvent, "item-merge"),
        (get_item_spawn, set_item_spawn, ItemSpawnEvent, "item-spawn"),
        (
            get_piglin_barter,
            set_piglin_barter,
            PiglinBarterEvent,
            "piglin-barter"
        ),
        (
            get_projectile_hit,
            set_projectile_hit,
            ProjectileHitEvent,
            "projectile-hit"
        ),
        (
            get_projectile_launch,
            set_projectile_launch,
            ProjectileLaunchEvent,
            "projectile-launch"
        ),
        (
            get_sheep_dye_wool,
            set_sheep_dye_wool,
            SheepDyeWoolEvent,
            "sheep-dye-wool"
        ),
        (
            get_sheep_regrow_wool,
            set_sheep_regrow_wool,
            SheepRegrowWoolEvent,
            "sheep-regrow-wool"
        ),
        (
            get_slime_split,
            set_slime_split,
            SlimeSplitEvent,
            "slime-split"
        ),
        (
            get_strider_temperature_change,
            set_strider_temperature_change,
            StriderTemperatureChangeEvent,
            "strider-temperature-change"
        ),
        (
            get_villager_acquire_trade,
            set_villager_acquire_trade,
            VillagerAcquireTradeEvent,
            "villager-acquire-trade"
        ),
        (
            get_villager_career_change,
            set_villager_career_change,
            VillagerCareerChangeEvent,
            "villager-career-change"
        ),
        (
            get_villager_replenish_trade,
            set_villager_replenish_trade,
            VillagerReplenishTradeEvent,
            "villager-replenish-trade"
        ),
        (
            get_warden_anger_change,
            set_warden_anger_change,
            WardenAngerChangeEvent,
            "warden-anger-change"
        ),
        (
            get_area_effect_cloud_apply,
            set_area_effect_cloud_apply,
            AreaEffectCloudApplyEvent,
            "area-effect-cloud-apply"
        ),
        (
            get_arrow_body_count_change,
            set_arrow_body_count_change,
            ArrowBodyCountChangeEvent,
            "arrow-body-count-change"
        ),
        (
            get_bat_toggle_sleep,
            set_bat_toggle_sleep,
            BatToggleSleepEvent,
            "bat-toggle-sleep"
        ),
        (
            get_creeper_power,
            set_creeper_power,
            CreeperPowerEvent,
            "creeper-power"
        ),
        (
            get_entity_combust_by_block,
            set_entity_combust_by_block,
            EntityCombustByBlockEvent,
            "entity-combust-by-block"
        ),
        (
            get_entity_combust_by_entity,
            set_entity_combust_by_entity,
            EntityCombustByEntityEvent,
            "entity-combust-by-entity"
        ),
        (
            get_entity_knockback_by_entity,
            set_entity_knockback_by_entity,
            EntityKnockbackByEntityEvent,
            "entity-knockback-by-entity"
        ),
        (
            get_entity_portal_enter,
            set_entity_portal_enter,
            EntityPortalEnterEvent,
            "entity-portal-enter"
        ),
        (
            get_entity_portal_exit,
            set_entity_portal_exit,
            EntityPortalExitEvent,
            "entity-portal-exit"
        ),
        (
            get_entity_remove,
            set_entity_remove,
            EntityRemoveEvent,
            "entity-remove"
        ),
        (
            get_entity_target_block,
            set_entity_target_block,
            EntityTargetBlockEvent,
            "entity-target-block"
        ),
        (
            get_entity_unleash,
            set_entity_unleash,
            EntityUnleashEvent,
            "entity-unleash"
        ),
        (get_exp_bottle, set_exp_bottle, ExpBottleEvent, "exp-bottle"),
        (get_horse_jump, set_horse_jump, HorseJumpEvent, "horse-jump"),
        (
            get_lingering_potion_splash,
            set_lingering_potion_splash,
            LingeringPotionSplashEvent,
            "lingering-potion-splash"
        ),
        (get_pig_zap, set_pig_zap, PigZapEvent, "pig-zap"),
        (
            get_pig_zombie_anger,
            set_pig_zombie_anger,
            PigZombieAngerEvent,
            "pig-zombie-anger"
        ),
        (
            get_potion_splash,
            set_potion_splash,
            PotionSplashEvent,
            "potion-splash"
        ),
        (
            get_spawner_spawn,
            set_spawner_spawn,
            SpawnerSpawnEvent,
            "spawner-spawn"
        ),
        (
            get_trial_spawner_spawn,
            set_trial_spawner_spawn,
            TrialSpawnerSpawnEvent,
            "trial-spawner-spawn"
        ),
        (
            get_villager_reputation_change,
            set_villager_reputation_change,
            VillagerReputationChangeEvent,
            "villager-reputation-change"
        ),
        (
            get_async_player_chat,
            set_async_player_chat,
            AsyncPlayerChatEvent,
            "async-player-chat"
        ),
        (
            get_async_player_pre_login,
            set_async_player_pre_login,
            AsyncPlayerPreLoginEvent,
            "async-player-pre-login"
        ),
        (
            get_player_advancement_done,
            set_player_advancement_done,
            PlayerAdvancementDoneEvent,
            "player-advancement-done"
        ),
        (
            get_player_animation,
            set_player_animation,
            PlayerAnimationEvent,
            "player-animation"
        ),
        (
            get_player_armor_stand_manipulate,
            set_player_armor_stand_manipulate,
            PlayerArmorStandManipulateEvent,
            "player-armor-stand-manipulate"
        ),
        (
            get_player_bucket_entity,
            set_player_bucket_entity,
            PlayerBucketEntityEvent,
            "player-bucket-entity"
        ),
        (
            get_player_changed_world,
            set_player_changed_world,
            PlayerChangedWorldEvent,
            "player-changed-world"
        ),
        (
            get_player_channel,
            set_player_channel,
            PlayerChannelEvent,
            "player-channel"
        ),
        (
            get_player_edit_book,
            set_player_edit_book,
            PlayerEditBookEvent,
            "player-edit-book"
        ),
        (
            get_player_elytra_boost,
            set_player_elytra_boost,
            PlayerElytraBoostEvent,
            "player-elytra-boost"
        ),
        (
            get_player_exp_cooldown_change,
            set_player_exp_cooldown_change,
            PlayerExpCooldownChangeEvent,
            "player-exp-cooldown-change"
        ),
        (
            get_player_harvest_block,
            set_player_harvest_block,
            PlayerHarvestBlockEvent,
            "player-harvest-block"
        ),
        (
            get_player_item_break,
            set_player_item_break,
            PlayerItemBreakEvent,
            "player-item-break"
        ),
        (
            get_player_item_mend,
            set_player_item_mend,
            PlayerItemMendEvent,
            "player-item-mend"
        ),
        (
            get_player_kick,
            set_player_kick,
            PlayerKickEvent,
            "player-kick"
        ),
        (
            get_player_leash_entity,
            set_player_leash_entity,
            PlayerLeashEntityEvent,
            "player-leash-entity"
        ),
        (
            get_player_level_change,
            set_player_level_change,
            PlayerLevelChangeEvent,
            "player-level-change"
        ),
        (
            get_player_locale_change,
            set_player_locale_change,
            PlayerLocaleChangeEvent,
            "player-locale-change"
        ),
        (
            get_player_name_entity,
            set_player_name_entity,
            PlayerNameEntityEvent,
            "player-name-entity"
        ),
        (
            get_player_open_sign,
            set_player_open_sign,
            PlayerOpenSignEvent,
            "player-open-sign"
        ),
        (
            get_player_portal,
            set_player_portal,
            PlayerPortalEvent,
            "player-portal"
        ),
        (
            get_player_pre_login,
            set_player_pre_login,
            PlayerPreLoginEvent,
            "player-pre-login"
        ),
        (
            get_player_riptide,
            set_player_riptide,
            PlayerRiptideEvent,
            "player-riptide"
        ),
        (
            get_player_shear_entity,
            set_player_shear_entity,
            PlayerShearEntityEvent,
            "player-shear-entity"
        ),
        (
            get_player_spawn_change,
            set_player_spawn_change,
            PlayerSpawnChangeEvent,
            "player-spawn-change"
        ),
        (
            get_player_statistic_increment,
            set_player_statistic_increment,
            PlayerStatisticIncrementEvent,
            "player-statistic-increment"
        ),
        (
            get_player_take_lectern_book,
            set_player_take_lectern_book,
            PlayerTakeLecternBookEvent,
            "player-take-lectern-book"
        ),
        (
            get_player_unleash_entity,
            set_player_unleash_entity,
            PlayerUnleashEntityEvent,
            "player-unleash-entity"
        ),
        (
            get_player_velocity,
            set_player_velocity,
            PlayerVelocityEvent,
            "player-velocity"
        ),
        (
            get_player_input,
            set_player_input,
            PlayerInputEvent,
            "player-input"
        ),
        (
            get_player_interact_at_entity,
            set_player_interact_at_entity,
            PlayerInteractAtEntityEvent,
            "player-interact-at-entity"
        ),
        (
            get_player_links_send,
            set_player_links_send,
            PlayerLinksSendEvent,
            "player-links-send"
        ),
        (
            get_player_pickup_arrow,
            set_player_pickup_arrow,
            PlayerPickupArrowEvent,
            "player-pickup-arrow"
        ),
        (
            get_player_recipe_book_click,
            set_player_recipe_book_click,
            PlayerRecipeBookClickEvent,
            "player-recipe-book-click"
        ),
        (
            get_player_recipe_book_settings_change,
            set_player_recipe_book_settings_change,
            PlayerRecipeBookSettingsChangeEvent,
            "player-recipe-book-settings-change"
        ),
        (
            get_player_recipe_discover,
            set_player_recipe_discover,
            PlayerRecipeDiscoverEvent,
            "player-recipe-discover"
        ),
        (
            get_player_register_channel,
            set_player_register_channel,
            PlayerRegisterChannelEvent,
            "player-register-channel"
        ),
        (
            get_player_spawn_location,
            set_player_spawn_location,
            PlayerSpawnLocationEvent,
            "player-spawn-location"
        ),
        (
            get_player_unregister_channel,
            set_player_unregister_channel,
            PlayerUnregisterChannelEvent,
            "player-unregister-channel"
        ),
        (
            get_raid_finish,
            set_raid_finish,
            RaidFinishEvent,
            "raid-finish"
        ),
        (
            get_raid_spawn_wave,
            set_raid_spawn_wave,
            RaidSpawnWaveEvent,
            "raid-spawn-wave"
        ),
        (get_raid_stop, set_raid_stop, RaidStopEvent, "raid-stop"),
        (
            get_raid_trigger,
            set_raid_trigger,
            RaidTriggerEvent,
            "raid-trigger"
        ),
        (
            get_lightning_strike,
            set_lightning_strike,
            LightningStrikeEvent,
            "lightning-strike"
        ),
    );

    fn drop(&mut self, rep: Resource<Event>) -> wasmtime::Result<()> {
        let _ = self.v2_events.remove(rep.rep());
        Ok(())
    }
}
