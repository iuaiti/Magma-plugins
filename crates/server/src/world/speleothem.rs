use std::sync::LazyLock;

use calcite_data::{Block, BlockState, Direction, RandomTickRule};
use calcite_random::RandomSource;
use calcite_physics::SupportType;
use calcite_worldgen::feature::LevelReader;

use super::Level;
use super::blocks::{Pos, UPDATE_ALL, UPDATE_LIMIT, named};
use calcite_data::env_ids::WATER_EVAPORATES;
use super::fluids::water;
use super::interaction::{has_tag, is_true, value, with, with_bool};

const TIP_DIRECTION: &str = "vertical_direction";
const THICKNESS: &str = "thickness";
const TIP: &str = "tip";
const TIP_MERGE: &str = "tip_merge";
const SPELEOTHEMS: &str = "minecraft:speleothems";
const DAMAGE_PER_SIZE: f32 = 1.0;
const MIN_DAMAGE_SIZE: i32 = 6;
const MAX_DAMAGE: i32 = 40;
const WATERLOGGED: &str = "waterlogged";
const GROWTH_CHANCE: f32 = 0.011_377_778;
const STALAGMITE_SEARCH: i32 = 10;
const MELTS_ICICLE_ABOVE: &str = "minecraft:melts_icicle_above";
const ICICLE_MELTING_LIGHT: i32 = 4;
const NATURAL_GROWTH: [Direction; 2] = [Direction::Up, Direction::Down];
const ICICLE_GROWTH: [Direction; 1] = [Direction::Down];

static WATER_BLOCK: LazyLock<Block> = LazyLock::new(|| named("minecraft:water"));

fn tip(state: BlockState) -> Option<Direction> {
    value(state, TIP_DIRECTION).and_then(Direction::from_name)
}

fn pointing(state: BlockState, direction: Direction) -> bool {
    has_tag(state, SPELEOTHEMS) && tip(state) == Some(direction)
}

pub fn survives(level: &Level, state: BlockState, pos: Pos) -> Option<bool> {
    Some(valid_placement(level, state.block(), pos, tip(state)?))
}

fn valid_placement(level: &Level, block: Block, pos: Pos, tip: Direction) -> bool {
    let behind_pos = tip.opposite().relative(pos);
    let behind = level.block(behind_pos);
    level.face_sturdy(behind, behind_pos, tip, SupportType::Full) || pointing(behind, tip) && behind.block() == block
}

fn is_tip(state: BlockState) -> bool {
    has_tag(state, SPELEOTHEMS) && matches!(value(state, THICKNESS), Some(TIP | TIP_MERGE))
}

fn is_unmerged_tip(state: BlockState) -> bool {
    has_tag(state, SPELEOTHEMS) && value(state, THICKNESS) == Some(TIP)
}

pub(in crate::world) fn is_stalactite(state: BlockState) -> bool {
    pointing(state, Direction::Down)
}

pub(in crate::world) fn is_free_hanging_stalactite(state: BlockState) -> bool {
    is_stalactite(state) && value(state, THICKNESS) == Some(TIP) && !is_true(state, WATERLOGGED)
}

pub(in crate::world) fn is_stalactite_start(level: &Level, state: BlockState, pos: Pos) -> bool {
    is_stalactite(state) && level.block(Direction::Up.relative(pos)).block() != state.block()
}

pub(in crate::world) fn is_stalagmite_start(level: &Level, state: BlockState, pos: Pos) -> bool {
    pointing(state, Direction::Up) && level.block(Direction::Down.relative(pos)).block() != state.block()
}

fn is_icicle(block: Block) -> bool {
    block.random_tick_rule() == RandomTickRule::Icicle
}

fn is_unmerged_tip_toward(state: BlockState, direction: Direction, block: Block) -> bool {
    is_unmerged_tip(state) && tip(state) == Some(direction) && state.block() == block
}

