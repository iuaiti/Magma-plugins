#![forbid(unsafe_code)]
#![deny(clippy::all)]

use std::collections::HashMap;

use calcite_brigadier::arguments::StringKind;
use wasmtime::component::{Accessor, HasSelf, Linker, Resource};

use crate::game::commands::arguments::Parser;
use crate::plugin::bridge::{HostQuery, HostReply};
use crate::plugin::host_server::eval_permission;
use crate::plugin::state::{
    HostAction, PluginCommandArgValue, PluginCommandNodeKind, PluginCommandNodeSpec,
    PluginCommandSpec, PluginState, SenderOrigin, SenderSnapshot, WorldHandle,
};
use crate::plugin::v2::bindings::generated::pumpkin::plugin::{
    command::{
        self, Arg, ArgumentType, Command, CommandNode, CommandSender, CommandSenderType,
        ConsumedArgs, HostCommand, HostCommandNode, HostCommandSender, HostCommandSenderWithStore,
        HostConsumedArgs, Number, PermissionLevel, StringType,
    },
    common::{BlockPos, Locale},
    player::Player,
    text::TextComponent,
    world::World,
};
use crate::plugin::v2::host_core::{push_v2_text, take_v2_text};
use crate::plugin::v2::host_server::{game_mode_from_v2, push_v2_player};

pub(crate) fn register_command_v2(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    command::add_to_linker::<_, HasSelf<PluginState>>(linker, |state| state)
}

pub fn push_v2_sender(state: &mut PluginState, sender: SenderSnapshot) -> Resource<CommandSender> {
    Resource::new_own(state.senders.insert(sender))
}

pub fn push_v2_consumed_args(
    state: &mut PluginState,
    args: HashMap<String, PluginCommandArgValue>,
) -> Resource<ConsumedArgs> {
    Resource::new_own(state.consumed_args.insert(args))
}

pub fn permission_from_v2(level: PermissionLevel) -> u8 {
    match level {
        PermissionLevel::Zero => 0,
        PermissionLevel::One => 1,
        PermissionLevel::Two => 2,
        PermissionLevel::Three => 3,
        PermissionLevel::Four => 4,
    }
}

pub fn permission_to_v2(level: u8) -> PermissionLevel {
    match level {
        0 => PermissionLevel::Zero,
        1 => PermissionLevel::One,
        2 => PermissionLevel::Two,
        3 => PermissionLevel::Three,
        _ => PermissionLevel::Four,
    }
}

impl command::Host for PluginState {}

impl HostCommand for PluginState {
    fn new(
        &mut self,
        names: Vec<String>,
        _description: String,
    ) -> wasmtime::Result<Resource<Command>> {
        let spec = PluginCommandSpec {
            names,
            children: Vec::new(),
            execute_handler_id: None,
        };
        Ok(Resource::new_own(self.commands.insert(spec)))
    }

