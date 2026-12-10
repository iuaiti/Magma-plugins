use calcite_data::{DoubleBounds, IntBounds};
use super::tables::{BlockTest, EntityPredicate, StateTest, ToolTest};

pub enum EntityPart {
    Living,
    Flags(EntityFlags),
    Worn(WornSlot, ToolTest),
    Movement(Box<MovementTest>),
    PeriodicTick(i32),
    Team(Box<str>),
    Effects(Box<[EffectTest]>),
    Nbt(Box<calcite_nbt::Compound>),
    Passenger(Box<EntityPredicate>),
    Targeted(Box<EntityPredicate>),
    Tags(TagTest),
    Location(Box<LocationTest>),
    SteppingOn(Box<LocationTest>),
    MovementAffectedBy(Box<LocationTest>),
    Slots(Box<[(&'static [i32], ToolTest)]>),
    Player(Box<super::players::PlayerTest>),
    Lightning(Box<super::players::LightningTest>),
    Predicates(Box<[calcite_items::ItemTest]>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WornSlot {
    Chest,
    Legs,
    Feet,
    Body,
    Saddle,
    Offhand,
}

#[derive(Default)]
pub struct EntityFlags {
    pub on_ground: Option<bool>,
    pub on_fire: Option<bool>,
    pub crouching: Option<bool>,
    pub sprinting: Option<bool>,
    pub swimming: Option<bool>,
    pub flying: Option<bool>,
    pub baby: Option<bool>,
    pub in_water: Option<bool>,
    pub fall_flying: Option<bool>,
}

pub struct MovementTest {
    pub x: DoubleBounds,
    pub y: DoubleBounds,
    pub z: DoubleBounds,
    pub speed: DoubleBounds,
    pub horizontal_speed: DoubleBounds,
    pub vertical_speed: DoubleBounds,
    pub fall_distance: DoubleBounds,
}

pub struct EffectTest {
    pub effect: u32,
    pub amplifier: IntBounds,
    pub duration: IntBounds,
    pub ambient: Option<bool>,
    pub visible: Option<bool>,
}

pub struct TagTest {
    pub any_of: Option<Box<[Box<str>]>>,
    pub all_of: Option<Box<[Box<str>]>>,
    pub none_of: Option<Box<[Box<str>]>>,
}

#[derive(Default)]
pub struct LocationTest {
    pub position: Option<[DoubleBounds; 3]>,
    pub biomes: Option<Box<[u32]>>,
    pub structures: Option<Box<[u16]>>,
    pub dimension: Option<Box<str>>,
    pub smokey: Option<bool>,
    pub light: Option<IntBounds>,
    pub block: Option<BlockTest>,
    pub fluid: Option<FluidTest>,
    pub can_see_sky: Option<bool>,
}

pub struct FluidTest {
    pub fluids: Option<Box<[u32]>>,
    pub properties: Option<StateTest>,
}
