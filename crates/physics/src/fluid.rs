use std::sync::OnceLock;

use calcite_data::{BlockState, tags};

use crate::aabb::Aabb;
use crate::getter::BlockGetter;
use crate::shape::{VoxelShape, box_shape};
use crate::tables::STATE_SHAPES;

const FLUID_REGISTRY: &str = "minecraft:fluid";
const EMPTY: u8 = 0;
const WATER: u8 = 1;
const LAVA: u8 = 2;
const LEVELS: usize = 9;
const HEIGHT_STEPS: f32 = 9.0;

static SHAPES: [OnceLock<VoxelShape>; 2 * LEVELS] = [const { OnceLock::new() }; 2 * LEVELS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FluidState {
    pub fluid: u8,
    pub amount: u8,
    pub source: bool,
    family: u8,
}

impl FluidState {
    pub fn of(state: BlockState) -> FluidState {
        let packed = STATE_SHAPES[usize::from(state.id())].fluid;
        FluidState { fluid: (packed & 0xff) as u8, amount: (packed >> 8 & 15) as u8, source: packed >> 12 & 1 == 1, family: (packed >> 13) as u8 }
    }

    pub fn is_empty(self) -> bool {
        self.family == EMPTY
    }

    pub fn is_water(self) -> bool {
        self.family == WATER
    }

    pub fn is_lava(self) -> bool {
        self.family == LAVA
    }

    pub fn is_same(self, other: FluidState) -> bool {
        self.family == other.family
    }

    pub fn is_in(self, tag: &str) -> bool {
        !self.is_empty() && tags().get(FLUID_REGISTRY, tag).is_some_and(|fluids| fluids.contains(&u32::from(self.fluid)))
    }

    pub fn is_source_of(self, tag: &str) -> bool {
        self.source && self.is_in(tag)
    }

    pub fn own_height(self) -> f32 {
        f32::from(self.amount) / HEIGHT_STEPS
    }

    pub fn height(self, getter: &impl BlockGetter, [x, y, z]: [i32; 3]) -> f32 {
        if self.is_same(FluidState::of(getter.block_state([x, y + 1, z]))) { 1.0 } else { self.own_height() }
    }

    pub fn area(self, getter: &impl BlockGetter, pos: [i32; 3]) -> Option<Aabb> {
        if self.is_empty() {
            return None;
        }
        let low = pos.map(f64::from);
        Some(Aabb::new(low, [low[0] + 1.0, low[1] + f64::from(self.height(getter, pos)), low[2] + 1.0]))
    }
}

pub fn fluid_shape(fluid: FluidState, getter: &impl BlockGetter, [x, y, z]: [i32; 3]) -> VoxelShape {
    let family = match fluid.family {
        WATER => 0,
        LAVA => 1,
        _ => return VoxelShape::empty(),
    };
    let level = if fluid.source { 0 } else { usize::from(fluid.amount) };
    SHAPES[family * LEVELS + level]
        .get_or_init(|| {
            let above = FluidState::of(getter.block_state([x, y + 1, z]));
            let height = if fluid.is_same(above) { 1.0 } else { fluid.own_height() };
            box_shape([0.0; 3], [1.0, f64::from(height), 1.0])
        })
        .clone()
}
