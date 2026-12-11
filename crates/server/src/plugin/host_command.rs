use std::collections::{HashMap, VecDeque};

use calcite_brigadier::arguments::StringKind;
use calcite_brigadier::{Flags, Kind, ROOT};
use calcite_data::{command_tree, registry};
use calcite_protocol::{Reader, write_utf, write_varint};
use wasmtime::component::Resource;

use crate::game::commands::arguments::{Parser, Profiles, Value};
use crate::game::commands::coordinates::CoordinateType;
use crate::game::commands::{Commands, Ctx, PluginCommandBinding, PluginSuggestionBinding};
use crate::plugin::bindings::generated::pumpkin::plugin::{
    command::{
        Arg, ArgumentType, Command, CommandNode, CommandSender, CommandSenderType, ConsumedArgs,
        Host, HostCommand, HostCommandNode, HostCommandSender, HostConsumedArgs, Number,
        PermissionLevel, StringType,
    },
    common::{BlockPos, Locale},
    player::Player,
    server::Server,
    text::TextComponent,
    world::World,
};
use crate::plugin::bridge::{HostQuery, HostReply};
use crate::plugin::host_server::{eval_permission, game_mode_from_u8};
use crate::plugin::host_text::PluginText;
use crate::plugin::state::{
    HostAction, PlayerSnapshot, PluginCommandArgValue, PluginCommandNodeKind,
    PluginCommandNodeSpec, PluginCommandSpec, PluginState, SenderOrigin, SenderSnapshot,
    WorldHandle,
};

const TYPE_MASK: u8 = 0x03;
const ROOT_KIND: u8 = 0;
const LITERAL_KIND: u8 = 1;
const ARGUMENT_KIND: u8 = 2;
const EXECUTABLE_FLAG: u8 = 0x04;
const REDIRECT_FLAG: u8 = 0x08;
const SUGGESTIONS_FLAG: u8 = 0x10;
const HAS_MIN: u8 = 0x01;
const HAS_MAX: u8 = 0x02;
const MAX_WIRE_NAME: usize = 32_767;
const ARGUMENT_TYPES_REGISTRY: &str = "minecraft:command_argument_type";
const SUGGESTION_TYPES_REGISTRY: &str = "minecraft:command_suggestion_type";
const LITERAL_SUGGESTIONS: &str = "minecraft:literal";
const ASK_SERVER: &str = "minecraft:ask_server";

impl PluginState {
    pub fn push_sender(&mut self, sender: SenderSnapshot) -> Resource<CommandSender> {
        Resource::new_own(self.senders.insert(sender))
    }

    pub fn push_consumed_args(
        &mut self,
        args: HashMap<String, PluginCommandArgValue>,
    ) -> Resource<ConsumedArgs> {
        Resource::new_own(self.consumed_args.insert(args))
    }
}

fn cmd_permission_from_u8(level: u8) -> PermissionLevel {
    match level {
        0 => PermissionLevel::Zero,
        1 => PermissionLevel::One,
        2 => PermissionLevel::Two,
        3 => PermissionLevel::Three,
        _ => PermissionLevel::Four,
    }
}

fn cmd_permission_to_u8(level: PermissionLevel) -> u8 {
    match level {
        PermissionLevel::Zero => 0,
        PermissionLevel::One => 1,
        PermissionLevel::Two => 2,
        PermissionLevel::Three => 3,
        PermissionLevel::Four => 4,
    }
}

