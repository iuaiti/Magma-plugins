use calcite_data::BlockState;
use calcite_random::RandomSource;

use super::super::Level;
use super::super::blocks::{Pos, UPDATE_ALL};
use super::super::interaction::{value, with, with_bool};
use super::known;

const FACING: &str = "facing";
const HALF: &str = "half";
const LOWER: &str = "lower";
const WATERLOGGED: &str = "waterlogged";
const UPDATE_CLIENTS_KNOWN_SHAPE: u32 = 18;
const HEIGHT: (i32, i32) = (2, 5);

fn above([x, y, z]: Pos) -> Pos {
    [x, y + 1, z]
}

impl Level {
    pub(super) fn big_dripleaf_can_grow(&self, pos: Pos) -> bool {
        let state = self.block(pos);
        self.is_inside_build_height(pos[1])
            && (state.is_air() || state.block() == known().water || state.block() == known().small_dripleaf)
    }

    pub(super) fn grow_big_dripleaf(&mut self, state: BlockState, pos: Pos) {
        let up = above(pos);
        if !self.big_dripleaf_can_grow(up) {
            return;
        }
        let facing = value(state, FACING).unwrap_or_default();
        self.place_dripleaf_part(known().big_dripleaf_stem, pos, facing);
        self.place_dripleaf_part(known().big_dripleaf, up, facing);
    }

    pub(super) fn big_dripleaf_stem_can_grow(&self, state: BlockState, pos: Pos) -> bool {
        self.dripleaf_head(state, pos).is_some_and(|head| self.big_dripleaf_can_grow(above(head)))
    }

    pub(super) fn grow_big_dripleaf_stem(&mut self, state: BlockState, pos: Pos) {
        let Some(head) = self.dripleaf_head(state, pos) else {
            return;
        };
        let facing = value(state, FACING).unwrap_or_default();
        self.place_dripleaf_part(known().big_dripleaf_stem, head, facing);
        self.place_dripleaf_part(known().big_dripleaf, above(head), facing);
    }

    fn dripleaf_head(&self, state: BlockState, pos: Pos) -> Option<Pos> {
        let mut forward = above(pos);
        while self.block(forward).block() == state.block() {
            forward = above(forward);
        }
        (self.block(forward).block() == known().big_dripleaf.block()).then_some(forward)
    }

    pub(super) fn small_dripleaf_has_other_half(&self, state: BlockState, [x, y, z]: Pos) -> bool {
        let lower = value(state, HALF) == Some(LOWER);
        let other = self.block([x, if lower { y + 1 } else { y - 1 }, z]);
        other.block() == state.block() && (value(other, HALF) == Some(LOWER)) != lower
    }

    pub(super) fn grow_small_dripleaf(&mut self, state: BlockState, [x, y, z]: Pos) {
        if !self.small_dripleaf_has_other_half(state, [x, y, z]) {
            return;
        }
        if value(state, HALF) != Some(LOWER) {
            let below = self.block([x, y - 1, z]);
            self.grow_small_dripleaf(below, [x, y - 1, z]);
            return;
        }
        let up = [x, y + 1, z];
        let left = self.block(up).fluid_state().legacy_block();
        self.set_block(up, left, UPDATE_CLIENTS_KNOWN_SHAPE);
        let facing = value(state, FACING).unwrap_or_default();
        self.place_dripleaf_with_random_height([x, y, z], facing);
    }

    fn place_dripleaf_with_random_height(&mut self, bottom: Pos, facing: &str) {
        let desired = self.random.next_int_bounded(HEIGHT.1 - HEIGHT.0 + 1) + HEIGHT.0;
        let mut height = 0;
        while height < desired && self.big_dripleaf_can_grow([bottom[0], bottom[1] + height, bottom[2]]) {
            height += 1;
        }
        let leaf_y = bottom[1] + height - 1;
        let mut pos = bottom;
        while pos[1] < leaf_y {
            self.place_dripleaf_part(known().big_dripleaf_stem, pos, facing);
            pos = above(pos);
        }
        self.place_dripleaf_part(known().big_dripleaf, pos, facing);
    }

    fn place_dripleaf_part(&mut self, part: BlockState, pos: Pos, facing: &str) {
        let water = self.block(pos).fluid().is_water_source();
        self.set_block(pos, with(with_bool(part, WATERLOGGED, water), FACING, facing), UPDATE_ALL);
    }
}
