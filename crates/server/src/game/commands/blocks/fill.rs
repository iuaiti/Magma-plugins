use calcite_data::game_rule_ids::MAX_BLOCK_MODIFICATIONS;
use calcite_nbt::Tag;

use super::super::arguments::{block_input, block_predicate};
use super::super::message::{CommandError, failure};
use super::super::{Ctx, Executor};
use super::region::{Region, region_too_large};
use super::{BLOCK, BlockInput, FILTER, destroy_block, loaded_block_pos, place_flags};
use crate::game::Game;
use crate::game::text::Text;

const FROM: &str = "from";
const TO: &str = "to";
const TOO_BIG: &str = "commands.fill.toobig";
const FAILED: &str = "commands.fill.failed";
const SUCCESS: &str = "commands.fill.success";

const REPLACE: u8 = 0;
const OUTLINE: u8 = 1;
const HOLLOW: u8 = 2;
const DESTROY: u8 = 3;
const ANY: u8 = 0;
const MATCHING: u8 = 1;
const EMPTY: u8 = 2;

pub fn executors() -> Vec<(String, Executor)> {
    let mut list: Vec<(String, Executor)> = Vec::new();
    let mut with_modes = |path: &str, plain: Executor, modes: [Executor; 4]| {
        list.push((path.to_owned(), plain));
        for (mode, executor) in ["outline", "hollow", "destroy", "strict"].into_iter().zip(modes) {
            list.push((format!("{path} {mode}"), executor));
        }
    };
    with_modes(
        "fill from to block",
        fill::<REPLACE, false, ANY>,
        [fill::<OUTLINE, false, ANY>, fill::<HOLLOW, false, ANY>, fill::<DESTROY, false, ANY>, fill::<REPLACE, true, ANY>],
    );
    with_modes(
        "fill from to block replace filter",
        fill::<REPLACE, false, MATCHING>,
        [
            fill::<OUTLINE, false, MATCHING>,
            fill::<HOLLOW, false, MATCHING>,
            fill::<DESTROY, false, MATCHING>,
            fill::<REPLACE, true, MATCHING>,
        ],
    );
    list.push(("fill from to block replace".to_owned(), fill::<REPLACE, false, ANY>));
    list.push(("fill from to block keep".to_owned(), fill::<REPLACE, false, EMPTY>));
    list
}

fn fill<const MODE: u8, const STRICT: bool, const FILTERED: u8>(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let level_index = context.source.level;
    let region = Region::from_corners(
        loaded_block_pos(game, context, level_index, FROM)?,
        loaded_block_pos(game, context, level_index, TO)?,
    );
    let target = block_input(context, BLOCK);
    let limit = game.shared.world.rules.int(MAX_BLOCK_MODIFICATIONS);
    let area = region.area();
    if area > i64::from(limit) {
        return Err(region_too_large(TOO_BIG, limit, area));
    }
    let hollow_core = BlockInput::air();
    let filter = (FILTERED == MATCHING).then(|| block_predicate(context, FILTER));
    let level = &mut game.shared.world.levels[level_index];
    let mut updated = Vec::new();
    let count = region.positions().fold(0, |count, pos| {
        level.load_chunk_at(pos);
        let selected = match (FILTERED, filter) {
            (MATCHING, Some(filter)) => filter.test(level, pos),
            (EMPTY, _) => level.is_empty_block(pos),
            _ => true,
        };
        if !selected {
            return count;
        }
        let old = level.block(pos);
        let affected = MODE == DESTROY && destroy_block(level, pos);
        let block = match MODE {
            OUTLINE if !region.on_edge(pos) => None,
            HOLLOW if !region.on_edge(pos) => Some(&hollow_core),
            _ => Some(target),
        };
        let placed = block.is_some_and(|block| block.place(level, pos, place_flags(STRICT)));
        if placed && !STRICT {
            updated.push((pos, old));
        }
        count + i32::from(placed || affected)
    });
    for &(pos, old) in &updated {
        level.update_neighbours_on_block_set(pos, old);
    }
    game.send_level_events(level_index);
    if count == 0 {
        return Err(failure(FAILED, Vec::new()));
    }
    let message = Text::translatable(SUCCESS, vec![Tag::Int(count)]);
    game.send_success(&context.source, || message.into_tag(), true);
    Ok(count)
}