    fn then(
        &mut self,
        self_: Resource<Command>,
        node: Resource<CommandNode>,
    ) -> wasmtime::Result<()> {
        let child = self
            .command_nodes
            .remove(node.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-node handle"))?;
        let cmd = self
            .commands
            .get_mut(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command handle"))?;
        cmd.children.push(child);
        Ok(())
    }

    fn execute_with_handler_id(
        &mut self,
        self_: Resource<Command>,
        handler_id: u32,
    ) -> wasmtime::Result<()> {
        let cmd = self
            .commands
            .get_mut(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command handle"))?;
        cmd.execute_handler_id = Some(handler_id);
        Ok(())
    }

    fn drop(&mut self, rep: Resource<Command>) -> wasmtime::Result<()> {
        self.commands.remove(rep.rep());
        Ok(())
    }
}

impl HostCommandNode for PluginState {
    fn literal(&mut self, name: String) -> wasmtime::Result<Resource<CommandNode>> {
        let node = PluginCommandNodeSpec {
            kind: PluginCommandNodeKind::Literal(name),
            children: Vec::new(),
            execute_handler_id: None,
            suggest_handler_id: None,
        };
        Ok(Resource::new_own(self.command_nodes.insert(node)))
    }

    fn argument(
        &mut self,
        name: String,
        type_: ArgumentType,
    ) -> wasmtime::Result<Resource<CommandNode>> {
        let parser = wit_argument_to_parser_v2(&type_);
        let node = PluginCommandNodeSpec {
            kind: PluginCommandNodeKind::Argument { name, parser },
            children: Vec::new(),
            execute_handler_id: None,
            suggest_handler_id: None,
        };
        Ok(Resource::new_own(self.command_nodes.insert(node)))
    }

    fn then(
        &mut self,
        self_: Resource<CommandNode>,
        node: Resource<CommandNode>,
    ) -> wasmtime::Result<()> {
        let child = self
            .command_nodes
            .remove(node.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-node handle"))?;
        let parent = self
            .command_nodes
            .get_mut(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-node handle"))?;
        parent.children.push(child);
        Ok(())
    }

    fn execute_with_handler_id(
        &mut self,
        self_: Resource<CommandNode>,
        handler_id: u32,
    ) -> wasmtime::Result<()> {
        let node = self
            .command_nodes
            .get_mut(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-node handle"))?;
        node.execute_handler_id = Some(handler_id);
        Ok(())
    }

    fn suggest_with_handler_id(
        &mut self,
        self_: Resource<CommandNode>,
        handler_id: u32,
    ) -> wasmtime::Result<()> {
        let node = self
            .command_nodes
            .get_mut(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-node handle"))?;
        node.suggest_handler_id = Some(handler_id);
        Ok(())
    }

    fn require_with_handler_id(
        &mut self,
        _self_: Resource<CommandNode>,
        _handler_id: u32,
    ) -> wasmtime::Result<()> {
        Ok(())
    }

    fn drop(&mut self, rep: Resource<CommandNode>) -> wasmtime::Result<()> {
        self.command_nodes.remove(rep.rep());
        Ok(())
    }
}

fn push_sender_message_v2(
    state: &mut PluginState,
    sender_handle: Resource<CommandSender>,
    text: Resource<TextComponent>,
    is_error: bool,
) -> wasmtime::Result<()> {
    let origin = state
        .senders
        .get(sender_handle.rep())
        .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?
        .origin;
    let message = take_v2_text(state, text)?.to_nbt();
    state.actions.push(HostAction::SendToSender {
        origin,
        message,
        is_error,
    });
    Ok(())
}

impl HostCommandSender for PluginState {
    fn get_command_sender_type(
        &mut self,
        self_: Resource<CommandSender>,
    ) -> wasmtime::Result<CommandSenderType> {
        let sender = self
            .senders
            .get(self_.rep())
            .cloned()
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(match sender.origin {
            SenderOrigin::Console => CommandSenderType::Console,
            SenderOrigin::Rcon => CommandSenderType::Rcon,
            SenderOrigin::Player(_) => match sender.player {
                Some(player) => CommandSenderType::Player(push_v2_player(self, player)),
                None => CommandSenderType::Dummy,
            },
            SenderOrigin::CommandBlock | SenderOrigin::Other => CommandSenderType::Dummy,
        })
    }

    fn get_name(&mut self, self_: Resource<CommandSender>) -> wasmtime::Result<String> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(sender.name.clone())
    }

    fn send_message(
        &mut self,
        self_: Resource<CommandSender>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        push_sender_message_v2(self, self_, text, false)
    }

    fn send_system_message(
        &mut self,
        self_: Resource<CommandSender>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        push_sender_message_v2(self, self_, text, false)
    }

    fn send_error(
        &mut self,
        self_: Resource<CommandSender>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        push_sender_message_v2(self, self_, text, true)
    }

    fn set_success_count(
        &mut self,
        self_: Resource<CommandSender>,
        _count: i32,
    ) -> wasmtime::Result<()> {
        self.senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(())
    }

    fn is_player(&mut self, self_: Resource<CommandSender>) -> wasmtime::Result<bool> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(sender.player.is_some())
    }

    fn is_console(&mut self, self_: Resource<CommandSender>) -> wasmtime::Result<bool> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(sender.origin == SenderOrigin::Console)
    }

    fn as_player(
        &mut self,
        self_: Resource<CommandSender>,
    ) -> wasmtime::Result<Option<Resource<Player>>> {
        let player = self.senders.get(self_.rep()).and_then(|s| s.player.clone());
        Ok(player.map(|p| push_v2_player(self, p)))
    }

    fn permission_level(
        &mut self,
        self_: Resource<CommandSender>,
    ) -> wasmtime::Result<PermissionLevel> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(permission_to_v2(sender.permission_level))
    }

    fn has_permission_level(
        &mut self,
        self_: Resource<CommandSender>,
        level: PermissionLevel,
    ) -> wasmtime::Result<bool> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(sender.permission_level >= permission_from_v2(level))
    }

    fn position(
        &mut self,
        self_: Resource<CommandSender>,
    ) -> wasmtime::Result<Option<(f64, f64, f64)>> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(sender.position)
    }

    fn world(
        &mut self,
        self_: Resource<CommandSender>,
    ) -> wasmtime::Result<Option<Resource<World>>> {
        let sender = self
            .senders
            .get(self_.rep())
            .cloned()
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        let Some(player) = sender.player else {
            return Ok(None);
        };
        let Some(HostReply::PlayerState(Some(live))) =
            self.query_live(HostQuery::PlayerGetState(player.conn_id))
        else {
            return Ok(None);
        };
        let handle = WorldHandle {
            level_index: live.level_index,
            name: live.world_name,
        };
        Ok(Some(Resource::new_own(self.worlds.insert(handle))))
    }

    fn get_locale(&mut self, _self_: Resource<CommandSender>) -> wasmtime::Result<Locale> {
        Ok(Locale::EnUs)
    }

    fn should_receive_feedback(
        &mut self,
        self_: Resource<CommandSender>,
    ) -> wasmtime::Result<bool> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(sender.should_receive_feedback)
    }

