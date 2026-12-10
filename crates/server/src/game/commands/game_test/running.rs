use calcite_nbt::Tag;

use super::super::super::Game;
use super::super::super::gametest::{DEFAULT_TESTS_PER_ROW, GameTestInfo, Grid, RetryOptions, Runner, Spawner, batch_infos, MAX_TESTS_PER_BATCH};
use super::super::super::gametest::Batch;
use super::super::super::text::Text;
use super::super::message::{CommandError, failure};
use super::super::source::Source;
use super::finding::{Finder, create_game_test_info, find_positions, find_tests, selected_infos};

const VERIFY_GRID_SIZE: i32 = 10;
const VERIFY_BATCH_SIZE: usize = 100;
const ROTATIONS: usize = 4;

pub struct RunOptions {
    pub retry: RetryOptions,
    pub rotation_steps: i32,
    pub tests_per_row: i32,
    pub copies: Option<i32>,
}

impl RunOptions {
    pub fn of(retry: RetryOptions) -> RunOptions {
        RunOptions { retry, rotation_steps: 0, tests_per_row: DEFAULT_TESTS_PER_ROW, copies: None }
    }
}

fn copied<T: Clone>(items: Vec<T>, copies: Option<i32>) -> Vec<T> {
    match copies {
        None => items,
        Some(amount) => (0..amount).flat_map(|_| items.clone()).collect(),
    }
}

fn all_infos(game: &mut Game, source: &Source, finder: &Finder, options: &RunOptions) -> Result<Vec<GameTestInfo>, CommandError> {
    let tests = copied(find_tests(game, finder), options.copies);
    game.clear_game_tests();
    let positions = copied(find_positions(game, source, finder)?, options.copies);
    let mut infos: Vec<GameTestInfo> = positions.into_iter().filter_map(|pos| create_game_test_info(game, source, pos, options.retry)).collect();
    infos.extend(selected_infos(game, source, tests, options.retry, options.rotation_steps)?);
    Ok(infos)
}

fn add_infos(game: &mut Game, infos: Vec<GameTestInfo>) -> Vec<usize> {
    infos.into_iter().map(|info| game.game_tests.add(info)).collect()
}

pub fn run(game: &mut Game, source: &Source, finder: &Finder, options: &RunOptions) -> Result<i32, CommandError> {
    let infos = all_infos(game, source, finder, options)?;
    if infos.is_empty() {
        game.send_success(source, || Text::translatable("commands.test.no_tests", Vec::new()).into_tag(), false);
        return Ok(0);
    }
    game.game_tests.forget_failed();
    let (manual, automatic): (Vec<GameTestInfo>, Vec<GameTestInfo>) = infos.into_iter().partition(|info| info.test.manual_only);
    let to_run = if automatic.is_empty() { manual } else { automatic };
    let count = to_run.len() as i32;
    let ids = add_infos(game, to_run);
    let batches = batch_infos(&mut game.game_tests, &ids, MAX_TESTS_PER_BATCH);
    let grid = Grid::new(source.clone(), options.tests_per_row, false);
    let runner = Runner::new(batches, Spawner::InPlace, Spawner::Grid, Some(grid));
    game.send_success(source, || Text::translatable("commands.test.run.running", vec![Tag::Int(count)]).into_tag(), false);
    Ok(game.track_and_start_runner(source, runner))
}

pub fn verify(game: &mut Game, source: &Source, finder: &Finder) -> Result<i32, CommandError> {
    let infos = all_infos(game, source, finder, &RunOptions::of(RetryOptions::NO_RETRIES))?;
    game.game_tests.forget_failed();
    let mut batches = Vec::new();
    for info in &infos {
        for rotation in 0..ROTATIONS {
            let copies: Vec<GameTestInfo> = (0..VERIFY_BATCH_SIZE)
                .map(|_| {
                    let mut copy = GameTestInfo::new(info.test.clone(), rotation, info.level, RetryOptions { tries: 1, halt_on_failure: true });
                    copy.block = info.block;
                    copy
                })
                .collect();
            let ids = add_infos(game, copies);
            batches.push(Batch { index: rotation, infos: ids, environment: info.test.environment.clone(), level: info.level });
        }
    }
    let grid = Grid::new(source.clone(), VERIFY_GRID_SIZE, true);
    let mut runner = Runner::new(batches, Spawner::Grid, Spawner::Grid, Some(grid));
    runner.batch_size = VERIFY_BATCH_SIZE;
    runner.halt_on_error = true;
    runner.clear_between_batches = true;
    Ok(game.track_and_start_runner(source, runner))
}

pub fn reset(game: &mut Game, source: &Source, finder: &Finder) -> Result<i32, CommandError> {
    game.clear_game_tests();
    let mut count = 0;
    for pos in find_positions(game, source, finder)? {
        if let Some(info) = create_game_test_info(game, source, pos, RetryOptions::NO_RETRIES) {
            game.reset_test(info.level, pos.1, source);
            count += 1;
        }
    }
    if count == 0 {
        return Err(failure("commands.test.clear.error.no_tests", Vec::new()));
    }
    game.send_success(source, || Text::translatable("commands.test.reset.success", vec![Tag::Int(count)]).into_tag(), true);
    Ok(count)
}
