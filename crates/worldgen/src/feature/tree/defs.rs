use calcite_data::Direction;

use crate::feature::defs::{BlockSet, FeatureId, IntDef, ProviderDef};

pub struct TreeDef {
    pub trunk_provider: ProviderDef,
    pub trunk: TrunkDef,
    pub foliage_provider: ProviderDef,
    pub foliage: FoliageDef,
    pub roots: Option<RootsDef>,
    pub size: SizeDef,
    pub decorators: &'static [DecoratorDef],
    pub ignore_vines: bool,
    pub below_trunk: ProviderDef,
}

pub struct TrunkDef {
    pub base_height: i32,
    pub rand_a: i32,
    pub rand_b: i32,
    pub kind: TrunkKind,
}

pub enum TrunkKind {
    Straight {
        width: IntDef,
    },
    Forking,
    Giant,
    MegaJungle,
    DarkOak,
    Fancy,
    Bending {
        min_height_for_leaves: i32,
        bend_length: IntDef,
    },
    UpwardsBranching {
        extra_branch_steps: IntDef,
        branch_chance: f32,
        extra_branch_length: IntDef,
        can_grow_through: BlockSet,
    },
    Cherry {
        branch_count: IntDef,
        horizontal_length: IntDef,
        start_offset: [i32; 2],
        end_offset: IntDef,
    },
    Poplar {
        above_branches: IntDef,
        branch_amount: IntDef,
    },
}

pub struct FoliageDef {
    pub radius: IntDef,
    pub offset: IntDef,
    pub kind: FoliageKind,
}

pub enum FoliageKind {
    Blob(i32),
    Bush(i32),
    Fancy(i32),
    Jungle(i32),
    Acacia,
    DarkOak,
    Spruce(IntDef),
    Pine(IntDef),
    MegaPine(IntDef),
    RandomSpread { height: IntDef, attempts: i32 },
    Cherry { height: IntDef, wide_bottom_hole: f32, corner_hole: f32, hanging: f32, hanging_extension: f32 },
    Poplar { height: IntDef, side_hole: f32 },
}

pub struct RootsDef {
    pub trunk_offset_y: IntDef,
    pub provider: ProviderDef,
    pub above: Option<(ProviderDef, f32)>,
    pub can_grow_through: BlockSet,
    pub muddy_roots_in: BlockSet,
    pub muddy_provider: ProviderDef,
    pub max_width: i32,
    pub max_length: i32,
    pub skew_chance: f32,
}

pub struct SizeDef {
    pub min_clipped_height: Option<i32>,
    pub limit: i32,
    pub upper_limit: Option<i32>,
    pub lower: i32,
    pub middle: i32,
    pub upper: i32,
}

pub enum DecoratorDef {
    Beehive(f32),
    Cocoa(f32),
    LeaveVine(f32),
    TrunkVine,
    AlterGround(ProviderDef),
    AttachedToLeaves {
        chance: f32,
        exclusion_xz: i32,
        exclusion_y: i32,
        provider: ProviderDef,
        required_empty: i32,
        directions: &'static [Direction],
    },
    AttachedToLogs {
        chance: f32,
        provider: ProviderDef,
        directions: &'static [Direction],
    },
    PlaceOnGround {
        tries: i32,
        radius: i32,
        height: i32,
        provider: ProviderDef,
    },
    PaleMoss {
        leaves: f32,
        trunk: f32,
        ground: f32,
        patch: FeatureId,
    },
    CreakingHeart(f32),
    ShelfMushroom(f32),
}

pub struct FallenTreeDef {
    pub trunk_provider: ProviderDef,
    pub log_length: IntDef,
    pub stump: &'static [DecoratorDef],
    pub log: &'static [DecoratorDef],
}