    fn should_broadcast_console_to_ops(
        &mut self,
        self_: Resource<CommandSender>,
    ) -> wasmtime::Result<bool> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(sender.should_broadcast_console_to_ops)
    }

    fn should_track_output(&mut self, self_: Resource<CommandSender>) -> wasmtime::Result<bool> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(sender.should_track_output)
    }

    fn drop(&mut self, rep: Resource<CommandSender>) -> wasmtime::Result<()> {
        self.senders.remove(rep.rep());
        Ok(())
    }
}

impl<T> HostCommandSenderWithStore<T> for HasSelf<PluginState> {
    async fn has_permission(
        accessor: &Accessor<T, Self>,
        self_: Resource<CommandSender>,
        node: String,
    ) -> wasmtime::Result<bool> {
        accessor.with(|mut access| {
            let state = access.get();
            let sender = state
                .senders
                .get(self_.rep())
                .cloned()
                .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
            if let Some(player) = &sender.player
                && let Some(HostReply::OptBool(Some(granted))) =
                    state.query_live(HostQuery::PlayerGetPermissionOverride {
                        conn_id: player.conn_id,
                        node: node.clone(),
                    })
            {
                return Ok(granted);
            }
            Ok(eval_permission(
                &state.permissions,
                &node,
                sender.permission_level,
            ))
        })
    }
}

impl HostConsumedArgs for PluginState {
    fn get_value(&mut self, self_: Resource<ConsumedArgs>, key: String) -> wasmtime::Result<Arg> {
        let map = self
            .consumed_args
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale consumed-args handle"))?;
        let Some(value) = map
            .get(&key)
            .or_else(|| {
                map.iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(&key))
                    .map(|(_, v)| v)
            })
            .cloned()
        else {
            return Ok(Arg::Simple(String::new()));
        };

