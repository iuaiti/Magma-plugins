#![forbid(unsafe_code)]
#![deny(clippy::all)]

use calcite_items::ItemStack;
use calcite_nbt::Tag;
use wasmtime::Store;
use wasmtime::component::{Func, Resource, ResourceAny, Type, TypedFunc, Val};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    common::{BlockPos, ClickType, GameMode},
    event::{
        BlockBreakEventData, BlockPlaceEventData, ClientboundPacket, Event, EventPriority,
        EventType, InteractAction, InventoryClickEventData, InventoryCloseEventData,
        InventoryOpenEventData, PacketReceivedEventData, PacketSentEventData, PlayerChatEventData,
        PlayerCommandSendEventData, PlayerCustomPayloadEventData, PlayerDropItemEventData,
        PlayerGamemodeChangeEventData, PlayerHideEntityEventData, PlayerInteractEventData,
        PlayerItemHeldEventData, PlayerJoinEventData, PlayerLeaveEventData, PlayerMoveEventData,
        PlayerResourcePackStatusEventData, PlayerShowEntityEventData, PlayerSwapHandsEventData,
        PlayerTeleportEventData, PlayerToggleFlightEventData, PlayerToggleSneakEventData,
        PlayerToggleSprintEventData, ServerBroadcastEventData, ServerCommandEventData,
        ServerListPingAddress, ServerListPingEventData, ServerTickEndEventData,
        ServerTickStartEventData, ServerboundPacket,
    },
    gui::Gui,
    inventory::{Inventory, PlayerInventory},
    item_stack::ItemStack as WitItemStack,
    java_packets::{
        CCustomPayload, ClientboundPacket as JavaClientboundPacket, SCustomPayload,
        ServerboundPacket as JavaServerboundPacket,
    },
    player::Player,
    server::Server,
    text::TextComponent,
};
use crate::plugin::host_gui::{screen_from_id, screen_wit_name};
use crate::plugin::host_server::{game_mode_from_u8, game_mode_to_u8};
use crate::plugin::host_text::PluginText;
use crate::plugin::java_packets::dynamic;
use crate::plugin::state::{PlayerSnapshot, PluginState};

pub(crate) type HandleEventTypedFunc = TypedFunc<(u32, Resource<Server>, Event), (Event,)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractActionKind {
    LeftClickBlock,
    LeftClickAir,
    RightClickAir,
    RightClickBlock,
}

#[derive(Debug, Clone)]
pub enum PluginEvent {
    ServerTickStart {
        tick: i32,
    },
    ServerTickEnd {
        tick: i32,
        duration_nanos: i64,
    },
    PlayerJoin {
        player: PlayerSnapshot,
        join_message: Tag,
        cancelled: bool,
    },
    PlayerLeave {
        player: PlayerSnapshot,
        leave_message: Tag,
        cancelled: bool,
    },
    PlayerChat {
        player: PlayerSnapshot,
        message: String,
        recipients: Vec<PlayerSnapshot>,
        signature: Option<Vec<u8>>,
        cancelled: bool,
    },
    PlayerCommandSend {
        player: PlayerSnapshot,
        command: String,
        cancelled: bool,
    },
    PlayerMove {
        player: PlayerSnapshot,
        from_position: (f64, f64, f64),
        to_position: (f64, f64, f64),
        cancelled: bool,
    },
    PlayerTeleport {
        player: PlayerSnapshot,
        from_position: (f64, f64, f64),
        to_position: (f64, f64, f64),
        cancelled: bool,
    },
    PlayerGamemodeChange {
        player: PlayerSnapshot,
        previous_gamemode: u8,
        new_gamemode: u8,
        cancelled: bool,
    },
    BlockBreak {
        player: Option<PlayerSnapshot>,
        block: String,
        block_pos: [i32; 3],
        exp: u32,
        should_drop: bool,
        cancelled: bool,
    },
    BlockPlace {
        player: PlayerSnapshot,
        block_placed: String,
        block_placed_against: String,
        block_pos: [i32; 3],
        can_build: bool,
        cancelled: bool,
    },
    ServerCommand {
        command: String,
        cancelled: bool,
    },
    ServerBroadcast {
        message: Tag,
        sender: Tag,
        cancelled: bool,
    },
    #[allow(dead_code)]
    ServerListPing {
        hostname: String,
        address_host: String,
        address_port: u16,
        motd: Tag,
        max_players: u32,
        num_players: u32,
        favicon: Option<String>,
    },
    InventoryClick {
        player: PlayerSnapshot,
        window_type: Option<u8>,
        click_type: ClickType,
        slot: i16,
        raw_slot: i16,
        clicked_item: Option<ItemStack>,
        cursor: Option<ItemStack>,
        hotbar_button: i32,
        cancelled: bool,
    },
    InventoryOpen {
        player: PlayerSnapshot,
        cancelled: bool,
    },
    InventoryClose {
        player: PlayerSnapshot,
        window_type: Option<u8>,
    },
    PlayerItemHeld {
        player: PlayerSnapshot,
        previous_slot: u8,
        new_slot: u8,
        cancelled: bool,
    },
    PlayerDropItem {
        player: PlayerSnapshot,
        item_name: String,
        count: u8,
        cancelled: bool,
    },
    PlayerSwapHands {
        player: PlayerSnapshot,
        cancelled: bool,
    },
    PlayerInteract {
        player: PlayerSnapshot,
        action: InteractActionKind,
        clicked_pos: Option<[i32; 3]>,
        block: String,
        cancelled: bool,
    },
    PlayerToggleSneak {
        player: PlayerSnapshot,
        is_sneaking: bool,
        cancelled: bool,
    },
    PlayerToggleSprint {
        player: PlayerSnapshot,
        is_sprinting: bool,
        cancelled: bool,
    },
    PlayerToggleFlight {
        player: PlayerSnapshot,
        is_flying: bool,
        cancelled: bool,
    },
    PlayerResourcePackStatus {
        player: PlayerSnapshot,
        pack_id: String,
        status: String,
        cancelled: bool,
    },
    PlayerCustomPayload {
        player: PlayerSnapshot,
        channel: String,
        data: Vec<u8>,
    },
    PlayerHideEntity {
        player: PlayerSnapshot,
        entity_id: i32,
        cancelled: bool,
    },
    PlayerShowEntity {
        player: PlayerSnapshot,
        entity_id: i32,
        cancelled: bool,
    },
    PacketReceived {
        player: PlayerSnapshot,
        packet: JavaServerboundPacket,
        packet_id: i32,
        raw_payload: Vec<u8>,
        custom_payload: Option<(String, Vec<u8>)>,
        cancelled: bool,
    },
    PacketSent {
        player: PlayerSnapshot,
        packet: JavaClientboundPacket,
        packet_id: i32,
        raw_payload: Vec<u8>,
        custom_payload: Option<(String, Vec<u8>)>,
        extra_packets: Vec<(i32, Vec<u8>)>,
        cancelled: bool,
    },
}

impl PluginEvent {
    pub fn event_type(&self) -> EventType {
        match self {
            Self::ServerTickStart { .. } => EventType::ServerTickStartEvent,
            Self::ServerTickEnd { .. } => EventType::ServerTickEndEvent,
            Self::PlayerJoin { .. } => EventType::PlayerJoinEvent,
            Self::PlayerLeave { .. } => EventType::PlayerLeaveEvent,
            Self::PlayerChat { .. } => EventType::PlayerChatEvent,
            Self::PlayerCommandSend { .. } => EventType::PlayerCommandSendEvent,
            Self::PlayerMove { .. } => EventType::PlayerMoveEvent,
            Self::PlayerTeleport { .. } => EventType::PlayerTeleportEvent,
            Self::PlayerGamemodeChange { .. } => EventType::PlayerGamemodeChangeEvent,
            Self::BlockBreak { .. } => EventType::BlockBreakEvent,
            Self::BlockPlace { .. } => EventType::BlockPlaceEvent,
            Self::ServerCommand { .. } => EventType::ServerCommandEvent,
            Self::ServerBroadcast { .. } => EventType::ServerBroadcastEvent,
            Self::ServerListPing { .. } => EventType::ServerListPingEvent,
            Self::InventoryClick { .. } => EventType::InventoryClickEvent,
            Self::InventoryOpen { .. } => EventType::InventoryOpenEvent,
            Self::InventoryClose { .. } => EventType::InventoryCloseEvent,
            Self::PlayerItemHeld { .. } => EventType::PlayerItemHeldEvent,
            Self::PlayerDropItem { .. } => EventType::PlayerDropItemEvent,
            Self::PlayerSwapHands { .. } => EventType::PlayerSwapHandsEvent,
            Self::PlayerInteract { .. } => EventType::PlayerInteractEvent,
            Self::PlayerToggleSneak { .. } => EventType::PlayerToggleSneakEvent,
            Self::PlayerToggleSprint { .. } => EventType::PlayerToggleSprintEvent,
            Self::PlayerToggleFlight { .. } => EventType::PlayerToggleFlightEvent,
            Self::PlayerResourcePackStatus { .. } => EventType::PlayerResourcePackStatusEvent,
            Self::PlayerCustomPayload { .. } => EventType::PlayerCustomPayloadEvent,
            Self::PlayerHideEntity { .. } => EventType::PlayerHideEntityEvent,
            Self::PlayerShowEntity { .. } => EventType::PlayerShowEntityEvent,
            Self::PacketReceived { .. } => EventType::PacketReceivedEvent,
            Self::PacketSent { .. } => EventType::PacketSentEvent,
        }
    }

    pub fn is_cancelled(&self) -> bool {
        match self {
            Self::ServerTickStart { .. }
            | Self::ServerTickEnd { .. }
            | Self::ServerListPing { .. }
            | Self::InventoryClose { .. }
            | Self::PlayerCustomPayload { .. } => false,
            Self::PlayerJoin { cancelled, .. }
            | Self::PlayerLeave { cancelled, .. }
            | Self::PlayerChat { cancelled, .. }
            | Self::PlayerCommandSend { cancelled, .. }
            | Self::PlayerMove { cancelled, .. }
            | Self::PlayerTeleport { cancelled, .. }
            | Self::PlayerGamemodeChange { cancelled, .. }
            | Self::BlockBreak { cancelled, .. }
            | Self::BlockPlace { cancelled, .. }
            | Self::ServerCommand { cancelled, .. }
            | Self::ServerBroadcast { cancelled, .. }
            | Self::InventoryClick { cancelled, .. }
            | Self::InventoryOpen { cancelled, .. }
            | Self::PlayerItemHeld { cancelled, .. }
            | Self::PlayerDropItem { cancelled, .. }
            | Self::PlayerSwapHands { cancelled, .. }
            | Self::PlayerInteract { cancelled, .. }
            | Self::PlayerToggleSneak { cancelled, .. }
            | Self::PlayerToggleSprint { cancelled, .. }
            | Self::PlayerToggleFlight { cancelled, .. }
            | Self::PlayerResourcePackStatus { cancelled, .. }
            | Self::PlayerHideEntity { cancelled, .. }
            | Self::PlayerShowEntity { cancelled, .. }
            | Self::PacketReceived { cancelled, .. }
            | Self::PacketSent { cancelled, .. } => *cancelled,
        }
    }

