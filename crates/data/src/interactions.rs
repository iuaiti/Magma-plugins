use crate::generated::{BLOCK_INTERACTIONS, INFESTED, ITEM_INTERACTIONS, PLANT_HEADS, STATE_INTERACTIONS, WAXED};
use crate::{Block, BlockState, Direction};

const FLUID_AMOUNT: u8 = 15;
const WATER: u8 = 16;
const LAVA: u8 = 32;
const SOURCE: u8 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceRule {
    Plain,
    Slab,
    Stairs,
    Pillar,
    Fence,
    Wall,
    Bars,
    Door,
    TrapDoor,
    FenceGate,
    FaceAttached,
    WallTorch,
    SnowLayer,
    Snowy,
    Bed,
    Candle,
    ClickedFace,
    StandingSign,
    WallSign,
    CeilingHangingSign,
    WallHangingSign,
    FacingAway,
    FacingAwayWaterlogged,
    FacingClockwise,
    FacingLook,
    FacingLooked,
    FacingClickedWaterlogged,
    Waterlogged,
    WaterloggedFull,
    PillarWaterlogged,
    Chest,
    Jukebox,
    Icicle,
    CopperChest,
    Hopper,
    Shelf,
    Lectern,
    DecoratedPot,
    CalibratedSensor,
    Campfire,
    Jigsaw,
    Crafter,
    Lamp,
    Note,
    TestBlock,
    Rail,
    EndRod,
    HugeMushroom,
    Fire,
    Ladder,
    Lantern,
    Cocoa,
    CoralWallFan,
    Skull,
    WallSkull,
    Banner,
    Bell,
    DoublePlant,
    SmallDripleaf,
    TallSeagrass,
    SeaPickle,
    TurtleEgg,
    Seagrass,
    Propagule,
    BigDripleaf,
    Bamboo,
    Vine,
    Multiface,
    ConcretePowder,
    Farmland,
    Leaves,
    Segmented,
    Wire,
    Diode,
    Repeater,
    Tripwire,
    Scaffolding,
    Speleothem,
    ChorusPlant,
    PaleMossCarpet,
    DirtPath,
    GrowingPlant,
    Kelp,
    Coral,
    PotentSulfur,
    CreakingHeart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplaceRule {
    Plain,
    Slab,
    SnowLayer,
    Candle,
    Segmented,
    SeaPickle,
    TurtleEgg,
    Multiface,
    Vine,
    PlantBody,
    Never,
    Held,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseRule {
    Pass,
    Fence,
    Door,
    TrapDoor,
    FenceGate,
    CraftingTable,
    Chest,
    Barrel,
    ShulkerBox,
    Dispenser,
    EnderChest,
    Furnace,
    Stonecutter,
    Loom,
    CartographyTable,
    SmithingTable,
    Grindstone,
    Anvil,
    EnchantingTable,
    Hopper,
    BrewingStand,
    Beacon,
    Lectern,
    Crafter,
    Bed,
    Note,
    Cake,
    CandleCake,
    Bell,
    FlowerPot,
    Composter,
    Jukebox,
    RespawnAnchor,
    ChiseledBookshelf,
    DecoratedPot,
    Button,
    Lever,
    Sign,
    CaveVines,
    SweetBerryBush,
    Repeater,
    Comparator,
    RedstoneWire,
    DragonEgg,
    Light,
    MovingPiston,
    DaylightDetector,
    GameMasterScreen,
    CommandBlock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseItemRule {
    TryEmptyHand,
    Note,
    Cake,
    CandleCake,
    Candle,
    FlowerPot,
    Tnt,
    Pumpkin,
    Lectern,
    Composter,
    Cauldron,
    Jukebox,
    RespawnAnchor,
    Beehive,
    ChiseledBookshelf,
    DecoratedPot,
    Campfire,
    Sign,
    CeilingHangingSign,
    WallHangingSign,
    SweetBerryBush,
    RedstoneOre,
    CopperGolemStatue,
    WeatheringCopperGolemStatue,
    Shelf,
    Vault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackRule {
    Nothing,
    Note,
    RedstoneOre,
    DragonEgg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloneRule {
    Item(u32),
    Banner,
    Beehive,
    CopperGolemStatue,
    DecoratedPot,
    Light,
    PistonHead,
    TestBlock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestroyRule {
    Plain,
    MovingPiston,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropsRule {
    Table,
    MovedBlock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerDestroyRule {
    Plain,
    Beehive,
    DoublePlant,
    Ice,
    TurtleEgg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WillDestroyRule {
    Plain,
    Beehive,
    Door,
    Bed,
    DecoratedPot,
    ShulkerBox,
    CreakingHeart,
    Tnt,
    DoublePlant,
    PistonHead,
    Fire,
    Tripwire,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacedByRule {
    Nothing,
    Door,
    Bed,
    Sign,
    Crafter,
    Jukebox,
    DriedGhast,
    DoublePlant,
    SmallDripleaf,
    Piston,
    Diode,
    TripwireHook,
    PaleMossCarpet,
    WitherSkull,
    CommandBlock,
    StructureBlock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemPlaceRule {
    None,
    Block,
    DoubleHigh,
    StandingAndWall,
    GameMaster,
    HangingSign,
    Scaffolding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemUseRule {
    Default,
    Bucket,
    Bottle,
    FoodOnAStick,
    Throw,
    WindCharge,
    Bow,
    Crossbow,
    Trident,
    Fish,
    EmptyMap,
    Rocket,
    Boat,
    PlaceOnWater,
    WrittenBook,
    WritableBook,
    KnowledgeBook,
    Spyglass,
    Instrument,
    Bundle,
    SpawnEgg,
    EnderEye,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseDuration {
    Components,
    Fixed(i32),
    Instrument,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemUseOnRule {
    Plain,
    Block,
    Honeycomb,
    FlintAndSteel,
    FireCharge,
    Shears,
    EnderEye,
    BoneMeal,
    Lead,
    Rocket,
    Map,
    Hanging,
    ArmorStand,
    Minecart,
    Pass,
    Compass,
    Potion,
    SolidBucket,
    EndCrystal,
    DebugStick,
    SpawnEgg,
    Brush,
    Cushion,
}

pub(crate) struct BlockInteraction {
    pub(crate) destroy_time: f32,
    pub(crate) requires_tool: bool,
    pub(crate) replaceable: bool,
    pub(crate) item: u32,
    pub(crate) game_master: bool,
    pub(crate) enabled: bool,
    pub(crate) open_sound: i32,
    pub(crate) close_sound: i32,
    pub(crate) opens_by_hand: bool,
    pub(crate) opens_by_wind: bool,
    pub(crate) place: PlaceRule,
    pub(crate) replace: ReplaceRule,
    pub(crate) use_without_item: UseRule,
    pub(crate) use_item_on: UseItemRule,
    pub(crate) will_destroy: WillDestroyRule,
    pub(crate) attack: AttackRule,
    pub(crate) default_progress: bool,
    pub(crate) placed_by: PlacedByRule,
    pub(crate) clone: CloneRule,
    pub(crate) player_destroy: PlayerDestroyRule,
    pub(crate) destroy: DestroyRule,
    pub(crate) drops: DropsRule,
    pub(crate) after_break: AfterBreakRule,
    pub(crate) loot: &'static str,
    pub(crate) beacon_beam: bool,
    pub(crate) cauldron: CauldronKind,
    pub(crate) explosion_resistance: f32,
    pub(crate) explosion: ExplosionRule,
    pub(crate) projectile_hit: ProjectileHitRule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CauldronKind {
    None,
    Empty,
    Water,
    Lava,
    PowderSnow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplosionRule {
    Plain,
    Triggered(ExplosionTrigger),
    Tnt,
    Beehive,
    CreakingHeart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectileHitRule {
    Nothing,
    Candle,
    Amethyst,
    Bell,
    BigDripleaf,
    Campfire,
    ChorusFlower,
    DecoratedPot,
    Speleothem,
    Target,
    Tnt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplosionTrigger {
    Candle,
    Bell,
    Button,
    Door,
    FenceGate,
    Lever,
    TrapDoor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExperienceRange {
    Constant(i32),
    Uniform(i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterBreakRule {
    Nothing,
    Experience(ExperienceRange),
    Spawner,
    Infestation,
}

pub(crate) struct StateInteraction {
    pub(crate) center: u8,
    pub(crate) rigid: u8,
    pub(crate) fluid: u8,
}

pub struct ItemInteraction {
    pub block: i32,
    pub wall: i32,
    pub attachment: i32,
    pub enabled: bool,
    pub places_fluid: bool,
    pub spawn_egg: bool,
    pub place: ItemPlaceRule,
    pub use_rule: ItemUseRule,
    pub use_on: ItemUseOnRule,
    pub use_duration: UseDuration,
    pub cleaning: CauldronCleaning,
    pub steering: Option<Steering>,
    pub sign_applicator: SignApplicator,
    pub place_sound: Option<u32>,
    pub name: ItemNameRule,
    pub destroyed: DestroyedRule,
    pub bundle_clicks: bool,
    pub map: bool,
    pub banner: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestroyedRule {
    None,
    Container,
    Bundle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemNameRule {
    Default,
    Air,
    Compass,
    PlayerHead(&'static str),
    Potion(&'static str),
    Shield(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignApplicator {
    None,
    Dye,
    GlowInk,
    Ink,
    Honeycomb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Steering {
    pub entity_type: i32,
    pub damage: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CauldronCleaning {
    None,
    Banner,
    ShulkerBox,
}

pub struct OpenSounds {
    pub open: u32,
    pub close: u32,
    pub by_hand: bool,
    pub by_wind: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fluid(u8);

impl Fluid {
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn amount(self) -> u8 {
        self.0 & FLUID_AMOUNT
    }

    pub fn is_water(self) -> bool {
        self.0 & WATER != 0
    }

    pub fn is_lava(self) -> bool {
        self.0 & LAVA != 0
    }

    pub fn is_source(self) -> bool {
        self.0 & SOURCE != 0
    }

    pub fn is_water_source(self) -> bool {
        self.is_water() && self.is_source()
    }
}

pub fn is_plant_head(block: Block) -> bool {
    PLANT_HEADS.binary_search(&block.id()).is_ok()
}

pub fn unwaxed_block(block: Block) -> Option<Block> {
    WAXED.iter().find(|(_, waxed)| *waxed == block.id()).and_then(|(unwaxed, _)| Block::from_id(*unwaxed))
}

pub fn waxed_block(block: Block) -> Option<Block> {
    let index = WAXED.binary_search_by_key(&block.id(), |(unwaxed, _)| *unwaxed).ok()?;
    Block::from_id(WAXED[index].1)
}

pub fn infested_block(host: Block) -> Option<Block> {
    let index = INFESTED.binary_search_by_key(&host.id(), |(host, _)| *host).ok()?;
    Block::from_id(INFESTED[index].1)
}

pub fn host_block(infested: Block) -> Option<Block> {
    INFESTED.iter().find(|(_, candidate)| *candidate == infested.id()).and_then(|(host, _)| Block::from_id(*host))
}

pub fn item_interaction(item: u32) -> &'static ItemInteraction {
    &ITEM_INTERACTIONS[item as usize]
}

impl Block {
    fn interaction(self) -> &'static BlockInteraction {
        &BLOCK_INTERACTIONS[usize::from(self.id())]
    }

    pub fn cauldron(self) -> CauldronKind {
        self.interaction().cauldron
    }

    pub fn destroy_time(self) -> f32 {
        self.interaction().destroy_time
    }

    pub fn explosion_resistance(self) -> f32 {
        self.interaction().explosion_resistance
    }

    pub fn explosion_rule(self) -> ExplosionRule {
        self.interaction().explosion
    }

    pub fn projectile_hit_rule(self) -> ProjectileHitRule {
        self.interaction().projectile_hit
    }

    pub fn requires_correct_tool(self) -> bool {
        self.interaction().requires_tool
    }

    pub fn is_replaceable(self) -> bool {
        self.interaction().replaceable
    }

    pub fn item(self) -> u32 {
        self.interaction().item
    }

    pub fn is_game_master(self) -> bool {
        self.interaction().game_master
    }

    pub fn is_enabled(self) -> bool {
        self.interaction().enabled
    }

    pub fn open_sounds(self) -> Option<OpenSounds> {
        let interaction = self.interaction();
        Some(OpenSounds {
            open: u32::try_from(interaction.open_sound).ok()?,
            close: u32::try_from(interaction.close_sound).ok()?,
            by_hand: interaction.opens_by_hand,
            by_wind: interaction.opens_by_wind,
        })
    }

    pub fn place_rule(self) -> PlaceRule {
        self.interaction().place
    }

    pub fn replace_rule(self) -> ReplaceRule {
        self.interaction().replace
    }

    pub fn use_rule(self) -> UseRule {
        self.interaction().use_without_item
    }

    pub fn beacon_beam(self) -> bool {
        self.interaction().beacon_beam
    }

    pub fn use_item_rule(self) -> UseItemRule {
        self.interaction().use_item_on
    }

    pub fn will_destroy_rule(self) -> WillDestroyRule {
        self.interaction().will_destroy
    }

    pub fn attack_rule(self) -> AttackRule {
        self.interaction().attack
    }

    pub fn has_default_progress(self) -> bool {
        self.interaction().default_progress
    }

    pub fn placed_by_rule(self) -> PlacedByRule {
        self.interaction().placed_by
    }

    pub fn clone_rule(self) -> CloneRule {
        self.interaction().clone
    }

    pub fn player_destroy_rule(self) -> PlayerDestroyRule {
        self.interaction().player_destroy
    }

    pub fn destroy_rule(self) -> DestroyRule {
        self.interaction().destroy
    }

    pub fn drops_rule(self) -> DropsRule {
        self.interaction().drops
    }

    pub fn after_break_rule(self) -> AfterBreakRule {
        self.interaction().after_break
    }

    pub fn loot_table_name(self) -> Option<&'static str> {
        let name = self.interaction().loot;
        (!name.is_empty()).then_some(name)
    }
}

impl BlockState {
    fn interaction(self) -> &'static StateInteraction {
        &STATE_INTERACTIONS[usize::from(self.id())]
    }

    pub fn is_face_sturdy_center(self, direction: Direction) -> bool {
        self.interaction().center & (1 << direction as u8) != 0
    }

    pub fn is_face_sturdy_rigid(self, direction: Direction) -> bool {
        self.interaction().rigid & (1 << direction as u8) != 0
    }

    pub fn fluid(self) -> Fluid {
        Fluid(self.interaction().fluid)
    }
}
