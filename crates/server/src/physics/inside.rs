use calcite_data::{BlockState, FluidType, InsideShape};
use calcite_physics::{
    Aabb, CollisionContext, FluidState, VoxelShape, axis_step_order, blocks_intersected_between, box_shape, collided_along_vector,
    collision_shape, or, outline_shape,
};

use super::Dimensions;
use super::level::LevelView;
use crate::world::portal_kind::resets_player_fall;
use crate::world::{BlockIntersection, ChunkState, World};

const MAX_ITERATIONS: i32 = 16;
const DEFLATE: f32 = 1.0e-5;
const MAX_MOVEMENTS: usize = 100;
const FAR: f64 = 0.999_990_000_000_252_6;
const SAME_END: f32 = 9.999_999_4e-11;
const CURSOR_CAPACITY: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Movement {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub original: Option<[f64; 3]>,
}

#[derive(Clone, Copy, Debug)]
pub struct Intersection {
    pub pos: [i32; 3],
    pub state: BlockState,
    pub step: i32,
    pub block: bool,
    pub fluid: bool,
    pub precise: bool,
    pub centered: bool,
    pub cursor: [i32; 3],
}

#[derive(Default)]
pub struct Crossing {
    pub resets_fall: bool,
    pub fluids: Vec<FluidType>,
}

pub struct Walker<'a> {
    pub world: &'a World,
    pub level: usize,
    pub size: Dimensions,
    pub context: &'a CollisionContext,
}

pub fn record_movement(movements: &mut Vec<Movement>, movement: Movement) {
    if movements.len() >= MAX_MOVEMENTS {
        let first = movements.remove(0);
        let second = movements.remove(0);
        movements.insert(0, Movement { from: first.from, to: second.to, original: None });
    }
    movements.push(movement);
}

pub fn final_movements(mut movements: Vec<Movement>, old: [f64; 3], position: [f64; 3]) -> Vec<Movement> {
    match movements.last() {
        None => movements.push(Movement { from: old, to: position, original: None }),
        Some(last) => {
            let gap: f64 = (0..3).map(|axis| (last.to[axis] - position[axis]) * (last.to[axis] - position[axis])).sum();
            if gap > f64::from(SAME_END) {
                movements.push(Movement { from: last.to, to: position, original: None });
            }
        }
    }
    movements
}

