use calcite_brigadier::error::BuiltIn;
use calcite_brigadier::reader::StringReader;
use calcite_data::{GameRuleKind, game_rules};
use calcite_world::RuleValue;

use super::super::Game;
use super::super::text::Text;
use super::arguments::{boolean, integer};
use super::message::{CommandError, failure, string};
use super::{Commands, Ctx, Executor};
use crate::log;
use crate::messages::ConnectionId;

const RULE_NODE: usize = 1;
const NAMESPACE_PREFIX: &str = "minecraft:";

pub fn executors() -> Vec<(String, Executor)> {
    let mut list: Vec<(String, Executor)> = Vec::new();
    for rule in game_rules().iter().filter(|rule| rule.enabled) {
        for name in [rule.name.to_owned(), format!("{NAMESPACE_PREFIX}{}", rule.name)] {
            list.push((format!("gamerule {name}"), query));
            list.push((format!("gamerule {name} value"), set));
        }
    }
    list
}

fn rule_of(commands: &Commands, context: &Ctx) -> usize {
    let literal = commands.tree.node(context.nodes[RULE_NODE].node).name();
    let name = literal.strip_prefix(NAMESPACE_PREFIX).unwrap_or(literal);
    game_rules()
        .iter()
        .position(|rule| rule.name == name)
        .unwrap_or_else(|| panic!("gamerule {literal} names no game rule"))
}

pub(super) fn query(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let id = rule_of(&game.shared.commands, context);
    let value = game.shared.world.rules.get(id).expect("only enabled rules have commands");
    game.send_success(
        &context.source,
        || {
            let arguments = vec![string(game_rules()[id].name), string(&value.serialize())];
            Text::translatable("commands.gamerule.query", arguments).into_tag()
        },
        false,
    );
    Ok(value.command_result())
}

pub(super) fn set(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let id = rule_of(&game.shared.commands, context);
    let rule = &game_rules()[id];
    let value = match rule.kind {
        GameRuleKind::Bool { .. } => RuleValue::Bool(boolean(context, "value")),
        GameRuleKind::Int { .. } => RuleValue::Int(integer(context, "value")),
    };
    let serialized = value.serialize();
    if game.shared.world.rules.get(id) == Some(value) {
        return Err(failure("commands.gamerule.not_set", vec![string(rule.name), string(&serialized)]));
    }
    game.set_game_rule(id, value);
    game.send_success(
        &context.source,
        || Text::translatable("commands.gamerule.set", vec![string(rule.name), string(&serialized)]).into_tag(),
        true,
    );
    Ok(value.command_result())
}

fn deserialize(kind: &GameRuleKind, text: &str) -> Option<RuleValue> {
    let mut reader = StringReader::new(text);
    let value = match *kind {
        GameRuleKind::Bool { .. } => RuleValue::Bool(reader.read_boolean::<BuiltIn>().ok()?),
        GameRuleKind::Int { min, max, .. } => RuleValue::Int(reader.read_int::<BuiltIn>().ok().filter(|value| (min..=max).contains(value))?),
    };
    (!reader.can_read()).then_some(value)
}

impl Game {
    pub(in crate::game) fn request_game_rules(&mut self, id: ConnectionId, entries: &[(String, String)]) {
        if !self.is_game_master(id) {
            let name = self.player(id).map(|player| player.profile.name.clone()).unwrap_or_default();
            log::warn(&format!("Player {name} tried to set game rule values without required permissions"));
            return;
        }
        for (key, text) in entries {
            let Some(rule) = key.strip_prefix(NAMESPACE_PREFIX).and_then(|name| game_rules().iter().position(|rule| rule.name == name)) else {
                log::warn(&format!("Received request to set unknown game rule: ResourceKey[minecraft:game_rule / {key}]"));
                continue;
            };
            let definition = &game_rules()[rule];
            let Some(value) = deserialize(&definition.kind, text) else {
                continue;
            };
            if definition.enabled {
                self.set_game_rule(rule, value);
            } else {
                log::warn(&format!("Tried to set invalid game rule '{key}' to value '{}'", value.serialize()));
            }
            let message = Text::translatable("commands.gamerule.set", vec![string(definition.name), string(&value.serialize())]).into_tag();
            let operators: Vec<ConnectionId> = self
                .in_game()
                .filter(|(_, player)| self.shared.players.is_op(player.profile.id))
                .map(|(other, _)| other)
                .collect();
            for operator in operators {
                self.tell_player(operator, &message);
            }
        }
    }
}
