use super::{EPSILON, VoxelShape};
use crate::aabb::Aabb;
use calcite_math::{java_max, java_min};

impl VoxelShape {
    pub fn collide(&self, axis: usize, moving: &Aabb, distance: f64) -> f64 {
        if self.is_empty() {
            return distance;
        }
        if distance.abs() < EPSILON {
            return 0.0;
        }
        if self.is_moved_unit_cube() {
            return self.collide_cube(axis, moving, distance);
        }
        let (b_axis, c_axis) = ((axis + 1) % 3, (axis + 2) % 3);
        let max_a = moving.max[axis];
        let min_a = moving.min[axis];
        let low = |axis: usize| self.find_index(axis, moving.min[axis] + EPSILON).max(0);
        let high = |axis: usize| (self.find_index(axis, moving.max[axis] - EPSILON) + 1).min(self.size(axis));
        let (b_min, b_max, c_min, c_max) = (low(b_axis), high(b_axis), low(c_axis), high(c_axis));
        let slice_has_full = |a: i32| {
            (b_min..b_max).any(|b| {
                (c_min..c_max).any(|c| {
                    let mut cell = [0; 3];
                    cell[axis] = a;
                    cell[b_axis] = b;
                    cell[c_axis] = c;
                    self.is_full_wide(cell)
                })
            })
        };
        if distance > 0.0 {
            let a_max = self.find_index(axis, max_a - EPSILON);
            if let Some(a) = (a_max + 1..self.size(axis)).find(|&a| slice_has_full(a)) {
                let reach = self.coord(axis, a as usize) - max_a;
                return if reach >= -EPSILON { java_min(distance, reach) } else { distance };
            }
        } else if distance < 0.0 {
            let a_min = self.find_index(axis, min_a + EPSILON);
            if let Some(a) = (0..a_min).rev().find(|&a| slice_has_full(a)) {
                let reach = self.coord(axis, a as usize + 1) - min_a;
                return if reach <= EPSILON { java_max(distance, reach) } else { distance };
            }
        }
        distance
    }
}

impl VoxelShape {
    fn collide_cube(&self, axis: usize, moving: &Aabb, distance: f64) -> f64 {
        let overlaps = |other: usize| moving.min[other] + EPSILON < self.coord(other, 1) && moving.max[other] - EPSILON >= self.coord(other, 0);
        if !overlaps((axis + 1) % 3) || !overlaps((axis + 2) % 3) {
            return distance;
        }
        if distance > 0.0 && moving.max[axis] - EPSILON < self.coord(axis, 0) {
            let reach = self.coord(axis, 0) - moving.max[axis];
            return if reach >= -EPSILON { java_min(distance, reach) } else { distance };
        }
        if distance < 0.0 && moving.min[axis] + EPSILON >= self.coord(axis, 1) {
            let reach = self.coord(axis, 1) - moving.min[axis];
            return if reach <= EPSILON { java_max(distance, reach) } else { distance };
        }
        distance
    }
}

pub fn collide_all<'a>(axis: usize, moving: &Aabb, shapes: impl IntoIterator<Item = &'a VoxelShape>, mut distance: f64) -> f64 {
    for shape in shapes {
        if distance.abs() < EPSILON {
            return 0.0;
        }
        distance = shape.collide(axis, moving, distance);
    }
    distance
}
