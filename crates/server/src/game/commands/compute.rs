use calcite_loot::{EntityParams, Escaped, IntProvider, LootFloat};
use calcite_nbt::Tag;

use super::super::Game;
use super::super::text::Text;
use super::arguments::{LootArgument, entity, float, loot_argument};
use super::blocks::loaded_block_pos;
use super::message::{CommandError, escaped, failure};
use super::{Ctx, Executor};
use crate::world::block_entities::BlockEntity;
use crate::world::drops::LootSite;

const PROVIDER: &str = "provider";
const SCALE: &str = "scale";
const POSITION: &str = "computePos";
const TARGET: &str = "computeTarget";
const SOURCES: [&str; 3] = ["default", "block computePos", "entity computeTarget"];

pub fn executors() -> Vec<(String, Executor)> {
    let mut list: Vec<(String, Executor)> = Vec::new();
    for source in SOURCES {
        list.push((format!("compute {source} float provider"), as_float));
        list.push((format!("compute {source} float provider scale"), as_float));
        list.push((format!("compute {source} integer provider"), as_int));
    }
    list
}

pub fn compute_paths() -> Vec<String> {
    SOURCES.iter().flat_map(|source| [format!("compute {source} float provider"), format!("compute {source} integer provider")]).collect()
}

pub fn site(game: &Game, context: &Ctx) -> Result<LootSite, CommandError> {
    let level = context.source.level;
    let this = context.source.entity.and_then(|target| game.loot_facts(target));
    let mut entity_params = EntityParams { this_absent: this.is_none(), this: this.unwrap_or_default(), ..EntityParams::default() };
    let mut block = None;
    if context.argument(POSITION).is_some() {
        let pos = loaded_block_pos(game, context, level, POSITION)?;
        let world = &game.shared.world.levels[level];
        block = Some((world.block(pos), world.block_entity(pos).map(BlockEntity::loot)));
    }
    if context.argument(TARGET).is_some() {
        let target = game.get_entity(entity(context, TARGET), &context.source)?;
        entity_params.target_entity = game.loot_facts(target);
    }
    let present = !entity_params.this_absent || entity_params.target_entity.is_some();
    Ok(LootSite { origin: context.source.position, entity: present.then_some(entity_params), block })
}

pub fn computed_tag(game: &mut Game, context: &Ctx) -> Result<Tag, CommandError> {
    let site = site(game, context)?;
    let argument = loot_argument(context, PROVIDER);
    let level = &mut game.shared.world.levels[context.source.level];
    if let Some(provider) = argument.int_provider() {
        let value = level.compute(&site, |params, random| calcite_loot::computed_int(provider, params, random)).map_err(escaped)?;
        return Ok(Tag::Int(value.unwrap_or(0)));
    }
    let provider = argument.float_provider().expect("a compute provider is an int or a float provider");
    let value = level.compute(&site, |params, random| calcite_loot::computed_float(provider, params, random)).map_err(escaped)?;
    Ok(Tag::Float(value.ok().filter(|value| value.is_finite()).unwrap_or(0.0)))
}

fn named(argument: &LootArgument) -> Option<Tag> {
    argument.name().map(|id| Text::literal(id).into_tag())
}

fn checked<T>(argument: &LootArgument, result: Result<Result<T, String>, Escaped>) -> Result<T, CommandError> {
    result.map_err(escaped)?.map_err(|message| invalid(argument, &message))
}

fn invalid(argument: &LootArgument, message: &str) -> CommandError {
    match named(argument) {
        Some(id) => failure("commands.compute.result.named.invalid", vec![id, Tag::String(message.to_owned())]),
        None => failure("commands.compute.result.unnamed.invalid", vec![Tag::String(message.to_owned())]),
    }
}

fn report(game: &Game, context: &Ctx, argument: &LootArgument, result: i32, original: Option<f32>) {
    let (kind, mut arguments) = match original {
        Some(original) => ("rounded", vec![Tag::Float(original), Tag::Int(result)]),
        None => ("exact", vec![Tag::Int(result)]),
    };
    let key = match named(argument) {
        Some(id) => {
            arguments.insert(0, id);
            format!("commands.compute.result.named.{kind}")
        }
        None => format!("commands.compute.result.unnamed.{kind}"),
    };
    game.send_success(&context.source, || Text::translatable(&key, arguments).into_tag(), false);
}

fn as_int(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let site = site(game, context)?;
    let argument = loot_argument(context, PROVIDER);
    let provider: &IntProvider = argument.int_provider().expect("the integer provider node reads an int provider");
    let level = &mut game.shared.world.levels[context.source.level];
    let result = checked(argument, level.compute(&site, |params, random| calcite_loot::computed_int(provider, params, random)))?;
    report(game, context, argument, result, None);
    Ok(result)
}

fn as_float(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let site = site(game, context)?;
    let argument = loot_argument(context, PROVIDER);
    let provider: &LootFloat = argument.float_provider().expect("the float provider node reads a float provider");
    let scale = if context.argument(SCALE).is_some() { float(context, SCALE) } else { 1.0 };
    let level = &mut game.shared.world.levels[context.source.level];
    let original = checked(argument, level.compute(&site, |params, random| calcite_loot::computed_float(provider, params, random)))?;
    if !original.is_finite() {
        return Err(invalid(argument, &calcite_java::float_to_string(original)));
    }
    let result = (original * scale).floor() as i32;
    report(game, context, argument, result, (result as f32 != original).then_some(original));
    Ok(result)
}