impl Host for PluginState {}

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
        let parser = wit_argument_to_parser(&type_);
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
                Some(player) => CommandSenderType::Player(self.push_player(player)),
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
        self.push_sender_message(self_, text, false)
    }

    fn send_system_message(
        &mut self,
        self_: Resource<CommandSender>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        self.push_sender_message(self_, text, false)
    }

    fn send_error(
        &mut self,
        self_: Resource<CommandSender>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        self.push_sender_message(self_, text, true)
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
        Ok(player.map(|p| self.push_player(p)))
    }

    fn permission_level(
        &mut self,
        self_: Resource<CommandSender>,
    ) -> wasmtime::Result<PermissionLevel> {
        let sender = self
            .senders
            .get(self_.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        Ok(cmd_permission_from_u8(sender.permission_level))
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
        Ok(sender.permission_level >= cmd_permission_to_u8(level))
    }

    fn has_permission(
        &mut self,
        self_: Resource<CommandSender>,
        _server: Resource<Server>,
        node: String,
    ) -> wasmtime::Result<bool> {
        let sender = self
            .senders
            .get(self_.rep())
            .cloned()
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?;
        if let Some(player) = &sender.player
            && let Some(HostReply::OptBool(Some(granted))) =
                self.query_live(HostQuery::PlayerGetPermissionOverride {
                    conn_id: player.conn_id,
                    node: node.clone(),
                })
        {
            return Ok(granted);
        }
        Ok(eval_permission(
            &self.permissions,
            &node,
            sender.permission_level,
        ))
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
        Ok(Some(self.push_world(WorldHandle {
            level_index: live.level_index,
            name: live.world_name,
        })))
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

impl PluginState {
    fn push_sender_message(
        &mut self,
        sender_handle: Resource<CommandSender>,
        text: Resource<TextComponent>,
        is_error: bool,
    ) -> wasmtime::Result<()> {
        let origin = self
            .senders
            .get(sender_handle.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command-sender handle"))?
            .origin;
        let message = self.take_text(text)?.to_nbt();
        self.actions.push(HostAction::SendToSender {
            origin,
            message,
            is_error,
        });
        Ok(())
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
            // Pumpkin plugins pass omitted optional arguments as absent keys rather than
            // sentinel values; return an empty simple string so handlers fallback cleanly.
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
                let handles = list.into_iter().map(|p| self.push_player(p)).collect();
                Arg::Players(handles)
            }
            PluginCommandArgValue::BlockPos { x, y, z } => Arg::BlockPos(BlockPos { x, y, z }),
            PluginCommandArgValue::Pos3d(x, y, z) => Arg::Pos3d((x, y, z)),
            PluginCommandArgValue::Pos2d(x, z) => Arg::Pos2d((x, z)),
            PluginCommandArgValue::GameMode(m) => Arg::Gamemode(game_mode_from_u8(m)),
            PluginCommandArgValue::Identifier(id) => Arg::ResourceLocation(id),
            PluginCommandArgValue::Text(tc) => Arg::TextComponent(self.push_text(*tc)),
        })
    }

    fn drop(&mut self, rep: Resource<ConsumedArgs>) -> wasmtime::Result<()> {
        self.consumed_args.remove(rep.rep());
        Ok(())
    }
}

pub fn wit_argument_to_parser(arg_type: &ArgumentType) -> Parser {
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
        ArgumentType::BlockPos => {
            Parser::Coordinates(crate::game::commands::coordinates::CoordinateType::BlockPos)
        }
        ArgumentType::ColumnPos => {
            Parser::Coordinates(crate::game::commands::coordinates::CoordinateType::ColumnPos)
        }
        ArgumentType::Position3d => {
            Parser::Coordinates(crate::game::commands::coordinates::CoordinateType::Vec3)
        }
        ArgumentType::Position2d => {
            Parser::Coordinates(crate::game::commands::coordinates::CoordinateType::Vec2)
        }
        ArgumentType::Rotation => {
            Parser::Coordinates(crate::game::commands::coordinates::CoordinateType::Rotation)
        }
        ArgumentType::Color => Parser::TeamColor,
        ArgumentType::Component => Parser::Component,
        _ => Parser::String(StringKind::Word),
    }
}

fn coordinate_arg_type(commands: &Commands, context: &Ctx, name: &str) -> Option<CoordinateType> {
    for parsed_node in &*context.nodes {
        let node = commands.tree.node(parsed_node.node);
        if node.name() != name {
            continue;
        }
        let Kind::Argument { parser, .. } = &node.kind else {
            continue;
        };
        if let Parser::Coordinates(kind) = parser {
            return Some(*kind);
        }
    }
    None
}

