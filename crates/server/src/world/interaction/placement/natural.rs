use calcite_data::{BlockState, Direction};
use calcite_worldgen::feature::shape::speleothem_placement;
use calcite_worldgen::feature::{chorus_connected, pale_moss_updated};

use super::super::super::Level;
use super::super::super::speleothem::{is_stalactite_start, is_stalagmite_start};
use super::super::with_bool;
use super::super::{NotPorted, PlaceContext, can_survive};
use super::waterlogged;

const DIRT: &str = "minecraft:dirt";
const ATTACHED: &str = "attached";

pub(super) fn speleothem(level: &Level, default: BlockState, context: &PlaceContext) -> Option<BlockState> {
    let vertical = if context.looking.pitch < 0.0 { Direction::Up } else { Direction::Down };
    let pos = context.pos();
    let state = speleothem_placement(level, default, pos, vertical.opposite(), !context.secondary)?;
    Some(waterlogged(level, state, pos))
}

pub(super) fn icicle(level: &Level, default: BlockState, context: &PlaceContext) -> Option<BlockState> {
    let state = speleothem(level, default, context)?;
    let pos = context.pos();
    let attached = is_stalactite_start(level, state, pos) || is_stalagmite_start(level, state, pos);
    Some(with_bool(state, ATTACHED, attached))
}

pub(super) fn chorus_plant(level: &Level, context: &PlaceContext) -> BlockState {
    chorus_connected(level, context.pos())
}

pub(super) fn pale_moss_carpet(level: &Level, default: BlockState, context: &PlaceContext) -> BlockState {
    pale_moss_updated(default, level, context.pos(), true)
}

pub(super) fn dirt_path(level: &Level, default: BlockState, context: &PlaceContext) -> Result<BlockState, NotPorted> {
    if can_survive(level, default, context.pos())? {
        return Ok(default);
    }
    Ok(calcite_data::Block::from_name(DIRT).ok_or(NotPorted)?.default_state())
}
