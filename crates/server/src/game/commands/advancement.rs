use calcite_brigadier::Suggestions;
use calcite_advancements::{AdvancementSet, advancements};
use calcite_nbt::Tag;

use super::super::play::{Granting, advancement_name};
use super::super::text::Text;
use super::super::{Game, Listener};
use super::arguments::{LoadedRegistry, entity, identifier, string};
use super::message::{CommandError, Message, failure, failure_owned, string as string_tag};
use super::scoreboard::Tracker;
use super::suggestions::{Builder, Suggester, suggest_matching};
use super::{Ctx, Executor};
use crate::messages::ConnectionId;

const TARGETS: &str = "targets";
const ADVANCEMENT: &str = "advancement";
const CRITERION: &str = "criterion";
const ONLY: usize = 0;
const FROM: usize = 1;
const UNTIL: usize = 2;
const THROUGH: usize = 3;
const MODES: [(bool, bool); 4] = [(false, false), (false, true), (true, false), (true, true)];

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("advancement grant targets only advancement", targeted::<false, ONLY>),
    ("advancement grant targets only advancement criterion", criterion::<false>),
    ("advancement grant targets from advancement", targeted::<false, FROM>),
    ("advancement grant targets until advancement", targeted::<false, UNTIL>),
    ("advancement grant targets through advancement", targeted::<false, THROUGH>),
    ("advancement grant targets everything", everything::<false>),
    ("advancement revoke targets only advancement", targeted::<true, ONLY>),
    ("advancement revoke targets only advancement criterion", criterion::<true>),
    ("advancement revoke targets from advancement", targeted::<true, FROM>),
    ("advancement revoke targets until advancement", targeted::<true, UNTIL>),
    ("advancement revoke targets through advancement", targeted::<true, THROUGH>),
    ("advancement revoke targets everything", everything::<true>),
];

pub const SUGGESTERS: &[(&str, Suggester)] = &[
    ("advancement grant targets only advancement criterion", suggest_criteria),
    ("advancement revoke targets only advancement criterion", suggest_criteria),
];

fn advancement_named(set: &AdvancementSet, context: &Ctx) -> Result<u16, CommandError> {
    let key = identifier(context, ADVANCEMENT);
    set.id_of(key).ok_or_else(|| failure("argument.resource.not_found", vec![string_tag(key), string_tag(LoadedRegistry::Advancement.name())]))
}

fn suggest_criteria(_game: &Game, context: &Ctx, mut builder: Builder) -> Suggestions<Message> {
    let set = advancements();
    if let Ok(advancement) = advancement_named(&set, context) {
        suggest_matching(set.get(advancement).criteria.iter().map(|criterion| &*criterion.name), &mut builder);
    }
    builder.build()
}

fn message(key: &str, args: Vec<Tag>) -> Tag {
    Text::translatable(key, args).into_tag()
}

fn action(revoke: bool) -> &'static str {
    if revoke { "revoke" } else { "grant" }
}

fn targeted<const REVOKE: bool, const MODE: usize>(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let targets = game.get_players(entity(context, TARGETS), &context.source)?;
    let set = advancements();
    let target = advancement_named(&set, context)?;
    let (parents, children) = MODES[MODE];
    let mut chosen = Vec::new();
    if parents {
        let mut parent = set.get(target).parent;
        while let Some(advancement) = parent {
            chosen.push(advancement);
            parent = set.get(advancement).parent;
        }
    }
    chosen.push(target);
    if children {
        add_children(&set, target, &mut chosen);
    }
    perform(game, context, REVOKE, &targets, &chosen, true)
}

fn add_children(set: &AdvancementSet, parent: u16, chosen: &mut Vec<u16>) {
    for &child in &set.get(parent).children {
        chosen.push(child);
        add_children(set, child, chosen);
    }
}

fn everything<const REVOKE: bool>(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let targets = game.get_players(entity(context, TARGETS), &context.source)?;
    let all: Vec<u16> = (0..advancements().len() as u16).collect();
    perform(game, context, REVOKE, &targets, &all, REVOKE)
}