pub fn extract_consumed_args(
    commands: &Commands,
    context: &Ctx,
    snapshot_players: &[PlayerSnapshot],
) -> HashMap<String, PluginCommandArgValue> {
    let mut map = HashMap::new();
    for (name, parsed) in context.arguments.iter() {
        let converted = match &parsed.value {
            Value::Bool(v) => PluginCommandArgValue::Bool(*v),
            Value::Integer(v) => PluginCommandArgValue::Int32(*v),
            Value::Long(v) => PluginCommandArgValue::Int64(*v),
            Value::Float(v) => PluginCommandArgValue::Float32(*v),
            Value::Double(v) => PluginCommandArgValue::Float64(*v),
            Value::String(s) => PluginCommandArgValue::String(s.clone()),
            Value::Message(msg) => PluginCommandArgValue::Message(msg.text.clone()),
            Value::Identifier(id) => PluginCommandArgValue::Identifier(id.clone()),
            Value::GameMode(gm) => PluginCommandArgValue::GameMode(*gm),
            Value::Coordinates(coords) => match coordinate_arg_type(commands, context, name) {
                Some(CoordinateType::BlockPos) => {
                    let [x, y, z] = coords.block_pos(&context.source);
                    PluginCommandArgValue::BlockPos { x, y, z }
                }
                Some(CoordinateType::Vec2 | CoordinateType::ColumnPos) => {
                    let [x, _, z] = coords.position(&context.source);
                    PluginCommandArgValue::Pos2d(x, z)
                }
                _ => {
                    let [x, y, z] = coords.position(&context.source);
                    PluginCommandArgValue::Pos3d(x, y, z)
                }
            },
            Value::Profiles(Profiles::Name(player_name)) => {
                let matched = snapshot_players
                    .iter()
                    .filter(|p| p.name.eq_ignore_case(player_name))
                    .cloned()
                    .collect();
                PluginCommandArgValue::Players(matched)
            }
            Value::Component(comp) => {
                let text = comp.collapsed().map_or_else(
                    || {
                        let encoded = crate::game::component::encode(comp.as_ref());
                        calcite_protocol::plain_text(&encoded)
                    },
                    str::to_owned,
                );
                PluginCommandArgValue::Text(Box::new(PluginText::plain(text)))
            }
            other => {
                let raw = parsed.range.get(&context.input);
                let _ = other;
                PluginCommandArgValue::String(raw.to_owned())
            }
        };
        map.insert(name.to_string(), converted);
    }
    map
}

trait EqIgnoreCase {
    fn eq_ignore_case(&self, other: &str) -> bool;
}

impl EqIgnoreCase for str {
    fn eq_ignore_case(&self, other: &str) -> bool {
        self.eq_ignore_ascii_case(other)
    }
}

pub fn register_spec_in_commands(
    commands: &mut Commands,
    plugin_id: usize,
    spec: &PluginCommandSpec,
    permission: &str,
) {
    for name in &spec.names {
        let trimmed = name.trim_start_matches('/');
        if trimmed.is_empty() {
            continue;
        }
        let executor = spec
            .execute_handler_id
            .map(|command_id| PluginCommandBinding {
                plugin_id,
                command_id,
                permission: permission.to_owned(),
            });
        let flags = Flags {
            level: 0,
            executable: executor.is_some(),
            fork: false,
            modifier: false,
        };
        let root_node = commands.add_plugin_node(
            ROOT,
            Kind::Literal(trimmed.to_owned()),
            flags,
            executor,
            None,
        );
        for child in &spec.children {
            add_child_node(commands, root_node, plugin_id, permission, child);
        }
    }
}

fn add_child_node(
    commands: &mut Commands,
    parent: usize,
    plugin_id: usize,
    permission: &str,
    spec: &PluginCommandNodeSpec,
) {
    let kind = match &spec.kind {
        PluginCommandNodeKind::Literal(name) => Kind::Literal(name.clone()),
        PluginCommandNodeKind::Argument { name, parser, .. } => Kind::Argument {
            name: name.as_str().into(),
            parser: parser.clone(),
        },
    };
    let executor = spec
        .execute_handler_id
        .map(|command_id| PluginCommandBinding {
            plugin_id,
            command_id,
            permission: permission.to_owned(),
        });
    let suggester = spec
        .suggest_handler_id
        .map(|handler_id| PluginSuggestionBinding {
            plugin_id,
            handler_id,
        });
    let flags = Flags {
        level: 0,
        executable: executor.is_some(),
        fork: false,
        modifier: false,
    };
    let id = commands.add_plugin_node(parent, kind, flags, executor, suggester);
    for child in &spec.children {
        add_child_node(commands, id, plugin_id, permission, child);
    }
}

struct VanillaWireNode {
    start: usize,
    end: usize,
    flags: u8,
    children: Vec<i32>,
    tail_start: usize,
}