        Ok(match value {
            PluginCommandArgValue::String(s) => Arg::Simple(s),
            PluginCommandArgValue::Message(s) => Arg::Msg(s),
            PluginCommandArgValue::Bool(b) => Arg::Bool(b),
            PluginCommandArgValue::Int32(n) => Arg::Num(Ok(Number::Int32(n))),
            PluginCommandArgValue::Int64(n) => Arg::Num(Ok(Number::Int64(n))),
            PluginCommandArgValue::Float32(n) => Arg::Num(Ok(Number::Float32(n))),
            PluginCommandArgValue::Float64(n) => Arg::Num(Ok(Number::Float64(n))),
            PluginCommandArgValue::Players(list) => {
                let handles = list.into_iter().map(|p| push_v2_player(self, p)).collect();
                Arg::Players(handles)
            }
            PluginCommandArgValue::BlockPos { x, y, z } => Arg::BlockPos(BlockPos { x, y, z }),
            PluginCommandArgValue::Pos3d(x, y, z) => Arg::Pos3d((x, y, z)),
            PluginCommandArgValue::Pos2d(x, z) => Arg::Pos2d((x, z)),
            PluginCommandArgValue::GameMode(m) => Arg::Gamemode(game_mode_from_v2(m)),
            PluginCommandArgValue::Identifier(id) => Arg::ResourceLocation(id),
            PluginCommandArgValue::Text(tc) => Arg::TextComponent(push_v2_text(self, *tc)),
        })
    }

    fn drop(&mut self, rep: Resource<ConsumedArgs>) -> wasmtime::Result<()> {
        self.consumed_args.remove(rep.rep());
        Ok(())
    }
}

fn wit_argument_to_parser_v2(arg_type: &ArgumentType) -> Parser {
    use crate::game::commands::coordinates::CoordinateType;

    match arg_type {
        ArgumentType::Bool => Parser::Bool,
        ArgumentType::Float((min, max)) => Parser::Float {
            min: min.unwrap_or(-f32::MAX),
            max: max.unwrap_or(f32::MAX),
        },
        ArgumentType::Double((min, max)) => Parser::Double {
            min: min.unwrap_or(-f64::MAX),
            max: max.unwrap_or(f64::MAX),
        },
        ArgumentType::Integer((min, max)) => Parser::Integer {
            min: min.unwrap_or(i32::MIN),
            max: max.unwrap_or(i32::MAX),
        },
        ArgumentType::Long((min, max)) => Parser::Long {
            min: min.unwrap_or(i64::MIN),
            max: max.unwrap_or(i64::MAX),
        },
        ArgumentType::String(StringType::SingleWord) => Parser::String(StringKind::Word),
        ArgumentType::String(StringType::Quotable) => Parser::String(StringKind::Phrase),
        ArgumentType::String(StringType::Greedy) => Parser::String(StringKind::Greedy),
        ArgumentType::Entities => Parser::Entity {
            single: false,
            players_only: false,
        },
        ArgumentType::Entity => Parser::Entity {
            single: true,
            players_only: false,
        },
        ArgumentType::Players => Parser::Entity {
            single: false,
            players_only: true,
        },
        ArgumentType::GameProfile => Parser::GameProfile,
        ArgumentType::Message => Parser::Message,
        ArgumentType::Gamemode => Parser::GameMode,
        ArgumentType::Time(min) => Parser::Time {
            min: min.unwrap_or(0),
            max: i32::MAX,
        },
        ArgumentType::IntRange => Parser::IntRange,
        ArgumentType::FloatRange => Parser::FloatRange,
        ArgumentType::Dimension => Parser::Dimension,
        ArgumentType::ResourceLocation => Parser::Identifier,
        ArgumentType::Uuid => Parser::Uuid,
        ArgumentType::BlockPos => Parser::Coordinates(CoordinateType::BlockPos),
        ArgumentType::ColumnPos => Parser::Coordinates(CoordinateType::ColumnPos),
        ArgumentType::Position3d => Parser::Coordinates(CoordinateType::Vec3),
        ArgumentType::Position2d => Parser::Coordinates(CoordinateType::Vec2),
        ArgumentType::Rotation => Parser::Coordinates(CoordinateType::Rotation),
        ArgumentType::Color => Parser::TeamColor,
        ArgumentType::Component => Parser::Component,
        _ => Parser::String(StringKind::Word),
    }
}
