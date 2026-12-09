use std::rc::Rc;

use calcite_brigadier::usage::smart_usage;
use calcite_brigadier::{ROOT, StringReader};
use calcite_nbt::Tag;

use super::super::Game;
use super::message::{CommandError, failure};
use super::{Ctx, Executor, Vanilla, arguments};

pub const EXECUTORS: &[(&str, Executor)] = &[("help", help), ("help command", help_command)];

fn help(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let usage = smart_usage::<Vanilla>(&game.shared.commands.tree, ROOT, &context.source);
    for (_, line) in &usage {
        game.send_success(&context.source, || Tag::String(format!("/{line}")), false);
    }
    Ok(usage.len() as i32)
}

fn help_command(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let command = arguments::string(context, "command");
    let parse = calcite_brigadier::parse::<Vanilla>(
        &game.shared.commands.tree,
        StringReader::new(command),
        Rc::clone(&context.source),
    );
    let Some(last) = parse.context.nodes.last() else {
        return Err(failure("commands.help.failed", Vec::new()));
    };
    let usage = smart_usage::<Vanilla>(&game.shared.commands.tree, last.node, &context.source);
    for (_, line) in &usage {
        game.send_success(
            &context.source,
            || Tag::String(format!("/{} {line}", parse.reader.string())),
            false,
        );
    }
    Ok(usage.len() as i32)
}
