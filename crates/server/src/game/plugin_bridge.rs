use std::path::Path;
use std::rc::Rc;

use calcite_brigadier::{Flags, Kind, ROOT, Suggestions, SyntaxError};
use calcite_data::game_rule_ids::SEND_COMMAND_FEEDBACK;
use calcite_nbt::Tag;
use calcite_protocol::plain_text;

use super::commands::{
    Builder, CommandError, CommandSource, Commands, Ctx, Message, Origin, PluginCommandBinding,
    PluginSuggestionBinding,
};
use super::text::Text;
use super::{Game, SystemChat};
use crate::clock::Moment;
use crate::log;
use crate::plugin::state::{
    HostAction, OpSnapshot, PlayerSnapshot, SenderOrigin, SenderSnapshot, ServerSnapshot,
};
use crate::plugin::{
    PluginCommandError, PluginHost, PluginInfo, SuggestionRequest, extract_consumed_args,
    register_spec_in_commands,
};
use crate::world::portal_kind::{END, NETHER};

impl Game {
    pub(crate) fn load_plugins(&mut self) {
        let mut host = match PluginHost::new() {
            Ok(host) => host,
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
            host.load_dir(plugins_dir, &snapshot, self.tick_count)
        };
        let count = host.plugin_count();
        self.plugins = Some(host);
        if count > 0 {
            log::info(&format!("Loaded {count} WASM plugin(s)"));
        }
        self.apply_plugin_action_batches(batches);
    }

    pub(crate) fn unload_plugins(&mut self) {
        let Some(mut host) = self.plugins.take() else {
            return;
        };
        let snapshot = self.plugin_snapshot();
        let batches = host.unload_all(&snapshot, self.tick_count);
        self.apply_plugin_action_batches(batches);
    }

    pub(super) fn on_plugin_tick_start(&mut self) {
        let Some(mut host) = self.plugins.take() else {
            return;
        };
        let snapshot = self.plugin_snapshot();
        let tick = i32::try_from(self.tick_count).unwrap_or(i32::MAX);
        let batches = host.dispatch_tick_start(tick, &snapshot, self.tick_count);
        let due = host.drain_due_tasks(self.tick_count);
        self.plugins = Some(host);
        for (plugin_id, task_id) in due {
            self.submit_plugin_task(plugin_id, task_id);
        }
        self.apply_plugin_action_batches(batches);
    }

    pub(super) fn on_plugin_tick_end(&mut self, started: Moment) {
        let Some(mut host) = self.plugins.take() else {
            return;
        };
        let snapshot = self.plugin_snapshot();
        let tick = i32::try_from(self.tick_count).unwrap_or(i32::MAX);
        let duration_nanos = i64::try_from(started.elapsed().as_nanos()).unwrap_or(i64::MAX);
        let batches = host.dispatch_tick_end(tick, duration_nanos, &snapshot, self.tick_count);
        self.plugins = Some(host);
        self.apply_plugin_action_batches(batches);
    }

    pub(super) fn run_plugin_task(&mut self, plugin_id: usize, task_id: u32) {
        let Some(mut host) = self.plugins.take() else {
            return;
        };
        let snapshot = self.plugin_snapshot();
        let actions = host.run_task(plugin_id, task_id, &snapshot, self.tick_count);
        self.plugins = Some(host);
        if self.apply_plugin_actions(plugin_id, actions) {
            self.broadcast_command_trees();
        }
    }

    pub(in crate::game) fn execute_plugin_command(
        &mut self,
        binding: &PluginCommandBinding,
        context: &Ctx,
    ) -> Result<i32, CommandError> {
        let Some(mut host) = self.plugins.take() else {
            return Err(SyntaxError::new(Message::plain(Tag::String(
                "Plugin host is unavailable".to_owned(),
            ))));
        };
        if !host.check_permission(
            binding.plugin_id,
            &binding.permission,
            context.source.permission,
        ) {
            self.plugins = Some(host);
            return Err(SyntaxError::new(Message::plain(Tag::String(
                "You do not have permission to execute this command".to_owned(),
            ))));
        }

        let snapshot = self.plugin_snapshot();
        let sender = self.sender_snapshot(&context.source);
        let args = extract_consumed_args(context, &snapshot.players);
        let outcome = host.execute_command(
            binding.plugin_id,
            binding.command_id,
            sender,
            args,
            snapshot,
            self.tick_count,
        );
        self.plugins = Some(host);

        let (result, actions) = match outcome {
            Ok(pair) => pair,
            Err(trap) => {
                return Err(SyntaxError::new(Message::plain(Tag::String(trap))));
            }
        };
        if self.apply_plugin_actions(binding.plugin_id, actions) {
            self.broadcast_command_trees();
        }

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
        let Some(mut host) = self.plugins.take() else {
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
        let outcome = host.suggest_command(
            binding.plugin_id,
            binding.handler_id,
            sender,
            request,
            snapshot,
            self.tick_count,
        );
        self.plugins = Some(host);

        let (result, actions) = match outcome {
            Ok(pair) => pair,
            Err(_) => return Suggestions::empty(),
        };
        if self.apply_plugin_actions(binding.plugin_id, actions) {
            self.broadcast_command_trees();
        }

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
            .map(|(conn_id, player)| PlayerSnapshot {
                conn_id,
                uuid: player.profile.id,
                name: player.profile.name.clone(),
                op_level: self.shared.players.op_level(player.profile.id),
                display_name: player.display_name(&self.scoreboard),
            })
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
            tick_count: self.tick_count,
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
            let player = self.player(conn_id)?;
            Some(PlayerSnapshot {
                conn_id,
                uuid: player.profile.id,
                name: player.profile.name.clone(),
                op_level: self.shared.players.op_level(player.profile.id),
                display_name: player.display_name(&self.scoreboard),
            })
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
            success_count: None,
        }
    }

    fn apply_plugin_action_batches(&mut self, batches: Vec<(usize, Vec<HostAction>)>) {
        let mut commands_changed = false;
        for (plugin_id, actions) in batches {
            commands_changed |= self.apply_plugin_actions(plugin_id, actions);
        }
        if commands_changed {
            self.broadcast_command_trees();
        }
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
        .map_or_else(Vec::new, PluginHost::active_plugins);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_plugin(
        name: &str,
        version: &str,
        authors: &[&str],
        description: &str,
    ) -> PluginInfo {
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

        let single = format_active_plugins_message(&[alpha.clone()]);
        assert_eq!(plain_text(&single), "Active plugins (1): alpha v1.2.3");

        let multiple = format_active_plugins_message(&[alpha, beta]);
        let text = plain_text(&multiple);
        assert_eq!(text, "Active plugins (2): alpha v1.2.3, beta v0.1.0");
    }
}
