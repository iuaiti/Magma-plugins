mod clearing;
mod creating;
mod finding;
mod locating;
mod running;

use calcite_brigadier::Suggestions;

use super::super::Game;
use super::super::gametest::test_instances;
use super::super::gametest::RetryOptions;
use super::arguments::{boolean, identifier, integer, resources, string};
use super::message::{CommandError, Message};
use super::suggestions::{Builder, Suggester, filter_resources};
use super::{Ctx, Executor};
use finding::Finder;
use running::RunOptions;

const MAX_CLEAR_RADIUS: i32 = 1024;
const DEFAULT_SIZE: i32 = 5;
const MINECRAFT: &str = "minecraft:";
const NUMBER_OF_TIMES: &str = "numberOfTimes";
const UNTIL_FAILED: &str = "untilFailed";
const ROTATION_STEPS: &str = "rotationSteps";
const TESTS_PER_ROW: &str = "testsPerRow";
const ONLY_REQUIRED: &str = "onlyRequiredTests";

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("test runthese", |game, context| run_found(game, context, Finder::Nearby)),
    ("test runthese numberOfTimes", |game, context| run_found(game, context, Finder::Nearby)),
    ("test runthese numberOfTimes untilFailed", |game, context| run_found(game, context, Finder::Nearby)),
    ("test runclosest", |game, context| run_found(game, context, Finder::Nearest)),
    ("test runclosest numberOfTimes", |game, context| run_found(game, context, Finder::Nearest)),
    ("test runclosest numberOfTimes untilFailed", |game, context| run_found(game, context, Finder::Nearest)),
    ("test runthat", |game, context| run_found(game, context, Finder::LookedAt)),
    ("test runthat numberOfTimes", |game, context| run_found(game, context, Finder::LookedAt)),
    ("test runthat numberOfTimes untilFailed", |game, context| run_found(game, context, Finder::LookedAt)),
    ("test runfailed", run_failed),
    ("test runfailed onlyRequiredTests", run_failed),
    ("test runfailed numberOfTimes", run_failed),
    ("test runfailed onlyRequiredTests numberOfTimes", run_failed),
    ("test runfailed numberOfTimes untilFailed", run_failed),
    ("test runfailed onlyRequiredTests numberOfTimes untilFailed", run_failed),
    ("test runfailed numberOfTimes untilFailed rotationSteps", run_failed),
    ("test runfailed onlyRequiredTests numberOfTimes untilFailed rotationSteps", run_failed),
    ("test runfailed numberOfTimes untilFailed rotationSteps testsPerRow", run_failed),
    ("test runfailed onlyRequiredTests numberOfTimes untilFailed rotationSteps testsPerRow", run_failed),
    ("test run tests", run_selected),
    ("test run tests numberOfTimes", run_selected),
    ("test run tests numberOfTimes untilFailed", run_selected),
    ("test run tests numberOfTimes untilFailed rotationSteps", run_selected),
    ("test run tests numberOfTimes untilFailed rotationSteps testsPerRow", run_selected),
    ("test runmultiple tests", run_multiple),
    ("test runmultiple tests amount", run_multiple),
    ("test verify tests", |game, context| running::verify(game, &context.source, &selected(context)?)),
    ("test locate tests", |game, context| locating::locate(game, &context.source, &resources(context, "tests")?)),
    ("test resetclosest", |game, context| running::reset(game, &context.source, &Finder::Nearest)),
    ("test resetthese", |game, context| running::reset(game, &context.source, &Finder::Nearby)),
    ("test resetthat", |game, context| running::reset(game, &context.source, &Finder::LookedAt)),
    ("test clearthat", |game, context| clearing::clear(game, &context.source, &Finder::LookedAt)),
    ("test clearthese", |game, context| clearing::clear(game, &context.source, &Finder::Nearby)),
    ("test clearall", |game, context| clearing::clear(game, &context.source, &Finder::Radius(finding::FULL_RADIUS))),
    ("test clearall radius", |game, context| {
        let radius = integer(context, "radius").clamp(0, MAX_CLEAR_RADIUS);
        clearing::clear(game, &context.source, &Finder::Radius(radius))
    }),
    ("test stop", |game, _| {
        game.clear_game_tests();
        Ok(1)
    }),
    ("test pos", |game, context| locating::show_pos(game, &context.source, "pos")),
    ("test pos var", |game, context| locating::show_pos(game, &context.source, string(context, "var"))),
    ("test create id", |game, context| create(game, context, [DEFAULT_SIZE; 3])),
    ("test create id width", |game, context| create(game, context, [integer(context, "width"); 3])),
    ("test create id width height depth", |game, context| {
        create(game, context, [integer(context, "width"), integer(context, "height"), integer(context, "depth")])
    }),
];

pub const SUGGESTERS: &[(&str, Suggester)] = &[
    ("test run tests", suggest_test_ids),
    ("test runmultiple tests", suggest_test_ids),
    ("test verify tests", suggest_test_ids),
    ("test locate tests", suggest_test_ids),
];

fn create(game: &mut Game, context: &Ctx, size: [i32; 3]) -> Result<i32, CommandError> {
    let id = identifier(context, "id").to_owned();
    creating::create(game, &context.source, &id, size)
}

fn retry_options(context: &Ctx) -> RetryOptions {
    match context.argument(NUMBER_OF_TIMES) {
        None => RetryOptions::NO_RETRIES,
        Some(_) => RetryOptions {
            tries: integer(context, NUMBER_OF_TIMES),
            halt_on_failure: context.argument(UNTIL_FAILED).is_some() && boolean(context, UNTIL_FAILED),
        },
    }
}

fn run_options(context: &Ctx) -> RunOptions {
    let mut options = RunOptions::of(retry_options(context));
    if context.argument(ROTATION_STEPS).is_some() {
        options.rotation_steps = integer(context, ROTATION_STEPS);
    }
    if context.argument(TESTS_PER_ROW).is_some() {
        options.tests_per_row = integer(context, TESTS_PER_ROW);
    }
    options
}

fn selected(context: &Ctx) -> Result<Finder, CommandError> {
    Ok(Finder::Selected(resources(context, "tests")?))
}

fn run_found(game: &mut Game, context: &Ctx, finder: Finder) -> Result<i32, CommandError> {
    running::run(game, &context.source, &finder, &run_options(context))
}

fn run_failed(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let only_required = context.argument(ONLY_REQUIRED).is_some() && boolean(context, ONLY_REQUIRED);
    running::run(game, &context.source, &Finder::Failed(only_required), &run_options(context))
}

fn run_selected(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    running::run(game, &context.source, &selected(context)?, &run_options(context))
}

fn run_multiple(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let mut options = RunOptions::of(RetryOptions::NO_RETRIES);
    if context.argument("amount").is_some() {
        options.copies = Some(integer(context, "amount"));
    }
    running::run(game, &context.source, &selected(context)?, &options)
}

fn suggest_test_ids(_: &Game, _: &Ctx, mut builder: Builder) -> Suggestions<Message> {
    let tests = test_instances();
    let contents = builder.remaining_lower().to_owned();
    let mut accept = |id: &str| builder.suggest(id.strip_prefix(MINECRAFT).unwrap_or(id));
    filter_resources(tests.iter().map(|test| test.id.as_str()), &contents, &mut accept);
    builder.build()
}
