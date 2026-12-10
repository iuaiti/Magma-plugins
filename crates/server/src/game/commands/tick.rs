use calcite_brigadier::Suggestions;
use calcite_java::format_fixed;
use calcite_nbt::Tag;

use super::super::Game;
use super::super::text::Text;
use super::arguments::{float, integer};
use super::message::{CommandError, Message, failure, string};
use super::suggestions::{Builder, Suggester, matching};
use super::{Ctx, Executor};

const RATE: &str = "rate";
const TIME: &str = "time";
const NANOS_PER_MILLI: f32 = 1_000_000.0;

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("tick query", query),
    ("tick rate rate", rate),
    ("tick step", step_once),
    ("tick step stop", stop_stepping),
    ("tick step time", step),
    ("tick sprint stop", stop_sprinting),
    ("tick sprint time", sprint),
    ("tick unfreeze", freeze::<false>),
    ("tick freeze", freeze::<true>),
];

pub const SUGGESTERS: &[(&str, Suggester)] = &[
    ("tick rate rate", suggest_rate),
    ("tick step time", suggest_step),
    ("tick sprint time", suggest_sprint),
];

fn suggest_rate(_game: &Game, _context: &Ctx, builder: Builder) -> Suggestions<Message> {
    matching(["20"], builder)
}

fn suggest_step(_game: &Game, _context: &Ctx, builder: Builder) -> Suggestions<Message> {
    matching(["1t", "1s"], builder)
}

fn suggest_sprint(_game: &Game, _context: &Ctx, builder: Builder) -> Suggestions<Message> {
    matching(["60s", "1d", "3d"], builder)
}

fn message(key: &str, args: Vec<Tag>) -> Tag {
    Text::translatable(key, args).into_tag()
}

fn millis(nanos: u64) -> Tag {
    string(&format_fixed(f64::from(nanos as f32 / NANOS_PER_MILLI), 1))
}

fn one_decimal(value: f32) -> Tag {
    string(&format_fixed(f64::from(value), 1))
}

fn query(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let tick_rate = &game.shared.tick_rate;
    let average = game.tick_times.average(game.tick_count);
    let mut lines = Vec::new();
    if tick_rate.sprinting() {
        lines.push(message("commands.tick.status.sprinting", Vec::new()));
        lines.push(message(
            "commands.tick.query.rate.sprinting",
            vec![one_decimal(tick_rate.rate()), millis(average)],
        ));
    } else {
        let status = if tick_rate.frozen() {
            "frozen"
        } else if tick_rate.nanos_per_tick() < average {
            "lagging"
        } else {
            "running"
        };
        lines.push(message(&format!("commands.tick.status.{status}"), Vec::new()));
        lines.push(message(
            "commands.tick.query.rate.running",
            vec![one_decimal(tick_rate.rate()), millis(average), millis(tick_rate.nanos_per_tick())],
        ));
    }
    let samples = game.tick_times.sorted();
    let at = |share: f64| millis(samples[(samples.len() as f64 * share) as usize]);
    lines.push(message(
        "commands.tick.query.percentiles",
        vec![at(0.5), at(0.95), at(0.99), Tag::Int(samples.len() as i32)],
    ));
    let rate = tick_rate.rate() as i32;
    for line in lines {
        game.send_success(&context.source, || line, false);
    }
    Ok(rate)
}

fn rate(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let rate = float(context, RATE);
    game.set_tick_rate(rate);
    game.send_success(&context.source, || message("commands.tick.rate.success", vec![one_decimal(rate)]), true);
    Ok(rate as i32)
}

fn step_once(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    advance(game, context, 1)
}

fn step(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    advance(game, context, integer(context, TIME))
}

fn advance(game: &mut Game, context: &Ctx, ticks: i32) -> Result<i32, CommandError> {
    if !game.step_if_paused(ticks) {
        return Err(failure("commands.tick.step.fail", Vec::new()));
    }
    game.send_success(&context.source, || message("commands.tick.step.success", vec![Tag::Int(ticks)]), true);
    Ok(1)
}

fn stop_stepping(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    if !game.stop_stepping() {
        return Err(failure("commands.tick.step.stop.fail", Vec::new()));
    }
    game.send_success(&context.source, || message("commands.tick.step.stop.success", Vec::new()), true);
    Ok(1)
}

fn sprint(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    if game.request_sprint(integer(context, TIME)) {
        game.send_success(&context.source, || message("commands.tick.sprint.stop.success", Vec::new()), true);
    }
    game.send_success(&context.source, || message("commands.tick.status.sprinting", Vec::new()), true);
    Ok(1)
}

fn stop_sprinting(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    if !game.stop_sprinting(&context.source) {
        return Err(failure("commands.tick.sprint.stop.fail", Vec::new()));
    }
    game.send_success(&context.source, || message("commands.tick.sprint.stop.success", Vec::new()), true);
    Ok(1)
}

fn freeze<const FROZEN: bool>(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    if FROZEN {
        if game.shared.tick_rate.sprinting() {
            game.stop_sprinting(&context.source);
        }
        if game.shared.tick_rate.stepping() {
            game.stop_stepping();
        }
    }
    game.set_frozen(FROZEN);
    let status = if FROZEN { "frozen" } else { "running" };
    game.send_success(&context.source, || message(&format!("commands.tick.status.{status}"), Vec::new()), true);
    Ok(i32::from(FROZEN))
}
