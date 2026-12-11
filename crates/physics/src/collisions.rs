use crate::aabb::Aabb;
use crate::blocks::collision_always_empty;
use crate::context::CollisionContext;
use crate::getter::{BlockGetter, CollisionGetter, SectionShapes};
use crate::java::floor;
use crate::shape::{BoxShape, EPSILON, VoxelShape};
use crate::tuning::tuning;
use crate::vec::distance_squared;

const FACE: u8 = 1;
const EDGE: u8 = 2;
const CORNER: u8 = 3;
const CENTER: f64 = 0.5;

type CachedChunk<G> = Option<((i32, i32), Option<<G as CollisionGetter>::Chunk>)>;

pub struct BlockCollisions<'a, G: CollisionGetter> {
    getter: G,
    context: &'a CollisionContext,
    entity: BoxShape,
    origin: [i32; 3],
    size: [i64; 3],
    cursor: [i64; 3],
    cached: CachedChunk<G>,
    walk: Walk,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    Fresh,
    Every,
    Inner,
}

impl<'a, G: CollisionGetter> BlockCollisions<'a, G> {
    pub fn new(getter: G, context: &'a CollisionContext, area: Aabb) -> BlockCollisions<'a, G> {
        let low = |axis: usize| floor(area.min[axis] - EPSILON) - 1;
        let high = |axis: usize| floor(area.max[axis] + EPSILON) + 1;
        let origin = [low(0), low(1), low(2)];
        let size = [0, 1, 2].map(|axis| i64::from(high(axis)) - i64::from(origin[axis]) + 1);
        BlockCollisions {
            getter,
            context,
            entity: BoxShape::new(area),
            origin,
            size,
            cursor: [0; 3],
            cached: None,
            walk: Walk::Fresh,
        }
    }

    fn narrow(&mut self) {
        let high = [0, 1, 2].map(|axis| i64::from(self.origin[axis]) + self.size[axis] - 1);
        let one_section = (0..3).all(|axis| i64::from(self.origin[axis] >> 4) == high[axis] >> 4);
        self.walk = Walk::Every;
        if !one_section {
            return;
        }
        let chunk = self.chunk(self.origin[0], self.origin[2]);
        match chunk.map_or(SectionShapes::Air, |chunk| chunk.section_shapes(self.origin[1])) {
            SectionShapes::Air => self.cursor[2] = self.size[2],
            SectionShapes::Plain => {
                self.walk = Walk::Inner;
                self.origin = self.origin.map(|axis| axis + 1);
                self.size = self.size.map(|axis| axis - 2);
            }
            SectionShapes::Any => {}
        }
    }

    fn collide(&self, chunk: G::Chunk, pos: [i32; 3]) -> Option<([i32; 3], VoxelShape)> {
        let state = chunk.block_state(pos);
        if collision_always_empty(state) {
            return None;
        }
        let shape = self.context.collision_shape(state, &self.getter, pos);
        if shape.is_block() {
            let corner = pos.map(f64::from);
            return self.entity.area().intersects(&Aabb { min: corner, max: corner.map(|value| value + 1.0) }).then(|| (pos, shape.moved_to_block(pos)));
        }
        let moved = shape.moved_to_block(pos);
        (!moved.is_empty() && self.entity.overlaps(&moved)).then_some((pos, moved))
    }

    fn chunk(&mut self, x: i32, z: i32) -> Option<G::Chunk> {
        let key = (x >> 4, z >> 4);
        match self.cached {
            Some((cached_key, chunk)) if cached_key == key => chunk,
            _ => {
                let chunk = self.getter.chunk_for_collisions(key.0, key.1);
                self.cached = Some((key, chunk));
                chunk
            }
        }
    }

    fn skip_to_chunk_end(&mut self, x: i32) {
        self.cursor[0] = i64::from((x | 15) - self.origin[0]).min(self.size[0] - 1);
        self.advance();
    }

    fn advance(&mut self) {
        self.cursor[0] += 1;
        if self.cursor[0] == self.size[0] {
            self.cursor[0] = 0;
            self.cursor[1] += 1;
            if self.cursor[1] == self.size[1] {
                self.cursor[1] = 0;
                self.cursor[2] += 1;
            }
        }
    }
}

impl<G: CollisionGetter> Iterator for BlockCollisions<'_, G> {
    type Item = ([i32; 3], VoxelShape);

    fn next(&mut self) -> Option<Self::Item> {
        if self.walk == Walk::Fresh {
            self.narrow();
        }
        while self.cursor[2] < self.size[2] {
            let local = self.cursor;
            let pos = [0, 1, 2].map(|axis| self.origin[axis] + local[axis] as i32);
            if self.walk == Walk::Inner {
                self.advance();
                let Some((_, Some(chunk))) = self.cached else {
                    continue;
                };
                match self.collide(chunk, pos) {
                    Some(found) => return Some(found),
                    None => continue,
                }
            }
            let chunk = self.chunk(pos[0], pos[2]);
            let shapes = chunk.map_or(SectionShapes::Air, |chunk| chunk.section_shapes(pos[1]));
            let border_row = (1..3).any(|axis| local[axis] == 0 || local[axis] == self.size[axis] - 1);
            if shapes == SectionShapes::Air || shapes == SectionShapes::Plain && border_row {
                self.skip_to_chunk_end(pos[0]);
                continue;
            }
            self.advance();
            let kind = (0..3)
                .filter(|&axis| local[axis] == 0 || local[axis] == self.size[axis] - 1)
                .count() as u8;
            if kind == CORNER || kind != 0 && shapes == SectionShapes::Plain {
                continue;
            }
            let Some(chunk) = chunk else {
                continue;
            };
            let state = chunk.block_state(pos);
            if kind == FACE && !state.has_large_collision_shape() || kind == EDGE && state.block() != tuning().moving_piston {
                continue;
            }
            if let Some(found) = self.collide(chunk, pos) {
                return Some(found);
            }
        }
        None
    }
}

pub fn no_block_collision<G: CollisionGetter>(getter: G, context: &CollisionContext, area: Aabb) -> bool {
    BlockCollisions::new(getter, context, area).next().is_none()
}

pub fn find_supporting_block<G: CollisionGetter>(getter: G, context: &CollisionContext, area: Aabb, position: [f64; 3]) -> Option<[i32; 3]> {
    let mut best: Option<[i32; 3]> = None;
    let mut best_distance = f64::MAX;
    for (block, _) in BlockCollisions::new(getter, context, area) {
        let center = block.map(|value| f64::from(value) + CENTER);
        let distance = distance_squared(center, position);
        if distance < best_distance || distance == best_distance && best.is_none_or(|current| compare(current, block) < 0) {
            best = Some(block);
            best_distance = distance;
        }
    }
    best
}

fn compare([x, y, z]: [i32; 3], [other_x, other_y, other_z]: [i32; 3]) -> i32 {
    if y != other_y {
        y.wrapping_sub(other_y)
    } else if z != other_z {
        z.wrapping_sub(other_z)
    } else {
        x.wrapping_sub(other_x)
    }
}
