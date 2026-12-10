use calcite_brigadier::Suggestions;
use calcite_data::recipes;
use calcite_nbt::Tag;

use super::super::text::Text;
use super::super::{Game, Listener};
use super::arguments::{entity, learnable_recipe, learnable_recipes};
use super::message::{CommandError, Message, failure_owned};
use super::suggestions::{Builder, Suggester, suggest_resources};
use super::{Ctx, Executor};

const TARGETS: &str = "targets";
const RECIPE: &str = "recipe";

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("recipe give targets recipe", give_one),
    ("recipe give targets *", give_all),
    ("recipe take targets recipe", take_one),
    ("recipe take targets *", take_all),
];

pub const SUGGESTERS: &[(&str, Suggester)] = &[
    ("recipe give targets recipe", suggest_learnable),
    ("recipe take targets recipe", suggest_learnable),
];

#[derive(Clone, Copy)]
enum Change {
    Give,
    Take,
}

impl Change {
    fn name(self) -> &'static str {
        match self {
            Change::Give => "give",
            Change::Take => "take",
        }
    }
}

fn suggest_learnable(_: &Game, _: &Ctx, mut builder: Builder) -> Suggestions<Message> {
    let data = recipes();
    suggest_resources(data.learnable().map(|id| &*data.recipe(id).name), &mut builder, "");
    builder.build()
}

fn give_one(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let recipe = learnable_recipe(context, RECIPE)?;
    change(game, context, &[recipe], Change::Give)
}

fn give_all(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let recipes = learnable_recipes();
    change(game, context, &recipes, Change::Give)
}

fn take_one(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let recipe = learnable_recipe(context, RECIPE)?;
    change(game, context, &[recipe], Change::Take)
}

fn take_all(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let recipes = learnable_recipes();
    change(game, context, &recipes, Change::Take)
}

fn change(game: &mut Game, context: &Ctx, recipes: &[u16], change: Change) -> Result<i32, CommandError> {
    let targets = game.get_players(entity(context, TARGETS), &context.source)?;
    let mut tracked = Vec::new();
    for target in targets {
        let Some(peer) = game.peers.get_mut(&target) else {
            continue;
        };
        let Listener::Play(player) = &mut peer.listener else {
            continue;
        };
        let mut announcements = Vec::new();
        let count = match change {
            Change::Give => player.award_recipes(&peer.commands, &game.shared, &game.scoreboard, recipes, &mut announcements),
            Change::Take => player.reset_recipes(&peer.commands, recipes),
        };
        game.announce(target, &announcements);
        tracked.push((target, count));
    }
    let name = change.name();
    if tracked.iter().all(|(_, count)| *count == 0) {
        return Err(failure_owned(format!("commands.recipe.{name}.failed"), Vec::new()));
    }
    Ok(game.send_tracked_values(
        &context.source,
        &tracked,
        |player, total| Text::translatable(&format!("commands.recipe.{name}.success.single"), vec![Tag::Int(total), player]).into_tag(),
        |count, total| {
            Text::translatable(&format!("commands.recipe.{name}.success.multiple"), vec![Tag::Int(total), Tag::Int(count)])
                .into_tag()
        },
    ))
}
