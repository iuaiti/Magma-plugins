use calcite_nbt::Tag;

use super::super::arguments::block_input;
use super::super::message::{CommandError, failure};
use super::super::{Ctx, Executor};
use super::{BLOCK, POS, destroy_block, loaded_block_pos, place_flags};
use crate::game::Game;
use crate::game::text::Text;

const FAILED: &str = "commands.setblock.failed";
const SUCCESS: &str = "commands.setblock.success";

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("setblock pos block", set_block::<false, false, false>),
    ("setblock pos block destroy", set_block::<true, false, false>),
    ("setblock pos block keep", set_block::<false, true, false>),
    ("setblock pos block replace", set_block::<false, false, false>),
    ("setblock pos block strict", set_block::<false, false, true>),
];

fn set_block<const DESTROY: bool, const KEEP: bool, const STRICT: bool>(
    game: &mut Game,
    context: &Ctx,
) -> Result<i32, CommandError> {
    let level_index = context.source.level;
    let pos = loaded_block_pos(game, context, level_index, POS)?;
    let input = block_input(context, BLOCK);
    let level = &mut game.shared.world.levels[level_index];
    if KEEP && !level.is_empty_block(pos) {
        return Err(failure(FAILED, Vec::new()));
    }
    let place_needed = if DESTROY {
        destroy_block(level, pos);
        !input.state.is_air() || !level.block(pos).is_air()
    } else {
        true
    };
    let old = level.block(pos);
    let placed = !place_needed || input.place(level, pos, place_flags(STRICT));
    if placed && !STRICT {
        level.update_neighbours_on_block_set(pos, old);
    }
    game.send_level_events(level_index);
    if !placed {
        return Err(failure(FAILED, Vec::new()));
    }
    let [x, y, z] = pos;
    let message = Text::translatable(SUCCESS, vec![Tag::Int(x), Tag::Int(y), Tag::Int(z)]);
    game.send_success(&context.source, || message.into_tag(), true);
    Ok(1)
}