/// Encodes the clientbound command tree packet for `level` + `features`,
/// splicing any runtime-registered plugin command subtrees into the root node
/// while preserving vanilla node bytes verbatim.
pub fn encode_command_tree_with_plugins(
    commands: &Commands,
    level: u8,
    features: &[&str],
) -> Vec<u8> {
    let base = command_tree(level, features);
    if commands.plugin_roots().is_empty() {
        return base.to_vec();
    }
    let Some((vanilla_nodes, root_index)) = parse_vanilla_command_tree(base) else {
        return base.to_vec();
    };

    let mut plugin_nodes: Vec<usize> = Vec::new();
    let mut wire_ids: HashMap<usize, i32> = HashMap::new();
    let mut top_wire_ids: Vec<i32> = Vec::new();
    let mut queue = VecDeque::new();

    for &root_child in commands.plugin_roots() {
        let node = commands.tree.node(root_child);
        if node.flags.level <= level && !wire_ids.contains_key(&root_child) {
            let wire_id = (vanilla_nodes.len() + plugin_nodes.len()) as i32;
            wire_ids.insert(root_child, wire_id);
            top_wire_ids.push(wire_id);
            plugin_nodes.push(root_child);
            queue.push_back(root_child);
        }
    }

    if plugin_nodes.is_empty() {
        return base.to_vec();
    }

    while let Some(node_id) = queue.pop_front() {
        for &child in commands.tree.node(node_id).children() {
            let child_node = commands.tree.node(child);
            if child_node.flags.level <= level && !wire_ids.contains_key(&child) {
                let wire_id = (vanilla_nodes.len() + plugin_nodes.len()) as i32;
                wire_ids.insert(child, wire_id);
                plugin_nodes.push(child);
                queue.push_back(child);
            }
        }
    }

    let mut out = Vec::with_capacity(base.len() + plugin_nodes.len() * 24);
    write_varint(&mut out, (vanilla_nodes.len() + plugin_nodes.len()) as i32);

    for (idx, node) in vanilla_nodes.iter().enumerate() {
        if idx == root_index {
            out.push(node.flags);
            write_varint(&mut out, (node.children.len() + top_wire_ids.len()) as i32);
            for &child in &node.children {
                write_varint(&mut out, child);
            }
            for &child in &top_wire_ids {
                write_varint(&mut out, child);
            }
            out.extend_from_slice(&base[node.tail_start..node.end]);
        } else {
            out.extend_from_slice(&base[node.start..node.end]);
        }
    }

    for &node_id in &plugin_nodes {
        write_plugin_wire_node(commands, node_id, &wire_ids, &mut out);
    }
    write_varint(&mut out, root_index as i32);
    out
}

fn write_plugin_wire_node(
    commands: &Commands,
    node_id: usize,
    wire_ids: &HashMap<usize, i32>,
    out: &mut Vec<u8>,
) {
    let node = commands.tree.node(node_id);
    let ask_server_id = registry(SUGGESTION_TYPES_REGISTRY)
        .and_then(|reg| reg.id_of(ASK_SERVER))
        .map(|id| id as i32);
    let has_suggestions = matches!(&node.kind, Kind::Argument { .. })
        && commands.plugin_suggester(node_id).is_some()
        && ask_server_id.is_some();
    let mut flags = match &node.kind {
        Kind::Root => ROOT_KIND,
        Kind::Literal(_) => LITERAL_KIND,
        Kind::Argument { .. } => ARGUMENT_KIND,
    };
    if node.flags.executable {
        flags |= EXECUTABLE_FLAG;
    }
    if has_suggestions {
        flags |= SUGGESTIONS_FLAG;
    }
    out.push(flags);

    let visible_children: Vec<i32> = node
        .children()
        .iter()
        .filter_map(|child| wire_ids.get(child).copied())
        .collect();
    write_varint(out, visible_children.len() as i32);
    for child in visible_children {
        write_varint(out, child);
    }

    match &node.kind {
        Kind::Root => {}
        Kind::Literal(name) => {
            let _ = write_utf(out, name, MAX_WIRE_NAME);
        }
        Kind::Argument { name, parser } => {
            let _ = write_utf(out, name, MAX_WIRE_NAME);
            write_parser_wire(parser, out);
            if has_suggestions && let Some(id) = ask_server_id {
                write_varint(out, id);
            }
        }
    }
}

fn write_i32_bounds(out: &mut Vec<u8>, min: i32, max: i32) {
    let mut flags = 0u8;
    if min != i32::MIN {
        flags |= HAS_MIN;
    }
    if max != i32::MAX {
        flags |= HAS_MAX;
    }
    out.push(flags);
    if flags & HAS_MIN != 0 {
        out.extend_from_slice(&min.to_be_bytes());
    }
    if flags & HAS_MAX != 0 {
        out.extend_from_slice(&max.to_be_bytes());
    }
}

