mod clip;
mod collide;
mod create;
mod face;
mod grid;
mod join;
mod merge;
mod overlap;

use std::borrow::Cow;
use std::sync::Arc;

use crate::aabb::Aabb;
use crate::java::floor;
use calcite_math::java_clamp;
use crate::tables::SHAPES;

pub use collide::collide_all;
pub use create::{box_shape, create};
pub use join::{BooleanOp, join, join_is_not_empty, join_unoptimized, or};
pub use overlap::BoxShape;

pub const EPSILON: f64 = 1.0e-7;

pub struct ShapeData {
    pub(crate) coords: [Cow<'static, [f64]>; 3],
    pub(crate) ranges: [bool; 3],
    pub(crate) cube: bool,
    pub(crate) sizes: [i32; 3],
    pub(crate) full: Cow<'static, [u64]>,
    pub(crate) first: [i32; 3],
    pub(crate) last: [i32; 3],
    pub(crate) empty: bool,
    pub(crate) boxes: Cow<'static, [Aabb]>,
}

impl ShapeData {
    fn is_full(&self, [x, y, z]: [i32; 3]) -> bool {
        let cell = ((x * self.sizes[1] + y) * self.sizes[2] + z) as usize;
        self.full[cell / 64] >> (cell % 64) & 1 == 1
    }
}

#[derive(Clone)]
enum Data {
    Static(&'static ShapeData),
    Shared(Arc<ShapeData>),
}

#[derive(Clone)]
pub struct VoxelShape {
    data: Data,
    offset: [f64; 3],
    moved: bool,
}

impl VoxelShape {
    pub fn empty() -> VoxelShape {
        VoxelShape::of_static(&SHAPES[0])
    }

    pub fn block() -> VoxelShape {
        VoxelShape::of_static(&SHAPES[1])
    }

    pub(crate) fn of_static(data: &'static ShapeData) -> VoxelShape {
        VoxelShape { data: Data::Static(data), offset: [0.0; 3], moved: false }
    }

    pub(crate) fn of_data(data: ShapeData) -> VoxelShape {
        VoxelShape { data: Data::Shared(Arc::new(data)), offset: [0.0; 3], moved: false }
    }

    pub(crate) fn data(&self) -> &ShapeData {
        match &self.data {
            Data::Static(data) => data,
            Data::Shared(data) => data,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.data().empty
    }

    pub(crate) fn is_moved_unit_cube(&self) -> bool {
        self.moved && matches!(self.data, Data::Static(data) if std::ptr::eq(data, &SHAPES[1]))
    }

    pub fn is_block(&self) -> bool {
        !self.moved && matches!(self.data, Data::Static(data) if std::ptr::eq(data, &SHAPES[1]))
    }

    pub fn same(&self, other: &VoxelShape) -> bool {
        let same_data = match (&self.data, &other.data) {
            (Data::Static(first), Data::Static(second)) => std::ptr::eq(*first, *second),
            (Data::Shared(first), Data::Shared(second)) => Arc::ptr_eq(first, second),
            _ => false,
        };
        same_data
            && self.moved == other.moved
            && (0..3).all(|axis| self.offset[axis].to_bits() == other.offset[axis].to_bits())
    }

    pub fn size(&self, axis: usize) -> i32 {
        self.data().sizes[axis]
    }

    pub fn coord(&self, axis: usize, index: usize) -> f64 {
        let value = self.data().coords[axis][index];
        if self.moved { value + self.offset[axis] } else { value }
    }

    pub fn coords(&self, axis: usize) -> impl ExactSizeIterator<Item = f64> + '_ {
        (0..self.data().coords[axis].len()).map(move |index| self.coord(axis, index))
    }

    pub fn is_point_range(&self, axis: usize) -> bool {
        !self.moved && self.data().ranges[axis]
    }

    pub fn is_cube(&self) -> bool {
        !self.moved && self.data().cube
    }

    pub fn first_full(&self, axis: usize) -> i32 {
        self.data().first[axis]
    }

    pub fn last_full(&self, axis: usize) -> i32 {
        self.data().last[axis]
    }

    pub fn is_full_wide(&self, cell: [i32; 3]) -> bool {
        let data = self.data();
        (0..3).all(|axis| cell[axis] >= 0 && cell[axis] < data.sizes[axis]) && data.is_full(cell)
    }

    pub fn find_index(&self, axis: usize, value: f64) -> i32 {
        let data = self.data();
        let size = data.sizes[axis];
        if data.cube && !self.moved {
            return floor(java_clamp(value * f64::from(size), -1.0, f64::from(size)));
        }
        let mut from = 0;
        let mut length = size + 1;
        while length > 0 {
            let half = length / 2;
            let middle = from + half;
            if value < self.coord(axis, middle as usize) {
                length = half;
            } else {
                from = middle + 1;
                length -= half + 1;
            }
        }
        from - 1
    }

    pub fn min(&self, axis: usize) -> f64 {
        let index = self.data().first[axis];
        if index >= self.size(axis) { f64::INFINITY } else { self.coord(axis, index as usize) }
    }

    pub fn max(&self, axis: usize) -> f64 {
        let index = self.data().last[axis];
        if index <= 0 { f64::NEG_INFINITY } else { self.coord(axis, index as usize) }
    }

    pub fn bounds(&self) -> Aabb {
        Aabb::new([0, 1, 2].map(|axis| self.min(axis)), [0, 1, 2].map(|axis| self.max(axis)))
    }

    pub fn boxes(&self) -> impl Iterator<Item = Aabb> + '_ {
        self.data().boxes.iter().map(move |corners| {
            if self.moved {
                Aabb::new(
                    [0, 1, 2].map(|axis| corners.min[axis] + self.offset[axis]),
                    [0, 1, 2].map(|axis| corners.max[axis] + self.offset[axis]),
                )
            } else {
                *corners
            }
        })
    }

    pub fn moved(&self, delta: [f64; 3]) -> VoxelShape {
        if self.is_empty() {
            return VoxelShape::empty();
        }
        let data = if self.moved { Data::Shared(Arc::new(self.materialized())) } else { self.data.clone() };
        VoxelShape { data, offset: delta, moved: true }
    }

    pub fn moved_to_block(&self, [x, y, z]: [i32; 3]) -> VoxelShape {
        self.moved([f64::from(x), f64::from(y), f64::from(z)])
    }

    fn materialized(&self) -> ShapeData {
        let data = self.data();
        ShapeData {
            coords: [0, 1, 2].map(|axis| Cow::Owned(self.coords(axis).collect())),
            ranges: [false; 3],
            cube: false,
            sizes: data.sizes,
            full: data.full.clone(),
            first: data.first,
            last: data.last,
            empty: data.empty,
            boxes: Cow::Owned(self.boxes().collect()),
        }
    }

    pub fn optimize(&self) -> VoxelShape {
        self.boxes()
            .fold(VoxelShape::empty(), |result, part| join_unoptimized(&result, &box_shape(part.min, part.max), BooleanOp::OR))
    }

    pub fn closest_point_to(&self, point: [f64; 3]) -> Option<[f64; 3]> {
        let mut closest: Option<[f64; 3]> = None;
        for part in self.boxes() {
            let candidate = [0, 1, 2].map(|axis| java_clamp(point[axis], part.min[axis], part.max[axis]));
            if closest.is_none_or(|best| crate::vec::distance_squared(point, candidate) < crate::vec::distance_squared(point, best)) {
                closest = Some(candidate);
            }
        }
        closest
    }
}
