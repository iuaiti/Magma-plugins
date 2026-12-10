use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use calcite_data::{Block, BlockState, Direction, FluidStateTest};
use calcite_random::LegacyRandom;

use crate::biome::Biome;
use crate::tables::features::{inline_feature_def, inline_placed_def};
use crate::tables::tables;
use crate::chunk::HeightmapKind;
use crate::definition::{Anchor, NoiseDef};
use crate::noise::{NoiseStack, NormalNoise};
use crate::feature::traits::FluidKind;
pub use crate::feature::cave_defs::{
    ClusterDef, ClusterMode, ClusterPlacement, CrevasseDef, LargeSpeleothemDef, PatchDef, RootSystemDef, SculkPatchDef, SpeleothemDef,
};
pub use crate::feature::template_defs::{FossilDef, TemplateEntryDef, TemplateFeatureDef};
pub use crate::feature::nether_defs::{ColumnsDef, FungusDef, NeighborSpreadDef, PatchySquareDef, PillarDef};
pub use crate::feature::tree::defs::{
    DecoratorDef, FallenTreeDef, FoliageDef, FoliageKind, RootsDef, SizeDef, TreeDef, TrunkDef, TrunkKind,
};
use crate::tags::{BlockTag, IdSet};

pub type FeatureId = u16;
pub type PlacedId = u16;

#[derive(Clone, Copy, Debug)]
pub struct StateId(pub BlockState);

#[derive(Clone, Copy, Debug)]
pub struct BlockId(pub Block);

#[derive(Clone, Copy, Debug)]
pub struct TagId(pub &'static TagCell);

pub struct TagCell {
    name: &'static str,
    tag: OnceLock<BlockTag>,
}

pub struct BlockSet {
    pub tag: Option<TagId>,
    pub blocks: &'static [BlockId],
}

pub struct Weighted<T: 'static> {
    pub entries: &'static [(T, i32)],
    pub total: i32,
}

pub use calcite_random::IntProvider as IntDef;

pub enum FloatDef {
    Constant(f32),
    Uniform { min: f32, max: f32 },
    ClampedNormal { mean: f32, deviation: f32, min: f32, max: f32 },
    Trapezoid { min: f32, max: f32, plateau: f32 },
}

pub enum HeightDef {
    Constant(Anchor),
    Uniform { min: Anchor, max: Anchor },
    Trapezoid { min: Anchor, max: Anchor, plateau: i32 },
    BiasedToBottom { min: Anchor, max: Anchor, inner: i32 },
    VeryBiasedToBottom { min: Anchor, max: Anchor, inner: i32 },
    WeightedList(Weighted<HeightDef>),
}