fn write_parser_wire(parser: &Parser, out: &mut Vec<u8>) {
    let arg_registry = registry(ARGUMENT_TYPES_REGISTRY);
    let parser_id = |name: &str| arg_registry.and_then(|reg| reg.id_of(name)).unwrap_or(0) as i32;
    match parser {
        Parser::Bool => write_varint(out, parser_id("minecraft:bool")),
        Parser::Integer { min, max } => {
            write_varint(out, parser_id("minecraft:integer"));
            write_i32_bounds(out, *min, *max);
        }
        Parser::Long { min, max } => {
            write_varint(out, parser_id("minecraft:long"));
            let mut flags = 0u8;
            if *min != i64::MIN {
                flags |= HAS_MIN;
            }
            if *max != i64::MAX {
                flags |= HAS_MAX;
            }
            out.push(flags);
            if flags & HAS_MIN != 0 {
                out.extend_from_slice(&min.to_be_bytes());
            }
            if flags & HAS_MAX != 0 {
                out.extend_from_slice(&max.to_be_bytes());
            }
        }
        Parser::Float { min, max } => {
            write_varint(out, parser_id("minecraft:float"));
            let mut flags = 0u8;
            if *min != -f32::MAX {
                flags |= HAS_MIN;
            }
            if *max != f32::MAX {
                flags |= HAS_MAX;
            }
            out.push(flags);
            if flags & HAS_MIN != 0 {
                out.extend_from_slice(&min.to_be_bytes());
            }
            if flags & HAS_MAX != 0 {
                out.extend_from_slice(&max.to_be_bytes());
            }
        }
        Parser::Double { min, max } => {
            write_varint(out, parser_id("minecraft:double"));
            let mut flags = 0u8;
            if *min != -f64::MAX {
                flags |= HAS_MIN;
            }
            if *max != f64::MAX {
                flags |= HAS_MAX;
            }
            out.push(flags);
            if flags & HAS_MIN != 0 {
                out.extend_from_slice(&min.to_be_bytes());
            }
            if flags & HAS_MAX != 0 {
                out.extend_from_slice(&max.to_be_bytes());
            }
        }
        Parser::String(kind) => {
            let name = match kind {
                StringKind::Word => "minecraft:word",
                StringKind::Phrase => "minecraft:quoted_string",
                StringKind::Greedy => "minecraft:greedy_string",
            };
            write_varint(out, parser_id(name));
        }
        Parser::Entity {
            single,
            players_only,
        } => {
            write_varint(out, parser_id("minecraft:entity"));
            let mut flags = 0u8;
            if *single {
                flags |= 0x01;
            }
            if *players_only {
                flags |= 0x02;
            }
            out.push(flags);
        }
        Parser::GameProfile => write_varint(out, parser_id("minecraft:game_profile")),
        Parser::Message => write_varint(out, parser_id("minecraft:message")),
        Parser::GameMode => write_varint(out, parser_id("minecraft:gamemode")),
        Parser::Time { min, max } => {
            write_varint(out, parser_id("minecraft:time"));
            write_i32_bounds(out, *min, *max);
        }
        Parser::IntRange => write_varint(out, parser_id("minecraft:int_range")),
        Parser::FloatRange => write_varint(out, parser_id("minecraft:float_range")),
        Parser::Identifier => write_varint(out, parser_id("minecraft:resource_location")),
        Parser::Dimension => write_varint(out, parser_id("minecraft:dimension")),
        Parser::Uuid => write_varint(out, parser_id("minecraft:uuid")),
        Parser::TeamColor => write_varint(out, parser_id("minecraft:team_color")),
        Parser::Component => write_varint(out, parser_id("minecraft:component")),
        Parser::Coordinates(kind) => {
            use crate::game::commands::coordinates::CoordinateType;
            match kind {
                CoordinateType::Vec3 => {
                    write_varint(out, parser_id("minecraft:vec3"));
                    out.push(0x01);
                }
                CoordinateType::Offset => {
                    write_varint(out, parser_id("minecraft:vec3"));
                    out.push(0x00);
                }
                CoordinateType::Vec2 => {
                    write_varint(out, parser_id("minecraft:vec2"));
                    out.push(0x01);
                }
                CoordinateType::BlockPos => write_varint(out, parser_id("minecraft:block_pos")),
                CoordinateType::ColumnPos => write_varint(out, parser_id("minecraft:column_pos")),
                CoordinateType::Rotation => write_varint(out, parser_id("minecraft:rotation")),
            }
        }
        _ => write_varint(out, parser_id("minecraft:word")),
    }
}