    fn wit_case_name(&self) -> &'static str {
        match self {
            Self::ServerTickStart { .. } => "server-tick-start-event",
            Self::ServerTickEnd { .. } => "server-tick-end-event",
            Self::PlayerJoin { .. } => "player-join-event",
            Self::PlayerLeave { .. } => "player-leave-event",
            Self::PlayerChat { .. } => "player-chat-event",
            Self::PlayerCommandSend { .. } => "player-command-send-event",
            Self::PlayerMove { .. } => "player-move-event",
            Self::PlayerTeleport { .. } => "player-teleport-event",
            Self::PlayerGamemodeChange { .. } => "player-gamemode-change-event",
            Self::BlockBreak { .. } => "block-break-event",
            Self::BlockPlace { .. } => "block-place-event",
            Self::ServerCommand { .. } => "server-command-event",
            Self::ServerBroadcast { .. } => "server-broadcast-event",
            Self::ServerListPing { .. } => "server-list-ping-event",
            Self::InventoryClick { .. } => "inventory-click-event",
            Self::InventoryOpen { .. } => "inventory-open-event",
            Self::InventoryClose { .. } => "inventory-close-event",
            Self::PlayerItemHeld { .. } => "player-item-held-event",
            Self::PlayerDropItem { .. } => "player-drop-item-event",
            Self::PlayerSwapHands { .. } => "player-swap-hands-event",
            Self::PlayerInteract { .. } => "player-interact-event",
            Self::PlayerToggleSneak { .. } => "player-toggle-sneak-event",
            Self::PlayerToggleSprint { .. } => "player-toggle-sprint-event",
            Self::PlayerToggleFlight { .. } => "player-toggle-flight-event",
            Self::PlayerResourcePackStatus { .. } => "player-resource-pack-status-event",
            Self::PlayerCustomPayload { .. } => "player-custom-payload-event",
            Self::PlayerHideEntity { .. } => "player-hide-entity-event",
            Self::PlayerShowEntity { .. } => "player-show-entity-event",
            Self::PacketReceived { .. } => "packet-received-event",
            Self::PacketSent { .. } => "packet-sent-event",
        }
    }

    fn build_typed(&self, state: &mut PluginState) -> Event {
        match self {
            Self::ServerTickStart { tick } => {
                Event::ServerTickStartEvent(ServerTickStartEventData { tick: *tick })
            }
            Self::ServerTickEnd {
                tick,
                duration_nanos,
            } => Event::ServerTickEndEvent(ServerTickEndEventData {
                tick: *tick,
                duration_nanos: *duration_nanos,
            }),
            Self::PlayerJoin {
                player,
                join_message,
                cancelled,
            } => Event::PlayerJoinEvent(PlayerJoinEventData {
                player: state.push_player(player.clone()),
                join_message: state.push_text(PluginText::from_nbt_tag(join_message.clone())),
                cancelled: *cancelled,
            }),
            Self::PlayerLeave {
                player,
                leave_message,
                cancelled,
            } => Event::PlayerLeaveEvent(PlayerLeaveEventData {
                player: state.push_player(player.clone()),
                leave_message: state.push_text(PluginText::from_nbt_tag(leave_message.clone())),
                cancelled: *cancelled,
            }),
            Self::PlayerChat {
                player,
                message,
                recipients,
                signature,
                cancelled,
            } => Event::PlayerChatEvent(PlayerChatEventData {
                player: state.push_player(player.clone()),
                message: message.clone(),
                recipients: recipients
                    .iter()
                    .map(|r| state.push_player(r.clone()))
                    .collect(),
                signature: signature.clone(),
                cancelled: *cancelled,
            }),
            Self::PlayerCommandSend {
                player,
                command,
                cancelled,
            } => Event::PlayerCommandSendEvent(PlayerCommandSendEventData {
                player: state.push_player(player.clone()),
                command: command.clone(),
                cancelled: *cancelled,
            }),
            Self::PlayerMove {
                player,
                from_position,
                to_position,
                cancelled,
            } => Event::PlayerMoveEvent(PlayerMoveEventData {
                player: state.push_player(player.clone()),
                from_position: *from_position,
                to_position: *to_position,
                cancelled: *cancelled,
            }),
            Self::PlayerTeleport {
                player,
                from_position,
                to_position,
                cancelled,
            } => Event::PlayerTeleportEvent(PlayerTeleportEventData {
                player: state.push_player(player.clone()),
                from_position: *from_position,
                to_position: *to_position,
                cancelled: *cancelled,
            }),
            Self::PlayerGamemodeChange {
                player,
                previous_gamemode,
                new_gamemode,
                cancelled,
            } => Event::PlayerGamemodeChangeEvent(PlayerGamemodeChangeEventData {
                player: state.push_player(player.clone()),
                previous_gamemode: game_mode_from_u8(*previous_gamemode),
                new_gamemode: game_mode_from_u8(*new_gamemode),
                cancelled: *cancelled,
            }),
            Self::BlockBreak {
                player,
                block,
                block_pos,
                exp,
                should_drop,
                cancelled,
            } => Event::BlockBreakEvent(BlockBreakEventData {
                player: player.as_ref().map(|p| state.push_player(p.clone())),
                block: block.clone(),
                block_pos: BlockPos {
                    x: block_pos[0],
                    y: block_pos[1],
                    z: block_pos[2],
                },
                exp: *exp,
                should_drop: *should_drop,
                cancelled: *cancelled,
            }),
            Self::BlockPlace {
                player,
                block_placed,
                block_placed_against,
                block_pos,
                can_build,
                cancelled,
            } => Event::BlockPlaceEvent(BlockPlaceEventData {
                player: state.push_player(player.clone()),
                block_placed: block_placed.clone(),
                block_placed_against: block_placed_against.clone(),
                block_pos: BlockPos {
                    x: block_pos[0],
                    y: block_pos[1],
                    z: block_pos[2],
                },
                can_build: *can_build,
                cancelled: *cancelled,
            }),
            Self::ServerCommand { command, cancelled } => {
                Event::ServerCommandEvent(ServerCommandEventData {
                    command: command.clone(),
                    cancelled: *cancelled,
                })
            }
            Self::ServerBroadcast {
                message,
                sender,
                cancelled,
            } => Event::ServerBroadcastEvent(ServerBroadcastEventData {
                message: state.push_text(PluginText::from_nbt_tag(message.clone())),
                sender: state.push_text(PluginText::from_nbt_tag(sender.clone())),
                cancelled: *cancelled,
            }),
            Self::ServerListPing {
                hostname,
                address_host,
                address_port,
                motd,
                max_players,
                num_players,
                favicon,
            } => Event::ServerListPingEvent(ServerListPingEventData {
                hostname: hostname.clone(),
                address: ServerListPingAddress {
                    host: address_host.clone(),
                    port: *address_port,
                },
                motd: state.push_text(PluginText::from_nbt_tag(motd.clone())),
                max_players: *max_players,
                num_players: *num_players,
                favicon: favicon.clone(),
            }),
            Self::InventoryClick {
                player,
                window_type,
                click_type,
                slot,
                raw_slot,
                clicked_item,
                cursor,
                hotbar_button,
                cancelled,
            } => Event::InventoryClickEvent(InventoryClickEventData {
                player: state.push_player(player.clone()),
                window_type: window_type.map(screen_from_id),
                click_type: *click_type,
                slot: *slot,
                raw_slot: *raw_slot,
                clicked_item: clicked_item
                    .as_ref()
                    .filter(|s| !s.is_empty())
                    .map(|s| state.push_item_stack(s.clone())),
                cursor: cursor
                    .as_ref()
                    .filter(|s| !s.is_empty())
                    .map(|s| state.push_item_stack(s.clone())),
                hotbar_button: *hotbar_button,
                cancelled: *cancelled,
            }),
            Self::InventoryOpen { player, cancelled } => {
                Event::InventoryOpenEvent(InventoryOpenEventData {
                    player: state.push_player(player.clone()),
                    cancelled: *cancelled,
                })
            }
            Self::InventoryClose {
                player,
                window_type,
            } => Event::InventoryCloseEvent(InventoryCloseEventData {
                player: state.push_player(player.clone()),
                window_type: window_type.map(screen_from_id),
            }),
            Self::PlayerItemHeld {
                player,
                previous_slot,
                new_slot,
                cancelled,
            } => Event::PlayerItemHeldEvent(PlayerItemHeldEventData {
                player: state.push_player(player.clone()),
                previous_slot: *previous_slot,
                new_slot: *new_slot,
                cancelled: *cancelled,
            }),
            Self::PlayerDropItem {
                player,
                item_name,
                count,
                cancelled,
            } => Event::PlayerDropItemEvent(PlayerDropItemEventData {
                player: state.push_player(player.clone()),
                item_name: item_name.clone(),
                count: *count,
                cancelled: *cancelled,
            }),
            Self::PlayerSwapHands { player, cancelled } => {
                Event::PlayerSwapHandsEvent(PlayerSwapHandsEventData {
                    player: state.push_player(player.clone()),
                    cancelled: *cancelled,
                })
            }
            Self::PlayerInteract {
                player,
                action,
                clicked_pos,
                block,
                cancelled,
            } => Event::PlayerInteractEvent(PlayerInteractEventData {
                player: state.push_player(player.clone()),
                action: interact_action_wit(*action),
                clicked_pos: clicked_pos.map(|p| BlockPos {
                    x: p[0],
                    y: p[1],
                    z: p[2],
                }),
                block: block.clone(),
                cancelled: *cancelled,
            }),
            Self::PlayerToggleSneak {
                player,
                is_sneaking,
                cancelled,
            } => Event::PlayerToggleSneakEvent(PlayerToggleSneakEventData {
                player: state.push_player(player.clone()),
                is_sneaking: *is_sneaking,
                cancelled: *cancelled,
            }),
            Self::PlayerToggleSprint {
                player,
                is_sprinting,
                cancelled,
            } => Event::PlayerToggleSprintEvent(PlayerToggleSprintEventData {
                player: state.push_player(player.clone()),
                is_sprinting: *is_sprinting,
                cancelled: *cancelled,
            }),
            Self::PlayerToggleFlight {
                player,
                is_flying,
                cancelled,
            } => Event::PlayerToggleFlightEvent(PlayerToggleFlightEventData {
                player: state.push_player(player.clone()),
                is_flying: *is_flying,
                cancelled: *cancelled,
            }),
            Self::PlayerResourcePackStatus {
                player,
                pack_id,
                status,
                cancelled,
            } => Event::PlayerResourcePackStatusEvent(PlayerResourcePackStatusEventData {
                player: state.push_player(player.clone()),
                pack_id: pack_id.clone(),
                status: status.clone(),
                cancelled: *cancelled,
            }),
            Self::PlayerCustomPayload {
                player,
                channel,
                data,
            } => Event::PlayerCustomPayloadEvent(PlayerCustomPayloadEventData {
                player: state.push_player(player.clone()),
                channel: channel.clone(),
                data: data.clone(),
            }),
            Self::PlayerHideEntity {
                player,
                entity_id,
                cancelled,
            } => Event::PlayerHideEntityEvent(PlayerHideEntityEventData {
                player: state.push_player(player.clone()),
                entity_id: *entity_id,
                cancelled: *cancelled,
            }),
            Self::PlayerShowEntity {
                player,
                entity_id,
                cancelled,
            } => Event::PlayerShowEntityEvent(PlayerShowEntityEventData {
                player: state.push_player(player.clone()),
                entity_id: *entity_id,
                cancelled: *cancelled,
            }),
            Self::PacketReceived {
                player,
                packet,
                packet_id,
                raw_payload,
                custom_payload,
                cancelled,
            } => Event::PacketReceivedEvent(PacketReceivedEventData {
                player: state.push_player(player.clone()),
                packet: match serverbound_packet(packet, custom_payload) {
                    JavaServerboundPacket::Unknown => ServerboundPacket::Unknown,
                    packet => ServerboundPacket::Java(packet),
                },
                packet_id: *packet_id,
                raw_payload: raw_payload.clone(),
                cancelled: *cancelled,
            }),
            Self::PacketSent {
                player,
                packet,
                packet_id,
                raw_payload,
                custom_payload,
                extra_packets: _,
                cancelled,
            } => Event::PacketSentEvent(PacketSentEventData {
                player: state.push_player(player.clone()),
                packet: match clientbound_packet(packet, custom_payload) {
                    JavaClientboundPacket::Unknown => ClientboundPacket::Unknown,
                    packet => ClientboundPacket::Java(packet),
                },
                packet_id: *packet_id,
                raw_payload: raw_payload.clone(),
                cancelled: *cancelled,
            }),
        }
    }

    fn apply_typed_result(&mut self, state: &mut PluginState, updated: Event, apply_changes: bool) {
        match (self, updated) {
            (
                Self::PlayerJoin {
                    join_message,
                    cancelled,
                    ..
                },
                Event::PlayerJoinEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                let new_text = state.take_text(data.join_message).ok();
                if apply_changes {
                    if let Some(tc) = new_text {
                        *join_message = tc.to_nbt();
                    }
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::PlayerLeave {
                    leave_message,
                    cancelled,
                    ..
                },
                Event::PlayerLeaveEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                let new_text = state.take_text(data.leave_message).ok();
                if apply_changes {
                    if let Some(tc) = new_text {
                        *leave_message = tc.to_nbt();
                    }
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::PlayerChat {
                    message,
                    recipients,
                    cancelled,
                    ..
                },
                Event::PlayerChatEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                let next_recipients: Vec<_> = data
                    .recipients
                    .into_iter()
                    .filter_map(|handle| state.players.remove(handle.rep()))
                    .collect();
                if apply_changes {
                    *message = data.message;
                    *recipients = next_recipients;
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::PlayerCommandSend {
                    command, cancelled, ..
                },
                Event::PlayerCommandSendEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *command = data.command;
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::PlayerMove {
                    from_position,
                    to_position,
                    cancelled,
                    ..
                },
                Event::PlayerMoveEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *from_position = data.from_position;
                    *to_position = data.to_position;
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::PlayerTeleport {
                    from_position,
                    to_position,
                    cancelled,
                    ..
                },
                Event::PlayerTeleportEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *from_position = data.from_position;
                    *to_position = data.to_position;
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::PlayerGamemodeChange {
                    new_gamemode,
                    cancelled,
                    ..
                },
                Event::PlayerGamemodeChangeEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *new_gamemode = game_mode_to_u8(data.new_gamemode);
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::BlockBreak {
                    exp,
                    should_drop,
                    cancelled,
                    ..
                },
                Event::BlockBreakEvent(data),
            ) => {
                if let Some(p) = data.player {
                    let _ = state.players.remove(p.rep());
                }
                if apply_changes {
                    *exp = data.exp;
                    *should_drop = data.should_drop;
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::BlockPlace {
                    can_build,
                    cancelled,
                    ..
                },
                Event::BlockPlaceEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *can_build = data.can_build;
                    *cancelled = data.cancelled;
                }
            }
            (Self::ServerCommand { command, cancelled }, Event::ServerCommandEvent(data)) => {
                if apply_changes {
                    *command = data.command;
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::ServerBroadcast {
                    message,
                    sender,
                    cancelled,
                },
                Event::ServerBroadcastEvent(data),
            ) => {
                let new_message = state.take_text(data.message).ok();
                let new_sender = state.take_text(data.sender).ok();
                if apply_changes {
                    if let Some(tc) = new_message {
                        *message = tc.to_nbt();
                    }
                    if let Some(tc) = new_sender {
                        *sender = tc.to_nbt();
                    }
                    *cancelled = data.cancelled;
                }
            }
            (Self::InventoryClick { cancelled, .. }, Event::InventoryClickEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if let Some(item) = data.clicked_item {
                    let _ = state.item_stacks.remove(item.rep());
                }
                if let Some(item) = data.cursor {
                    let _ = state.item_stacks.remove(item.rep());
                }
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (Self::InventoryOpen { cancelled, .. }, Event::InventoryOpenEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (Self::InventoryClose { .. }, Event::InventoryCloseEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
            }
            (
                Self::PlayerItemHeld {
                    new_slot,
                    cancelled,
                    ..
                },
                Event::PlayerItemHeldEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *new_slot = data.new_slot;
                    *cancelled = data.cancelled;
                }
            }
            (Self::PlayerDropItem { cancelled, .. }, Event::PlayerDropItemEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (Self::PlayerSwapHands { cancelled, .. }, Event::PlayerSwapHandsEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (Self::PlayerInteract { cancelled, .. }, Event::PlayerInteractEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (Self::PlayerToggleSneak { cancelled, .. }, Event::PlayerToggleSneakEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (Self::PlayerToggleSprint { cancelled, .. }, Event::PlayerToggleSprintEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (Self::PlayerToggleFlight { cancelled, .. }, Event::PlayerToggleFlightEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::PlayerResourcePackStatus { cancelled, .. },
                Event::PlayerResourcePackStatusEvent(data),
            ) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::PlayerCustomPayload { channel, data, .. },
                Event::PlayerCustomPayloadEvent(ev),
            ) => {
                let _ = state.players.remove(ev.player.rep());
                if apply_changes {
                    *channel = ev.channel;
                    *data = ev.data;
                }
            }
            (Self::PlayerHideEntity { cancelled, .. }, Event::PlayerHideEntityEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (Self::PlayerShowEntity { cancelled, .. }, Event::PlayerShowEntityEvent(data)) => {
                let _ = state.players.remove(data.player.rep());
                if apply_changes {
                    *cancelled = data.cancelled;
                }
            }
            (
                Self::PacketReceived {
                    packet,
                    packet_id,
                    raw_payload,
                    custom_payload,
                    cancelled,
                    ..
                },
                Event::PacketReceivedEvent(ev),
            ) => {
                let _ = state.players.remove(ev.player.rep());
                if apply_changes {
                    *cancelled = ev.cancelled;
                    *packet_id = ev.packet_id;
                    *raw_payload = ev.raw_payload;
                    if let ServerboundPacket::Java(updated) = ev.packet {
                        apply_serverbound_packet(packet, custom_payload, updated);
                    }
                }
            }
            (
                Self::PacketSent {
                    packet,
                    packet_id,
                    raw_payload,
                    custom_payload,
                    cancelled,
                    ..
                },
                Event::PacketSentEvent(ev),
            ) => {
                let _ = state.players.remove(ev.player.rep());
                if apply_changes {
                    *cancelled = ev.cancelled;
                    *packet_id = ev.packet_id;
                    *raw_payload = ev.raw_payload;
                    if let ClientboundPacket::Java(updated) = ev.packet {
                        apply_clientbound_packet(packet, custom_payload, updated);
                    }
                }
            }
            (
                Self::ServerListPing {
                    motd,
                    max_players,
                    num_players,
                    favicon,
                    ..
                },
                Event::ServerListPingEvent(ev),
            ) => {
                let new_motd = state.take_text(ev.motd).ok();
                if apply_changes {
                    if let Some(tc) = new_motd {
                        *motd = tc.to_nbt();
                    }
                    *max_players = ev.max_players;
                    *num_players = ev.num_players;
                    *favicon = ev.favicon;
                }
            }
            _ => {}
        }
    }
}

fn serverbound_packet(
    packet: &JavaServerboundPacket,
    custom_payload: &Option<(String, Vec<u8>)>,
) -> JavaServerboundPacket {
    match (packet, custom_payload) {
        (JavaServerboundPacket::Unknown, Some((channel, data))) => {
            JavaServerboundPacket::SCustomPayload(SCustomPayload {
                channel: channel.clone(),
                data: data.clone(),
            })
        }
        _ => packet.clone(),
    }
}

fn apply_serverbound_packet(
    packet: &mut JavaServerboundPacket,
    custom_payload: &mut Option<(String, Vec<u8>)>,
    updated: JavaServerboundPacket,
) {
    if matches!(updated, JavaServerboundPacket::Unknown) {
        return;
    }
    *custom_payload = match &updated {
        JavaServerboundPacket::SCustomPayload(payload) => {
            Some((payload.channel.clone(), payload.data.clone()))
        }
        _ => None,
    };
    *packet = updated;
}

fn clientbound_packet(
    packet: &JavaClientboundPacket,
    custom_payload: &Option<(String, Vec<u8>)>,
) -> JavaClientboundPacket {
    match (packet, custom_payload) {
        (JavaClientboundPacket::Unknown, Some((channel, data))) => {
            JavaClientboundPacket::CCustomPayload(CCustomPayload {
                channel: channel.clone(),
                data: data.clone(),
            })
        }
        _ => packet.clone(),
    }
}

fn apply_clientbound_packet(
    packet: &mut JavaClientboundPacket,
    custom_payload: &mut Option<(String, Vec<u8>)>,
    updated: JavaClientboundPacket,
) {
    if matches!(updated, JavaClientboundPacket::Unknown) {
        return;
    }
    *custom_payload = match &updated {
        JavaClientboundPacket::CCustomPayload(payload) => {
            Some((payload.channel.clone(), payload.data.clone()))
        }
        _ => None,
    };
    *packet = updated;
}

fn interact_action_wit(action: InteractActionKind) -> InteractAction {
    match action {
        InteractActionKind::LeftClickBlock => InteractAction::LeftClickBlock,
        InteractActionKind::LeftClickAir => InteractAction::LeftClickAir,
        InteractActionKind::RightClickAir => InteractAction::RightClickAir,
        InteractActionKind::RightClickBlock => InteractAction::RightClickBlock,
    }
}

fn interact_action_name(action: InteractActionKind) -> &'static str {
    match action {
        InteractActionKind::LeftClickBlock => "left-click-block",
        InteractActionKind::LeftClickAir => "left-click-air",
        InteractActionKind::RightClickAir => "right-click-air",
        InteractActionKind::RightClickBlock => "right-click-block",
    }
}

fn click_type_wit_name(click: ClickType) -> &'static str {
    match click {
        ClickType::Left => "left",
        ClickType::Right => "right",
        ClickType::ShiftLeft => "shift-left",
        ClickType::ShiftRight => "shift-right",
        ClickType::Middle => "middle",
        ClickType::Drop => "drop",
        ClickType::ControlDrop => "control-drop",
        ClickType::DoubleClick => "double-click",
        ClickType::NumberKey => "number-key",
        ClickType::Unknown => "unknown",
    }
}

fn push_item_opt_val(
    store: &mut Store<PluginState>,
    item: Option<&ItemStack>,
) -> wasmtime::Result<Val> {
    let inner = match item.filter(|s| !s.is_empty()) {
        Some(stack) => {
            let res = store.data_mut().push_item_stack(stack.clone());
            let any = res.try_into_resource_any(store)?;
            Some(Box::new(Val::Resource(any)))
        }
        None => None,
    };
    Ok(Val::Option(inner))
}

pub(crate) fn is_supported_event_type(ty: EventType) -> bool {
    matches!(
        ty,
        EventType::ServerTickStartEvent
            | EventType::ServerTickEndEvent
            | EventType::PlayerJoinEvent
            | EventType::PlayerLeaveEvent
            | EventType::PlayerChatEvent
            | EventType::PlayerCommandSendEvent
            | EventType::PlayerMoveEvent
            | EventType::PlayerTeleportEvent
            | EventType::PlayerGamemodeChangeEvent
            | EventType::BlockBreakEvent
            | EventType::BlockPlaceEvent
            | EventType::ServerCommandEvent
            | EventType::ServerBroadcastEvent
            | EventType::ServerListPingEvent
            | EventType::InventoryClickEvent
            | EventType::InventoryOpenEvent
            | EventType::InventoryCloseEvent
            | EventType::PlayerItemHeldEvent
            | EventType::PlayerDropItemEvent
            | EventType::PlayerSwapHandsEvent
            | EventType::PlayerInteractEvent
            | EventType::PlayerToggleSneakEvent
            | EventType::PlayerToggleSprintEvent
            | EventType::PlayerToggleFlightEvent
            | EventType::PlayerResourcePackStatusEvent
            | EventType::PlayerCustomPayloadEvent
            | EventType::PlayerHideEntityEvent
            | EventType::PlayerShowEntityEvent
            | EventType::PacketReceivedEvent
            | EventType::PacketSentEvent
    )
}

pub(crate) fn priority_rank(priority: EventPriority) -> u8 {
    match priority {
        EventPriority::Highest => 0,
        EventPriority::High => 1,
        EventPriority::Normal => 2,
        EventPriority::Low => 3,
        EventPriority::Lowest => 4,
    }
}

pub(crate) enum HandleEventExport {
    Typed(HandleEventTypedFunc),
    Dynamic(Func),
}

impl HandleEventExport {
    pub(crate) fn call_event(
        &self,
        store: &mut Store<PluginState>,
        handler_id: u32,
        server: Resource<Server>,
        event: &mut PluginEvent,
        apply_changes: bool,
        plugin_label: &str,
    ) -> wasmtime::Result<()> {
        match self {
            Self::Typed(func) => {
                let wit_event = event.build_typed(store.data_mut());
                let (updated,) = func.call(&mut *store, (handler_id, server, wit_event))?;
                event.apply_typed_result(store.data_mut(), updated, apply_changes);
                Ok(())
            }
            Self::Dynamic(func) => call_dynamic_event(
                func,
                store,
                handler_id,
                server,
                event,
                apply_changes,
                plugin_label,
            ),
        }
    }
}

fn push_player_val(
    store: &mut Store<PluginState>,
    player: &PlayerSnapshot,
) -> wasmtime::Result<Val> {
    let res = store.data_mut().push_player(player.clone());
    let any = res.try_into_resource_any(store)?;
    Ok(Val::Resource(any))
}

fn push_text_val(store: &mut Store<PluginState>, tag: &Tag) -> wasmtime::Result<Val> {
    let res = store
        .data_mut()
        .push_text(PluginText::from_nbt_tag(tag.clone()));
    let any = res.try_into_resource_any(store)?;
    Ok(Val::Resource(any))
}

fn position_val(pos: (f64, f64, f64)) -> Val {
    Val::Tuple(vec![
        Val::Float64(pos.0),
        Val::Float64(pos.1),
        Val::Float64(pos.2),
    ])
}

fn block_pos_val(pos: [i32; 3]) -> Val {
    Val::Record(vec![
        ("x".to_owned(), Val::S32(pos[0])),
        ("y".to_owned(), Val::S32(pos[1])),
        ("z".to_owned(), Val::S32(pos[2])),
    ])
}

fn game_mode_val(mode: u8) -> Val {
    let name = match game_mode_from_u8(mode) {
        GameMode::Survival => "survival",
        GameMode::Creative => "creative",
        GameMode::Adventure => "adventure",
        GameMode::Spectator => "spectator",
    };
    Val::Enum(name.to_owned())
}

fn u8_list_val(bytes: &[u8]) -> Val {
    Val::List(bytes.iter().copied().map(Val::U8).collect())
}

fn build_dynamic_event_val(
    store: &mut Store<PluginState>,
    event: &PluginEvent,
) -> wasmtime::Result<Val> {
    let case_name = event.wit_case_name().to_owned();
    let payload = match event {
        PluginEvent::ServerTickStart { tick } => {
            Val::Record(vec![("tick".to_owned(), Val::S32(*tick))])
        }
        PluginEvent::ServerTickEnd {
            tick,
            duration_nanos,
        } => Val::Record(vec![
            ("tick".to_owned(), Val::S32(*tick)),
            ("duration-nanos".to_owned(), Val::S64(*duration_nanos)),
        ]),
        PluginEvent::PlayerJoin {
            player,
            join_message,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            (
                "join-message".to_owned(),
                push_text_val(store, join_message)?,
            ),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerLeave {
            player,
            leave_message,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            (
                "leave-message".to_owned(),
                push_text_val(store, leave_message)?,
            ),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerChat {
            player,
            message,
            recipients,
            signature,
            cancelled,
        } => {
            let mut recipient_vals = Vec::with_capacity(recipients.len());
            for recipient in recipients {
                recipient_vals.push(push_player_val(store, recipient)?);
            }
            let sig_val = Val::Option(
                signature
                    .as_deref()
                    .map(|bytes| Box::new(u8_list_val(bytes))),
            );
            Val::Record(vec![
                ("player".to_owned(), push_player_val(store, player)?),
                ("message".to_owned(), Val::String(message.clone())),
                ("recipients".to_owned(), Val::List(recipient_vals)),
                ("signature".to_owned(), sig_val),
                ("cancelled".to_owned(), Val::Bool(*cancelled)),
            ])
        }
        PluginEvent::PlayerCommandSend {
            player,
            command,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("command".to_owned(), Val::String(command.clone())),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerMove {
            player,
            from_position,
            to_position,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("from-position".to_owned(), position_val(*from_position)),
            ("to-position".to_owned(), position_val(*to_position)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerTeleport {
            player,
            from_position,
            to_position,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("from-position".to_owned(), position_val(*from_position)),
            ("to-position".to_owned(), position_val(*to_position)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerGamemodeChange {
            player,
            previous_gamemode,
            new_gamemode,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            (
                "previous-gamemode".to_owned(),
                game_mode_val(*previous_gamemode),
            ),
            ("new-gamemode".to_owned(), game_mode_val(*new_gamemode)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::BlockBreak {
            player,
            block,
            block_pos,
            exp,
            should_drop,
            cancelled,
        } => {
            let player_opt = match player {
                Some(p) => Some(Box::new(push_player_val(store, p)?)),
                None => None,
            };
            Val::Record(vec![
                ("player".to_owned(), Val::Option(player_opt)),
                ("block".to_owned(), Val::String(block.clone())),
                ("block-pos".to_owned(), block_pos_val(*block_pos)),
                ("exp".to_owned(), Val::U32(*exp)),
                ("should-drop".to_owned(), Val::Bool(*should_drop)),
                ("cancelled".to_owned(), Val::Bool(*cancelled)),
            ])
        }
        PluginEvent::BlockPlace {
            player,
            block_placed,
            block_placed_against,
            block_pos,
            can_build,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("block-placed".to_owned(), Val::String(block_placed.clone())),
            (
                "block-placed-against".to_owned(),
                Val::String(block_placed_against.clone()),
            ),
            ("block-pos".to_owned(), block_pos_val(*block_pos)),
            ("can-build".to_owned(), Val::Bool(*can_build)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::ServerCommand { command, cancelled } => Val::Record(vec![
            ("command".to_owned(), Val::String(command.clone())),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::ServerBroadcast {
            message,
            sender,
            cancelled,
        } => Val::Record(vec![
            ("message".to_owned(), push_text_val(store, message)?),
            ("sender".to_owned(), push_text_val(store, sender)?),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::ServerListPing {
            hostname,
            address_host,
            address_port,
            motd,
            max_players,
            num_players,
            favicon,
        } => Val::Record(vec![
            ("hostname".to_owned(), Val::String(hostname.clone())),
            (
                "address".to_owned(),
                Val::Record(vec![
                    ("host".to_owned(), Val::String(address_host.clone())),
                    ("port".to_owned(), Val::U16(*address_port)),
                ]),
            ),
            ("motd".to_owned(), push_text_val(store, motd)?),
            ("max-players".to_owned(), Val::U32(*max_players)),
            ("num-players".to_owned(), Val::U32(*num_players)),
            (
                "favicon".to_owned(),
                Val::Option(favicon.clone().map(|s| Box::new(Val::String(s)))),
            ),
        ]),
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
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            (
                "window-type".to_owned(),
                Val::Option(
                    window_type.map(|id| Box::new(Val::Enum(screen_wit_name(id).to_owned()))),
                ),
            ),
            (
                "click-type".to_owned(),
                Val::Enum(click_type_wit_name(*click_type).to_owned()),
            ),
            ("slot".to_owned(), Val::S16(*slot)),
            ("raw-slot".to_owned(), Val::S16(*raw_slot)),
            (
                "clicked-item".to_owned(),
                push_item_opt_val(store, clicked_item.as_ref())?,
            ),
            (
                "cursor".to_owned(),
                push_item_opt_val(store, cursor.as_ref())?,
            ),
            ("hotbar-button".to_owned(), Val::S32(*hotbar_button)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::InventoryOpen { player, cancelled } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::InventoryClose {
            player,
            window_type,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            (
                "window-type".to_owned(),
                Val::Option(
                    window_type.map(|id| Box::new(Val::Enum(screen_wit_name(id).to_owned()))),
                ),
            ),
        ]),
        PluginEvent::PlayerItemHeld {
            player,
            previous_slot,
            new_slot,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("previous-slot".to_owned(), Val::U8(*previous_slot)),
            ("new-slot".to_owned(), Val::U8(*new_slot)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerDropItem {
            player,
            item_name,
            count,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("item-name".to_owned(), Val::String(item_name.clone())),
            ("count".to_owned(), Val::U8(*count)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerSwapHands { player, cancelled } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerInteract {
            player,
            action,
            clicked_pos,
            block,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            (
                "action".to_owned(),
                Val::Enum(interact_action_name(*action).to_owned()),
            ),
            (
                "clicked-pos".to_owned(),
                Val::Option(clicked_pos.map(|p| Box::new(block_pos_val(p)))),
            ),
            ("block".to_owned(), Val::String(block.clone())),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerToggleSneak {
            player,
            is_sneaking,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("is-sneaking".to_owned(), Val::Bool(*is_sneaking)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerToggleSprint {
            player,
            is_sprinting,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("is-sprinting".to_owned(), Val::Bool(*is_sprinting)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerToggleFlight {
            player,
            is_flying,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("is-flying".to_owned(), Val::Bool(*is_flying)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerResourcePackStatus {
            player,
            pack_id,
            status,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("pack-id".to_owned(), Val::String(pack_id.clone())),
            ("status".to_owned(), Val::String(status.clone())),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PlayerCustomPayload {
            player,
            channel,
            data,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("channel".to_owned(), Val::String(channel.clone())),
            ("data".to_owned(), u8_list_val(data)),
        ]),
        PluginEvent::PlayerHideEntity {
            player,
            entity_id,
            cancelled,
        }
        | PluginEvent::PlayerShowEntity {
            player,
            entity_id,
            cancelled,
        } => Val::Record(vec![
            ("player".to_owned(), push_player_val(store, player)?),
            ("entity-id".to_owned(), Val::S32(*entity_id)),
            ("cancelled".to_owned(), Val::Bool(*cancelled)),
        ]),
        PluginEvent::PacketReceived {
            player,
            packet_id,
            raw_payload,
            cancelled,
            ..
        }
        | PluginEvent::PacketSent {
            player,
            packet_id,
            raw_payload,
            cancelled,
            ..
        } => {
            let packet = match event {
                PluginEvent::PacketReceived {
                    packet,
                    custom_payload,
                    ..
                } => dynamic::serverbound_to_val(&serverbound_packet(packet, custom_payload)),
                PluginEvent::PacketSent {
                    packet,
                    custom_payload,
                    ..
                } => dynamic::clientbound_to_val(&clientbound_packet(packet, custom_payload)),
                _ => unreachable!(),
            };
            Val::Record(vec![
                ("player".to_owned(), push_player_val(store, player)?),
                (
                    "packet".to_owned(),
                    match packet {
                        Val::Variant(name, None) if name == "unknown" => Val::Variant(name, None),
                        packet => Val::Variant("java".to_owned(), Some(Box::new(packet))),
                    },
                ),
                ("packet-id".to_owned(), Val::S32(*packet_id)),
                ("raw-payload".to_owned(), u8_list_val(raw_payload)),
                ("cancelled".to_owned(), Val::Bool(*cancelled)),
            ])
        }
    };
    Ok(Val::Variant(case_name, Some(Box::new(payload))))
}

fn reflect_dynamic_event_val(event: &PluginEvent, value: &Val, ty: &Type) -> Option<Val> {
    let (Val::Variant(name, Some(payload)), Type::Variant(variant)) = (value, ty) else {
        return None;
    };
    let payload_ty = variant.cases().find(|case| case.name == name)?.ty?;
    let (Val::Record(fields), Type::Record(record)) = (&**payload, &payload_ty) else {
        return None;
    };
    if fields.len() != record.fields().len() {
        return None;
    }
    let fields = record
        .fields()
        .map(|field| {
            let value = if field.name == "packet" {
                match event {
                    PluginEvent::PacketReceived {
                        packet,
                        custom_payload,
                        ..
                    } => {
                        let packet = serverbound_packet(packet, custom_payload);
                        reflect_packet(&field.ty, |ty| {
                            if matches!(packet, JavaServerboundPacket::Unknown) {
                                return None;
                            }
                            dynamic::serverbound_to_guest_val(&packet, ty)
                        })?
                    }
                    PluginEvent::PacketSent {
                        packet,
                        custom_payload,
                        ..
                    } => {
                        let packet = clientbound_packet(packet, custom_payload);
                        reflect_packet(&field.ty, |ty| {
                            if matches!(packet, JavaClientboundPacket::Unknown) {
                                return None;
                            }
                            dynamic::clientbound_to_guest_val(&packet, ty)
                        })?
                    }
                    _ => return None,
                }
            } else {
                dynamic::adapt_to_type(find_field(fields, field.name)?, &field.ty)?
            };
            Some((field.name.to_owned(), value))
        })
        .collect::<Option<_>>()?;
    Some(Val::Variant(
        name.clone(),
        Some(Box::new(Val::Record(fields))),
    ))
}

fn reflect_packet(ty: &Type, build_java: impl FnOnce(&Type) -> Option<Val>) -> Option<Val> {
    let Type::Variant(variant) = ty else {
        return None;
    };
    if let Some(java) = variant.cases().find(|case| case.name == "java")
        && let Some(java_ty) = java.ty
    {
        let packet = build_java(&java_ty).or_else(|| {
            dynamic::adapt_to_type(&Val::Variant("unknown".to_owned(), None), &java_ty)
        });
        if let Some(packet) = packet {
            return Some(Val::Variant("java".to_owned(), Some(Box::new(packet))));
        }
    }
    dynamic::adapt_to_type(&Val::Variant("unknown".to_owned(), None), ty)
}

fn call_dynamic_event(
    func: &Func,
    store: &mut Store<PluginState>,
    handler_id: u32,
    server: Resource<Server>,
    event: &mut PluginEvent,
    apply_changes: bool,
    plugin_label: &str,
) -> wasmtime::Result<()> {
    let case_name = event.wit_case_name();
    let server_is_borrow = matches!(
        func.ty(&*store).params().nth(1).map(|(_, ty)| ty),
        Some(Type::Borrow(_))
    );
    let server_any = server.try_into_resource_any(&mut *store)?;
    let event_val = match build_dynamic_event_val(&mut *store, event) {
        Ok(val) => val,
        Err(err) => {
            let _ = server_any.resource_drop(&mut *store);
            return Err(err);
        }
    };
    let reflected = func
        .ty(&*store)
        .params()
        .nth(2)
        .and_then(|(_, ty)| reflect_dynamic_event_val(event, &event_val, &ty));
    let Some(event_val) = reflected else {
        crate::log::warn(&format!(
            "[plugin:{plugin_label}] skipping dynamic event `{case_name}`: guest event record schema differs"
        ));
        let _ = server_any.resource_drop(&mut *store);
        drop_val_resources(event_val, &mut *store);
        return Ok(());
    };

    let mut results = [Val::Bool(false)];
    let call_res = func.call(
        &mut *store,
        &[Val::U32(handler_id), Val::Resource(server_any), event_val],
        &mut results,
    );
    if server_is_borrow {
        let _ = server_any.resource_drop(&mut *store);
    }
    call_res?;

    for val in results {
        apply_dynamic_result(event, val, &mut *store, apply_changes);
    }
    Ok(())
}

fn find_field<'a>(fields: &'a [(String, Val)], name: &str) -> Option<&'a Val> {
    fields.iter().find_map(|(k, v)| (k == name).then_some(v))
}

fn read_position(val: &Val) -> Option<(f64, f64, f64)> {
    let Val::Tuple(items) = val else {
        return None;
    };
    match items.as_slice() {
        [Val::Float64(x), Val::Float64(y), Val::Float64(z)] => Some((*x, *y, *z)),
        _ => None,
    }
}

fn take_text_from_val(val: Val, store: &mut Store<PluginState>) -> Option<Tag> {
    if let Val::Resource(res) = val
        && let Ok(typed) = res.try_into_resource::<TextComponent>(&mut *store)
    {
        return store.data_mut().take_text(typed).ok().map(|t| t.to_nbt());
    }
    drop_val_resources(val, store);
    None
}

fn take_player_from_val(val: Val, store: &mut Store<PluginState>) -> Option<PlayerSnapshot> {
    if let Val::Resource(res) = val
        && let Ok(typed) = res.try_into_resource::<Player>(&mut *store)
    {
        return store.data_mut().take_player(typed).ok();
    }
    drop_val_resources(val, store);
    None
}

fn take_u8_list(val: Val, store: &mut Store<PluginState>) -> Option<Vec<u8>> {
    let Val::List(items) = val else {
        drop_val_resources(val, store);
        return None;
    };
    if !items.iter().all(|item| matches!(item, Val::U8(_))) {
        drop_val_resources(Val::List(items), store);
        return None;
    }
    let mut bytes = Vec::with_capacity(items.len());
    for item in items {
        if let Val::U8(b) = item {
            bytes.push(b);
        }
    }
    Some(bytes)
}

fn apply_packet_dynamic_result(
    fields: Vec<(String, Val)>,
    packet_id: &mut i32,
    raw_payload: &mut Vec<u8>,
    cancelled: &mut bool,
    store: &mut Store<PluginState>,
    mut update_packet: impl FnMut(&Val),
) {
    for (name, value) in fields {
        match name.as_str() {
            "packet-id" => {
                if let Val::S32(value) = value {
                    *packet_id = value;
                } else {
                    drop_val_resources(value, store);
                }
            }
            "packet" => {
                if let Val::Variant(name, Some(packet)) = &value
                    && name == "java"
                {
                    update_packet(packet);
                }
                drop_val_resources(value, store);
            }
            "raw-payload" => {
                if let Some(bytes) = take_u8_list(value, store) {
                    *raw_payload = bytes;
                }
            }
            "cancelled" => {
                if let Val::Bool(value) = value {
                    *cancelled = value;
                } else {
                    drop_val_resources(value, store);
                }
            }
            _ => drop_val_resources(value, store),
        }
    }
}

fn apply_dynamic_result(
    event: &mut PluginEvent,
    val: Val,
    store: &mut Store<PluginState>,
    apply_changes: bool,
) {
    let Val::Variant(case_name, Some(inner)) = val else {
        drop_val_resources(val, store);
        return;
    };
    let Val::Record(fields) = *inner else {
        drop_val_resources(Val::Variant(case_name, Some(inner)), store);
        return;
    };

    if !apply_changes || case_name != event.wit_case_name() {
        drop_val_resources(Val::Record(fields), store);
        return;
    }

    match event {
        PluginEvent::ServerTickStart { .. } | PluginEvent::ServerTickEnd { .. } => {
            drop_val_resources(Val::Record(fields), store);
        }
        PluginEvent::PlayerJoin {
            join_message,
            cancelled,
            ..
        } => {
            for (k, v) in fields {
                match k.as_str() {
                    "join-message" => {
                        if let Some(tag) = take_text_from_val(v, store) {
                            *join_message = tag;
                        }
                    }
                    "cancelled" => {
                        if let Val::Bool(c) = v {
                            *cancelled = c;
                        }
                    }
                    _ => drop_val_resources(v, store),
                }
            }
        }
        PluginEvent::PlayerLeave {
            leave_message,
            cancelled,
            ..
        } => {
            for (k, v) in fields {
                match k.as_str() {
                    "leave-message" => {
                        if let Some(tag) = take_text_from_val(v, store) {
                            *leave_message = tag;
                        }
                    }
                    "cancelled" => {
                        if let Val::Bool(c) = v {
                            *cancelled = c;
                        }
                    }
                    _ => drop_val_resources(v, store),
                }
            }
        }
        PluginEvent::PlayerChat {
            message,
            recipients,
            cancelled,
            ..
        } => {
            for (k, v) in fields {
                match k.as_str() {
                    "message" => {
                        if let Val::String(s) = v {
                            *message = s;
                        }
                    }
                    "recipients" => {
                        if let Val::List(items) = v {
                            *recipients = items
                                .into_iter()
                                .filter_map(|item| take_player_from_val(item, store))
                                .collect();
                        } else {
                            drop_val_resources(v, store);
                        }
                    }
                    "cancelled" => {
                        if let Val::Bool(c) = v {
                            *cancelled = c;
                        }
                    }
                    _ => drop_val_resources(v, store),
                }
            }
        }
        PluginEvent::PlayerCommandSend {
            command, cancelled, ..
        } => {
            for (k, v) in fields {
                match k.as_str() {
                    "command" => {
                        if let Val::String(cmd) = v {
                            *command = cmd;
                        }
                    }
                    "cancelled" => {
                        if let Val::Bool(c) = v {
                            *cancelled = c;
                        }
                    }
                    _ => drop_val_resources(v, store),
                }
            }
        }
        PluginEvent::PlayerMove {
            from_position,
            to_position,
            cancelled,
            ..
        }
        | PluginEvent::PlayerTeleport {
            from_position,
            to_position,
            cancelled,
            ..
        } => {
            for (k, v) in fields {
                match k.as_str() {
                    "from-position" => {
                        if let Some(pos) = read_position(&v) {
                            *from_position = pos;
                        }
                    }
                    "to-position" => {
                        if let Some(pos) = read_position(&v) {
                            *to_position = pos;
                        }
                    }
                    "cancelled" => {
                        if let Val::Bool(c) = v {
                            *cancelled = c;
                        }
                    }
                    _ => drop_val_resources(v, store),
                }
            }
        }
        PluginEvent::PlayerGamemodeChange {
            new_gamemode,
            cancelled,
            ..
        } => {
            if let Some(Val::Enum(mode)) = find_field(&fields, "new-gamemode") {
                *new_gamemode = match mode.as_str() {
                    "creative" => 1,
                    "adventure" => 2,
                    "spectator" => 3,
                    _ => 0,
                };
            }
            if let Some(Val::Bool(c)) = find_field(&fields, "cancelled") {
                *cancelled = *c;
            }
            drop_val_resources(Val::Record(fields), store);
        }
        PluginEvent::BlockBreak {
            exp,
            should_drop,
            cancelled,
            ..
        } => {
            if let Some(Val::U32(val)) = find_field(&fields, "exp") {
                *exp = *val;
            }
            if let Some(Val::Bool(val)) = find_field(&fields, "should-drop") {
                *should_drop = *val;
            }
            if let Some(Val::Bool(c)) = find_field(&fields, "cancelled") {
                *cancelled = *c;
            }
            drop_val_resources(Val::Record(fields), store);
        }
        PluginEvent::BlockPlace {
            can_build,
            cancelled,
            ..
        } => {
            if let Some(Val::Bool(val)) = find_field(&fields, "can-build") {
                *can_build = *val;
            }
            if let Some(Val::Bool(c)) = find_field(&fields, "cancelled") {
                *cancelled = *c;
            }
            drop_val_resources(Val::Record(fields), store);
        }
        PluginEvent::ServerCommand { command, cancelled } => {
            if let Some(Val::String(cmd)) = find_field(&fields, "command") {
                command.clone_from(cmd);
            }
            if let Some(Val::Bool(c)) = find_field(&fields, "cancelled") {
                *cancelled = *c;
            }
            drop_val_resources(Val::Record(fields), store);
        }
        PluginEvent::ServerBroadcast {
            message,
            sender,
            cancelled,
        } => {
            for (k, v) in fields {
                match k.as_str() {
                    "message" => {
                        if let Some(tag) = take_text_from_val(v, store) {
                            *message = tag;
                        }
                    }
                    "sender" => {
                        if let Some(tag) = take_text_from_val(v, store) {
                            *sender = tag;
                        }
                    }
                    "cancelled" => {
                        if let Val::Bool(c) = v {
                            *cancelled = c;
                        }
                    }
                    _ => drop_val_resources(v, store),
                }
            }
        }
        PluginEvent::ServerListPing {
            motd,
            max_players,
            num_players,
            favicon,
            ..
        } => {
            for (k, v) in fields {
                match k.as_str() {
                    "motd" => {
                        if let Some(tag) = take_text_from_val(v, store) {
                            *motd = tag;
                        }
                    }
                    "max-players" => {
                        if let Val::U32(n) = v {
                            *max_players = n;
                        }
                    }
                    "num-players" => {
                        if let Val::U32(n) = v {
                            *num_players = n;
                        }
                    }
                    "favicon" => {
                        if let Val::Option(opt) = v {
                            match opt {
                                None => *favicon = None,
                                Some(inner) => {
                                    if let Val::String(s) = *inner {
                                        *favicon = Some(s);
                                    } else {
                                        drop_val_resources(*inner, store);
                                    }
                                }
                            }
                        } else {
                            drop_val_resources(v, store);
                        }
                    }
                    _ => drop_val_resources(v, store),
                }
            }
        }
        PluginEvent::PlayerItemHeld {
            new_slot,
            cancelled,
            ..
        } => {
            if let Some(Val::U8(s)) = find_field(&fields, "new-slot") {
                *new_slot = *s;
            }
            if let Some(Val::Bool(c)) = find_field(&fields, "cancelled") {
                *cancelled = *c;
            }
            drop_val_resources(Val::Record(fields), store);
        }
        PluginEvent::InventoryClose { .. } => {
            drop_val_resources(Val::Record(fields), store);
        }
        PluginEvent::PlayerCustomPayload { channel, data, .. } => {
            for (k, v) in fields {
                match k.as_str() {
                    "channel" => {
                        if let Val::String(s) = v {
                            *channel = s;
                        } else {
                            drop_val_resources(v, store);
                        }
                    }
                    "data" => {
                        if let Some(bytes) = take_u8_list(v, store) {
                            *data = bytes;
                        }
                    }
                    _ => drop_val_resources(v, store),
                }
            }
        }
        PluginEvent::PacketReceived {
            packet,
            packet_id,
            raw_payload,
            custom_payload,
            cancelled,
            ..
        } => {
            apply_packet_dynamic_result(fields, packet_id, raw_payload, cancelled, store, |value| {
                if let Some(updated) = dynamic::serverbound_from_val(value) {
                    apply_serverbound_packet(packet, custom_payload, updated);
                }
            })
        }
        PluginEvent::PacketSent {
            packet,
            packet_id,
            raw_payload,
            custom_payload,
            cancelled,
            ..
        } => {
            apply_packet_dynamic_result(fields, packet_id, raw_payload, cancelled, store, |value| {
                if let Some(updated) = dynamic::clientbound_from_val(value) {
                    apply_clientbound_packet(packet, custom_payload, updated);
                }
            })
        }
        PluginEvent::InventoryClick { cancelled, .. }
        | PluginEvent::InventoryOpen { cancelled, .. }
        | PluginEvent::PlayerDropItem { cancelled, .. }
        | PluginEvent::PlayerSwapHands { cancelled, .. }
        | PluginEvent::PlayerInteract { cancelled, .. }
        | PluginEvent::PlayerToggleSneak { cancelled, .. }
        | PluginEvent::PlayerToggleSprint { cancelled, .. }
        | PluginEvent::PlayerToggleFlight { cancelled, .. }
        | PluginEvent::PlayerResourcePackStatus { cancelled, .. }
        | PluginEvent::PlayerHideEntity { cancelled, .. }
        | PluginEvent::PlayerShowEntity { cancelled, .. } => {
            if let Some(Val::Bool(c)) = find_field(&fields, "cancelled") {
                *cancelled = *c;
            }
            drop_val_resources(Val::Record(fields), store);
        }
    }
}

pub(crate) fn drop_val_resources(val: Val, store: &mut Store<PluginState>) {
    match val {
        Val::Resource(res) => {
            drop_resource_any(res, store);
        }
        Val::List(items) | Val::Tuple(items) | Val::FixedLengthList(items) => {
            for item in items {
                drop_val_resources(item, store);
            }
        }
        Val::Map(entries) => {
            for (key, value) in entries {
                drop_val_resources(key, store);
                drop_val_resources(value, store);
            }
        }
        Val::Record(fields) => {
            for (_, value) in fields {
                drop_val_resources(value, store);
            }
        }
        Val::Variant(_, Some(inner)) | Val::Option(Some(inner)) => {
            drop_val_resources(*inner, store);
        }
        Val::Result(Ok(Some(inner)) | Err(Some(inner))) => {
            drop_val_resources(*inner, store);
        }
        _ => {}
    }
}

fn drop_resource_any(res: ResourceAny, store: &mut Store<PluginState>) {
    if let Ok(typed) = res.try_into_resource::<Player>(&mut *store) {
        let _ = store.data_mut().players.remove(typed.rep());
        return;
    }
    if let Ok(typed) = res.try_into_resource::<TextComponent>(&mut *store) {
        let _ = store.data_mut().texts.remove(typed.rep());
        return;
    }
    if let Ok(typed) = res.try_into_resource::<WitItemStack>(&mut *store) {
        let _ = store.data_mut().item_stacks.remove(typed.rep());
        return;
    }
    if let Ok(typed) = res.try_into_resource::<Inventory>(&mut *store) {
        let _ = store.data_mut().inventories.remove(typed.rep());
        return;
    }
    if let Ok(typed) = res.try_into_resource::<PlayerInventory>(&mut *store) {
        let _ = store.data_mut().player_inventories.remove(typed.rep());
        return;
    }
    if let Ok(typed) = res.try_into_resource::<Gui>(&mut *store) {
        let _ = store.data_mut().guis.remove(typed.rep());
        return;
    }
    let _ = res.resource_drop(&mut *store);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::IpcRouter;

    fn test_player(name: &str) -> PlayerSnapshot {
        PlayerSnapshot {
            conn_id: 1,
            uuid: 1,
            name: name.to_owned(),
            op_level: 0,
            display_name: Tag::String(name.to_owned()),
        }
    }

    #[test]
    fn priority_rank_orders_highest_to_lowest() {
        assert!(
            priority_rank(EventPriority::Highest) < priority_rank(EventPriority::High)
                && priority_rank(EventPriority::High) < priority_rank(EventPriority::Normal)
                && priority_rank(EventPriority::Normal) < priority_rank(EventPriority::Low)
                && priority_rank(EventPriority::Low) < priority_rank(EventPriority::Lowest)
        );
    }

    #[test]
    fn supported_event_types_match_plugin_events() {
        assert!(is_supported_event_type(EventType::PlayerJoinEvent));
        assert!(is_supported_event_type(EventType::BlockBreakEvent));
        assert!(is_supported_event_type(EventType::BlockPlaceEvent));
        assert!(is_supported_event_type(EventType::ServerBroadcastEvent));
        assert!(is_supported_event_type(EventType::InventoryClickEvent));
        assert!(is_supported_event_type(EventType::InventoryOpenEvent));
        assert!(is_supported_event_type(EventType::InventoryCloseEvent));
        assert!(is_supported_event_type(EventType::PlayerItemHeldEvent));
        assert!(is_supported_event_type(EventType::PlayerDropItemEvent));
        assert!(is_supported_event_type(EventType::PlayerSwapHandsEvent));
        assert!(is_supported_event_type(EventType::PlayerInteractEvent));
        assert!(is_supported_event_type(EventType::PlayerToggleSneakEvent));
        assert!(is_supported_event_type(EventType::PlayerToggleSprintEvent));
        assert!(is_supported_event_type(EventType::PlayerToggleFlightEvent));
        assert!(is_supported_event_type(
            EventType::PlayerResourcePackStatusEvent
        ));
        assert!(is_supported_event_type(EventType::PlayerCustomPayloadEvent));
        assert!(is_supported_event_type(EventType::PlayerHideEntityEvent));
        assert!(is_supported_event_type(EventType::PlayerShowEntityEvent));
        assert!(is_supported_event_type(EventType::PacketReceivedEvent));
        assert!(is_supported_event_type(EventType::PacketSentEvent));
        assert!(!is_supported_event_type(EventType::LightningStrikeEvent));
    }

    #[test]
    fn typed_event_roundtrip_updates_and_frees_slabs() {
        let mut state = PluginState::new(
            "evt_test".to_owned(),
            None,
            Default::default(),
            false,
            IpcRouter::default(),
            None,
        )
        .expect("PluginState");

        let mut event = PluginEvent::PlayerChat {
            player: test_player("Alice"),
            message: "hello".to_owned(),
            recipients: vec![test_player("Bob")],
            signature: None,
            cancelled: false,
        };
        let built = event.build_typed(&mut state);
        let Event::PlayerChatEvent(mut data) = built else {
            panic!("expected chat event");
        };
        data.message = "edited".to_owned();
        data.cancelled = true;
        // Observe without applying changes first:
        event.apply_typed_result(&mut state, Event::PlayerChatEvent(data), false);
        assert!(!event.is_cancelled());

        let rebuilt = event.build_typed(&mut state);
        let Event::PlayerChatEvent(mut data2) = rebuilt else {
            panic!("expected chat event");
        };
        data2.message = "mutated".to_owned();
        data2.cancelled = true;
        event.apply_typed_result(&mut state, Event::PlayerChatEvent(data2), true);
        assert!(event.is_cancelled());
        if let PluginEvent::PlayerChat { message, .. } = event {
            assert_eq!(message, "mutated");
        }
        assert!(state.players.remove(0).is_none());
    }

    #[test]
    fn phase4_2_event_roundtrips_and_slab_cleanup() {
        use calcite_data::registry;
        use calcite_items::Patch;

        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        let engine = wasmtime::Engine::new(&config).expect("wasmtime engine");
        let state = PluginState::new(
            "evt_phase4_2".to_owned(),
            None,
            Default::default(),
            false,
            IpcRouter::default(),
            None,
        )
        .expect("PluginState");
        let mut store = Store::new(&engine, state);

        let diamond_id = registry("minecraft:item")
            .and_then(|r| r.id_of("minecraft:diamond"))
            .and_then(|id| u32::try_from(id).ok())
            .expect("diamond item id");
        let clicked = ItemStack::new(diamond_id, 5, Patch::default());
        let cursor = ItemStack::new(diamond_id, 2, Patch::default());

        let mut click_evt = PluginEvent::InventoryClick {
            player: test_player("Alice"),
            window_type: Some(2),
            click_type: ClickType::Left,
            slot: 3,
            raw_slot: 3,
            clicked_item: Some(clicked),
            cursor: Some(cursor),
            hotbar_button: 0,
            cancelled: false,
        };
        let built_click = click_evt.build_typed(store.data_mut());
        let Event::InventoryClickEvent(mut click_data) = built_click else {
            panic!("expected InventoryClickEvent");
        };
        assert_eq!(click_data.slot, 3);
        assert_eq!(click_data.raw_slot, 3);
        assert!(click_data.clicked_item.is_some());
        assert!(click_data.cursor.is_some());
        click_data.cancelled = true;
        click_evt.apply_typed_result(
            store.data_mut(),
            Event::InventoryClickEvent(click_data),
            false,
        );
        assert!(!click_evt.is_cancelled());

        let dyn_click = build_dynamic_event_val(&mut store, &click_evt).expect("dynamic click");
        apply_dynamic_result(&mut click_evt, dyn_click, &mut store, false);
        assert!(store.data_mut().item_stacks.remove(0).is_none());

        let rebuilt_click = click_evt.build_typed(store.data_mut());
        let Event::InventoryClickEvent(mut click_data2) = rebuilt_click else {
            panic!("expected InventoryClickEvent");
        };
        click_data2.cancelled = true;
        click_evt.apply_typed_result(
            store.data_mut(),
            Event::InventoryClickEvent(click_data2),
            true,
        );
        assert!(click_evt.is_cancelled());

        let mut held_evt = PluginEvent::PlayerItemHeld {
            player: test_player("Alice"),
            previous_slot: 0,
            new_slot: 4,
            cancelled: false,
        };
        let built_held = held_evt.build_typed(store.data_mut());
        let Event::PlayerItemHeldEvent(mut held_data) = built_held else {
            panic!("expected PlayerItemHeldEvent");
        };
        held_data.new_slot = 7;
        held_data.cancelled = false;
        held_evt.apply_typed_result(
            store.data_mut(),
            Event::PlayerItemHeldEvent(held_data),
            true,
        );
        assert!(matches!(
            held_evt,
            PluginEvent::PlayerItemHeld {
                new_slot: 7,
                cancelled: false,
                ..
            }
        ));
        let dyn_held = Val::Variant(
            "player-item-held-event".to_owned(),
            Some(Box::new(Val::Record(vec![
                ("new-slot".to_owned(), Val::U8(6)),
                ("cancelled".to_owned(), Val::Bool(true)),
            ]))),
        );
        apply_dynamic_result(&mut held_evt, dyn_held, &mut store, true);
        assert!(matches!(
            held_evt,
            PluginEvent::PlayerItemHeld {
                new_slot: 6,
                cancelled: true,
                ..
            }
        ));

        let mut close_evt = PluginEvent::InventoryClose {
            player: test_player("Alice"),
            window_type: Some(2),
        };
        let built_close = close_evt.build_typed(store.data_mut());
        close_evt.apply_typed_result(store.data_mut(), built_close, true);
        assert!(!close_evt.is_cancelled());
        let dyn_close = build_dynamic_event_val(&mut store, &close_evt).expect("dynamic close");
        apply_dynamic_result(&mut close_evt, dyn_close, &mut store, true);

        let mut cancellable = [
            PluginEvent::InventoryOpen {
                player: test_player("Alice"),
                cancelled: false,
            },
            PluginEvent::PlayerDropItem {
                player: test_player("Alice"),
                item_name: "minecraft:diamond".to_owned(),
                count: 1,
                cancelled: false,
            },
            PluginEvent::PlayerSwapHands {
                player: test_player("Alice"),
                cancelled: false,
            },
            PluginEvent::PlayerInteract {
                player: test_player("Alice"),
                action: InteractActionKind::RightClickBlock,
                clicked_pos: Some([1, 64, 2]),
                block: "minecraft:chest".to_owned(),
                cancelled: false,
            },
            PluginEvent::PlayerToggleSneak {
                player: test_player("Alice"),
                is_sneaking: true,
                cancelled: false,
            },
            PluginEvent::PlayerToggleSprint {
                player: test_player("Alice"),
                is_sprinting: true,
                cancelled: false,
            },
            PluginEvent::PlayerToggleFlight {
                player: test_player("Alice"),
                is_flying: true,
                cancelled: false,
            },
            PluginEvent::PlayerResourcePackStatus {
                player: test_player("Alice"),
                pack_id: "00000000-0000-0000-0000-000000000001".to_owned(),
                status: "accepted".to_owned(),
                cancelled: false,
            },
        ];

        for evt in &mut cancellable {
            let built = evt.build_typed(store.data_mut());
            let canceled_variant = match built {
                Event::InventoryOpenEvent(mut d) => {
                    d.cancelled = true;
                    Event::InventoryOpenEvent(d)
                }
                Event::PlayerDropItemEvent(mut d) => {
                    d.cancelled = true;
                    Event::PlayerDropItemEvent(d)
                }
                Event::PlayerSwapHandsEvent(mut d) => {
                    d.cancelled = true;
                    Event::PlayerSwapHandsEvent(d)
                }
                Event::PlayerInteractEvent(mut d) => {
                    d.cancelled = true;
                    Event::PlayerInteractEvent(d)
                }
                Event::PlayerToggleSneakEvent(mut d) => {
                    d.cancelled = true;
                    Event::PlayerToggleSneakEvent(d)
                }
                Event::PlayerToggleSprintEvent(mut d) => {
                    d.cancelled = true;
                    Event::PlayerToggleSprintEvent(d)
                }
                Event::PlayerToggleFlightEvent(mut d) => {
                    d.cancelled = true;
                    Event::PlayerToggleFlightEvent(d)
                }
                Event::PlayerResourcePackStatusEvent(mut d) => {
                    d.cancelled = true;
                    Event::PlayerResourcePackStatusEvent(d)
                }
                other => other,
            };
            evt.apply_typed_result(store.data_mut(), canceled_variant, true);
            assert!(evt.is_cancelled());
        }

        assert!(store.data_mut().players.remove(0).is_none());
        assert!(store.data_mut().item_stacks.remove(0).is_none());
    }

    #[test]
    fn phase4_2_voice_chat_events_roundtrip_and_slab_cleanup() {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        let engine = wasmtime::Engine::new(&config).expect("wasmtime engine");
        let state = PluginState::new(
            "evt_voice".to_owned(),
            None,
            Default::default(),
            false,
            IpcRouter::default(),
            None,
        )
        .expect("PluginState");
        let mut store = Store::new(&engine, state);

        let mut payload_evt = PluginEvent::PlayerCustomPayload {
            player: test_player("Alice"),
            channel: "voicechat:secret".to_owned(),
            data: vec![1, 2, 3, 4],
        };
        let built_payload = payload_evt.build_typed(store.data_mut());
        let Event::PlayerCustomPayloadEvent(payload_data) = built_payload else {
            panic!("expected PlayerCustomPayloadEvent");
        };
        assert_eq!(payload_data.channel, "voicechat:secret");
        assert_eq!(payload_data.data, vec![1, 2, 3, 4]);
        payload_evt.apply_typed_result(
            store.data_mut(),
            Event::PlayerCustomPayloadEvent(payload_data),
            true,
        );
        assert!(!payload_evt.is_cancelled());

        let dyn_payload = build_dynamic_event_val(&mut store, &payload_evt).expect("dyn payload");
        apply_dynamic_result(&mut payload_evt, dyn_payload, &mut store, true);
        assert!(!payload_evt.is_cancelled());

        let mut hide_evt = PluginEvent::PlayerHideEntity {
            player: test_player("Alice"),
            entity_id: 99,
            cancelled: false,
        };
        let built_hide = hide_evt.build_typed(store.data_mut());
        let Event::PlayerHideEntityEvent(mut hide_data) = built_hide else {
            panic!("expected PlayerHideEntityEvent");
        };
        assert_eq!(hide_data.entity_id, 99);
        hide_data.cancelled = true;
        hide_evt.apply_typed_result(
            store.data_mut(),
            Event::PlayerHideEntityEvent(hide_data),
            true,
        );
        assert!(hide_evt.is_cancelled());

        let mut show_evt = PluginEvent::PlayerShowEntity {
            player: test_player("Bob"),
            entity_id: 100,
            cancelled: false,
        };
        let dyn_show = Val::Variant(
            "player-show-entity-event".to_owned(),
            Some(Box::new(Val::Record(vec![(
                "cancelled".to_owned(),
                Val::Bool(true),
            )]))),
        );
        apply_dynamic_result(&mut show_evt, dyn_show, &mut store, true);
        assert!(show_evt.is_cancelled());

        let rebuilt_show = build_dynamic_event_val(&mut store, &show_evt).expect("dyn show");
        apply_dynamic_result(&mut show_evt, rebuilt_show, &mut store, false);
        assert!(store.data_mut().players.remove(0).is_none());
    }

    #[test]
    fn phase4_4_custom_payload_and_packet_events_roundtrip() {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        let engine = wasmtime::Engine::new(&config).expect("wasmtime engine");
        let state = PluginState::new(
            "evt_phase4_4".to_owned(),
            None,
            Default::default(),
            false,
            IpcRouter::default(),
            None,
        )
        .expect("PluginState");
        let mut store = Store::new(&engine, state);

        // PlayerCustomPayload write-back (typed + dynamic)
        let mut custom_evt = PluginEvent::PlayerCustomPayload {
            player: test_player("Alice"),
            channel: "voicechat:secret".to_owned(),
            data: vec![1, 2, 3, 4],
        };
        let built_custom = custom_evt.build_typed(store.data_mut());
        let Event::PlayerCustomPayloadEvent(mut custom_data) = built_custom else {
            panic!("expected PlayerCustomPayloadEvent");
        };
        custom_data.channel = "ignored:channel".to_owned();
        custom_data.data = vec![9, 9];
        custom_evt.apply_typed_result(
            store.data_mut(),
            Event::PlayerCustomPayloadEvent(custom_data),
            false,
        );
        let PluginEvent::PlayerCustomPayload { channel, data, .. } = &custom_evt else {
            panic!("expected PlayerCustomPayload");
        };
        assert_eq!(channel, "voicechat:secret");
        assert_eq!(*data, vec![1, 2, 3, 4]);

        let rebuilt_custom = custom_evt.build_typed(store.data_mut());
        let Event::PlayerCustomPayloadEvent(mut custom_data2) = rebuilt_custom else {
            panic!("expected PlayerCustomPayloadEvent");
        };
        custom_data2.channel = "voicechat:updated".to_owned();
        custom_data2.data = vec![5, 6, 7];
        custom_evt.apply_typed_result(
            store.data_mut(),
            Event::PlayerCustomPayloadEvent(custom_data2),
            true,
        );
        let PluginEvent::PlayerCustomPayload { channel, data, .. } = &custom_evt else {
            panic!("expected PlayerCustomPayload");
        };
        assert_eq!(channel, "voicechat:updated");
        assert_eq!(*data, vec![5, 6, 7]);

        let dyn_custom = build_dynamic_event_val(&mut store, &custom_evt).expect("dyn custom");
        apply_dynamic_result(&mut custom_evt, dyn_custom, &mut store, false);
        assert!(store.data_mut().players.remove(0).is_none());

        let dyn_custom_mut = Val::Variant(
            "player-custom-payload-event".to_owned(),
            Some(Box::new(Val::Record(vec![
                (
                    "player".to_owned(),
                    push_player_val(&mut store, &test_player("Alice")).expect("player val"),
                ),
                (
                    "channel".to_owned(),
                    Val::String("mod:dyn_channel".to_owned()),
                ),
                ("data".to_owned(), u8_list_val(&[42, 43])),
            ]))),
        );
        apply_dynamic_result(&mut custom_evt, dyn_custom_mut, &mut store, true);
        let PluginEvent::PlayerCustomPayload { channel, data, .. } = &custom_evt else {
            panic!("expected PlayerCustomPayload");
        };
        assert_eq!(channel, "mod:dyn_channel");
        assert_eq!(*data, vec![42, 43]);
        assert!(store.data_mut().players.remove(0).is_none());

        // Malformed dynamic data should leave data unchanged and not leak resources.
        let dyn_custom_bad = Val::Variant(
            "player-custom-payload-event".to_owned(),
            Some(Box::new(Val::Record(vec![
                (
                    "player".to_owned(),
                    push_player_val(&mut store, &test_player("Alice")).expect("player val"),
                ),
                ("data".to_owned(), Val::List(vec![Val::Bool(false)])),
            ]))),
        );
        apply_dynamic_result(&mut custom_evt, dyn_custom_bad, &mut store, true);
        let PluginEvent::PlayerCustomPayload { data, .. } = &custom_evt else {
            panic!("expected PlayerCustomPayload");
        };
        assert_eq!(*data, vec![42, 43]);
        assert!(store.data_mut().players.remove(0).is_none());

        // PacketReceived roundtrip (typed + dynamic)
        let mut recv_evt = PluginEvent::PacketReceived {
            player: test_player("Alice"),
            packet: JavaServerboundPacket::Unknown,
            packet_id: 21,
            raw_payload: vec![10, 20],
            custom_payload: Some(("minecraft:brand".to_owned(), vec![1, 2])),
            cancelled: false,
        };
        assert_eq!(recv_evt.event_type(), EventType::PacketReceivedEvent);
        assert_eq!(recv_evt.wit_case_name(), "packet-received-event");
        assert!(!recv_evt.is_cancelled());

        let built_recv = recv_evt.build_typed(store.data_mut());
        let Event::PacketReceivedEvent(mut recv_data) = built_recv else {
            panic!("expected PacketReceivedEvent");
        };
        assert_eq!(recv_data.packet_id, 21);
        assert_eq!(recv_data.raw_payload, vec![10, 20]);
        assert!(!recv_data.cancelled);
        let ServerboundPacket::Java(JavaServerboundPacket::SCustomPayload(cp)) = &recv_data.packet
        else {
            panic!("expected java s-custom-payload");
        };
        assert_eq!(cp.channel, "minecraft:brand");
        assert_eq!(cp.data, vec![1, 2]);

        recv_data.cancelled = true;
        recv_data.packet_id = 22;
        recv_data.raw_payload = vec![99];
        recv_data.packet =
            ServerboundPacket::Java(JavaServerboundPacket::SCustomPayload(SCustomPayload {
                channel: "custom:in".to_owned(),
                data: vec![7, 8],
            }));
        recv_evt.apply_typed_result(
            store.data_mut(),
            Event::PacketReceivedEvent(recv_data),
            false,
        );
        assert!(!recv_evt.is_cancelled());
        let PluginEvent::PacketReceived {
            raw_payload,
            custom_payload,
            ..
        } = &recv_evt
        else {
            panic!("expected PacketReceived");
        };
        assert_eq!(*raw_payload, vec![10, 20]);
        let PluginEvent::PacketReceived { packet_id, .. } = &recv_evt else {
            unreachable!()
        };
        assert_eq!(*packet_id, 21);
        assert_eq!(
            custom_payload.as_ref(),
            Some(&("minecraft:brand".to_owned(), vec![1, 2]))
        );

        let rebuilt_recv = recv_evt.build_typed(store.data_mut());
        let Event::PacketReceivedEvent(mut recv_data2) = rebuilt_recv else {
            panic!("expected PacketReceivedEvent");
        };
        recv_data2.cancelled = true;
        recv_data2.packet_id = 23;
        recv_data2.raw_payload = vec![99];
        recv_data2.packet =
            ServerboundPacket::Java(JavaServerboundPacket::SCustomPayload(SCustomPayload {
                channel: "custom:in".to_owned(),
                data: vec![7, 8],
            }));
        recv_evt.apply_typed_result(
            store.data_mut(),
            Event::PacketReceivedEvent(recv_data2),
            true,
        );
        assert!(recv_evt.is_cancelled());
        let PluginEvent::PacketReceived {
            raw_payload,
            custom_payload,
            ..
        } = &recv_evt
        else {
            panic!("expected PacketReceived");
        };
        assert_eq!(*raw_payload, vec![99]);
        let PluginEvent::PacketReceived { packet_id, .. } = &recv_evt else {
            unreachable!()
        };
        assert_eq!(*packet_id, 23);
        assert_eq!(
            custom_payload.as_ref(),
            Some(&("custom:in".to_owned(), vec![7, 8]))
        );

        let built_recv3 = recv_evt.build_typed(store.data_mut());
        let Event::PacketReceivedEvent(mut recv_data3) = built_recv3 else {
            panic!("expected PacketReceivedEvent");
        };
        recv_data3.packet = ServerboundPacket::Unknown;
        recv_evt.apply_typed_result(
            store.data_mut(),
            Event::PacketReceivedEvent(recv_data3),
            true,
        );
        let PluginEvent::PacketReceived { custom_payload, .. } = &recv_evt else {
            panic!("expected PacketReceived");
        };
        assert!(
            custom_payload.is_some(),
            "unknown must preserve the typed packet"
        );

        let built_recv_unknown = recv_evt.build_typed(store.data_mut());
        let Event::PacketReceivedEvent(recv_unknown_data) = built_recv_unknown else {
            panic!("expected PacketReceivedEvent");
        };
        assert!(matches!(
            &recv_unknown_data.packet,
            ServerboundPacket::Java(JavaServerboundPacket::SCustomPayload(_))
        ));
        recv_evt.apply_typed_result(
            store.data_mut(),
            Event::PacketReceivedEvent(recv_unknown_data),
            false,
        );

        let dyn_recv_unknown =
            build_dynamic_event_val(&mut store, &recv_evt).expect("dyn recv unknown");
        let Val::Variant(case_name, Some(inner)) = &dyn_recv_unknown else {
            panic!("expected dynamic variant");
        };
        assert_eq!(case_name, "packet-received-event");
        let Val::Record(fields) = inner.as_ref() else {
            panic!("expected dynamic record");
        };
        assert_eq!(
            fields.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
            vec!["player", "packet", "packet-id", "raw-payload", "cancelled"]
        );
        assert!(matches!(
            find_field(fields, "packet"),
            Some(Val::Variant(name, Some(_))) if name == "java"
        ));
        apply_dynamic_result(&mut recv_evt, dyn_recv_unknown, &mut store, false);

        let dyn_recv_update = Val::Variant(
            "packet-received-event".to_owned(),
            Some(Box::new(Val::Record(vec![
                (
                    "player".to_owned(),
                    push_player_val(&mut store, &test_player("Alice")).expect("player val"),
                ),
                (
                    "packet".to_owned(),
                    Val::Variant(
                        "java".to_owned(),
                        Some(Box::new(Val::Variant(
                            "s-custom-payload".to_owned(),
                            Some(Box::new(Val::Record(vec![
                                ("channel".to_owned(), Val::String("dyn:in".to_owned())),
                                ("data".to_owned(), u8_list_val(&[1, 3, 5])),
                            ]))),
                        ))),
                    ),
                ),
                ("packet-id".to_owned(), Val::S32(24)),
                ("raw-payload".to_owned(), u8_list_val(&[44, 55])),
                ("cancelled".to_owned(), Val::Bool(false)),
            ]))),
        );
        apply_dynamic_result(&mut recv_evt, dyn_recv_update, &mut store, true);
        assert!(!recv_evt.is_cancelled());
        let PluginEvent::PacketReceived {
            raw_payload,
            custom_payload,
            ..
        } = &recv_evt
        else {
            panic!("expected PacketReceived");
        };
        assert_eq!(*raw_payload, vec![44, 55]);
        let PluginEvent::PacketReceived { packet_id, .. } = &recv_evt else {
            unreachable!()
        };
        assert_eq!(*packet_id, 24);
        assert_eq!(
            custom_payload.as_ref(),
            Some(&("dyn:in".to_owned(), vec![1, 3, 5]))
        );

        let dyn_recv_some = build_dynamic_event_val(&mut store, &recv_evt).expect("dyn recv some");
        let Val::Variant(_, Some(inner_some)) = &dyn_recv_some else {
            panic!("expected dynamic variant");
        };
        let Val::Record(fields_some) = inner_some.as_ref() else {
            panic!("expected dynamic record");
        };
        assert!(matches!(
            find_field(fields_some, "packet"),
            Some(Val::Variant(outer, Some(inner_pkt)))
                if outer == "java"
                    && matches!(
                        inner_pkt.as_ref(),
                        Val::Variant(case, Some(_)) if case == "s-custom-payload"
                    )
        ));
        apply_dynamic_result(&mut recv_evt, dyn_recv_some, &mut store, false);

        let dyn_recv_clear = Val::Variant(
            "packet-received-event".to_owned(),
            Some(Box::new(Val::Record(vec![(
                "packet".to_owned(),
                Val::Variant("unknown".to_owned(), None),
            )]))),
        );
        apply_dynamic_result(&mut recv_evt, dyn_recv_clear, &mut store, true);
        let PluginEvent::PacketReceived { custom_payload, .. } = &recv_evt else {
            panic!("expected PacketReceived");
        };
        assert!(
            custom_payload.is_some(),
            "unknown must preserve the typed packet"
        );

        // PacketSent roundtrip (typed + dynamic)
        let mut sent_evt = PluginEvent::PacketSent {
            player: test_player("Bob"),
            packet: JavaClientboundPacket::Unknown,
            packet_id: 25,
            raw_payload: vec![30, 40],
            custom_payload: Some(("voicechat:audio".to_owned(), vec![3, 4])),
            extra_packets: Vec::new(),
            cancelled: false,
        };
        assert_eq!(sent_evt.event_type(), EventType::PacketSentEvent);
        assert_eq!(sent_evt.wit_case_name(), "packet-sent-event");
        assert!(!sent_evt.is_cancelled());

        let built_sent = sent_evt.build_typed(store.data_mut());
        let Event::PacketSentEvent(mut sent_data) = built_sent else {
            panic!("expected PacketSentEvent");
        };
        assert_eq!(sent_data.packet_id, 25);
        assert_eq!(sent_data.raw_payload, vec![30, 40]);
        assert!(!sent_data.cancelled);
        let ClientboundPacket::Java(JavaClientboundPacket::CCustomPayload(cp)) = &sent_data.packet
        else {
            panic!("expected java c-custom-payload");
        };
        assert_eq!(cp.channel, "voicechat:audio");
        assert_eq!(cp.data, vec![3, 4]);

        sent_data.cancelled = true;
        sent_data.packet_id = 26;
        sent_data.raw_payload = vec![55, 66];
        sent_data.packet =
            ClientboundPacket::Java(JavaClientboundPacket::CCustomPayload(CCustomPayload {
                channel: "voicechat:out".to_owned(),
                data: vec![11, 12],
            }));
        sent_evt.apply_typed_result(store.data_mut(), Event::PacketSentEvent(sent_data), false);
        assert!(!sent_evt.is_cancelled());

        let rebuilt_sent = sent_evt.build_typed(store.data_mut());
        let Event::PacketSentEvent(mut sent_data2) = rebuilt_sent else {
            panic!("expected PacketSentEvent");
        };
        sent_data2.cancelled = true;
        sent_data2.packet_id = 27;
        sent_data2.raw_payload = vec![55, 66];
        sent_data2.packet =
            ClientboundPacket::Java(JavaClientboundPacket::CCustomPayload(CCustomPayload {
                channel: "voicechat:out".to_owned(),
                data: vec![11, 12],
            }));
        sent_evt.apply_typed_result(store.data_mut(), Event::PacketSentEvent(sent_data2), true);
        assert!(sent_evt.is_cancelled());
        let PluginEvent::PacketSent {
            raw_payload,
            custom_payload,
            ..
        } = &sent_evt
        else {
            panic!("expected PacketSent");
        };
        assert_eq!(*raw_payload, vec![55, 66]);
        let PluginEvent::PacketSent { packet_id, .. } = &sent_evt else {
            unreachable!()
        };
        assert_eq!(*packet_id, 27);
        assert_eq!(
            custom_payload.as_ref(),
            Some(&("voicechat:out".to_owned(), vec![11, 12]))
        );

        let built_sent3 = sent_evt.build_typed(store.data_mut());
        let Event::PacketSentEvent(mut sent_data3) = built_sent3 else {
            panic!("expected PacketSentEvent");
        };
        sent_data3.packet = ClientboundPacket::Unknown;
        sent_evt.apply_typed_result(store.data_mut(), Event::PacketSentEvent(sent_data3), true);
        let PluginEvent::PacketSent { custom_payload, .. } = &sent_evt else {
            panic!("expected PacketSent");
        };
        assert!(
            custom_payload.is_some(),
            "unknown must preserve the typed packet"
        );

        let built_sent_unknown = sent_evt.build_typed(store.data_mut());
        let Event::PacketSentEvent(sent_unknown_data) = built_sent_unknown else {
            panic!("expected PacketSentEvent");
        };
        assert!(matches!(
            &sent_unknown_data.packet,
            ClientboundPacket::Java(JavaClientboundPacket::CCustomPayload(_))
        ));
        sent_evt.apply_typed_result(
            store.data_mut(),
            Event::PacketSentEvent(sent_unknown_data),
            false,
        );

        let dyn_sent_update = Val::Variant(
            "packet-sent-event".to_owned(),
            Some(Box::new(Val::Record(vec![
                (
                    "player".to_owned(),
                    push_player_val(&mut store, &test_player("Bob")).expect("player val"),
                ),
                (
                    "packet".to_owned(),
                    Val::Variant(
                        "java".to_owned(),
                        Some(Box::new(Val::Variant(
                            "c-custom-payload".to_owned(),
                            Some(Box::new(Val::Record(vec![
                                ("channel".to_owned(), Val::String("dyn:out".to_owned())),
                                ("data".to_owned(), u8_list_val(&[8, 9])),
                            ]))),
                        ))),
                    ),
                ),
                ("packet-id".to_owned(), Val::S32(28)),
                ("raw-payload".to_owned(), u8_list_val(&[77, 88])),
                ("cancelled".to_owned(), Val::Bool(false)),
            ]))),
        );
        apply_dynamic_result(&mut sent_evt, dyn_sent_update, &mut store, true);
        assert!(!sent_evt.is_cancelled());
        let PluginEvent::PacketSent {
            raw_payload,
            custom_payload,
            ..
        } = &sent_evt
        else {
            panic!("expected PacketSent");
        };
        assert_eq!(*raw_payload, vec![77, 88]);
        let PluginEvent::PacketSent { packet_id, .. } = &sent_evt else {
            unreachable!()
        };
        assert_eq!(*packet_id, 28);
        assert_eq!(
            custom_payload.as_ref(),
            Some(&("dyn:out".to_owned(), vec![8, 9]))
        );

        let dyn_sent_some = build_dynamic_event_val(&mut store, &sent_evt).expect("dyn sent some");
        let Val::Variant(sent_case, Some(sent_inner)) = &dyn_sent_some else {
            panic!("expected dynamic variant");
        };
        assert_eq!(sent_case, "packet-sent-event");
        let Val::Record(sent_fields) = sent_inner.as_ref() else {
            panic!("expected dynamic record");
        };
        assert!(matches!(
            find_field(sent_fields, "packet"),
            Some(Val::Variant(outer, Some(inner_pkt)))
                if outer == "java"
                    && matches!(
                        inner_pkt.as_ref(),
                        Val::Variant(case, Some(_)) if case == "c-custom-payload"
                    )
        ));
        apply_dynamic_result(&mut sent_evt, dyn_sent_some, &mut store, false);

        let dyn_sent_clear = Val::Variant(
            "packet-sent-event".to_owned(),
            Some(Box::new(Val::Record(vec![(
                "packet".to_owned(),
                Val::Variant("unknown".to_owned(), None),
            )]))),
        );
        apply_dynamic_result(&mut sent_evt, dyn_sent_clear, &mut store, true);
        let PluginEvent::PacketSent { custom_payload, .. } = &sent_evt else {
            panic!("expected PacketSent");
        };
        assert!(
            custom_payload.is_some(),
            "unknown must preserve the typed packet"
        );

        let dyn_sent_unknown =
            build_dynamic_event_val(&mut store, &sent_evt).expect("dyn sent unknown");
        let Val::Variant(_, Some(sent_unknown_inner)) = &dyn_sent_unknown else {
            panic!("expected dynamic variant");
        };
        let Val::Record(sent_unknown_fields) = sent_unknown_inner.as_ref() else {
            panic!("expected dynamic record");
        };
        assert!(matches!(
            find_field(sent_unknown_fields, "packet"),
            Some(Val::Variant(name, Some(_))) if name == "java"
        ));
        apply_dynamic_result(&mut sent_evt, dyn_sent_unknown, &mut store, false);

        assert!(store.data_mut().players.remove(0).is_none());
        assert!(store.data_mut().players.remove(1).is_none());
    }

    #[test]
    fn reflected_packet_fallback_keeps_metadata_for_old_guest_cases_and_records() {
        use crate::plugin::bindings::generated::pumpkin::plugin::java_packets::SKeepAlive;
        use crate::plugin::java_packets::dynamic::test_support::{Types, parameter_type};

        let engine = wasmtime::Engine::default();
        for mismatch in [false, true] {
            let mut types = Types::default();
            let bytes = types.define("bytes", &[0x70, 0x7d]);
            let java = if mismatch {
                let payload = types.record("keep-alive", &[("renamed-id", 0x78)]);
                types.variant(
                    "java-packet",
                    &[("s-keep-alive", Some(payload)), ("unknown", None)],
                )
            } else {
                types.variant("java-packet", &[("unknown", None)])
            };
            let packet = types.variant("packet", &[("unknown", None), ("java", Some(java))]);
            let data = types.record(
                "packet-data",
                &[
                    ("cancelled", 0x7f),
                    ("raw-payload", bytes),
                    ("packet-id", 0x7a),
                    ("packet", packet),
                    ("player", 0x79),
                ],
            );
            let ty = types.variant("event", &[("packet-received-event", Some(data))]);
            types.function("inspect", &[("event", ty)], None);
            let component = types.component(&engine);
            let event = PluginEvent::PacketReceived {
                player: test_player("Alice"),
                packet: JavaServerboundPacket::SKeepAlive(SKeepAlive { keep_alive_id: 123 }),
                packet_id: 7,
                raw_payload: vec![1, 2, 3],
                custom_payload: None,
                cancelled: true,
            };
            let PluginEvent::PacketReceived { packet, .. } = &event else {
                unreachable!()
            };
            let value = Val::Variant(
                "packet-received-event".to_owned(),
                Some(Box::new(Val::Record(vec![
                    ("player".to_owned(), Val::U32(0)),
                    (
                        "packet".to_owned(),
                        Val::Variant(
                            "java".to_owned(),
                            Some(Box::new(dynamic::serverbound_to_val(packet))),
                        ),
                    ),
                    ("packet-id".to_owned(), Val::S32(7)),
                    ("raw-payload".to_owned(), u8_list_val(&[1, 2, 3])),
                    ("cancelled".to_owned(), Val::Bool(true)),
                ]))),
            );
            let reflected = reflect_dynamic_event_val(
                &event,
                &value,
                &parameter_type(&engine, &component, "inspect", 0),
            )
            .expect("fallback remains a complete event");
            let Val::Variant(_, Some(data)) = reflected else {
                panic!("event variant");
            };
            let Val::Record(fields) = &*data else {
                panic!("event record");
            };
            assert_eq!(
                fields
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
                ["cancelled", "raw-payload", "packet-id", "packet", "player"]
            );
            assert_eq!(
                find_field(fields, "packet"),
                Some(&Val::Variant(
                    "java".to_owned(),
                    Some(Box::new(Val::Variant("unknown".to_owned(), None))),
                )),
                "packet fallback with mismatched record: {mismatch}"
            );
            assert_eq!(find_field(fields, "packet-id"), Some(&Val::S32(7)));
            assert_eq!(
                find_field(fields, "raw-payload"),
                Some(&u8_list_val(&[1, 2, 3]))
            );
            assert_eq!(find_field(fields, "cancelled"), Some(&Val::Bool(true)));
        }
    }

    #[test]
    fn reflected_packet_fallback_requires_a_payloadless_unknown_case() {
        use crate::plugin::java_packets::dynamic::test_support::{Types, parameter_type};

        let engine = wasmtime::Engine::default();
        for malformed_unknown in [false, true] {
            let mut types = Types::default();
            let java = types.variant(
                "java-packet",
                &[if malformed_unknown {
                    ("unknown", Some(0x79))
                } else {
                    ("unrecognized", None)
                }],
            );
            let packet = types.variant("packet", &[("java", Some(java)), ("unknown", None)]);
            let no_fallback = types.variant("no-fallback", &[("java", Some(java))]);
            types.function(
                "inspect",
                &[("packet", packet), ("no-fallback", no_fallback)],
                None,
            );
            let component = types.component(&engine);
            assert_eq!(
                reflect_packet(&parameter_type(&engine, &component, "inspect", 0), |_| None),
                Some(Val::Variant("unknown".to_owned(), None)),
                "outer fallback with malformed inner unknown: {malformed_unknown}"
            );
            assert!(
                reflect_packet(&parameter_type(&engine, &component, "inspect", 1), |_| None)
                    .is_none(),
                "must reject schemas without a safe unknown fallback"
            );
        }
    }

    #[test]
    fn non_custom_packet_events_roundtrip_typed_and_dynamic() {
        use crate::plugin::bindings::generated::pumpkin::plugin::java_packets::{
            CKeepAlive, SKeepAlive,
        };

        let engine = wasmtime::Engine::default();
        let state = PluginState::new(
            "typed-packets".to_owned(),
            None,
            Default::default(),
            false,
            IpcRouter::default(),
            None,
        )
        .expect("plugin state");
        let mut store = Store::new(&engine, state);
        let mut event = PluginEvent::PacketReceived {
            player: test_player("Alice"),
            packet: JavaServerboundPacket::SKeepAlive(SKeepAlive { keep_alive_id: 1 }),
            packet_id: 7,
            raw_payload: vec![1],
            custom_payload: None,
            cancelled: false,
        };
        let Event::PacketReceivedEvent(mut data) = event.build_typed(store.data_mut()) else {
            panic!("received event");
        };
        assert!(matches!(
            data.packet,
            ServerboundPacket::Java(JavaServerboundPacket::SKeepAlive(_))
        ));
        data.packet = ServerboundPacket::Java(JavaServerboundPacket::SKeepAlive(SKeepAlive {
            keep_alive_id: 2,
        }));
        event.apply_typed_result(store.data_mut(), Event::PacketReceivedEvent(data), true);
        let value = Val::Variant(
            "packet-received-event".to_owned(),
            Some(Box::new(Val::Record(vec![(
                "packet".to_owned(),
                Val::Variant(
                    "java".to_owned(),
                    Some(Box::new(dynamic::serverbound_to_val(
                        &JavaServerboundPacket::SKeepAlive(SKeepAlive { keep_alive_id: 3 }),
                    ))),
                ),
            )]))),
        );
        apply_dynamic_result(&mut event, value, &mut store, true);
        let PluginEvent::PacketReceived {
            packet: JavaServerboundPacket::SKeepAlive(data),
            custom_payload,
            ..
        } = &event
        else {
            panic!("typed received packet retained");
        };
        assert_eq!(data.keep_alive_id, 3);
        assert!(custom_payload.is_none());
        let mut event = PluginEvent::PacketSent {
            player: test_player("Bob"),
            packet: JavaClientboundPacket::CKeepAlive(CKeepAlive { keep_alive_id: 4 }),
            packet_id: 8,
            raw_payload: vec![4],
            custom_payload: None,
            extra_packets: Vec::new(),
            cancelled: false,
        };
        let Event::PacketSentEvent(mut data) = event.build_typed(store.data_mut()) else {
            panic!("sent event");
        };
        assert!(matches!(
            data.packet,
            ClientboundPacket::Java(JavaClientboundPacket::CKeepAlive(_))
        ));
        data.packet = ClientboundPacket::Java(JavaClientboundPacket::CKeepAlive(CKeepAlive {
            keep_alive_id: 5,
        }));
        event.apply_typed_result(store.data_mut(), Event::PacketSentEvent(data), true);
        let value = Val::Variant(
            "packet-sent-event".to_owned(),
            Some(Box::new(Val::Record(vec![(
                "packet".to_owned(),
                Val::Variant(
                    "java".to_owned(),
                    Some(Box::new(dynamic::clientbound_to_val(
                        &JavaClientboundPacket::CKeepAlive(CKeepAlive { keep_alive_id: 6 }),
                    ))),
                ),
            )]))),
        );
        apply_dynamic_result(&mut event, value, &mut store, true);
        let PluginEvent::PacketSent {
            packet: JavaClientboundPacket::CKeepAlive(data),
            custom_payload,
            ..
        } = &event
        else {
            panic!("typed sent packet retained");
        };
        assert_eq!(data.keep_alive_id, 6);
        assert!(custom_payload.is_none());
        assert!(store.data_mut().players.remove(0).is_none());
    }
}