pub enum PredicateDef {
    True,
    Not(&'static PredicateDef),
    AllOf(&'static [PredicateDef]),
    AnyOf(&'static [PredicateDef]),
    MatchingBlocks { offset: [i32; 3], blocks: BlockSet },
    MatchingBlockTag { offset: [i32; 3], tag: TagId },
    MatchingFluids { offset: [i32; 3], fluids: IdSet<FluidKind>, state: FluidStateTest },
    Solid { offset: [i32; 3] },
    Replaceable { offset: [i32; 3] },
    InsideWorldBounds { offset: [i32; 3] },
    Unobstructed { offset: [i32; 3] },
    WouldSurvive { offset: [i32; 3], state: StateId },
    HasSturdyFace { offset: [i32; 3], direction: Direction },
    HeightRange { min: Anchor, max: Anchor },
    MatchingBiomes(IdSet<Biome>),
    VolumeMatch { min: [i32; 3], max: [i32; 3], predicate: &'static PredicateDef },
    BelowHeightmap(HeightmapKind),
}

pub enum RuleTestDef {
    AlwaysTrue,
    Tag(TagId),
    Block(BlockId),
    State(StateId),
    RandomBlock(BlockId, f32),
    RandomState(StateId, f32),
    Height { min: i32, max: i32 },
    Not(&'static RuleTestDef),
    AllOf(&'static [RuleTestDef]),
    AnyOf(&'static [RuleTestDef]),
}

pub enum ModifierDef {
    Biome,
    InSquare,
    Count(IntDef),
    CountOnEveryLayer(IntDef),
    Rarity(i32),
    RandomChance(f32),
    HeightRange(HeightDef),
    Heightmap(HeightmapKind),
    Filter(PredicateDef),
    SurfaceWaterDepth(i32),
    SurfaceRelative { heightmap: HeightmapKind, min: i32, max: i32 },
    NoiseBasedCount { ratio: i32, factor: f64, offset: f64 },
    NoiseThresholdCount { level: f64, below: i32, above: i32 },
    Cuboid { xz_size: IntDef, y_size: IntDef, edges: bool, interior: bool },
    EnvironmentScan { up: bool, target: PredicateDef, allowed: PredicateDef, max_steps: i32 },
    Offset([IntDef; 3]),
    RandomlySelected(&'static [ModifierDef]),
    Fixed(&'static [[i32; 3]]),
}

pub struct BiomeFeatures {
    pub name: &'static str,
    pub steps: &'static [IdSet<PlacedId>],
    pub precipitation: bool,
    pub increased_fire_burnout: bool,
    pub pillager_patrols: bool,
}

pub struct PlacedDef {
    pub feature: FeatureId,
    pub placement: &'static [ModifierDef],
}

pub struct Replacement {
    pub target: RuleTestDef,
    pub state: StateId,
}

pub struct OreDef {
    pub targets: &'static [Replacement],
    pub size: i32,
    pub discard_chance: f32,
}

pub enum ProviderDef {
    Simple(StateId),
    CopyProperties(&'static ProviderDef),
    RuleBased { fallback: Option<&'static ProviderDef>, rules: &'static [(PredicateDef, ProviderDef)] },
    Weighted(Weighted<StateId>),
    RandomizedInt { source: &'static ProviderDef, property: &'static str, values: IntDef },
    Rotated { state: &'static ProviderDef, direction: Option<Direction> },
    RandomBlock(IdSet<BlockId>),
    Noise { noise: &'static ProviderNoise, scale: f32, states: &'static [StateId] },
    DualNoise {
        noise: &'static ProviderNoise,
        scale: f32,
        states: &'static [StateId],
        variety: [i32; 2],
        slow_noise: &'static ProviderNoise,
        slow_scale: f32,
    },
    NoiseThreshold {
        noise: &'static ProviderNoise,
        scale: f32,
        threshold: f32,
        high_chance: f32,
        default: StateId,
        low: &'static [StateId],
        high: &'static [StateId],
    },
}

pub struct ProviderNoise {
    seed: i64,
    def: NoiseDef,
    stack: OnceLock<NoiseStack>,
}

impl ProviderNoise {
    pub const fn new(seed: i64, def: NoiseDef) -> ProviderNoise {
        ProviderNoise { seed, def, stack: OnceLock::new() }
    }

    pub fn stack(&'static self) -> &'static NoiseStack {
        self.stack.get_or_init(|| NormalNoise::new(&self.def).create(&mut LegacyRandom::new(self.seed)))
    }
}

pub struct SpringDef {
    pub fluid: FluidKind,
    pub source: bool,
    pub amount: i32,
    pub requires_block_below: bool,
    pub rock_count: i32,
    pub hole_count: i32,
    pub valid: BlockSet,
}

pub struct LakeDef {
    pub fluid: ProviderDef,
    pub barrier: ProviderDef,
    pub can_place: PredicateDef,
    pub can_replace: PredicateDef,
    pub can_replace_with_barrier: PredicateDef,
}

pub struct DiskDef {
    pub state: ProviderDef,
    pub target: PredicateDef,
    pub radius: IntDef,
    pub half_height: i32,
}

pub struct GeodeDef {
    pub providers: [ProviderDef; 5],
    pub inner_placements: &'static [StateId],
    pub cannot_replace: BlockSet,
    pub invalid: BlockSet,
    pub layers: [f64; 4],
    pub crack_chance: f64,
    pub crack_size: f64,
    pub crack_point_offset: i32,
    pub potential_placements_chance: f64,
    pub alternate_layer_chance: f64,
    pub placements_require_alternate: bool,
    pub outer_wall_distance: IntDef,
    pub distribution_points: IntDef,
    pub point_offset: IntDef,
    pub min_offset: i32,
    pub max_offset: i32,
    pub noise_multiplier: f64,
    pub invalid_threshold: i32,
}

pub enum FeatureDef {
    Ore(OreDef),
    ScatteredOre(OreDef),
    FreezeTopLayer,
    Spring(SpringDef),
    Lake(&'static LakeDef),
    Disk(DiskDef),
    UnderwaterMagma { floor_search_range: i32, radius: i32, probability: f32 },
    MonsterRoom,
    Geode(&'static GeodeDef),
    SimpleBlock { state: ProviderDef, schedule_tick: bool },
    BlockColumn(&'static BlockColumnDef),
    RandomSelector { features: &'static [(PlacedId, f32)], default: PlacedId },
    WeightedSelector(Weighted<PlacedId>),
    SimpleSelector(IdSet<PlacedId>),
    BooleanSelector(PlacedId, PlacedId),
    Sequence(IdSet<PlacedId>),
    MultifaceGrowth(&'static MultifaceDef),
    Vines,
    Bamboo(f32),
    HugeMushroom(&'static MushroomDef),
    BlockPile(ProviderDef),
    BlockBlob { state: StateId, can_place_on: PredicateDef },
    Speleothem(&'static SpeleothemDef),
    SpeleothemCluster(&'static ClusterDef),
    LargeSpeleothem(&'static LargeSpeleothemDef),
    Crevasse(&'static CrevasseDef),
    VegetationPatch(&'static PatchDef),
    RootSystem(&'static RootSystemDef),
    SculkPatch(SculkPatchDef),
    Overlay(IdSet<PlacedId>),
    CoralTree(PlacedId),
    CoralClaw(PlacedId),
    BlueIce,
    Iceberg(StateId),
    Spike { state: StateId, can_place_on: PredicateDef, can_replace: PredicateDef },
    NeighborSpread(&'static NeighborSpreadDef),
    Pillar(&'static PillarDef),
    PatchySquare(&'static PatchySquareDef),
    ReplaceBlobs { target: StateId, state: StateId, radius: IntDef },
    Delta { contents: StateId, rim: StateId, size: IntDef, rim_size: IntDef },
    Columns(&'static ColumnsDef),
    HugeFungus(&'static FungusDef),
    EndIsland,
    EndPlatform,
    BonusChest,
    VoidStartPlatform,
    ChorusPlant,
    EndGateway { exit: Option<[i32; 3]>, exact: bool },
    EndSpike { spikes: &'static [SpikeDef], invulnerable: bool, beam_target: Option<[i32; 3]> },
    FillLayer { height: i32, state: StateId },
    ReplaceSingleBlock(&'static [Replacement]),
    EndPodium { active: bool },
    Template(&'static TemplateFeatureDef),
    Fossil(&'static FossilDef),
    Tree(&'static TreeDef),
    FallenTree(&'static FallenTreeDef),
    NoOp,
}

#[derive(Clone, Copy, Debug)]
pub struct SpikeDef {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub height: i32,
    pub guarded: bool,
}

pub struct MultifaceDef {
    pub block: BlockId,
    pub sculk: bool,
    pub search_range: i32,
    pub floor: bool,
    pub ceiling: bool,
    pub wall: bool,
    pub spread_chance: f32,
    pub placed_on: BlockSet,
}

pub struct MushroomDef {
    pub red: bool,
    pub cap: ProviderDef,
    pub stem: ProviderDef,
    pub radius: i32,
    pub can_place_on: PredicateDef,
}

pub struct BlockColumnDef {
    pub layers: &'static [(IntDef, ProviderDef)],
    pub direction: Direction,
    pub allowed: PredicateDef,
    pub prioritize_tip: bool,
}


impl StateId {
    pub fn get(self) -> BlockState {
        self.0
    }
}

impl BlockId {
    pub fn get(self) -> Block {
        self.0
    }
}

impl std::fmt::Debug for TagCell {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(self.name)
    }
}

impl TagCell {
    pub const fn new(name: &'static str) -> TagCell {
        TagCell { name, tag: OnceLock::new() }
    }
}

impl TagId {
    pub fn named(name: &str) -> TagId {
        static CELLS: OnceLock<Mutex<HashMap<String, &'static TagCell>>> = OnceLock::new();
        let mut cells = CELLS.get_or_init(Mutex::default).lock().expect("no thread panics holding the tag cells");
        let cell = *cells.entry(name.to_owned()).or_insert_with(|| crate::tables::leak::value(TagCell::new(crate::tables::leak::text(name))));
        TagId(cell)
    }

    pub fn get(self) -> &'static BlockTag {
        self.0.tag.get_or_init(|| BlockTag::load(self.0.name))
    }

    pub fn contains(self, state: BlockState) -> bool {
        self.get().contains(state.block())
    }
}

impl BlockSet {
    pub fn contains(&self, state: BlockState) -> bool {
        let block = state.block();
        self.tag.is_some_and(|tag| tag.get().contains(block)) || self.blocks.iter().any(|known| known.get() == block)
    }
}

pub fn features() -> &'static [FeatureDef] {
    &tables().features.features
}

pub fn feature_def(id: FeatureId) -> &'static FeatureDef {
    let index = usize::from(id);
    let loaded = features();
    loaded.get(index).unwrap_or_else(|| inline_feature_def(index - loaded.len()))
}

pub fn feature_names() -> &'static [&'static str] {
    &tables().features.feature_names
}

pub fn placed() -> &'static [PlacedDef] {
    &tables().features.placed
}

pub fn placed_def(id: PlacedId) -> &'static PlacedDef {
    let index = usize::from(id);
    let loaded = placed();
    loaded.get(index).unwrap_or_else(|| inline_placed_def(index - loaded.len()))
}

pub fn placed_names() -> &'static [&'static str] {
    &tables().features.placed_names
}

pub fn biome_features(biome: Biome) -> &'static BiomeFeatures {
    &tables().features.biomes[usize::from(biome)]
}

pub fn bone_meal_tag() -> Cow<'static, [FeatureId]> {
    tables().features.bone_meal.members()
}

pub fn placed_name(placed: PlacedId) -> &'static str {
    tables().features.placed_names.get(usize::from(placed)).copied().unwrap_or("an inline placed feature")
}
