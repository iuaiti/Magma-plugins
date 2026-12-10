use crate::items::{AttributeEffect, EntityEffect, LevelValue};
use crate::loot_kinds::FloatProvider;
use crate::FluidStateTest;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PositionKind {
    EntityPosition,
    InBoundingBox,
}

pub struct PositionSource {
    pub kind: PositionKind,
    pub offset: f32,
    pub scale: f32,
}

pub struct VelocitySource {
    pub movement_scale: f32,
    pub base: FloatProvider,
}

pub struct ParticleSpawn {
    pub particle: &'static str,
    pub horizontal: PositionSource,
    pub vertical: PositionSource,
    pub horizontal_velocity: VelocitySource,
    pub vertical_velocity: VelocitySource,
    pub speed: FloatProvider,
}

pub enum DiskTest {
    All(&'static [DiskTest]),
    BlockTag { offset: [i32; 3], tag: &'static str },
    Blocks { offset: [i32; 3], blocks: &'static [u32] },
    Fluids { offset: [i32; 3], fluids: &'static [u32], state: FluidStateTest },
    Unobstructed { offset: [i32; 3] },
}

pub struct Disk {
    pub radius: LevelValue,
    pub height: LevelValue,
    pub offset: [i32; 3],
    pub predicate: Option<DiskTest>,
    pub block: u32,
    pub properties: &'static [(&'static str, &'static str)],
    pub game_event: Option<&'static str>,
}

pub enum LocationCondition {
    All(&'static [LocationCondition]),
    Any(&'static [LocationCondition]),
    Not(&'static LocationCondition),
    Active(bool),
    Chance(LevelValue),
    OnGround(bool),
    Flying(bool),
    InVehicle,
    AffectedBy(&'static str),
    HorizontalSpeedAtLeast(f64),
    EveryTicks(i32),
    Loot(&'static str),
}

pub enum LocationPart {
    Attribute(AttributeEffect),
    Entity(EntityEffect),
}

pub struct LocationEffect {
    pub requirement: LocationCondition,
    pub parts: &'static [LocationPart],
    pub key: usize,
}
