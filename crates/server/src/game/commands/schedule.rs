use calcite_brigadier::Suggestions;
use calcite_data::identifier;
use calcite_nbt::Tag;

use super::super::Game;
use super::super::functions::{Scheduled, Thrown};
use super::super::text::Text;
use super::arguments::{function_reference, identifier, integer};
use super::message::{CommandError, Message, failure};
use super::escaped::{self, IDENTIFIER_EXCEPTION};
use super::suggestions::{Builder, Suggester, suggest_resources};
use super::{Ctx, Executor};

const FUNCTION: &str = "function";
const TIME: &str = "time";
const TAG_MARK: &str = "#";

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("schedule function function time", schedule::<true>),
    ("schedule function function time append", schedule::<false>),
    ("schedule function function time replace", schedule::<true>),
    ("schedule clear function", clear),
];

pub const SUGGESTERS: &[(&str, Suggester)] = &[("schedule clear function", suggest_scheduled)];

fn suggest_scheduled(game: &Game, _: &Ctx, mut builder: Builder) -> Suggestions<Message> {
    if let Some(Err(message)) = game.scheduled.ids().map(identifier::read).find(Result::is_err) {
        escaped::throw(Thrown {
            class: IDENTIFIER_EXCEPTION,
            message,
        });
        return Suggestions::empty();
    }
    suggest_resources(game.scheduled.ids(), &mut builder, "");
    builder.build()
}

fn schedule<const REPLACE: bool>(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let (tag, id) = function_reference(context, FUNCTION);
    let mut found = game.function_collection(context, FUNCTION)?.1;
    let function = if tag { None } else { Some(found.remove(0)) };
    let time = integer(context, TIME);
    if time == 0 {
        return Err(failure("commands.schedule.same_tick", Vec::new()));
    }
    let trigger = game.shared.world.data.game_time + i64::from(time);
    let (key, callback, scheduled) = match function {
        Some(function) => {
            if function.is_macro() {
                return Err(failure("commands.schedule.macro", Vec::new()));
            }
            (id.to_owned(), "commands.schedule.created.function", Scheduled::Function(id.to_owned()))
        }
        None => (format!("{TAG_MARK}{id}"), "commands.schedule.created.tag", Scheduled::Tag(id.to_owned())),
    };
    if REPLACE {
        game.scheduled.remove(&key);
    }
    game.scheduled.schedule(&key, trigger, scheduled);
    let arguments = vec![Tag::String(id.to_owned()), Tag::Int(time), Tag::Long(trigger)];
    game.send_success(&context.source, || Text::translatable(callback, arguments).into_tag(), true);
    Ok(trigger.rem_euclid(i64::from(i32::MAX)) as i32)
}

fn clear(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let id = identifier(context, FUNCTION).to_owned();
    let count = game.scheduled.remove(&id);
    if count == 0 {
        return Err(failure("commands.schedule.cleared.failure", vec![Tag::String(id)]));
    }
    let arguments = vec![Tag::Int(count), Tag::String(id)];
    game.send_success(
        &context.source,
        || Text::translatable("commands.schedule.cleared.success", arguments).into_tag(),
        true,
    );
    Ok(count)
}
