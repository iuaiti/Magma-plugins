use calcite_data::{BlockState, RedstoneRule};
use calcite_physics::BlockEntityShape;

use super::super::Level;
use super::super::block_entities::{Data, MovingPiston};
use super::super::blocks::{Pos, UPDATE_ALL};
use super::super::interaction::{is_true, with_bool};
use super::pushing::PistonStep;

const PROGRESS_STEP: f32 = 0.5;
const DONE: f32 = 1.0;
const WATERLOGGED: &str = "waterlogged";
const SETTLE_FLAGS: u32 = 67;
const DESTROYED_SETTLE_FLAGS: u32 = 340;
const SHAPE_LIMIT: i32 = 512;

impl Level {
    pub(in crate::world) fn tick_moving_piston(&mut self, pos: Pos) -> Option<PistonStep> {
        let game_time = self.game_time();
        let mut piston = self.moving_piston(pos)?;
        piston.last_ticked = game_time;
        piston.progress_o = piston.progress;
        if piston.progress_o < DONE {
            self.store_moving_piston(pos, piston.clone());
            let new_progress = piston.progress + PROGRESS_STEP;
            return Some(PistonStep { pos, piston, new_progress });
        }
        self.settle_moving_piston(pos, &piston);
        None
    }

    pub fn advance_moving_piston(&mut self, step: &PistonStep) {
        if let Some(mut piston) = self.moving_piston(step.pos) {
            piston.progress = step.new_progress.min(DONE);
            self.store_moving_piston(step.pos, piston);
        }
    }

    pub fn block_entity_collision(&self, pos: Pos) -> Option<BlockEntityShape> {
        self.chunk_reads.volatile();
        let Some(Data::MovingPiston(piston)) = self.block_entity(pos).map(|entity| &entity.data) else {
            return self.shulker_collision(pos);
        };
        Some(BlockEntityShape::MovingPiston(calcite_physics::MovingPiston {
            moved_state: piston.moved,
            direction: piston.direction,
            extending: piston.extending,
            source: piston.source,
            progress: piston.progress,
            no_clip: self.piston_no_clip.get(),
        }))
    }

    fn settle_moving_piston(&mut self, pos: Pos, piston: &MovingPiston) {
        self.remove_block_entity(pos);
        if self.block(pos).block().redstone_rule() != RedstoneRule::MovingPiston {
            return;
        }
        let shaped = self.update_from_neighbour_shapes_ticking(piston.moved, pos);
        if shaped.is_air() {
            self.set_block(pos, piston.moved, DESTROYED_SETTLE_FLAGS);
            self.update_or_destroy(piston.moved, shaped, pos, UPDATE_ALL, SHAPE_LIMIT);
        } else {
            let settled = if is_true(shaped, WATERLOGGED) { with_bool(shaped, WATERLOGGED, false) } else { shaped };
            self.set_block(pos, settled, SETTLE_FLAGS);
            let orientation = self.initial_orientation(Some(piston.movement()), None);
            self.neighbor_changed_at(pos, settled.block(), orientation);
        }
    }

    pub(super) fn finish_moving_piston(&mut self, pos: Pos) {
        let Some(piston) = self.moving_piston(pos) else {
            return;
        };
        if piston.progress_o >= DONE {
            return;
        }
        self.remove_block_entity(pos);
        if self.block(pos).block().redstone_rule() != RedstoneRule::MovingPiston {
            return;
        }
        let settled = if piston.source {
            BlockState::AIR
        } else {
            self.update_from_neighbour_shapes_ticking(piston.moved, pos)
        };
        self.set_block(pos, settled, UPDATE_ALL);
        let orientation = self.initial_orientation(Some(piston.movement()), None);
        self.neighbor_changed_at(pos, settled.block(), orientation);
    }

    pub(super) fn moving_piston(&self, pos: Pos) -> Option<MovingPiston> {
        match self.block_entity(pos).map(|entity| &entity.data) {
            Some(Data::MovingPiston(piston)) => Some(piston.clone()),
            _ => None,
        }
    }

    fn store_moving_piston(&mut self, pos: Pos, piston: MovingPiston) {
        if let Some(entity) = self.block_entity_mut(pos)
            && let Data::MovingPiston(stored) = &mut entity.data
        {
            *stored = piston;
        }
    }
}