pub(in crate::world) fn find_vertical(
    level: &Level,
    pos: Pos,
    direction: Direction,
    path: impl Fn(Pos, BlockState) -> bool,
    target: impl Fn(BlockState) -> bool,
    max_steps: i32,
) -> Option<Pos> {
    let mut at = pos;
    for _ in 1..max_steps {
        at = direction.relative(at);
        let state = level.block(at);
        if target(state) {
            return Some(at);
        }
        if !level.is_inside_build_height(at[1]) || !path(at, state) {
            return None;
        }
    }
    None
}

pub(in crate::world) fn find_tip(level: &Level, state: BlockState, pos: Pos, max_steps: i32, include_merged: bool) -> Option<Pos> {
    let reached = |candidate: BlockState| if include_merged { is_tip(candidate) } else { is_unmerged_tip(candidate) };
    if reached(state) {
        return Some(pos);
    }
    let direction = tip(state)?;
    let path = |_: Pos, candidate: BlockState| candidate.block() == state.block() && tip(candidate) == Some(direction);
    find_vertical(level, pos, direction, path, reached, max_steps)
}

pub(in crate::world) fn find_root(level: &Level, state: BlockState, pos: Pos, max_steps: i32) -> Option<Pos> {
    let direction = tip(state)?;
    let path = |_: Pos, candidate: BlockState| candidate.block() == state.block() && tip(candidate) == Some(direction);
    find_vertical(level, pos, direction.opposite(), path, |candidate| candidate.block() != state.block(), max_steps)
}

impl Level {
    pub(in crate::world) fn speleothem_tick(&mut self, state: BlockState, pos: Pos) {
        if pointing(state, Direction::Up) && survives(self, state, pos) == Some(false) {
            self.destroy_block(pos, true, UPDATE_LIMIT);
            return;
        }
        self.spawn_falling_stalactite(state, pos);
    }

    fn spawn_falling_stalactite(&mut self, state: BlockState, pos: Pos) {
        let mut fall_pos = pos;
        let mut fall_state = state;
        while pointing(fall_state, Direction::Down) {
            if is_tip(fall_state) {
                let size = (1 + pos[1] - fall_pos[1]).max(MIN_DAMAGE_SIZE);
                self.fall(fall_state, fall_pos, Some((DAMAGE_PER_SIZE * size as f32, MAX_DAMAGE)), true);
                break;
            }
            self.fall(fall_state, fall_pos, None, true);
            fall_pos = Direction::Down.relative(fall_pos);
            fall_state = self.block(fall_pos);
        }
    }
}

impl Level {
    pub(in crate::world) fn icicle_random_tick(&mut self, state: BlockState, pos: Pos) {
        let start = is_stalactite_start(self, state, pos) || is_stalagmite_start(self, state, pos);
        if start || !self.icicle_would_melt(pos) {
            self.speleothem_random_tick(state, pos);
            return;
        }
        let below_air = self.block(Direction::Down.relative(pos)).is_air();
        if !pointing(state, Direction::Up) && (!is_tip(state) || below_air) {
            self.spawn_falling_stalactite(state, pos);
        } else {
            self.destroy_block(pos, true, UPDATE_LIMIT);
        }
    }

    fn icicle_would_melt(&self, pos: Pos) -> bool {
        let below = Direction::Down.relative(pos);
        self.block_flag(WATER_EVAPORATES, pos)
            || self.block_light(pos) > ICICLE_MELTING_LIGHT
            || has_tag(self.block(below), MELTS_ICICLE_ABOVE)
            || has_tag(self.block(Direction::Down.relative(below)), MELTS_ICICLE_ABOVE)
    }

    pub(in crate::world) fn speleothem_random_tick(&mut self, state: BlockState, pos: Pos) {
        if self.random.next_float() < GROWTH_CHANCE && is_stalactite_start(self, state, pos) {
            self.grow_speleothem(state, pos);
        }
    }

