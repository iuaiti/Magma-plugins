use std::path::Path;
use std::rc::Rc;

use calcite_brigadier::{Flags, Kind, ROOT, Suggestions, SyntaxError};
use calcite_data::game_rule_ids::SEND_COMMAND_FEEDBACK;
use calcite_data::packets::play::{clientbound, serverbound};
use calcite_items::ItemStack;
use calcite_nbt::Tag;
use calcite_protocol::custom_payload::Payload;
use calcite_protocol::play::{self, ItemAction, PlayerAction, Serverbound};
use calcite_protocol::{PacketWriter, Reader, plain_text, write_utf};

use super::chat::PlayerChatMessage;
use super::commands::{
    Builder, CommandError, CommandSource, Commands, Ctx, Message, Origin, PluginCommandBinding,
    PluginSuggestionBinding,
};
use super::play::{PendingPluginPlace, PlayListener, Relatives, Scores};
use super::plugin_gui::click_type_from_input;
use super::text::Text;
use super::{Game, Listener, SystemChat, send};
use crate::clock::Moment;
use crate::log;
use crate::messages::{Command, ConnectionId};
use crate::plugin::bindings::generated::pumpkin::plugin::event::EventType;
use crate::plugin::bridge::{
    CommandExecutionRequest, CommandSuggestionRequest, PlayerEquipSlot, PluginClient,
};
use crate::plugin::dynamic_event::{InteractActionKind, PluginEvent};
use crate::plugin::host_item_stack::item_registry_key;
use crate::plugin::state::{
    HostAction, OpSnapshot, PlayerSnapshot, SenderOrigin, SenderSnapshot, ServerSnapshot,
};
use crate::plugin::{
    PluginCommandError, PluginInfo, SuggestionRequest, extract_consumed_args,
    register_spec_in_commands,
};
use crate::world::blocks::Pos;
use crate::world::portal_kind::{END, NETHER};

const MAX_BRAND_CHARS: usize = 32_767;

impl Game {
    pub(crate) fn load_plugins(&mut self) {
        let mut client = match PluginClient::spawn() {
            Ok(client) => client,
            Err(err) => {
                log::error(&format!("Failed to initialize WASM plugin host: {err:#}"));
                return;
            }
        };
        let snapshot = self.plugin_snapshot();
        let plugins_dir = Path::new("plugins");
        let batches = if self.is_headless() && !plugins_dir.is_dir() {
            Vec::new()
        } else {
            client.load_dir(plugins_dir, &snapshot, self.tick_count, |query| {
                self.handle_plugin_query(query)
            })
        };
        let count = client.plugin_count();
        self.plugins = Some(client);
        self.sync_plugin_hooks();
        if count > 0 {
            log::info(&format!("Loaded {count} WASM plugin(s)"));
        }
        self.apply_plugin_action_batches(batches);
    }

    pub(crate) fn unload_plugins(&mut self) {
        let Some(client) = self.plugins.take() else {
            return;
        };
        self.sync_plugin_hooks();
        let snapshot = self.plugin_snapshot();
        let batches = client.shutdown(&snapshot, self.tick_count, |query| {
            self.handle_plugin_query(query)
        });
        self.apply_plugin_action_batches(batches);
    }

