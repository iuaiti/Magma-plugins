use crate::feature::defs::{BlockId, BlockSet, FloatDef, IntDef, PlacedId, PredicateDef, ProviderDef};

pub struct SpeleothemDef {
    pub base: BlockId,
    pub pointed: BlockId,
    pub replaceable: BlockSet,
    pub taller: f32,
    pub directional: f32,
    pub radius2: f32,
    pub radius3: f32,
}

pub struct ClusterDef {
    pub base: BlockId,
    pub pointed: BlockId,
    pub replaceable: BlockSet,
    pub search_range: i32,
    pub height: IntDef,
    pub radius: IntDef,
    pub max_height_diff: i32,
    pub height_deviation: i32,
    pub layer_thickness: IntDef,
    pub density: FloatDef,
    pub wetness: FloatDef,
    pub edge_chance: f32,
    pub edge_distance: i32,
    pub center_distance: i32,
    pub placement: ClusterPlacement,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClusterMode {
    FloorAndCeiling,
    FloorOnly,
    CeilingOnly,
}

pub struct ClusterPlacement {
    pub mode: ClusterMode,
    pub set_attached: bool,
    pub allow_water: bool,
}

pub struct LargeSpeleothemDef {
    pub base: BlockId,
    pub replaceable: BlockSet,
    pub search_range: i32,
    pub column_radius: IntDef,
    pub height_scale: FloatDef,
    pub radius_ratio: f32,
    pub stalactite_bluntness: FloatDef,
    pub stalagmite_bluntness: FloatDef,
    pub wind_speed: FloatDef,
    pub wind_radius: i32,
    pub wind_bluntness: f32,
}

pub struct CrevasseDef {
    pub max_width: i32,
    pub max_length: i32,
    pub min_footprint: i32,
    pub cursor_search_range: i32,
    pub column_search_range: i32,
    pub twistiness: f32,
    pub tapering: f32,
    pub turn_factor: f32,
    pub carve_depth: IntDef,
    pub fill_depth: IntDef,
    pub surface: ProviderDef,
    pub fill: ProviderDef,
    pub carvable: PredicateDef,
    pub barrier: PredicateDef,
}

pub struct PatchDef {
    pub waterlogged: bool,
    pub replaceable: BlockSet,
    pub ground: ProviderDef,
    pub vegetation: PlacedId,
    pub ceiling: bool,
    pub depth: IntDef,
    pub extra_bottom: f32,
    pub vertical_range: i32,
    pub vegetation_chance: f32,
    pub xz_radius: IntDef,
    pub extra_edge: f32,
}

pub struct RootSystemDef {
    pub tree: PlacedId,
    pub tree_space: i32,
    pub level_distance: i32,
    pub level_deviation: i32,
    pub root_radius: i32,
    pub root_replaceable: BlockSet,
    pub roots: ProviderDef,
    pub root_attempts: i32,
    pub column_max: i32,
    pub hanging_radius: i32,
    pub hanging_span: i32,
    pub hanging: ProviderDef,
    pub hanging_attempts: i32,
    pub water_allowed: i32,
    pub allowed: PredicateDef,
}

pub struct SculkPatchDef {
    pub charge_count: i32,
    pub amount_per_charge: i32,
    pub spread_attempts: i32,
    pub growth_rounds: i32,
    pub spread_rounds: i32,
}
