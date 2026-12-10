use calcite_data::mob_effects;
use calcite_nbt::Tag;

use super::super::play::{EffectInstance, INFINITE, effect_id};
use super::super::text::Text;
use super::super::Game;
use super::arguments::{ResourceOrTag, boolean, entity, integer, resource_or_tag};
use super::message::{CommandError, failure};
use super::{Ctx, Executor, Target};
use crate::game::entities::{Effect, Entity, mob};

const TARGETS: &str = "targets";
const EFFECT: &str = "effect";
const SECONDS: &str = "seconds";
const AMPLIFIER: &str = "amplifier";
const HIDE_PARTICLES: &str = "hideParticles";
const TICKS_PER_SECOND: i32 = 20;
const DEFAULT_TICKS: i32 = 600;
const DEFAULT_INSTANT_TICKS: i32 = 1;
const MOB_EFFECTS: &str = "minecraft:mob_effect";

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("effect clear", clear_own),
    ("effect clear targets", clear_all),
    ("effect clear targets effect", clear_one),
    ("effect give targets effect", give_default),
    ("effect give targets effect seconds", give_timed),
    ("effect give targets effect seconds amplifier", give_timed),
    ("effect give targets effect seconds amplifier hideParticles", give_timed),
    ("effect give targets effect infinite", give_infinite),
    ("effect give targets effect infinite amplifier", give_infinite),
    ("effect give targets effect infinite amplifier hideParticles", give_infinite),
];

fn chosen_effects(context: &Ctx) -> Result<Vec<usize>, CommandError> {
    let effects: Vec<usize> = match resource_or_tag(context, EFFECT) {
        ResourceOrTag::Resource(key) => vec![effect_id(key).unwrap_or_else(|| panic!("{key} is a mob effect"))],
        ResourceOrTag::Tag(tag) => calcite_data::tags().get(MOB_EFFECTS, tag).unwrap_or(&[]).iter().map(|&id| id as usize).collect(),
    };
    if effects.is_empty() {
        return Err(failure("commands.effect.no_effects", Vec::new()));
    }
    Ok(effects)
}

fn give_default(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    give(game, context, None)
}

fn give_timed(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    give(game, context, Some(integer(context, SECONDS)))
}

fn give_infinite(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    give(game, context, Some(INFINITE))
}

fn duration_in_ticks(seconds: Option<i32>, effect: usize) -> i32 {
    let instantaneous = mob_effects()[effect].instantaneous;
    match seconds {
        Some(seconds) if instantaneous || seconds == INFINITE => seconds,
        Some(seconds) => seconds * TICKS_PER_SECOND,
        None if instantaneous => DEFAULT_INSTANT_TICKS,
        None => DEFAULT_TICKS,
    }
}

fn give(game: &mut Game, context: &Ctx, seconds: Option<i32>) -> Result<i32, CommandError> {
    let targets = game.get_entities(entity(context, TARGETS), &context.source)?;
    let effects = chosen_effects(context)?;
    let amplifier = context.argument(AMPLIFIER).map_or(0, |_| integer(context, AMPLIFIER));
    let particles = context.argument(HIDE_PARTICLES).is_none_or(|_| !boolean(context, HIDE_PARTICLES));
    let instances: Vec<EffectInstance> = effects
        .iter()
        .map(|&effect| EffectInstance::new(effect, duration_in_ticks(seconds, effect), amplifier, false, particles))
        .collect();
    let source = context.source.entity.and_then(|source| game.loot_facts(source));
    let tracked = track(
        game,
        &targets,
        |player, arena| instances.iter().filter(|&instance| player.add_effect_from(instance.clone(), source.as_ref(), arena)).count(),
        |mob, active| instances.iter().filter(|&instance| mob::add_effect(mob, instance.clone(), active)).count(),
    );
    let effect_count = Tag::Int(effects.len() as i32);
    if total(&tracked) == 0 {
        return Err(match tracked.as_slice() {
            [(only, _)] => failure("commands.effect.give.failed.single", vec![effect_count, game.display_name_of(*only)]),
            _ => failure("commands.effect.give.failed.multiple", vec![effect_count, Tag::Int(tracked.len() as i32)]),
        });
    }
    Ok(game.send_tracked_values(
        &context.source,
        &tracked,
        |target, total| message("commands.effect.give.success.single", vec![Tag::Int(total), target]),
        |count, total| message("commands.effect.give.success.multiple", vec![Tag::Int(total), Tag::Int(count)]),
    ))
}

fn clear_own(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let target = game.entity_or_error(&context.source)?;
    clear_everything(game, context, &[target])
}

fn clear_all(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let targets = game.get_entities(entity(context, TARGETS), &context.source)?;
    clear_everything(game, context, &targets)
}

fn clear_everything(game: &mut Game, context: &Ctx, targets: &[Target]) -> Result<i32, CommandError> {
    let tracked = track(
        game,
        targets,
        |player, arena| usize::from(player.remove_all_effects(arena)),
        |mob, active| usize::from(mob::remove_all_effects(mob, active)),
    );
    if total(&tracked) == 0 {
        return Err(failure("commands.effect.clear.everything.failed", Vec::new()));
    }
    Ok(game.send_tracked_values(
        &context.source,
        &tracked,
        |target, _| message("commands.effect.clear.everything.success.single", vec![target]),
        |count, _| message("commands.effect.clear.everything.success.multiple", vec![Tag::Int(count)]),
    ))
}

fn clear_one(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let targets = game.get_entities(entity(context, TARGETS), &context.source)?;
    let effects = chosen_effects(context)?;
    let tracked = track(
        game,
        &targets,
        |player, arena| effects.iter().filter(|&&effect| player.remove_effect(effect, arena)).count(),
        |mob, active| effects.iter().filter(|&&effect| mob::remove_effect(mob, effect, active)).count(),
    );
    if total(&tracked) == 0 {
        return Err(match tracked.as_slice() {
            [(only, _)] => failure("commands.effect.clear.specific.failed.single", vec![game.display_name_of(*only)]),
            _ => failure("commands.effect.clear.specific.failed.multiple", vec![Tag::Int(tracked.len() as i32)]),
        });
    }
    Ok(game.send_tracked_values(
        &context.source,
        &tracked,
        |target, total| message("commands.effect.clear.specific.success.single", vec![Tag::Int(total), target]),
        |count, total| message("commands.effect.clear.specific.success.multiple", vec![Tag::Int(total), Tag::Int(count)]),
    ))
}

fn message(key: &str, args: Vec<Tag>) -> Tag {
    Text::translatable(key, args).into_tag()
}

fn total(tracked: &[(Target, i32)]) -> i32 {
    tracked.iter().fold(0_i32, |sum, (_, value)| sum.wrapping_add(*value))
}

fn track(
    game: &mut Game,
    targets: &[Target],
    mut act: impl FnMut(&mut super::super::play::PlayListener, &mut super::super::play::Arena) -> usize,
    mut affect: impl FnMut(&mut Entity, &mut Vec<Effect>) -> usize,
) -> Vec<(Target, i32)> {
    let mut tracked = Vec::new();
    for &target in targets {
        let changed = match target {
            Target::Player(id) => {
                let mut others = Vec::new();
                let changed = game.with_arena(id, &mut others, &mut act).unwrap_or(0);
                game.broadcast_from(id, &others);
                game.flush_signals(id);
                changed
            }
            Target::Entity(level, id) => game.affect_mob(level, id, |mob, _, effects| affect(mob, effects)).unwrap_or(0),
        };
        tracked.push((target, changed as i32));
    }
    tracked
}