fn parse_vanilla_command_tree(bytes: &[u8]) -> Option<(Vec<VanillaWireNode>, usize)> {
    let mut reader = Reader::new(bytes);
    let count = usize::try_from(reader.varint().ok()?).ok()?;
    let mut nodes = Vec::with_capacity(count);
    let arg_registry = registry(ARGUMENT_TYPES_REGISTRY)?;

    for _ in 0..count {
        let start = bytes.len() - reader.remaining();
        let flags = reader.u8().ok()?;
        let child_count = usize::try_from(reader.varint().ok()?).ok()?;
        let mut children = Vec::with_capacity(child_count);
        for _ in 0..child_count {
            children.push(reader.varint().ok()?);
        }
        let tail_start = bytes.len() - reader.remaining();
        if flags & REDIRECT_FLAG != 0 {
            reader.varint().ok()?;
        }
        let kind = flags & TYPE_MASK;
        if kind == LITERAL_KIND || kind == ARGUMENT_KIND {
            reader.utf(MAX_WIRE_NAME).ok()?;
        }
        if kind == ARGUMENT_KIND {
            let parser_id = usize::try_from(reader.varint().ok()?).ok()?;
            let parser_name = arg_registry.name_of(parser_id)?;
            skip_parser_properties(&mut reader, parser_name)?;
        }
        if flags & SUGGESTIONS_FLAG != 0 {
            skip_suggestion(&mut reader)?;
        }
        let end = bytes.len() - reader.remaining();
        nodes.push(VanillaWireNode {
            start,
            end,
            flags,
            children,
            tail_start,
        });
    }
    let root_index = usize::try_from(reader.varint().ok()?).ok()?;
    reader.finish().ok()?;
    Some((nodes, root_index))
}

fn skip_suggestion(reader: &mut Reader<'_>) -> Option<()> {
    let id = usize::try_from(reader.varint().ok()?).ok()?;
    let name = registry(SUGGESTION_TYPES_REGISTRY)?.name_of(id)?;
    if name == LITERAL_SUGGESTIONS {
        let count = usize::try_from(reader.varint().ok()?).ok()?;
        for _ in 0..count {
            reader.utf(MAX_WIRE_NAME).ok()?;
        }
    }
    Some(())
}

fn skip_parser_properties(reader: &mut Reader<'_>, parser_name: &str) -> Option<()> {
    match parser_name {
        "minecraft:float" | "minecraft:integer" | "minecraft:time" => {
            let flags = reader.u8().ok()?;
            if flags & HAS_MIN != 0 {
                reader.i32().ok()?;
            }
            if flags & HAS_MAX != 0 {
                reader.i32().ok()?;
            }
        }
        "minecraft:double" | "minecraft:long" => {
            let flags = reader.u8().ok()?;
            if flags & HAS_MIN != 0 {
                reader.i64().ok()?;
            }
            if flags & HAS_MAX != 0 {
                reader.i64().ok()?;
            }
        }
        "minecraft:entity" | "minecraft:score_holder" | "minecraft:vec2" | "minecraft:vec3" => {
            reader.u8().ok()?;
        }
        "minecraft:resource" | "minecraft:resource_or_tag" | "minecraft:resource_selector" => {
            reader.identifier().ok()?;
        }
        "minecraft:pattern" => {
            reader.utf(MAX_WIRE_NAME).ok()?;
            if reader.bool().ok()? {
                let rest = reader.rest();
                let (_, length) =
                    calcite_nbt::read_any_prefix(rest, &mut calcite_nbt::Accounter::unlimited())
                        .ok()?;
                *reader = Reader::new(&rest[length..]);
            }
        }
        "minecraft:context_float_provider"
        | "minecraft:context_int_provider"
        | "minecraft:loot_modifier"
        | "minecraft:loot_predicate"
        | "minecraft:loot_table"
        | "minecraft:slot_source" => {
            reader.varint().ok()?;
        }
        _ => {}
    }
    Some(())
}
