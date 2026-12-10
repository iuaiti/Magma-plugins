use crate::generated::{RANDOM_TICK_BLOCKS, RANDOM_TICK_STATES, TREE_GROWERS};
use crate::{Block, BlockState, Direction};

const BLOCK_TICKING: u8 = 1;
const FLUID_TICKING: u8 = 2;
const SPELEOTHEM: &str = "speleothem";
const WEATHERING: &str = "weathering";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RandomTickRule {
    None,
    Crop,
    GatedCrop,
    NetherWart,
    Cocoa,
    SweetBerryBush,
    Stem,
    SugarCane,
    Cactus,
    Bamboo,
    BambooSapling,
    PitcherCrop,
    Sapling,
    Propagule,
    Leaves,
    Liquid,
    Mushroom,
    Nylium,
    GrowingPlant,
    Vine,
    Spreading,
    Farmland,
    SnowLayer,
    Ice,
    Weathering,
    WeatheringChest,
    Speleothem,
    PointedDripstone,
    Icicle,
    RedstoneOre,
    BuddingAmethyst,
    ChorusFlower,
    Eyeblossom,
    FlowerPot,
    TurtleEgg,
    DriedGhast,
    NetherPortal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BonemealRule {
    None,
    Crop,
    CropThird,
    CropOne,
    Stem,
    Sapling,
    Propagule,
    Azalea,
    SweetBerry,
    Cocoa,
    TallGrass,
    TallFlower,
    Grass,
    Mushroom,
    Nylium,
    Netherrack,
    FeaturePlacer,
    Seagrass,
    Fungus,
    Bamboo,
    BambooSapling,
    GrowingHead,
    GrowingBody,
    Berries,
    SeaPickle,
    RootedDirt,
    GlowLichen,
    BigDripleaf,
    BigDripleafStem,
    SmallDripleaf,
    FlowerBed,
    MossyCarpet,
    SpreadSelf,
    TallDryGrass,
    ShortDryGrass,
    HangingMoss,
    MangroveLeaves,
    PitcherCrop,
    ShelfMushroom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrecipitationRule {
    Ignore,
    Cauldron,
    RainCauldron,
    SnowCauldron,
}

pub struct TreeGrower {
    pub name: &'static str,
    pub trees: &'static [(&'static str, i32)],
    pub mega_trees: &'static [(&'static str, i32)],
    pub flower_trees: &'static [(&'static str, i32)],
    pub shortest: Option<&'static str>,
}

pub fn tree_growers() -> &'static [TreeGrower] {
    &TREE_GROWERS
}

pub fn tree_grower(name: &str) -> Option<&'static TreeGrower> {
    TREE_GROWERS.iter().find(|grower| grower.name == name)
}

pub(crate) struct RandomTickBlock {
    pub(crate) rule: RandomTickRule,
    pub(crate) precipitation: PrecipitationRule,
    pub(crate) numbers: &'static [i32],
    pub(crate) chance: f64,
    pub(crate) name: &'static str,
    pub(crate) bonemeal: BonemealRule,
    pub(crate) grown: i32,
}

impl Block {
    pub fn random_tick_rule(self) -> RandomTickRule {
        self.random_ticks().rule
    }

    pub fn precipitation_rule(self) -> PrecipitationRule {
        self.random_ticks().precipitation
    }

    pub fn bonemeal_rule(self) -> BonemealRule {
        self.random_ticks().bonemeal
    }

    pub fn grown_by_bonemeal(self) -> Option<Block> {
        Block::from_id(u16::try_from(self.random_ticks().grown).ok()?)
    }

    pub fn crop_max_age(self) -> usize {
        self.random_ticks().numbers.len().saturating_sub(1)
    }

    pub fn crop_age_state(self, age: usize) -> Option<BlockState> {
        let id = *self.random_ticks().numbers.get(age)?;
        BlockState::from_id(u16::try_from(id).ok()?)
    }

    pub fn stem_fruit(self) -> Option<Block> {
        self.numbered_block(0)
    }

    pub fn stem_partner(self) -> Option<Block> {
        self.numbered_block(1)
    }

    pub fn plant_parts(self) -> (Block, Block) {
        (self.numbered_block(0).unwrap_or(self), self.numbered_block(1).unwrap_or(self))
    }

    pub fn grows_into_water(self) -> bool {
        self.random_ticks().numbers.get(2) == Some(&1)
    }

    pub fn grows_like_nether_vines(self) -> bool {
        self.random_ticks().numbers.get(3) == Some(&1)
    }

    pub fn fungus_base(self) -> Option<Block> {
        self.numbered_block(0)
    }

    pub fn growth_direction(self) -> Option<Direction> {
        Direction::from_name(self.random_ticks().name)
    }

    pub fn base_block(self) -> Option<Block> {
        self.numbered_block(0)
    }

    pub fn melts_into(self) -> Option<BlockState> {
        BlockState::from_id(u16::try_from(*self.random_ticks().numbers.first()?).ok()?)
    }

    pub fn weathering_age(self) -> Option<usize> {
        let ticks = self.random_ticks();
        (ticks.name == WEATHERING).then(|| ticks.numbers.first().map(|&age| age as usize)).flatten()
    }

    pub fn weathers_into(self) -> Option<Block> {
        self.weathering_age()?;
        self.numbered_block(1)
    }

    pub fn speleothem_growth(self) -> Option<(Block, i32)> {
        let ticks = self.random_ticks();
        if ticks.name != SPELEOTHEM {
            return None;
        }
        Some((self.numbered_block(0)?, *ticks.numbers.get(1)?))
    }

    pub fn speleothem_landing_event(self) -> Option<i32> {
        let ticks = self.random_ticks();
        if ticks.name != SPELEOTHEM {
            return None;
        }
        ticks.numbers.get(2).copied()
    }

    fn numbered_block(self, index: usize) -> Option<Block> {
        Block::from_id(u16::try_from(*self.random_ticks().numbers.get(index)?).ok()?)
    }

    pub fn random_tick_chance(self) -> f64 {
        self.random_ticks().chance
    }

    pub fn tree_grower(self) -> Option<&'static TreeGrower> {
        tree_grower(self.random_ticks().name)
    }

    pub fn random_tick_name(self) -> &'static str {
        self.random_ticks().name
    }

    fn random_ticks(self) -> &'static RandomTickBlock {
        &RANDOM_TICK_BLOCKS[usize::from(self.id())]
    }
}

impl BlockState {
    pub fn is_randomly_ticking(self) -> bool {
        RANDOM_TICK_STATES[usize::from(self.id())] & BLOCK_TICKING != 0
    }

    pub fn is_fluid_randomly_ticking(self) -> bool {
        RANDOM_TICK_STATES[usize::from(self.id())] & FLUID_TICKING != 0
    }
}