impl Walker<'_> {
    pub fn quiet_chunk(&self, movements: &[Movement]) -> Option<(i32, i32)> {
        if movements.is_empty() || self.world.levels[self.level].watches_block_intersections() {
            return None;
        }
        let mut low = [i32::MAX; 3];
        let mut high = [i32::MIN; 3];
        for position in movements.iter().flat_map(|movement| [movement.from, movement.to]) {
            let area = self.size.area(position);
            for axis in 0..3 {
                low[axis] = low[axis].min(area.min[axis].floor() as i32 - 1);
                high[axis] = high[axis].max(area.max[axis].floor() as i32 + 1);
            }
        }
        let chunk = (low[0] >> 4, low[2] >> 4);
        if chunk != (high[0] >> 4, high[2] >> 4) {
            return None;
        }
        let ChunkState::Loaded(loaded) = self.world.chunk(self.level, chunk.0, chunk.1) else {
            return None;
        };
        let lowest = loaded.min_y >> 4;
        let busy = ((low[1] >> 4)..=(high[1] >> 4)).any(|section| {
            usize::try_from(section - lowest).ok().and_then(|index| loaded.sections.get(index)).is_some_and(|section| section.has_inside_effects())
        });
        (!busy).then_some(chunk)
    }

    pub fn intersections(&self, movements: &[Movement]) -> Vec<Intersection> {
        let mut visited = Vec::new();
        let mut inside = Vec::new();
        for movement in movements {
            let delta = [0, 1, 2].map(|axis| movement.to[axis] - movement.from[axis]);
            let mut left = MAX_ITERATIONS;
            match movement.original {
                Some(original) if delta.iter().map(|value| value * value).sum::<f64>() > 0.0 => {
                    let mut pos = movement.from;
                    for axis in axis_step_order(original) {
                        if delta[axis] != 0.0 {
                            let mut to = pos;
                            to[axis] += delta[axis];
                            left -= self.walk((pos, to), left, &mut visited, &mut inside);
                            pos = to;
                        }
                    }
                }
                _ => left -= self.walk((movement.from, movement.to), MAX_ITERATIONS, &mut visited, &mut inside),
            }
            if left <= 0 {
                self.walk((movement.to, movement.to), 1, &mut visited, &mut inside);
            }
        }
        inside
    }

    fn walk(&self, (from, to): ([f64; 3], [f64; 3]), max: i32, visited: &mut Vec<[i32; 3]>, inside: &mut Vec<Intersection>) -> i32 {
        let view = LevelView { world: self.world, level: self.level };
        let at_target = self.size.area(to).deflate(f64::from(DEFLATE));
        let distance: f64 = (0..3).map(|axis| (to[axis] - from[axis]) * (to[axis] - from[axis])).sum();
        let far = distance > FAR * FAR;
        let start = self.size.area(from);
        let travel = [0, 1, 2].map(|axis| to[axis] - from[axis]);
        let mut iterations = 0;
        let mut cursors = Vec::with_capacity(CURSOR_CAPACITY);
        let found = inside.len();
        let mut loops = Vec::new();
        let level = &self.world.levels[self.level];
        let debug = level.watches_block_intersections();
        blocks_intersected_between(from, to, &at_target, &mut |pos, step, cursor| {
            if step >= max {
                return false;
            }
            iterations = step;
            let state = view.world.block_state(view.level, pos);
            if state.is_air() {
                if debug {
                    level.note_block_intersection(pos, BlockIntersection::InAir);
                }
                return true;
            }
            let block = match state.block().inside_shape() {
                InsideShape::Block => true,
                InsideShape::Outline => {
                    let shape = outline_shape(state, &view, pos, &CollisionContext::empty()).moved_to_block(pos);
                    collided_along_vector(&start, travel, shape.boxes())
                }
                InsideShape::PowderSnow => {
                    let shape = collision_shape(state, &view, pos, self.context);
                    shape.is_empty() || shape.is_block() || collided_along_vector(&start, travel, shape.moved_to_block(pos).boxes())
                }
                InsideShape::Boxes => {
                    let parts = state.inside_boxes().iter().map(|part| {
                        Aabb::new([part[0], part[1], part[2]], [part[3], part[4], part[5]]).moved_to_block(pos)
                    });
                    collided_along_vector(&start, travel, parts)
                }
            };
            let fluid = FluidState::of(state)
                .area(&view, pos)
                .is_some_and(|area| collided_along_vector(&start, travel, [area]));
            if (block || fluid) && !visited.contains(&pos) {
                visited.push(pos);
                let precise = far || at_target.intersects(&Aabb::of_block(pos));
                let centered = block && state.resets_fall_damage() && self.inside_shape(&view, state, pos).clip(from, to, pos).is_some();
                inside.push(Intersection { pos, state, step, block, fluid, precise, centered, cursor: pos });
                loops.push(cursor);
                if debug {
                    level.note_block_intersection(pos, if fluid { BlockIntersection::InFluid } else { BlockIntersection::InBlock });
                }
            }
            true
        }, &mut cursors);
        for (intersection, cursor) in inside[found..].iter_mut().zip(loops) {
            intersection.cursor = cursors[cursor];
        }
        iterations + 1
    }

    pub fn crossing(&self, (from, to): ([f64; 3], [f64; 3]), instant_nether_portals: bool) -> Crossing {
        let view = LevelView { world: self.world, level: self.level };
        let start = self.size.area(from);
        let travel = [0, 1, 2].map(|axis| to[axis] - from[axis]);
        let mut crossing = Crossing::default();
        let mut cursors = Vec::with_capacity(CURSOR_CAPACITY);
        blocks_intersected_between(from, to, &self.size.area(to), &mut |pos, _, _| {
            let state = view.world.block_state(view.level, pos);
            if resets_player_fall(state, instant_nether_portals) || state.resets_fall_damage() && self.inside_shape(&view, state, pos).clip(from, to, pos).is_some() {
                crossing.resets_fall = true;
            }
            if FluidState::of(state).area(&view, pos).is_some_and(|area| collided_along_vector(&start, travel, [area])) {
                crossing.fluids.push(state.fluid_state().kind());
            }
            true
        }, &mut cursors);
        crossing
    }

    fn inside_shape(&self, view: &LevelView, state: BlockState, pos: [i32; 3]) -> VoxelShape {
        match state.block().inside_shape() {
            InsideShape::Block => VoxelShape::block(),
            InsideShape::Outline => outline_shape(state, view, pos, &CollisionContext::empty()),
            InsideShape::PowderSnow => collision_shape(state, view, pos, self.context),
            InsideShape::Boxes => state.inside_boxes().iter().fold(VoxelShape::empty(), |shape, part| {
                or(&shape, &box_shape([part[0], part[1], part[2]], [part[3], part[4], part[5]]))
            }),
        }
    }
}
