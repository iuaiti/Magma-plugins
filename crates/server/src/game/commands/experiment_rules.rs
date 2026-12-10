use std::sync::OnceLock;

use calcite_brigadier::{Flags, Kind};
use calcite_data::{GameRuleKind, game_rules};

use super::Commands;
use super::arguments::Parser;
use super::game_rules::{query, set};

const GAMERULE: &str = "gamerule";
const VALUE: &str = "value";
const NAMESPACE_PREFIX: &str = "minecraft:";

static FEATURES: OnceLock<Vec<&'static str>> = OnceLock::new();

pub fn set_features(features: Vec<&'static str>) {
    let _ = FEATURES.set(features);
}

pub fn enabled_features() -> &'static [&'static str] {
    FEATURES.get().map_or(&[], Vec::as_slice)
}

fn copy(flags: &Flags) -> Flags {
    Flags { level: flags.level, executable: flags.executable, fork: flags.fork, modifier: flags.modifier }
}

pub(super) fn add(commands: &mut Commands) {
    let Some(features) = FEATURES.get() else {
        return;
    };
    let Some(gamerule) = commands.tree.find(&[GAMERULE]) else {
        return;
    };
    let Some(&template) = commands.tree.node(gamerule).children().first() else {
        return;
    };
    let Some(value_template) = commands.tree.child(template, VALUE).or_else(|| commands.tree.node(template).children().first().copied()) else {
        return;
    };
    let literal_flags = copy(&commands.tree.node(template).flags);
    let value_flags = copy(&commands.tree.node(value_template).flags);
    for rule in game_rules().iter().filter(|rule| !rule.enabled && rule.available_with(features)) {
        let parser = match rule.kind {
            GameRuleKind::Bool { .. } => Parser::Bool,
            GameRuleKind::Int(rule) => Parser::Integer { min: rule.lowest(), max: rule.highest() },
        };
        for name in [rule.name.to_owned(), format!("{NAMESPACE_PREFIX}{}", rule.name)] {
            let literal = commands.tree.add(gamerule, Kind::Literal(name), copy(&literal_flags));
            let value = commands.tree.add(literal, Kind::Argument { name: VALUE.into(), parser: parser.clone() }, copy(&value_flags));
            commands.grow(value + 1);
            commands.set_executor(literal, query);
            commands.set_executor(value, set);
        }
    }
}
