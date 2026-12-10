use crate::generated::{BLOCK_INSIDES, INSIDE_BOXES};
use crate::{Block, BlockState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsideRule {
    None,
    Fire,
    Web,
    SweetBerryBush,
    PowderSnow,
    Honey,
    BubbleColumn,
    Cactus,
    WitherRose,
    Campfire,
    PressurePlate,
    Tripwire,
    DetectorRail,
    EndPortal,
    NetherPortal,
    EndGateway,
    LavaCauldron,
    LayeredCauldron,
    Hopper,
    Frogspawn,
    LilyPad,
    BigDripleaf,
    Button,
    Crop,
    Eyeblossom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepRule {
    None,
    Magma,
    Slime,
    Shrieker,
    RedstoneOre,
    TurtleEgg,
    SculkSensor,
    BrittleIce,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsideShape {
    Block,
    Outline,
    PowderSnow,
    Boxes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlateKind {
    None,
    Everything,
    Mobs,
    Weighted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plate {
    pub kind: PlateKind,
    pub pressed_ticks: i32,
    pub click_on: i32,
    pub click_off: i32,
    pub max_weight: i32,
}

pub(crate) struct BlockInside {
    pub(crate) inside: InsideRule,
    pub(crate) step: StepRule,
    pub(crate) shape: InsideShape,
    pub(crate) fire_damage: f32,
    pub(crate) plate: Plate,
}

impl Block {
    pub fn inside_rule(self) -> InsideRule {
        self.inside().inside
    }

    pub fn step_rule(self) -> StepRule {
        self.inside().step
    }

    pub fn inside_shape(self) -> InsideShape {
        self.inside().shape
    }

    pub fn fire_damage(self) -> f32 {
        self.inside().fire_damage
    }

    pub fn plate(self) -> Plate {
        self.inside().plate
    }

    fn inside(self) -> &'static BlockInside {
        &BLOCK_INSIDES[usize::from(self.id())]
    }
}

impl BlockState {
    pub fn inside_boxes(self) -> &'static [[f64; 6]] {
        INSIDE_BOXES
            .binary_search_by_key(&self.id(), |(state, _)| *state)
            .map_or(&[], |index| INSIDE_BOXES[index].1)
    }
}