    fn sync_plugin_hooks(&mut self) {
        self.shared.plugin_block_break_hook = self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::BlockBreakEvent));
        self.shared.plugin_block_place_hook = self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::BlockPlaceEvent));
    }

    pub(super) fn dispatch_plugin_event(&mut self, event: &mut PluginEvent) -> bool {
        let Some(mut client) = self.plugins.take() else {
            return false;
        };
        if !client.has_event(event.event_type()) {
            self.plugins = Some(client);
            return false;
        }
        let snapshot = self.plugin_snapshot();
        let batches = client.dispatch_event(event, &snapshot, self.tick_count, |query| {
            self.handle_plugin_query(query)
        });
        self.plugins = Some(client);
        self.sync_plugin_hooks();
        self.apply_plugin_action_batches(batches);
        true
    }

    pub(super) fn on_plugin_tick_start(&mut self) {
        let Some(mut client) = self.plugins.take() else {
            return;
        };
        let has_tick_start = client.has_event(EventType::ServerTickStartEvent);
        let has_tasks = client.has_scheduled_tasks();
        let batches = if has_tick_start {
            let snapshot = self.plugin_snapshot();
            let tick = i32::try_from(self.tick_count).unwrap_or(i32::MAX);
            let mut event = PluginEvent::ServerTickStart { tick };
            client.dispatch_event(&mut event, &snapshot, self.tick_count, |query| {
                self.handle_plugin_query(query)
            })
        } else {
            Vec::new()
        };
        let due = if has_tasks {
            client.drain_due_tasks(self.tick_count)
        } else {
            Vec::new()
        };
        self.plugins = Some(client);
        self.sync_plugin_hooks();
        for (plugin_id, task_id) in due {
            self.submit_plugin_task(plugin_id, task_id);
        }
        self.apply_plugin_action_batches(batches);
    }

    pub(super) fn on_plugin_tick_end(&mut self, started: Moment) {
        let Some(mut client) = self.plugins.take() else {
            return;
        };
        if !client.has_event(EventType::ServerTickEndEvent) {
            self.plugins = Some(client);
            return;
        }
        let snapshot = self.plugin_snapshot();
        let tick = i32::try_from(self.tick_count).unwrap_or(i32::MAX);
        let duration_nanos = i64::try_from(started.elapsed().as_nanos()).unwrap_or(i64::MAX);
        let mut event = PluginEvent::ServerTickEnd {
            tick,
            duration_nanos,
        };
        let batches = client.dispatch_event(&mut event, &snapshot, self.tick_count, |query| {
            self.handle_plugin_query(query)
        });
        self.plugins = Some(client);
        self.sync_plugin_hooks();
        self.apply_plugin_action_batches(batches);
    }

    pub(super) fn on_plugin_player_join(
        &mut self,
        id: ConnectionId,
        join_message: Tag,
    ) -> Option<Tag> {
        if !self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::PlayerJoinEvent))
        {
            return Some(join_message);
        }
        let Some(player) = self
            .player(id)
            .map(|listener| self.player_snapshot_for(id, listener))
        else {
            return Some(join_message);
        };
        let mut event = PluginEvent::PlayerJoin {
            player,
            join_message,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::PlayerJoin {
                join_message,
                cancelled,
                ..
            } if !cancelled => Some(join_message),
            _ => None,
        }
    }

    pub(super) fn on_plugin_player_leave(
        &mut self,
        id: ConnectionId,
        player: &PlayListener,
        leave_message: Tag,
    ) -> Option<Tag> {
        if !self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::PlayerLeaveEvent))
        {
            return Some(leave_message);
        }
        let mut event = PluginEvent::PlayerLeave {
            player: self.player_snapshot_for(id, player),
            leave_message,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::PlayerLeave {
                leave_message,
                cancelled,
                ..
            } if !cancelled => Some(leave_message),
            _ => None,
        }
    }

    pub(super) fn on_plugin_player_chat(
        &mut self,
        id: ConnectionId,
        message: &PlayerChatMessage,
    ) -> Option<(String, Option<Vec<ConnectionId>>)> {
        if !self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::PlayerChatEvent))
        {
            return Some((message.content.clone(), None));
        }
        let Some(player) = self
            .player(id)
            .map(|listener| self.player_snapshot_for(id, listener))
        else {
            return Some((message.content.clone(), None));
        };
        let recipients: Vec<PlayerSnapshot> = self
            .in_game()
            .map(|(conn_id, listener)| self.player_snapshot_for(conn_id, listener))
            .collect();
        let signature = message.signature.as_ref().map(|bytes| bytes.to_vec());
        let mut event = PluginEvent::PlayerChat {
            player,
            message: message.content.clone(),
            recipients,
            signature,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::PlayerChat {
                message,
                recipients,
                cancelled,
                ..
            } if !cancelled => {
                let ids = recipients.into_iter().map(|entry| entry.conn_id).collect();
                Some((message, Some(ids)))
            }
            _ => None,
        }
    }

    pub(super) fn on_plugin_player_command_send(
        &mut self,
        id: ConnectionId,
        command: String,
    ) -> Option<String> {
        if !self.plugin_has_event(EventType::PlayerCommandSendEvent) {
            return Some(command);
        }
        let Some(player) = self
            .player(id)
            .map(|listener| self.player_snapshot_for(id, listener))
        else {
            return Some(command);
        };
        let mut event = PluginEvent::PlayerCommandSend {
            player,
            command,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::PlayerCommandSend {
                command, cancelled, ..
            } if !cancelled => Some(command),
            _ => None,
        }
    }

    pub(super) fn on_plugin_player_custom_payload(
        &mut self,
        id: ConnectionId,
        channel: String,
        data: Vec<u8>,
    ) -> Option<(String, Vec<u8>)> {
        if !self.plugin_has_event(EventType::PlayerCustomPayloadEvent) {
            return None;
        }
        let player = self
            .player(id)
            .map(|listener| self.player_snapshot_for(id, listener))?;
        let mut event = PluginEvent::PlayerCustomPayload {
            player,
            channel,
            data,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::PlayerCustomPayload { channel, data, .. } => Some((channel, data)),
            _ => None,
        }
    }

    pub(super) fn notify_plugin_entity_visibility(
        &mut self,
        viewer: ConnectionId,
        entity_id: i32,
        shown: bool,
    ) {
        if self.plugins.is_none() {
            self.plugin_state
                .pending_visibility_events
                .push((viewer, entity_id, shown));
            return;
        }
        let event_type = if shown {
            EventType::PlayerShowEntityEvent
        } else {
            EventType::PlayerHideEntityEvent
        };
        if !self.plugin_has_event(event_type) {
            return;
        }
        let Some(player) = self
            .player(viewer)
            .map(|listener| self.player_snapshot_for(viewer, listener))
        else {
            return;
        };
        let mut event = if shown {
            PluginEvent::PlayerShowEntity {
                player,
                entity_id,
                cancelled: false,
            }
        } else {
            PluginEvent::PlayerHideEntity {
                player,
                entity_id,
                cancelled: false,
            }
        };
        self.dispatch_plugin_event(&mut event);
    }

    fn drain_pending_visibility_events(&mut self) {
        if self.plugin_state.draining_visibility
            || self.plugins.is_none()
            || self.plugin_state.pending_visibility_events.is_empty()
        {
            return;
        }
        self.plugin_state.draining_visibility = true;
        let events = std::mem::take(&mut self.plugin_state.pending_visibility_events);
        for (viewer, entity_id, shown) in events {
            self.notify_plugin_entity_visibility(viewer, entity_id, shown);
        }
        self.plugin_state.draining_visibility = false;
    }

    pub(super) fn on_plugin_server_command(&mut self, command: String) -> Option<String> {
        if !self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::ServerCommandEvent))
        {
            return Some(command);
        }
        let mut event = PluginEvent::ServerCommand {
            command,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::ServerCommand {
                command, cancelled, ..
            } if !cancelled => Some(command),
            _ => None,
        }
    }

    pub(super) fn on_plugin_server_broadcast(&mut self, message: Tag) -> Option<Tag> {
        if !self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::ServerBroadcastEvent))
        {
            return Some(message);
        }
        let mut event = PluginEvent::ServerBroadcast {
            message,
            sender: Tag::String(String::new()),
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::ServerBroadcast {
                message, cancelled, ..
            } if !cancelled => Some(message),
            _ => None,
        }
    }

    pub(super) fn on_plugin_gamemode_change(
        &mut self,
        id: ConnectionId,
        previous_gamemode: u8,
        new_gamemode: u8,
    ) -> Option<u8> {
        if !self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::PlayerGamemodeChangeEvent))
        {
            return Some(new_gamemode);
        }
        let Some(player) = self
            .player(id)
            .map(|listener| self.player_snapshot_for(id, listener))
        else {
            return Some(new_gamemode);
        };
        let mut event = PluginEvent::PlayerGamemodeChange {
            player,
            previous_gamemode,
            new_gamemode,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::PlayerGamemodeChange {
                new_gamemode,
                cancelled,
                ..
            } if !cancelled => Some(new_gamemode),
            _ => None,
        }
    }

    pub(super) fn on_plugin_player_move(
        &mut self,
        id: ConnectionId,
        from: [f64; 3],
        to: [f64; 3],
        from_rot: [f32; 2],
    ) {
        if !self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::PlayerMoveEvent))
        {
            return;
        }
        let Some((player, to_rot)) = self
            .player(id)
            .map(|listener| (self.player_snapshot_for(id, listener), listener.rotation()))
        else {
            return;
        };
        let mut event = PluginEvent::PlayerMove {
            player,
            from_position: (from[0], from[1], from[2]),
            to_position: (to[0], to[1], to[2]),
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        if let PluginEvent::PlayerMove {
            to_position,
            cancelled,
            ..
        } = event
        {
            if cancelled {
                self.teleport_player_in_current_level(id, from, from_rot);
            } else if to_position != (to[0], to[1], to[2]) {
                self.teleport_player_in_current_level(
                    id,
                    [to_position.0, to_position.1, to_position.2],
                    to_rot,
                );
            }
        }
    }

    pub(super) fn on_plugin_player_teleport(
        &mut self,
        id: ConnectionId,
        from: [f64; 3],
        to: [f64; 3],
    ) -> Option<[f64; 3]> {
        if !self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::PlayerTeleportEvent))
        {
            return Some(to);
        }
        let Some(player) = self
            .player(id)
            .map(|listener| self.player_snapshot_for(id, listener))
        else {
            return Some(to);
        };
        let mut event = PluginEvent::PlayerTeleport {
            player,
            from_position: (from[0], from[1], from[2]),
            to_position: (to[0], to[1], to[2]),
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::PlayerTeleport {
                to_position,
                cancelled,
                ..
            } if !cancelled => Some([to_position.0, to_position.1, to_position.2]),
            _ => None,
        }
    }

    pub(super) fn finish_plugin_block_break(&mut self, id: ConnectionId, pos: Pos) {
        let Some((player, level_index)) = self.player(id).map(|listener| {
            (
                self.player_snapshot_for(id, listener),
                listener.level_index(),
            )
        }) else {
            return;
        };
        let Some(level) = self.shared.world.levels.get(level_index) else {
            return;
        };
        let block = level.block(pos).block().name().to_owned();
        let mut event = PluginEvent::BlockBreak {
            player: Some(player),
            block,
            block_pos: pos,
            exp: 0,
            should_drop: true,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        let PluginEvent::BlockBreak {
            exp,
            should_drop,
            cancelled,
            ..
        } = event
        else {
            return;
        };
        if cancelled {
            if let Some(peer) = self.peers.get_mut(&id)
                && let Listener::Play(player) = &mut peer.listener
            {
                player.resend_block_at(&peer.commands, &self.shared, pos);
            }
            return;
        }
        let mut others = Vec::new();
        let mut broken = false;
        let mut level_up = None;
        let mut sound_pos = None;
        if let Some(peer) = self.peers.get_mut(&id)
            && let Listener::Play(player) = &mut peer.listener
        {
            player.set_approved_plugin_break(pos, should_drop);
            let mut scores = Scores {
                board: &mut self.scoreboard,
                to_others: &mut others,
            };
            broken = player.destroy_block(pos, &peer.commands, &mut self.shared, &mut scores);
            player.clear_approved_plugin_break();
            if broken {
                if exp > 0 {
                    let points = i32::try_from(exp).unwrap_or(i32::MAX);
                    if let Some(vol) = player.give_experience_points(points) {
                        level_up = Some(vol);
                        sound_pos = Some((player.level_index(), player.position()));
                    }
                    player.force_sync_experience(&peer.commands);
                }
            } else {
                player.resend_block_at(&peer.commands, &self.shared, pos);
            }
        }
        if let (Some(volume), Some((level_idx, sound_at))) = (level_up, sound_pos) {
            self.play_sound(
                level_idx,
                &super::sounds::LEVEL_UP,
                sound_at,
                volume,
                super::sounds::LEVEL_UP_PITCH,
            );
        }
        if broken {
            self.broadcast_from(id, &others);
            self.flush_signals(id);
        }
    }

    pub(super) fn on_plugin_block_place(
        &mut self,
        id: ConnectionId,
        pending: PendingPluginPlace,
    ) -> bool {
        if !self
            .plugins
            .as_ref()
            .is_some_and(|client| client.has_event(EventType::BlockPlaceEvent))
        {
            return true;
        }
        let Some(player) = self
            .player(id)
            .map(|listener| self.player_snapshot_for(id, listener))
        else {
            return true;
        };
        let mut event = PluginEvent::BlockPlace {
            player,
            block_placed: pending.block_placed.to_owned(),
            block_placed_against: pending.block_placed_against.to_owned(),
            block_pos: pending.pos,
            can_build: true,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match event {
            PluginEvent::BlockPlace {
                can_build,
                cancelled,
                ..
            } => !cancelled && can_build,
            _ => false,
        }
    }

    fn teleport_player_in_current_level(
        &mut self,
        id: ConnectionId,
        pos: [f64; 3],
        rotation: [f32; 2],
    ) {
        let Some(peer) = self.peers.get_mut(&id) else {
            return;
        };
        let Listener::Play(player) = &mut peer.listener else {
            return;
        };
        let level = player.level_index();
        player.teleport(&self.shared, &peer.commands, pos, rotation, Relatives::NONE);
        let (entity, placed) = (player.entity_id(), player.position());
        self.entities[level].move_player(entity, placed);
        self.flush_signals(id);
    }

    pub(super) fn run_plugin_task(&mut self, plugin_id: usize, task_id: u32) {
        let Some(mut client) = self.plugins.take() else {
            return;
        };
        let snapshot = self.plugin_snapshot();
        let actions = client.run_task(plugin_id, task_id, &snapshot, self.tick_count, |query| {
            self.handle_plugin_query(query)
        });
        self.plugins = Some(client);
        self.sync_plugin_hooks();
        if self.apply_plugin_actions(plugin_id, actions) {
            self.broadcast_command_trees();
        }
        self.drain_pending_visibility_events();
    }

    pub(in crate::game) fn execute_plugin_command(
        &mut self,
        binding: &PluginCommandBinding,
        context: &Ctx,
    ) -> Result<i32, CommandError> {
        let permission_override = match context.source.origin {
            Origin::Player(conn_id) => self
                .plugin_state
                .permission_overrides
                .get(&(conn_id, binding.permission.clone()))
                .copied(),
            _ => None,
        };
        let Some(mut client) = self.plugins.take() else {
            return Err(SyntaxError::new(Message::plain(Tag::String(
                "Plugin host is unavailable".to_owned(),
            ))));
        };
        let allowed = permission_override.unwrap_or_else(|| {
            client.check_permission(
                binding.plugin_id,
                &binding.permission,
                context.source.permission,
            )
        });
        if !allowed {
            self.plugins = Some(client);
            return Err(SyntaxError::new(Message::plain(Tag::String(
                "You do not have permission to execute this command".to_owned(),
            ))));
        }

        let snapshot = self.plugin_snapshot();
        let sender = self.sender_snapshot(&context.source);
        let args = extract_consumed_args(&self.shared.commands, context, &snapshot.players);
        let req = CommandExecutionRequest {
            plugin_id: binding.plugin_id,
            command_id: binding.command_id,
            sender,
            args,
            snapshot,
            current_tick: self.tick_count,
        };
        let outcome = client.execute_command(req, |query| self.handle_plugin_query(query));
        self.plugins = Some(client);
        self.sync_plugin_hooks();

        let result = match self.finish_plugin_outcome(
            binding.plugin_id,
            outcome.recovery_actions,
            outcome.result,
        ) {
            Ok(result) => result,
            Err(trap) => {
                return Err(SyntaxError::new(Message::plain(Tag::String(trap))));
            }
        };

        match result {
            Ok(code) => Ok(code),
            Err(PluginCommandError::InvalidConsumption(msg)) => {
                Err(SyntaxError::new(Message::plain(Tag::String(
                    msg.unwrap_or_else(|| "Invalid command arguments".to_owned()),
                ))))
            }
            Err(PluginCommandError::InvalidRequirement) => Err(SyntaxError::new(Message::plain(
                Tag::String("Command requirements were not met".to_owned()),
            ))),
            Err(PluginCommandError::PermissionDenied) => Err(SyntaxError::new(Message::plain(
                Tag::String("Permission denied".to_owned()),
            ))),
            Err(PluginCommandError::CommandFailed(tag)) => {
                Err(SyntaxError::new(Message::plain(tag)))
            }
        }
    }

    pub(in crate::game) fn suggest_plugin_command(
        &mut self,
        binding: PluginSuggestionBinding,
        context: &Ctx,
        builder: Builder<'_>,
    ) -> Suggestions<Message> {
        let Some(mut client) = self.plugins.take() else {
            return Suggestions::empty();
        };
        let input = builder.input();
        let request = SuggestionRequest {
            input: input.to_owned(),
            cursor: u32::try_from(input.len()).unwrap_or(u32::MAX),
            start: u32::try_from(builder.start()).unwrap_or(u32::MAX),
            remaining: builder.remaining().to_owned(),
        };
        let snapshot = self.plugin_snapshot();
        let sender = self.sender_snapshot(&context.source);
        let req = CommandSuggestionRequest {
            plugin_id: binding.plugin_id,
            handler_id: binding.handler_id,
            sender,
            request,
            snapshot,
            current_tick: self.tick_count,
        };
        let outcome = client.suggest_command(req, |query| self.handle_plugin_query(query));
        self.plugins = Some(client);
        self.sync_plugin_hooks();

        let Ok(result) =
            self.finish_plugin_outcome(binding.plugin_id, outcome.recovery_actions, outcome.result)
        else {
            return Suggestions::empty();
        };

        let raw_start = usize::try_from(result.start)
            .unwrap_or(input.len())
            .min(input.len());
        let offset = if input.is_char_boundary(raw_start) {
            raw_start
        } else {
            builder.start().min(input.len())
        };
        let mut out = builder.create_offset(offset);
        for (value, tooltip) in result.values {
            if let Some(tag) = tooltip {
                out.suggest_with(&value, Message::plain(tag));
            } else {
                out.suggest(&value);
            }
        }
        out.build()
    }

    fn plugin_snapshot(&self) -> ServerSnapshot {
        let players = self
            .in_game()
            .map(|(conn_id, player)| self.player_snapshot_for(conn_id, player))
            .collect();
        let ops = self
            .shared
            .players
            .op_entries()
            .into_iter()
            .map(|entry| OpSnapshot {
                uuid: entry.user.id,
                name: entry.user.name,
                level: entry.level,
                bypasses_player_limit: entry.bypasses_player_limit,
            })
            .collect();
        let mspt = self.tick_times.average(self.tick_count) as f64 / 1_000_000.0;
        let nominal_tps = f64::from(self.shared.tick_rate.rate());
        let tps = if mspt > 0.0 {
            nominal_tps.min(1000.0 / mspt)
        } else {
            nominal_tps
        };
        let props = &self.shared.properties;
        ServerSnapshot {
            players,
            ops,
            mspt,
            tps,
            difficulty: self.shared.difficulty(),
            max_players: u32::try_from(props.max_players).unwrap_or(0),
            hardcore: self.shared.world.data.hardcore || props.hardcore,
            online_mode: props.online_mode,
            motd: props.motd.clone(),
            whitelist: props.white_list,
            view_distance: u8::try_from(props.view_distance).unwrap_or(u8::MAX),
            simulation_distance: u8::try_from(props.simulation_distance).unwrap_or(u8::MAX),
            default_gamemode: self.shared.settings.default_game_mode,
            allow_nether: self
                .shared
                .world
                .levels
                .iter()
                .any(|level| level.name == NETHER),
            allow_end: self
                .shared
                .world
                .levels
                .iter()
                .any(|level| level.name == END),
        }
    }

    fn sender_snapshot(&self, source: &CommandSource) -> SenderSnapshot {
        let origin = match source.origin {
            Origin::Console => SenderOrigin::Console,
            Origin::Rcon => SenderOrigin::Rcon,
            Origin::Player(id) => SenderOrigin::Player(id),
            Origin::CommandBlock => SenderOrigin::CommandBlock,
            Origin::Tracer | Origin::Null => SenderOrigin::Other,
        };
        let player = self.source_player(source).and_then(|conn_id| {
            let listener = self.player(conn_id)?;
            Some(self.player_snapshot_for(conn_id, listener))
        });
        let should_receive_feedback = match source.origin {
            Origin::Console | Origin::Tracer | Origin::Rcon => !source.silent,
            Origin::Player(_) | Origin::CommandBlock => {
                !source.silent && self.shared.world.rules.boolean(SEND_COMMAND_FEEDBACK)
            }
            Origin::Null => false,
        };
        SenderSnapshot {
            origin,
            name: self.source_text_name(source),
            player,
            permission_level: source.permission,
            position: Some((source.position[0], source.position[1], source.position[2])),
            should_receive_feedback,
            should_broadcast_console_to_ops: self.shared.properties.broadcast_console_to_ops,
            should_track_output: !source.silent,
        }
    }

    fn finish_plugin_outcome<T>(
        &mut self,
        plugin_id: usize,
        recovery_actions: Vec<(usize, Vec<HostAction>)>,
        result: Result<(T, Vec<HostAction>), String>,
    ) -> Result<T, String> {
        let mut commands_changed = false;
        for (recovered_id, actions) in recovery_actions {
            commands_changed |= self.apply_plugin_actions(recovered_id, actions);
        }
        let out = match result {
            Ok((value, actions)) => {
                commands_changed |= self.apply_plugin_actions(plugin_id, actions);
                Ok(value)
            }
            Err(trap) => Err(trap),
        };
        if commands_changed {
            self.broadcast_command_trees();
        }
        self.drain_pending_visibility_events();
        out
    }

    fn apply_plugin_action_batches(&mut self, batches: Vec<(usize, Vec<HostAction>)>) {
        let mut commands_changed = false;
        for (plugin_id, actions) in batches {
            commands_changed |= self.apply_plugin_actions(plugin_id, actions);
        }
        if commands_changed {
            self.broadcast_command_trees();
        }
        self.drain_pending_visibility_events();
    }

    fn apply_plugin_actions(&mut self, plugin_id: usize, actions: Vec<HostAction>) -> bool {
        let mut commands_changed = false;
        for action in actions {
            match action {
                HostAction::Broadcast(message) => {
                    self.broadcast_system_message(&message);
                }
                HostAction::SendToSender {
                    origin,
                    message,
                    is_error,
                } => {
                    let target = match origin {
                        SenderOrigin::Console => Origin::Console,
                        SenderOrigin::Rcon => Origin::Rcon,
                        SenderOrigin::Player(id) => Origin::Player(id),
                        SenderOrigin::CommandBlock => Origin::CommandBlock,
                        SenderOrigin::Other => Origin::Null,
                    };
                    if is_error && target == Origin::Console {
                        log::error(&plain_text(&message));
                    } else {
                        self.tell(target, &message);
                    }
                }
                HostAction::SendToPlayer {
                    conn_id,
                    message,
                    overlay,
                } => {
                    if self
                        .player(conn_id)
                        .is_some_and(|player| player.accepts_system_chat())
                    {
                        self.send_system_chat(conn_id, &SystemChat::new(&message, overlay));
                    }
                }
                HostAction::ExecuteCommand {
                    command,
                    sender_player,
                } => {
                    let source = match sender_player {
                        Some(conn_id) => {
                            let Some(player) = self.player(conn_id) else {
                                continue;
                            };
                            let permission = self.shared.players.op_level(player.profile.id);
                            CommandSource::player(conn_id, player, &self.shared, permission)
                        }
                        None => CommandSource::console(&self.shared.world),
                    };
                    self.perform_prefixed_command(Rc::new(source), &command);
                }
                HostAction::RegisterCommand { spec, permission } => {
                    register_spec_in_commands(
                        &mut self.shared.commands,
                        plugin_id,
                        &spec,
                        &permission,
                    );
                    commands_changed = true;
                }
                HostAction::RegisterEvent { .. }
                | HostAction::ScheduleTask { .. }
                | HostAction::CancelTask(_) => {}
            }
        }
        commands_changed
    }

    fn broadcast_command_trees(&self) {
        for (conn_id, player) in self.in_game() {
            if let Some(peer) = self.peers.get(&conn_id) {
                let level = self.shared.players.op_level(player.profile.id);
                player.send_permission_level(&peer.commands, level, &self.shared.commands);
            }
        }
    }
}

pub(in crate::game) fn register_builtin_commands(commands: &mut Commands) {
    let flags = Flags {
        level: 0,
        executable: true,
        fork: false,
        modifier: false,
    };
    for name in ["plugin", "plugins"] {
        commands.add_builtin_node(
            ROOT,
            Kind::Literal(name.to_owned()),
            flags,
            Some(list_plugins_command),
        );
    }
}

fn list_plugins_command(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let active = game
        .plugins
        .as_ref()
        .map_or_else(Vec::new, |client| client.active_plugins().to_vec());
    let count = i32::try_from(active.len()).unwrap_or(i32::MAX);
    game.send_success(
        &context.source,
        || format_active_plugins_message(&active),
        false,
    );
    Ok(count)
}

fn format_active_plugins_message(plugins: &[PluginInfo]) -> Tag {
    if plugins.is_empty() {
        return Text::literal("Active plugins (0): ")
            .append(Text::literal("none").color("gray").into_tag())
            .into_tag();
    }

    let mut message = Text::literal(&format!("Active plugins ({}): ", plugins.len()));
    let separator = Text::literal(", ").color("gray").into_tag();
    for (index, plugin) in plugins.iter().enumerate() {
        if index > 0 {
            message = message.append(separator.clone());
        }
        let label = format!("{} v{}", plugin.name, plugin.version);
        let mut details = vec![label.clone()];
        if !plugin.description.is_empty() {
            details.push(plugin.description.clone());
        }
        if !plugin.authors.is_empty() {
            details.push(format!("Authors: {}", plugin.authors.join(", ")));
        }
        let entry = Text::literal(&label)
            .color("green")
            .hover_text(Text::literal(&details.join("\n")).into_tag())
            .into_tag();
        message = message.append(entry);
    }
    message.into_tag()
}

impl Game {
    pub(super) fn intercept_plugin_play_packet(
        &mut self,
        id: ConnectionId,
        packet: &mut Serverbound,
    ) -> bool {
        let Some(peer) = self.peers.get(&id) else {
            return false;
        };
        if peer.closing.is_some() || !matches!(peer.listener, Listener::Play(_)) {
            return false;
        }
        if matches!(
            packet,
            Serverbound::MovePlayer(_) | Serverbound::MoveVehicle(_)
        ) && self.plugin_state.movement_locked_players.contains(&id)
        {
            if let Some(peer) = self.peers.get_mut(&id)
                && let Listener::Play(player) = &mut peer.listener
            {
                let (pos, rot) = (player.position(), player.rotation());
                player.teleport_to(&self.shared, &peer.commands, pos, rot);
            }
            return true;
        }
        if self.plugin_has_event(EventType::PacketReceivedEvent)
            && self.dispatch_plugin_packet_received(id, packet)
        {
            return true;
        }
        match packet {
            Serverbound::ContainerClick(click) => {
                if self.handle_plugin_gui_click(id, click) {
                    return true;
                }
                if !self.plugin_has_event(EventType::InventoryClickEvent) {
                    return false;
                }
                let (player, window_type, clicked_item) = {
                    let Some(listener) = self.player(id) else {
                        return false;
                    };
                    let wtype = listener.open_vanilla_screen_id();
                    let clicked = if click.container == 0 && wtype.is_none() {
                        vanilla_self_slot_item(listener, click.slot)
                    } else {
                        None
                    };
                    (self.player_snapshot_for(id, listener), wtype, clicked)
                };
                let mut event = PluginEvent::InventoryClick {
                    player,
                    window_type,
                    click_type: click_type_from_input(click.input, click.button),
                    slot: click.slot,
                    raw_slot: click.slot,
                    clicked_item,
                    cursor: None,
                    hotbar_button: i32::from(click.button),
                    cancelled: false,
                };
                self.dispatch_plugin_event(&mut event);
                if event.is_cancelled() {
                    self.resync_player_inventory(id);
                    return true;
                }
                false
            }
            Serverbound::ContainerClose(container_id) => {
                if self
                    .plugin_state
                    .active_plugin_guis
                    .get(&id)
                    .is_some_and(|active| active.container_id == *container_id)
                {
                    self.close_plugin_gui(id, false);
                    return true;
                }
                if !self.plugin_has_event(EventType::InventoryCloseEvent) {
                    return false;
                }
                if let Some(listener) = self.player(id)
                    && let Some(screen_id) = listener.open_vanilla_screen_id()
                {
                    let mut event = PluginEvent::InventoryClose {
                        player: self.player_snapshot_for(id, listener),
                        window_type: Some(screen_id),
                    };
                    self.dispatch_plugin_event(&mut event);
                }
                false
            }
            Serverbound::SetCarriedItem(slot) => {
                if !self.plugin_has_event(EventType::PlayerItemHeldEvent) {
                    return false;
                }
                let Some((player, prev_slot)) = self.player(id).map(|listener| {
                    (
                        self.player_snapshot_for(id, listener),
                        listener.selected_hotbar_slot(),
                    )
                }) else {
                    return false;
                };
                if !(0..9).contains(slot) || *slot as u8 == prev_slot {
                    return false;
                }
                let requested = *slot as u8;
                let mut event = PluginEvent::PlayerItemHeld {
                    player,
                    previous_slot: prev_slot,
                    new_slot: requested,
                    cancelled: false,
                };
                self.dispatch_plugin_event(&mut event);
                match event {
                    PluginEvent::PlayerItemHeld {
                        cancelled: true, ..
                    } => {
                        if let Some(peer) = self.peers.get(&id)
                            && let Listener::Play(listener) = &peer.listener
                        {
                            listener.send_held_slot_packet(&peer.commands);
                        }
                        true
                    }
                    PluginEvent::PlayerItemHeld {
                        new_slot,
                        cancelled: false,
                        ..
                    } if new_slot != requested && new_slot < 9 => {
                        let packets = if let Some(peer) = self.peers.get_mut(&id)
                            && let Listener::Play(listener) = &mut peer.listener
                        {
                            listener.set_selected_slot_live(&peer.commands, new_slot)
                        } else {
                            Vec::new()
                        };
                        self.broadcast_from(id, &packets);
                        true
                    }
                    _ => false,
                }
            }
            Serverbound::Action(req) => match req.action {
                ItemAction::DropItem | ItemAction::DropAllItems => {
                    if !self.plugin_has_event(EventType::PlayerDropItemEvent) {
                        return false;
                    }
                    let Some((player, held)) = self.player(id).and_then(|listener| {
                        let stack = listener.equip_slot(PlayerEquipSlot::MainHand)?;
                        (!stack.is_empty()).then(|| (self.player_snapshot_for(id, listener), stack))
                    }) else {
                        return false;
                    };
                    let drop_count = if req.action == ItemAction::DropAllItems {
                        held.count
                    } else {
                        1
                    };
                    let mut event = PluginEvent::PlayerDropItem {
                        player,
                        item_name: item_registry_key(held.item),
                        count: u8::try_from(drop_count.clamp(1, 255)).unwrap_or(1),
                        cancelled: false,
                    };
                    self.dispatch_plugin_event(&mut event);
                    if event.is_cancelled() {
                        self.resync_player_inventory(id);
                        return true;
                    }
                    false
                }
                ItemAction::SwapItemWithOffhand => {
                    if !self.plugin_has_event(EventType::PlayerSwapHandsEvent) {
                        return false;
                    }
                    let Some(player) = self
                        .player(id)
                        .map(|listener| self.player_snapshot_for(id, listener))
                    else {
                        return false;
                    };
                    let mut event = PluginEvent::PlayerSwapHands {
                        player,
                        cancelled: false,
                    };
                    self.dispatch_plugin_event(&mut event);
                    if event.is_cancelled() {
                        self.resync_player_inventory(id);
                        return true;
                    }
                    false
                }
                ItemAction::StartDestroyBlock => {
                    if !self.plugin_has_event(EventType::PlayerInteractEvent) {
                        return false;
                    }
                    let pos = play::unpack_block_position(req.position);
                    let Some((player, level)) = self.player(id).map(|listener| {
                        (
                            self.player_snapshot_for(id, listener),
                            listener.level_index(),
                        )
                    }) else {
                        return false;
                    };
                    let block = self
                        .shared
                        .world
                        .levels
                        .get(level)
                        .map(|lvl| lvl.block(pos).block().name().to_owned())
                        .unwrap_or_else(|| "minecraft:air".to_owned());
                    let mut event = PluginEvent::PlayerInteract {
                        player,
                        action: InteractActionKind::LeftClickBlock,
                        clicked_pos: Some(pos),
                        block,
                        cancelled: false,
                    };
                    self.dispatch_plugin_event(&mut event);
                    if event.is_cancelled() {
                        self.resend_block_to_player(id, pos);
                        return true;
                    }
                    false
                }
                _ => false,
            },
            Serverbound::Punch => {
                if !self.plugin_has_event(EventType::PlayerInteractEvent) {
                    return false;
                }
                let Some(player) = self
                    .player(id)
                    .map(|listener| self.player_snapshot_for(id, listener))
                else {
                    return false;
                };
                let mut event = PluginEvent::PlayerInteract {
                    player,
                    action: InteractActionKind::LeftClickAir,
                    clicked_pos: None,
                    block: "minecraft:air".to_owned(),
                    cancelled: false,
                };
                self.dispatch_plugin_event(&mut event);
                event.is_cancelled()
            }
            Serverbound::UseItemOn(req) => {
                if !self.plugin_has_event(EventType::PlayerInteractEvent) {
                    return false;
                }
                let pos = req.hit.pos;
                let Some((player, level)) = self.player(id).map(|listener| {
                    (
                        self.player_snapshot_for(id, listener),
                        listener.level_index(),
                    )
                }) else {
                    return false;
                };
                let block = self
                    .shared
                    .world
                    .levels
                    .get(level)
                    .map(|lvl| lvl.block(pos).block().name().to_owned())
                    .unwrap_or_else(|| "minecraft:air".to_owned());
                let mut event = PluginEvent::PlayerInteract {
                    player,
                    action: InteractActionKind::RightClickBlock,
                    clicked_pos: Some(pos),
                    block,
                    cancelled: false,
                };
                self.dispatch_plugin_event(&mut event);
                if event.is_cancelled() {
                    self.resend_block_to_player(id, pos);
                    self.resync_player_inventory(id);
                    return true;
                }
                false
            }
            Serverbound::UseItem(_) => {
                if !self.plugin_has_event(EventType::PlayerInteractEvent) {
                    return false;
                }
                let Some(player) = self
                    .player(id)
                    .map(|listener| self.player_snapshot_for(id, listener))
                else {
                    return false;
                };
                let mut event = PluginEvent::PlayerInteract {
                    player,
                    action: InteractActionKind::RightClickAir,
                    clicked_pos: None,
                    block: "minecraft:air".to_owned(),
                    cancelled: false,
                };
                self.dispatch_plugin_event(&mut event);
                event.is_cancelled()
            }
            Serverbound::PlayerInput { shift, .. } => {
                if !self.plugin_has_event(EventType::PlayerToggleSneakEvent) {
                    return false;
                }
                let Some((player, current)) = self.player(id).map(|listener| {
                    (
                        self.player_snapshot_for(id, listener),
                        listener.is_sneaking(),
                    )
                }) else {
                    return false;
                };
                if *shift == current {
                    return false;
                }
                let mut event = PluginEvent::PlayerToggleSneak {
                    player,
                    is_sneaking: *shift,
                    cancelled: false,
                };
                self.dispatch_plugin_event(&mut event);
                event.is_cancelled()
            }
            Serverbound::PlayerCommand(action, _) => {
                let next_sprint = match action {
                    PlayerAction::StartSprinting => true,
                    PlayerAction::StopSprinting => false,
                    _ => return false,
                };
                if !self.plugin_has_event(EventType::PlayerToggleSprintEvent) {
                    return false;
                }
                let Some((player, current)) = self.player(id).map(|listener| {
                    (
                        self.player_snapshot_for(id, listener),
                        listener.is_sprinting(),
                    )
                }) else {
                    return false;
                };
                if next_sprint == current {
                    return false;
                }
                let mut event = PluginEvent::PlayerToggleSprint {
                    player,
                    is_sprinting: next_sprint,
                    cancelled: false,
                };
                self.dispatch_plugin_event(&mut event);
                event.is_cancelled()
            }
            Serverbound::PlayerAbilities { flying } => {
                if !self.plugin_has_event(EventType::PlayerToggleFlightEvent) {
                    return false;
                }
                let Some((player, current)) = self
                    .player(id)
                    .map(|listener| (self.player_snapshot_for(id, listener), listener.is_flying()))
                else {
                    return false;
                };
                if *flying == current {
                    return false;
                }
                let mut event = PluginEvent::PlayerToggleFlight {
                    player,
                    is_flying: *flying,
                    cancelled: false,
                };
                self.dispatch_plugin_event(&mut event);
                if event.is_cancelled() {
                    if let Some(peer) = self.peers.get(&id)
                        && let Listener::Play(listener) = &peer.listener
                    {
                        send(&peer.commands, listener.abilities_packet());
                    }
                    return true;
                }
                false
            }
            Serverbound::ResourcePack {
                id: pack_id,
                action,
            } => {
                if !self.plugin_has_event(EventType::PlayerResourcePackStatusEvent) {
                    return false;
                }
                let Some(player) = self
                    .player(id)
                    .map(|listener| self.player_snapshot_for(id, listener))
                else {
                    return false;
                };
                let mut event = PluginEvent::PlayerResourcePackStatus {
                    player,
                    pack_id: format_uuid_dashed(*pack_id),
                    status: resource_pack_status_name(*action).to_owned(),
                    cancelled: false,
                };
                self.dispatch_plugin_event(&mut event);
                event.is_cancelled()
            }
            Serverbound::CustomPayload(payload) => {
                if !self.plugin_has_event(EventType::PlayerCustomPayloadEvent) {
                    return false;
                }
                let Some((orig_channel, orig_data)) = extract_custom_payload_wire(payload) else {
                    return false;
                };
                if let Some((new_channel, new_data)) =
                    self.on_plugin_player_custom_payload(id, orig_channel, orig_data)
                {
                    apply_custom_payload_wire(payload, new_channel, new_data);
                }
                false
            }
            _ => false,
        }
    }

    fn dispatch_plugin_packet_received(
        &mut self,
        id: ConnectionId,
        packet: &mut Serverbound,
    ) -> bool {
        let Some(player) = self
            .player(id)
            .map(|listener| self.player_snapshot_for(id, listener))
        else {
            return false;
        };
        let packet_id = serverbound_packet_id(packet);
        let custom_payload = match packet {
            Serverbound::CustomPayload(payload) => extract_custom_payload_wire(payload),
            _ => None,
        };
        let raw_payload = match &custom_payload {
            Some((channel, data)) => encode_custom_payload_body(channel, data),
            None => Vec::new(),
        };
        let orig_custom = custom_payload.clone();
        let mut event = PluginEvent::PacketReceived {
            player,
            packet_id,
            raw_payload,
            custom_payload,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        let PluginEvent::PacketReceived {
            custom_payload: updated_custom,
            cancelled,
            ..
        } = event
        else {
            return false;
        };
        if cancelled {
            return true;
        }
        if updated_custom != orig_custom
            && let (Some((new_channel, new_data)), Serverbound::CustomPayload(payload)) =
                (updated_custom, packet)
        {
            apply_custom_payload_wire(payload, new_channel, new_data);
        }
        false
    }

    pub(super) fn filter_plugin_outgoing_packets(&mut self, id: ConnectionId) {
        if !self.plugin_has_event(EventType::PacketSentEvent) {
            return;
        }
        let Some(commands) = self.peers.get(&id).map(|peer| peer.commands.clone()) else {
            return;
        };
        let Some(player) = self
            .player(id)
            .map(|listener| self.player_snapshot_for(id, listener))
        else {
            return;
        };
        let queued = commands.take();
        if queued.is_empty() {
            return;
        }
        let mut kept = Vec::with_capacity(queued.len());
        for cmd in queued {
            match cmd {
                Command::Send(bytes) => match self.filter_outgoing_packet_bytes(&player, &bytes) {
                    OutgoingPacketFilter::KeepUnchanged => kept.push(Command::Send(bytes)),
                    OutgoingPacketFilter::KeepModified(updated) => {
                        kept.push(Command::Send(updated))
                    }
                    OutgoingPacketFilter::Drop => {}
                },
                Command::SendOr(bytes, fallback) => {
                    match self.filter_outgoing_packet_bytes(&player, &bytes) {
                        OutgoingPacketFilter::KeepUnchanged => {
                            kept.push(Command::SendOr(bytes, fallback))
                        }
                        OutgoingPacketFilter::KeepModified(updated) => {
                            kept.push(Command::SendOr(updated, fallback))
                        }
                        OutgoingPacketFilter::Drop => {}
                    }
                }
                Command::SendShared(shared) => {
                    match self.filter_outgoing_packet_bytes(&player, shared.bytes()) {
                        OutgoingPacketFilter::KeepUnchanged => {
                            kept.push(Command::SendShared(shared))
                        }
                        OutgoingPacketFilter::KeepModified(updated) => {
                            kept.push(Command::Send(updated))
                        }
                        OutgoingPacketFilter::Drop => {}
                    }
                }
                other => kept.push(other),
            }
        }
        let secondary = commands.take();
        for cmd in kept {
            let _ = commands.send(cmd);
        }
        for cmd in secondary {
            let _ = commands.send(cmd);
        }
    }

    fn filter_outgoing_packet_bytes(
        &mut self,
        player: &PlayerSnapshot,
        bytes: &[u8],
    ) -> OutgoingPacketFilter {
        let mut reader = Reader::new(bytes);
        let Ok(packet_id) = reader.varint() else {
            return OutgoingPacketFilter::KeepUnchanged;
        };
        let orig_raw = reader.rest().to_vec();
        let orig_custom = if packet_id == clientbound::CUSTOM_PAYLOAD {
            decode_custom_payload_body(&orig_raw)
        } else {
            None
        };
        let mut event = PluginEvent::PacketSent {
            player: player.clone(),
            packet_id,
            raw_payload: orig_raw.clone(),
            custom_payload: orig_custom.clone(),
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        let PluginEvent::PacketSent {
            packet_id: out_id,
            raw_payload: out_raw,
            custom_payload: out_custom,
            cancelled,
            ..
        } = event
        else {
            return OutgoingPacketFilter::KeepUnchanged;
        };
        if cancelled {
            return OutgoingPacketFilter::Drop;
        }
        if out_custom != orig_custom
            && let Some((channel, data)) = out_custom
            && let Ok(rebuilt) = play::custom_payload(&channel, &data)
        {
            return OutgoingPacketFilter::KeepModified(rebuilt);
        }
        if out_raw != orig_raw || out_id != packet_id {
            let mut writer = PacketWriter::new(out_id);
            writer.bytes(&out_raw);
            return OutgoingPacketFilter::KeepModified(writer.finish());
        }
        OutgoingPacketFilter::KeepUnchanged
    }

    pub(super) fn check_plugin_vanilla_inventory_open(
        &mut self,
        id: ConnectionId,
        before_menu: Option<u8>,
    ) {
        if before_menu.is_some() || !self.plugin_has_event(EventType::InventoryOpenEvent) {
            return;
        }
        let Some(player_snapshot) = self.player(id).and_then(|listener| {
            listener.open_vanilla_screen_id()?;
            Some(self.player_snapshot_for(id, listener))
        }) else {
            return;
        };
        let mut event = PluginEvent::InventoryOpen {
            player: player_snapshot,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        if event.is_cancelled() {
            let (close_followups, close_others) = {
                let Some(peer) = self.peers.get_mut(&id) else {
                    return;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return;
                };
                player.close_vanilla_menu_for_plugin(
                    &peer.commands,
                    &mut self.shared,
                    &mut self.scoreboard,
                )
            };
            self.broadcast_from(id, &close_others);
            for followup in close_followups {
                if followup.is_server_task() {
                    self.submit_task(id, followup);
                } else {
                    self.follow_up(id, followup);
                }
            }
        }
    }

    fn plugin_has_event(&self, event_type: EventType) -> bool {
        self.plugins
            .as_ref()
            .is_some_and(|client| client.has_event(event_type))
    }

    fn resync_player_inventory(&mut self, id: ConnectionId) {
        if let Some(peer) = self.peers.get_mut(&id)
            && let Listener::Play(listener) = &mut peer.listener
        {
            listener.sync_all_inventory(&peer.commands, &self.shared);
        }
    }

    fn resend_block_to_player(&mut self, id: ConnectionId, pos: Pos) {
        if let Some(peer) = self.peers.get_mut(&id)
            && let Listener::Play(listener) = &mut peer.listener
        {
            listener.resend_block_at(&peer.commands, &self.shared, pos);
        }
    }
}

fn vanilla_self_slot_item(listener: &PlayListener, raw: i16) -> Option<ItemStack> {
    match raw {
        5 => listener.equip_slot(PlayerEquipSlot::Helmet),
        6 => listener.equip_slot(PlayerEquipSlot::Chestplate),
        7 => listener.equip_slot(PlayerEquipSlot::Leggings),
        8 => listener.equip_slot(PlayerEquipSlot::Boots),
        9..=35 => listener.inventory_slot(raw as usize),
        36..=44 => listener.inventory_slot((raw - 36) as usize),
        45 => listener.equip_slot(PlayerEquipSlot::OffHand),
        _ => None,
    }
}

fn format_uuid_dashed(id: u128) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        (id >> 96) as u32,
        ((id >> 80) & 0xffff) as u16,
        ((id >> 64) & 0xffff) as u16,
        ((id >> 48) & 0xffff) as u16,
        id & 0xffff_ffff_ffff
    )
}

fn resource_pack_status_name(action: i32) -> &'static str {
    match action {
        0 => "successfully_loaded",
        1 => "declined",
        2 => "failed_download",
        3 => "accepted",
        4 => "downloaded",
        5 => "invalid_url",
        6 => "failed_reload",
        7 => "discarded",
        _ => "unknown",
    }
}

enum OutgoingPacketFilter {
    KeepUnchanged,
    KeepModified(Vec<u8>),
    Drop,
}

fn extract_custom_payload_wire(payload: &Payload) -> Option<(String, Vec<u8>)> {
    match payload {
        Payload::Custom { channel, data } => Some((channel.clone(), data.clone())),
        Payload::Brand(brand) => {
            let mut data = Vec::new();
            if write_utf(&mut data, brand, MAX_BRAND_CHARS).is_err() {
                return None;
            }
            Some(("minecraft:brand".to_owned(), data))
        }
        Payload::ModList(_) => None,
    }
}

fn apply_custom_payload_wire(payload: &mut Payload, channel: String, data: Vec<u8>) {
    if channel == "minecraft:brand" {
        let mut reader = Reader::new(&data);
        if let Ok(brand) = reader.utf(MAX_BRAND_CHARS)
            && reader.remaining() == 0
        {
            *payload = Payload::Brand(brand);
            return;
        }
    }
    *payload = Payload::Custom { channel, data };
}

fn encode_custom_payload_body(channel: &str, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = write_utf(&mut out, channel, MAX_BRAND_CHARS);
    out.extend_from_slice(data);
    out
}

fn decode_custom_payload_body(body: &[u8]) -> Option<(String, Vec<u8>)> {
    let mut reader = Reader::new(body);
    let channel = reader.utf(MAX_BRAND_CHARS).ok()?;
    let data = reader.rest().to_vec();
    Some((channel, data))
}

fn serverbound_packet_id(packet: &Serverbound) -> i32 {
    match packet {
        Serverbound::AcceptTeleportation { .. } => serverbound::ACCEPT_TELEPORTATION,
        Serverbound::ChunkBatchReceived(_) => serverbound::CHUNK_BATCH_RECEIVED,
        Serverbound::MovePlayer(req) => match (req.position.is_some(), req.rotation.is_some()) {
            (true, false) => serverbound::MOVE_PLAYER_POS,
            (true, true) => serverbound::MOVE_PLAYER_POS_ROT,
            (false, true) => serverbound::MOVE_PLAYER_ROT,
            (false, false) => serverbound::MOVE_PLAYER_STATUS_ONLY,
        },
        Serverbound::MoveVehicle(_) => serverbound::MOVE_VEHICLE,
        Serverbound::PaddleBoat { .. } => serverbound::PADDLE_BOAT,
        Serverbound::SpectatorAction(_) => serverbound::SPECTATOR_ACTION,
        Serverbound::TeleportToEntity(_) => serverbound::TELEPORT_TO_ENTITY,
        Serverbound::ClientTickEnd => serverbound::CLIENT_TICK_END,
        Serverbound::PlayerLoaded => serverbound::PLAYER_LOADED,
        Serverbound::KeepAlive(_) => serverbound::KEEP_ALIVE,
        Serverbound::ClientInformation(_) => serverbound::CLIENT_INFORMATION,
        Serverbound::PlayerInput { .. } => serverbound::PLAYER_INPUT,
        Serverbound::PlayerCommand(..) => serverbound::PLAYER_COMMAND,
        Serverbound::SetCarriedItem(_) => serverbound::SET_CARRIED_ITEM,
        Serverbound::PlayerAbilities { .. } => serverbound::PLAYER_ABILITIES,
        Serverbound::Chat(_) => serverbound::CHAT,
        Serverbound::ChatAck(_) => serverbound::CHAT_ACK,
        Serverbound::ChatCommand(_) => serverbound::CHAT_COMMAND,
        Serverbound::ChatCommandSigned(_) => serverbound::CHAT_COMMAND_SIGNED,
        Serverbound::ChatSessionUpdate(_) => serverbound::CHAT_SESSION_UPDATE,
        Serverbound::CommandSuggestion { .. } | Serverbound::UnreadCommandSuggestion => {
            serverbound::COMMAND_SUGGESTION
        }
        Serverbound::Punch => serverbound::PUNCH,
        Serverbound::ClientCommand(_) => serverbound::CLIENT_COMMAND,
        Serverbound::ContainerClick(_) => serverbound::CONTAINER_CLICK,
        Serverbound::ContainerClose(_) => serverbound::CONTAINER_CLOSE,
        Serverbound::ContainerButtonClick { .. } => serverbound::CONTAINER_BUTTON_CLICK,
        Serverbound::RenameItem(_) => serverbound::RENAME_ITEM,
        Serverbound::SelectTrade(_) => serverbound::SELECT_TRADE,
        Serverbound::SetBeacon { .. } => serverbound::SET_BEACON,
        Serverbound::ContainerSlotStateChanged { .. } => serverbound::CONTAINER_SLOT_STATE_CHANGED,
        Serverbound::SetCreativeModeSlot { .. } => serverbound::SET_CREATIVE_MODE_SLOT,
        Serverbound::PlaceRecipe { .. } => serverbound::PLACE_RECIPE,
        Serverbound::Action(_) => serverbound::PLAYER_ACTION,
        Serverbound::UseItemOn(_) => serverbound::USE_ITEM_ON,
        Serverbound::UseItem(_) => serverbound::USE_ITEM,
        Serverbound::PickItemFromBlock { .. } => serverbound::PICK_ITEM_FROM_BLOCK,
        Serverbound::Attack(_) => serverbound::ATTACK,
        Serverbound::Interact(_) => serverbound::INTERACT,
        Serverbound::SignUpdate { .. } => serverbound::SIGN_UPDATE,
        Serverbound::BundleItemSelected { .. } => serverbound::BUNDLE_ITEM_SELECTED,
        Serverbound::SetCommandBlock(_) => serverbound::SET_COMMAND_BLOCK,
        Serverbound::SetCommandMinecart { .. } => serverbound::SET_COMMAND_MINECART,
        Serverbound::SetStructureBlock(_) => serverbound::SET_STRUCTURE_BLOCK,
        Serverbound::TestInstanceBlockAction(_) => serverbound::TEST_INSTANCE_BLOCK_ACTION,
        Serverbound::ChangeGameMode(_) => serverbound::CHANGE_GAME_MODE,
        Serverbound::ChangeDifficulty(_) => serverbound::CHANGE_DIFFICULTY,
        Serverbound::LockDifficulty(_) => serverbound::LOCK_DIFFICULTY,
        Serverbound::RecipeBookSettings { .. } => serverbound::RECIPE_BOOK_CHANGE_SETTINGS,
        Serverbound::RecipeSeen(_) => serverbound::RECIPE_BOOK_SEEN_RECIPE,
        Serverbound::SeenAdvancements(_) => serverbound::SEEN_ADVANCEMENTS,
        Serverbound::BlockEntityTagQuery { .. } => serverbound::BLOCK_ENTITY_TAG_QUERY,
        Serverbound::EntityTagQuery { .. } => serverbound::ENTITY_TAG_QUERY,
        Serverbound::SetGameRule(_) => serverbound::SET_GAME_RULE,
        Serverbound::EditBook { .. } => serverbound::EDIT_BOOK,
        Serverbound::PickItemFromEntity { .. } => serverbound::PICK_ITEM_FROM_ENTITY,
        Serverbound::ConfigurationAcknowledged => serverbound::CONFIGURATION_ACKNOWLEDGED,
        Serverbound::SetJigsawBlock(_) => serverbound::SET_JIGSAW_BLOCK,
        Serverbound::JigsawGenerate(_) => serverbound::JIGSAW_GENERATE,
        Serverbound::SetTestBlock { .. } => serverbound::SET_TEST_BLOCK,
        Serverbound::DebugSubscriptionRequest(_) => serverbound::DEBUG_SUBSCRIPTION_REQUEST,
        Serverbound::PingRequest(_) => serverbound::PING_REQUEST,
        Serverbound::CookieResponse => serverbound::COOKIE_RESPONSE,
        Serverbound::ResourcePack { .. } => serverbound::RESOURCE_PACK,
        Serverbound::CustomPayload(_) => serverbound::CUSTOM_PAYLOAD,
        Serverbound::Ignored => -1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_plugin(name: &str, version: &str, authors: &[&str], description: &str) -> PluginInfo {
        PluginInfo {
            name: name.to_owned(),
            version: version.to_owned(),
            authors: authors.iter().copied().map(str::to_owned).collect(),
            description: description.to_owned(),
        }
    }

    #[test]
    fn formats_empty_and_active_plugin_lists() {
        let empty = format_active_plugins_message(&[]);
        assert_eq!(plain_text(&empty), "Active plugins (0): none");

        let alpha = sample_plugin("alpha", "1.2.3", &["Alice"], "Alpha plugin");
        let beta = sample_plugin("beta", "0.1.0", &[], "");

        let single = format_active_plugins_message(std::slice::from_ref(&alpha));
        assert_eq!(plain_text(&single), "Active plugins (1): alpha v1.2.3");

        let multiple = format_active_plugins_message(&[alpha, beta]);
        let text = plain_text(&multiple);
        assert_eq!(text, "Active plugins (2): alpha v1.2.3, beta v0.1.0");
    }

    #[test]
    fn phase44_custom_payload_and_packet_id_helpers() {
        let mut brand_payload = Payload::Brand("vanilla".to_owned());
        let (ch, data) = extract_custom_payload_wire(&brand_payload).expect("extract brand");
        assert_eq!(ch, "minecraft:brand");
        let modified_data = {
            let mut out = Vec::new();
            write_utf(&mut out, "fabric", MAX_BRAND_CHARS).expect("encode brand");
            out
        };
        apply_custom_payload_wire(
            &mut brand_payload,
            "minecraft:brand".to_owned(),
            modified_data,
        );
        assert_eq!(brand_payload, Payload::Brand("fabric".to_owned()));
        assert_ne!(data, b"fabric");

        let body = encode_custom_payload_body("voicechat:secret", &[1, 2, 3, 4]);
        assert_eq!(
            decode_custom_payload_body(&body),
            Some(("voicechat:secret".to_owned(), vec![1, 2, 3, 4]))
        );

        let custom_pkt = Serverbound::CustomPayload(Payload::Custom {
            channel: "test:chan".to_owned(),
            data: vec![9],
        });
        assert_eq!(
            serverbound_packet_id(&custom_pkt),
            serverbound::CUSTOM_PAYLOAD
        );
        let ignored = Serverbound::Ignored;
        assert_eq!(serverbound_packet_id(&ignored), -1);
    }
}
