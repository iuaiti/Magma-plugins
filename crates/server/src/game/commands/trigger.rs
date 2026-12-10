use calcite_brigadier::Suggestions;
use calcite_nbt::Tag;

use super::super::Game;
use super::super::component::encode;
use super::super::scoreboard::ScoreAccess;
use super::super::text::Text;
use super::arguments::integer;
use super::message::{CommandError, Message, failure};
use super::scoreboard::read_only_failure;
use super::suggestions::{Builder, Suggester, suggest_matching};
use super::{Ctx, Executor, View};

const OBJECTIVE: &str = "objective";
const VALUE: &str = "value";

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("trigger objective", simple),
    ("trigger objective add value", add),
    ("trigger objective set value", set),
];

pub const SUGGESTERS: &[(&str, Suggester)] = &[("trigger objective", suggest_objectives)];

fn suggest_objectives(game: &Game, context: &Ctx, mut builder: Builder) -> Suggestions<Message> {
    let names: Vec<&str> = match context.source.entity.and_then(|entity| game.view(entity)).map(View::scoreboard_name) {
        Some(holder) => game
            .scoreboard
            .objectives()
            .filter(|objective| objective.criteria.is_trigger())
            .filter(|objective| game.scoreboard.score(&holder, &objective.name).is_some_and(|score| !score.locked))
            .map(|objective| objective.name.as_str())
            .collect(),
        None => Vec::new(),
    };
    suggest_matching(names, &mut builder);
    builder.build()
}

fn simple(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    trigger(game, context, |game, score, packets| {
        score.add(&mut game.scoreboard, 1, packets).map_err(read_only_failure)
    })
    .map(|(value, display)| {
        game.send_success(&context.source, || message("commands.trigger.simple.success", vec![display]), true);
        value
    })
}

fn add(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let amount = integer(context, VALUE);
    trigger(game, context, |game, score, packets| {
        score.add(&mut game.scoreboard, amount, packets).map_err(read_only_failure)
    })
    .map(|(value, display)| {
        let args = vec![display, Tag::Int(amount)];
        game.send_success(&context.source, || message("commands.trigger.add.success", args), true);
        value
    })
}

fn set(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let amount = integer(context, VALUE);
    trigger(game, context, |game, score, packets| {
        score.set(&mut game.scoreboard, amount, packets).map_err(read_only_failure)?;
        Ok(amount)
    })
    .map(|(value, display)| {
        let args = vec![display, Tag::Int(amount)];
        game.send_success(&context.source, || message("commands.trigger.set.success", args), true);
        value
    })
}

fn trigger(
    game: &mut Game,
    context: &Ctx,
    change: impl FnOnce(&mut Game, &mut ScoreAccess, &mut Vec<Vec<u8>>) -> Result<i32, CommandError>,
) -> Result<(i32, Tag), CommandError> {
    let id = game.player_or_error(&context.source)?;
    let objective = game.objective_named(context, OBJECTIVE)?;
    if !objective.criteria.is_trigger() {
        return Err(failure("commands.trigger.failed.invalid", Vec::new()));
    }
    let name = objective.name.clone();
    let display = encode(&objective.formatted_display_name());
    let player = game.player(id).ok_or_else(|| failure("commands.trigger.failed.unprimed", Vec::new()))?;
    let holder = player.score_holder(&game.scoreboard);
    if !game.scoreboard.score(&holder.name, &name).is_some_and(|score| !score.locked) {
        return Err(failure("commands.trigger.failed.unprimed", Vec::new()));
    }
    let mut packets = Vec::new();
    let mut score = game.scoreboard.access(&holder, &name, false);
    score.set_locked(&mut game.scoreboard, true, &mut packets);
    let result = change(game, &mut score, &mut packets);
    game.scoreboard_packets(packets);
    Ok((result?, display))
}

fn message(key: &str, args: Vec<Tag>) -> Tag {
    Text::translatable(key, args).into_tag()
}