    fn grow_speleothem(&mut self, state: BlockState, pos: Pos) {
        let block = state.block();
        let Some((grows_on, max_length)) = block.speleothem_growth() else {
            return;
        };
        if !self.can_grow_speleothem(block, grows_on, pos, state) {
            return;
        }
        let Some(tip_pos) = find_tip(self, state, pos, max_length, false) else {
            return;
        };
        let tip_state = self.block(tip_pos);
        if !is_free_hanging_stalactite(tip_state) || !self.can_tip_grow(tip_state, tip_pos) {
            return;
        }
        let directions: &[Direction] = if is_icicle(block) { &ICICLE_GROWTH } else { &NATURAL_GROWTH };
        match directions[self.random.next_int_bounded(directions.len() as i32) as usize] {
            Direction::Down => self.grow_speleothem_toward(block, tip_pos, Direction::Down),
            _ => self.grow_stalagmite_below(block, tip_pos),
        }
    }

    fn can_grow_speleothem(&self, block: Block, grows_on: Block, pos: Pos, state: BlockState) -> bool {
        let above = Direction::Up.relative(pos);
        if self.block(above).block() != grows_on {
            return false;
        }
        if is_icicle(block) {
            return !self.icicle_would_melt(pos) && is_stalactite(state);
        }
        if block.random_tick_rule() != RandomTickRule::PointedDripstone {
            return true;
        }
        let fluid = self.block(Direction::Up.relative(above)).fluid_state();
        fluid.kind() == water() && fluid.is_source()
    }

    fn can_tip_grow(&self, tip_state: BlockState, tip_pos: Pos) -> bool {
        let Some(direction) = tip(tip_state) else {
            return false;
        };
        let next = self.block(direction.relative(tip_pos));
        if !next.fluid_state().is_empty() {
            return false;
        }
        next.is_air() || is_unmerged_tip_toward(next, direction.opposite(), tip_state.block())
    }

    fn grow_speleothem_toward(&mut self, block: Block, from: Pos, direction: Direction) {
        let target = direction.relative(from);
        let existing = self.block(target);
        if is_unmerged_tip_toward(existing, direction.opposite(), block) && !is_icicle(block) {
            self.merge_tips(block, existing, target);
        } else if existing.is_air() || existing.block() == *WATER_BLOCK {
            self.create_speleothem(block, target, direction, TIP);
        }
    }

    fn merge_tips(&mut self, block: Block, tip_state: BlockState, tip_pos: Pos) {
        let (stalactite, stalagmite) = if tip(tip_state) == Some(Direction::Up) {
            (Direction::Up.relative(tip_pos), tip_pos)
        } else {
            (tip_pos, Direction::Down.relative(tip_pos))
        };
        self.create_speleothem(block, stalactite, Direction::Down, TIP_MERGE);
        self.create_speleothem(block, stalagmite, Direction::Up, TIP_MERGE);
    }

    fn create_speleothem(&mut self, block: Block, pos: Pos, direction: Direction, thickness: &str) {
        let pointed = with(block.default_state(), TIP_DIRECTION, direction.name());
        let shaped = with(pointed, THICKNESS, thickness);
        let state = with_bool(shaped, WATERLOGGED, self.fluid(pos).kind() == water());
        self.set_block(pos, state, UPDATE_ALL);
    }

    fn grow_stalagmite_below(&mut self, block: Block, above: Pos) {
        let mut pos = above;
        for _ in 0..STALAGMITE_SEARCH {
            pos = Direction::Down.relative(pos);
            let state = self.block(pos);
            if !state.fluid_state().is_empty() {
                return;
            }
            if is_unmerged_tip_toward(state, Direction::Up, block) && self.can_tip_grow(state, pos) {
                self.grow_speleothem_toward(block, pos, Direction::Up);
                return;
            }
            let below = Direction::Down.relative(pos);
            if valid_placement(self, block, pos, Direction::Up) && !self.fluid(below).kind().is_water() {
                self.grow_speleothem_toward(block, below, Direction::Up);
                return;
            }
            if block.random_tick_rule() == RandomTickRule::PointedDripstone && !self.can_drip_through(pos, state) {
                return;
            }
        }
    }
}