fn change<T>(game: &mut Game, target: ConnectionId, apply: impl FnOnce(&mut Granting) -> T) -> Option<T> {
    let peer = game.peers.get_mut(&target)?;
    let Listener::Play(player) = &mut peer.listener else {
        return None;
    };
    let mut announcements = Vec::new();
    let result = player.change_advancements(&peer.commands, &game.shared, &game.scoreboard, &mut announcements, apply);
    game.announce(target, &announcements);
    game.grant_pending_rewards(target);
    Some(result)
}

fn track(game: &Game, tracker: &mut Tracker, target: ConnectionId, value: i32) {
    if let Some(player) = game.player(target) {
        tracker.track_with(|| player.display_component(&game.scoreboard), value);
    }
}

fn perform(
    game: &mut Game,
    context: &Ctx,
    revoke: bool,
    targets: &[ConnectionId],
    chosen: &[u16],
    show: bool,
) -> Result<i32, CommandError> {
    let mut tracker = Tracker::default();
    for &target in targets {
        let count = change(game, target, |granting| {
            if !show {
                granting.flush(true);
            }
            let mut count = 0;
            for &advancement in chosen {
                let changed = if revoke { granting.revoke(advancement) } else { granting.grant(advancement) };
                count += i32::from(changed);
            }
            if !show {
                granting.flush(false);
            }
            count
        });
        track(game, &mut tracker, target, count.unwrap_or(0));
    }
    let prefix = format!("commands.advancement.{}", action(revoke));
    let (kind, shown) = match chosen {
        [only] => ("one", advancement_name(advancements().get(*only))),
        _ => ("many", Tag::Int(chosen.len() as i32)),
    };
    if tracker.total() == 0 {
        return Err(tracker.dispatch(
            true,
            |player, _| failure_owned(format!("{prefix}.{kind}.to.one.failure"), vec![shown.clone(), player]),
            |count, _| failure_owned(format!("{prefix}.{kind}.to.many.failure"), vec![shown.clone(), Tag::Int(count)]),
        ));
    }
    Ok(tracker.feedback(
        game,
        context,
        false,
        |player, _| message(&format!("{prefix}.{kind}.to.one.success"), vec![shown.clone(), player]),
        |count, _| message(&format!("{prefix}.{kind}.to.many.success"), vec![shown.clone(), Tag::Int(count)]),
    ))
}

fn criterion<const REVOKE: bool>(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let targets = game.get_players(entity(context, TARGETS), &context.source)?;
    let set = advancements();
    let advancement = advancement_named(&set, context)?;
    let name = string(context, CRITERION);
    let shown = advancement_name(set.get(advancement));
    let Some(criterion) = set.get(advancement).criteria.iter().position(|candidate| &*candidate.name == name) else {
        return Err(failure("commands.advancement.criterionNotFound", vec![shown, string_tag(name)]));
    };
    let mut tracker = Tracker::default();
    for &target in &targets {
        let changed = change(game, target, |granting| {
            if REVOKE {
                granting.revoke_criterion(advancement, criterion)
            } else {
                granting.grant_criterion(advancement, criterion)
            }
        });
        track(game, &mut tracker, target, i32::from(changed.unwrap_or(false)));
    }
    let prefix = format!("commands.advancement.{}.criterion", action(REVOKE));
    let criterion_tag = string_tag(name);
    if tracker.total() == 0 {
        return Err(tracker.dispatch(
            true,
            |player, _| failure_owned(format!("{prefix}.to.one.failure"), vec![criterion_tag.clone(), shown.clone(), player]),
            |count, _| {
                failure_owned(format!("{prefix}.to.many.failure"), vec![criterion_tag.clone(), shown.clone(), Tag::Int(count)])
            },
        ));
    }
    Ok(tracker.feedback(
        game,
        context,
        false,
        |player, _| message(&format!("{prefix}.to.one.success"), vec![criterion_tag.clone(), shown.clone(), player]),
        |count, _| message(&format!("{prefix}.to.many.success"), vec![criterion_tag.clone(), shown.clone(), Tag::Int(count)]),
    ))
}
