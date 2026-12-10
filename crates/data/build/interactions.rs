use std::env;
use std::fmt::Write;
use std::path::Path;

use serde_json::Value;

use crate::extractor::Extraction;
use crate::read_json;

pub const EXTRACTION: Extraction = Extraction { source: "build/BlockInteractions.java", outputs: &["block_interactions.json"] };
const PLACE_RULES: [(&str, &str); 115] = [
    ("Block", "Plain"),
    ("SlabBlock", "Slab"),
    ("StairBlock", "Stairs"),
    ("RotatedPillarBlock", "Pillar"),
    ("FenceBlock", "Fence"),
    ("WallBlock", "Wall"),
    ("IronBarsBlock", "Bars"),
    ("DoorBlock", "Door"),
    ("TrapDoorBlock", "TrapDoor"),
    ("FenceGateBlock", "FenceGate"),
    ("FaceAttachedHorizontalDirectionalBlock", "FaceAttached"),
    ("WallTorchBlock", "WallTorch"),
    ("SnowLayerBlock", "SnowLayer"),
    ("SnowyBlock", "Snowy"),
    ("AbstractBedBlock", "Bed"),
    ("CandleBlock", "Candle"),
    ("ShulkerBoxBlock", "ClickedFace"),
    ("StandingSignBlock", "StandingSign"),
    ("WallSignBlock", "WallSign"),
    ("CeilingHangingSignBlock", "CeilingHangingSign"),
    ("WallHangingSignBlock", "WallHangingSign"),
    ("InfestedRotatedPillarBlock", "Pillar"),
    ("AbstractFurnaceBlock", "FacingAway"),
    ("BeehiveBlock", "FacingAway"),
    ("CarvedPumpkinBlock", "FacingAway"),
    ("GlazedTerracottaBlock", "FacingAway"),
    ("LoomBlock", "FacingAway"),
    ("StonecutterBlock", "FacingAway"),
    ("ChiseledBookShelfBlock", "FacingAway"),
    ("VaultBlock", "FacingAway"),
    ("EndPortalFrameBlock", "FacingAway"),
    ("EnderChestBlock", "FacingAwayWaterlogged"),
    ("CopperGolemStatueBlock", "FacingAwayWaterlogged"),
    ("DriedGhastBlock", "FacingAwayWaterlogged"),
    ("AnvilBlock", "FacingClockwise"),
    ("BarrelBlock", "FacingLook"),
    ("CommandBlock", "FacingLook"),
    ("DispenserBlock", "FacingLook"),
    ("PistonBaseBlock", "FacingLook"),
    ("ObserverBlock", "FacingLooked"),
    ("AbstractCrystalClusterBlock", "FacingClickedWaterlogged"),
    ("LightningRodBlock", "FacingClickedWaterlogged"),
    ("BarrierBlock", "Waterlogged"),
    ("HeavyCoreBlock", "Waterlogged"),
    ("SculkSensorBlock", "Waterlogged"),
    ("SculkShriekerBlock", "Waterlogged"),
    ("WaterloggedTransparentBlock", "Waterlogged"),
    ("MangroveRootsBlock", "Waterlogged"),
    ("HangingRootsBlock", "Waterlogged"),
    ("BaseCoralPlantTypeBlock", "WaterloggedFull"),
    ("ConduitBlock", "WaterloggedFull"),
    ("ChainBlock", "PillarWaterlogged"),
    ("ChestBlock", "Chest"),
    ("JukeboxBlock", "Jukebox"),
    ("IcicleBlock", "Icicle"),
    ("CopperChestBlock", "CopperChest"),
    ("HopperBlock", "Hopper"),
    ("ShelfBlock", "Shelf"),
    ("LecternBlock", "Lectern"),
    ("DecoratedPotBlock", "DecoratedPot"),
    ("CalibratedSculkSensorBlock", "CalibratedSensor"),
    ("CampfireBlock", "Campfire"),
    ("JigsawBlock", "Jigsaw"),
    ("CrafterBlock", "Crafter"),
    ("RedstoneLampBlock", "Lamp"),
    ("NoteBlock", "Note"),
    ("TestBlock", "TestBlock"),
    ("BaseRailBlock", "Rail"),
    ("EndRodBlock", "EndRod"),
    ("HugeMushroomBlock", "HugeMushroom"),
    ("BaseFireBlock", "Fire"),
    ("FireBlock", "Fire"),
    ("PitcherCropBlock", "Plain"),
    ("RedstoneWallTorchBlock", "WallTorch"),
    ("ShelfMushroomBlock", "WallTorch"),
    ("WallBannerBlock", "WallTorch"),
    ("TripWireHookBlock", "WallTorch"),
    ("LadderBlock", "Ladder"),
    ("LanternBlock", "Lantern"),
    ("CocoaBlock", "Cocoa"),
    ("BaseCoralWallFanBlock", "CoralWallFan"),
    ("SkullBlock", "Skull"),
    ("WallSkullBlock", "WallSkull"),
    ("BannerBlock", "Banner"),
    ("BellBlock", "Bell"),
    ("DoublePlantBlock", "DoublePlant"),
    ("SmallDripleafBlock", "SmallDripleaf"),
    ("TallSeagrassBlock", "TallSeagrass"),
    ("FlowerBedBlock", "Segmented"),
    ("LeafLitterBlock", "Segmented"),
    ("SeaPickleBlock", "SeaPickle"),
    ("TurtleEggBlock", "TurtleEgg"),
    ("SeagrassBlock", "Seagrass"),
    ("MangrovePropaguleBlock", "Propagule"),
    ("BigDripleafBlock", "BigDripleaf"),
    ("BambooStalkBlock", "Bamboo"),
    ("VineBlock", "Vine"),
    ("MultifaceBlock", "Multiface"),
    ("ConcretePowderBlock", "ConcretePowder"),
    ("FarmlandBlock", "Farmland"),
    ("LeavesBlock", "Leaves"),
    ("RedstoneWireBlock", "Wire"),
    ("DiodeBlock", "Diode"),
    ("RepeaterBlock", "Repeater"),
    ("TripWireBlock", "Tripwire"),
    ("ScaffoldingBlock", "Scaffolding"),
    ("SpeleothemBlock", "Speleothem"),
    ("ChorusPlantBlock", "ChorusPlant"),
    ("MossyCarpetBlock", "PaleMossCarpet"),
    ("PathBlock", "DirtPath"),
    ("GrowingPlantBlock", "GrowingPlant"),
    ("KelpBlock", "Kelp"),
    ("CoralBlock", "Coral"),
    ("PotentSulfurBlock", "PotentSulfur"),
    ("CreakingHeartBlock", "CreakingHeart"),
];
const REPLACE_RULES: [(&str, &str); 13] = [
    ("BlockBehaviour", "Plain"),
    ("SlabBlock", "Slab"),
    ("SnowLayerBlock", "SnowLayer"),
    ("CandleBlock", "Candle"),
    ("FlowerBedBlock", "Segmented"),
    ("LeafLitterBlock", "Segmented"),
    ("SeaPickleBlock", "SeaPickle"),
    ("TurtleEggBlock", "TurtleEgg"),
    ("MultifaceBlock", "Multiface"),
    ("VineBlock", "Vine"),
    ("GrowingPlantBodyBlock", "PlantBody"),
    ("PitcherCropBlock", "Never"),
    ("ScaffoldingBlock", "Held"),
];
const USE_RULES: [(&str, &str); 53] = [
    ("BlockBehaviour", "Pass"),
    ("FenceBlock", "Fence"),
    ("DoorBlock", "Door"),
    ("TrapDoorBlock", "TrapDoor"),
    ("FenceGateBlock", "FenceGate"),
    ("CraftingTableBlock", "CraftingTable"),
    ("ChestBlock", "Chest"),
    ("BarrelBlock", "Barrel"),
    ("ShulkerBoxBlock", "ShulkerBox"),
    ("DispenserBlock", "Dispenser"),
    ("EnderChestBlock", "EnderChest"),
    ("AbstractFurnaceBlock", "Furnace"),
    ("StonecutterBlock", "Stonecutter"),
    ("LoomBlock", "Loom"),
    ("CartographyTableBlock", "CartographyTable"),
    ("SmithingTableBlock", "SmithingTable"),
    ("GrindstoneBlock", "Grindstone"),
    ("AnvilBlock", "Anvil"),
    ("EnchantingTableBlock", "EnchantingTable"),
    ("HopperBlock", "Hopper"),
    ("BrewingStandBlock", "BrewingStand"),
    ("BeaconBlock", "Beacon"),
    ("LecternBlock", "Lectern"),
    ("CrafterBlock", "Crafter"),
    ("AbstractBedBlock", "Bed"),
    ("NoteBlock", "Note"),
    ("CakeBlock", "Cake"),
    ("CandleCakeBlock", "CandleCake"),
    ("BellBlock", "Bell"),
    ("FlowerPotBlock", "FlowerPot"),
    ("ComposterBlock", "Composter"),
    ("JukeboxBlock", "Jukebox"),
    ("RespawnAnchorBlock", "RespawnAnchor"),
    ("ChiseledBookShelfBlock", "ChiseledBookshelf"),
    ("DecoratedPotBlock", "DecoratedPot"),
    ("ButtonBlock", "Button"),
    ("LeverBlock", "Lever"),
    ("SignBlock", "Sign"),
    ("CaveVinesBlock", "CaveVines"),
    ("CaveVinesPlantBlock", "CaveVines"),
    ("SweetBerryBushBlock", "SweetBerryBush"),
    ("RepeaterBlock", "Repeater"),
    ("ComparatorBlock", "Comparator"),
    ("RedstoneWireBlock", "RedstoneWire"),
    ("DragonEggBlock", "DragonEgg"),
    ("LightBlock", "Light"),
    ("MovingPistonBlock", "MovingPiston"),
    ("DaylightDetectorBlock", "DaylightDetector"),
    ("TestBlock", "GameMasterScreen"),
    ("JigsawBlock", "GameMasterScreen"),
    ("CommandBlock", "CommandBlock"),
    ("StructureBlock", "GameMasterScreen"),
    ("TestInstanceBlock", "GameMasterScreen"),
];
const USE_ITEM_RULES: [(&str, &str); 26] = [
    ("BlockBehaviour", "TryEmptyHand"),
    ("NoteBlock", "Note"),
    ("CakeBlock", "Cake"),
    ("CandleCakeBlock", "CandleCake"),
    ("CandleBlock", "Candle"),
    ("FlowerPotBlock", "FlowerPot"),
    ("TntBlock", "Tnt"),
    ("PumpkinBlock", "Pumpkin"),
    ("LecternBlock", "Lectern"),
    ("ComposterBlock", "Composter"),
    ("AbstractCauldronBlock", "Cauldron"),
    ("JukeboxBlock", "Jukebox"),
    ("RespawnAnchorBlock", "RespawnAnchor"),
    ("BeehiveBlock", "Beehive"),
    ("ChiseledBookShelfBlock", "ChiseledBookshelf"),
    ("DecoratedPotBlock", "DecoratedPot"),
    ("CampfireBlock", "Campfire"),
    ("SignBlock", "Sign"),
    ("CeilingHangingSignBlock", "CeilingHangingSign"),
    ("WallHangingSignBlock", "WallHangingSign"),
    ("SweetBerryBushBlock", "SweetBerryBush"),
    ("RedStoneOreBlock", "RedstoneOre"),
    ("CopperGolemStatueBlock", "CopperGolemStatue"),
    ("WeatheringCopperGolemStatueBlock", "WeatheringCopperGolemStatue"),
    ("ShelfBlock", "Shelf"),
    ("VaultBlock", "Vault"),
];
const ATTACK_RULES: [(&str, &str); 4] = [("BlockBehaviour", "Nothing"), ("NoteBlock", "Note"), ("RedStoneOreBlock", "RedstoneOre"), ("DragonEggBlock", "DragonEgg")];
const WILL_DESTROY_RULES: [(&str, &str); 12] = [
    ("Block", "Plain"),
    ("DoorBlock", "Door"),
    ("AbstractBedBlock", "Bed"),
    ("DecoratedPotBlock", "DecoratedPot"),
    ("BeehiveBlock", "Beehive"),
    ("ShulkerBoxBlock", "ShulkerBox"),
    ("CreakingHeartBlock", "CreakingHeart"),
    ("TntBlock", "Tnt"),
    ("DoublePlantBlock", "DoublePlant"),
    ("PistonHeadBlock", "PistonHead"),
    ("BaseFireBlock", "Fire"),
    ("TripWireBlock", "Tripwire"),
];
const PLAYER_DESTROY_RULES: [(&str, &str); 5] = [
    ("Block", "Plain"),
    ("BeehiveBlock", "Beehive"),
    ("DoublePlantBlock", "DoublePlant"),
    ("IceBlock", "Ice"),
    ("TurtleEggBlock", "TurtleEgg"),
];
const PLACED_BY_RULES: [(&str, &str); 18] = [
    ("Block", "Nothing"),
    ("DoorBlock", "Door"),
    ("AbstractBedBlock", "Bed"),
    ("SignBlock", "Sign"),
    ("PitcherCropBlock", "Nothing"),
    ("CrafterBlock", "Crafter"),
    ("JukeboxBlock", "Jukebox"),
    ("DriedGhastBlock", "DriedGhast"),
    ("DoublePlantBlock", "DoublePlant"),
    ("SmallDripleafBlock", "SmallDripleaf"),
    ("PistonBaseBlock", "Piston"),
    ("DiodeBlock", "Diode"),
    ("TripWireHookBlock", "TripwireHook"),
    ("MossyCarpetBlock", "PaleMossCarpet"),
    ("WitherSkullBlock", "WitherSkull"),
    ("WitherWallSkullBlock", "WitherSkull"),
    ("CommandBlock", "CommandBlock"),
    ("StructureBlock", "StructureBlock"),
];
const DEFAULT_PROGRESS: &str = "BlockBehaviour";
const CLONE_RULES: [(&str, &str); 26] = [
    ("BlockBehaviour", "Item"),
    ("AttachedStemBlock", "Item"),
    ("BambooSaplingBlock", "Item"),
    ("BigDripleafStemBlock", "Item"),
    ("CandleCakeBlock", "Item"),
    ("CaveVinesBlock", "Item"),
    ("CaveVinesPlantBlock", "Item"),
    ("CropBlock", "Item"),
    ("EndGatewayBlock", "Item"),
    ("EndPortalBlock", "Item"),
    ("FlowerPotBlock", "Item"),
    ("FrostedIceBlock", "Item"),
    ("GrowingPlantBodyBlock", "Item"),
    ("MovingPistonBlock", "Item"),
    ("NetherPortalBlock", "Item"),
    ("NetherWartBlock", "Item"),
    ("StemBlock", "Item"),
    ("SweetBerryBushBlock", "Item"),
    ("TallSeagrassBlock", "Item"),
    ("AbstractBannerBlock", "Banner"),
    ("BeehiveBlock", "Beehive"),
    ("CopperGolemStatueBlock", "CopperGolemStatue"),
    ("DecoratedPotBlock", "DecoratedPot"),
    ("LightBlock", "Light"),
    ("PistonHeadBlock", "PistonHead"),
    ("TestBlock", "TestBlock"),
];
const DESTROY_RULES: [(&str, &str); 2] = [("Block", "Plain"), ("MovingPistonBlock", "MovingPiston")];
const ITEM_PLACE_RULES: [(&str, &str); 10] = [
    ("BlockItem", "Block"),
    ("SolidBucketItem", "Block"),
    ("DoubleHighBlockItem", "DoubleHigh"),
    ("StandingAndWallBlockItem", "StandingAndWall"),
    ("BannerItem", "StandingAndWall"),
    ("PlayerHeadItem", "StandingAndWall"),
    ("GameMasterBlockItem", "GameMaster"),
    ("HangingSignItem", "HangingSign"),
    ("ScaffoldingBlockItem", "Scaffolding"),
    ("PlaceOnFluidBlockItem", "Block"),
];
const SIGN_APPLICATORS: [(&str, &str); 4] = [
    ("DyeItem", "Dye"),
    ("GlowInkSacItem", "GlowInk"),
    ("InkSacItem", "Ink"),
    ("HoneycombItem", "Honeycomb"),
];
const ITEM_NAME_RULES: [(&str, &str); 7] = [
    ("Item", "Default"),
    ("AirItem", "Air"),
    ("CompassItem", "Compass"),
    ("PlayerHeadItem", "PlayerHead"),
    ("PotionItem", "Potion"),
    ("ShieldItem", "Shield"),
    ("TippedArrowItem", "Potion"),
];

const ITEM_USE_RULES: [(&str, &str); 28] = [
    ("SpawnEggItem", "SpawnEgg"),
    ("BoatItem", "Boat"),
    ("BundleItem", "Bundle"),
    ("SpyglassItem", "Spyglass"),
    ("InstrumentItem", "Instrument"),
    ("WrittenBookItem", "WrittenBook"),
    ("WritableBookItem", "WritableBook"),
    ("KnowledgeBookItem", "KnowledgeBook"),
    ("BowItem", "Bow"),
    ("CrossbowItem", "Crossbow"),
    ("TridentItem", "Trident"),
    ("FishingRodItem", "Fish"),
    ("Item", "Default"),
    ("BucketItem", "Bucket"),
    ("BottleItem", "Bottle"),
    ("FoodOnAStickItem", "FoodOnAStick"),
    ("SnowballItem", "Throw"),
    ("IceBallItem", "Throw"),
    ("EggItem", "Throw"),
    ("EnderpearlItem", "Throw"),
    ("ExperienceBottleItem", "Throw"),
    ("SplashPotionItem", "Throw"),
    ("LingeringPotionItem", "Throw"),
    ("WindChargeItem", "WindCharge"),
    ("EmptyMapItem", "EmptyMap"),
    ("FireworkRocketItem", "Rocket"),
    ("PlaceOnFluidBlockItem", "PlaceOnWater"),
    ("EnderEyeItem", "EnderEye"),
];
const ITEM_USE_ON_RULES: [(&str, &str); 23] = [
    ("SpawnEggItem", "SpawnEgg"),
    ("Item", "Plain"),
    ("DebugStickItem", "DebugStick"),
    ("EndCrystalItem", "EndCrystal"),
    ("SolidBucketItem", "SolidBucket"),
    ("PotionItem", "Potion"),
    ("CompassItem", "Compass"),
    ("BlockItem", "Block"),
    ("HoneycombItem", "Honeycomb"),
    ("FlintAndSteelItem", "FlintAndSteel"),
    ("FireChargeItem", "FireCharge"),
    ("ShearsItem", "Shears"),
    ("EnderEyeItem", "EnderEye"),
    ("BoneMealItem", "BoneMeal"),
    ("LeadItem", "Lead"),
    ("FireworkRocketItem", "Rocket"),
    ("MapItem", "Map"),
    ("HangingEntityItem", "Hanging"),
    ("ArmorStandItem", "ArmorStand"),
    ("MinecartItem", "Minecart"),
    ("PlaceOnFluidBlockItem", "Pass"),
    ("BrushItem", "Brush"),
    ("CushionItem", "Cushion"),
];
const TRIGGERED_BY_EXPLOSIONS: [(&str, &str); 7] = [
    ("AbstractCandleBlock", "Candle"),
    ("BellBlock", "Bell"),
    ("ButtonBlock", "Button"),
    ("DoorBlock", "Door"),
    ("FenceGateBlock", "FenceGate"),
    ("LeverBlock", "Lever"),
    ("TrapDoorBlock", "TrapDoor"),
];
const EXPLOSION_HIT_RULES: [(&str, &str); 2] = [("BeehiveBlock", "Beehive"), ("CreakingHeartBlock", "CreakingHeart")];
const PROJECTILE_HIT_RULES: [(&str, &str); 12] = [
    ("BlockBehaviour", "Nothing"),
    ("AbstractCandleBlock", "Candle"),
    ("AmethystBlock", "Amethyst"),
    ("AmethystClusterBlock", "Amethyst"),
    ("BellBlock", "Bell"),
    ("BigDripleafBlock", "BigDripleaf"),
    ("CampfireBlock", "Campfire"),
    ("ChorusFlowerBlock", "ChorusFlower"),
    ("DecoratedPotBlock", "DecoratedPot"),
    ("SpeleothemBlock", "Speleothem"),
    ("TargetBlock", "Target"),
    ("TntBlock", "Tnt"),
];
const DROPS_RULES: [(&str, &str); 6] = [
    ("BlockBehaviour", "Table"),
    ("ShulkerBoxBlock", "Table"),
    ("DecoratedPotBlock", "Table"),
    ("BeehiveBlock", "Table"),
    ("LiquidBlock", "Table"),
    ("MovingPistonBlock", "MovedBlock"),
];
const AFTER_BREAK_RULES: [(&str, &str); 6] = [
    ("SpawnerBlock", "Spawner"),
    ("BlockBehaviour", "Nothing"),
    ("InfestedBlock", "Infestation"),
    ("DropExperienceBlock", "Experience"),
    ("DropExperienceEntityBlock", "Experience"),
    ("RedStoneOreBlock", "Experience"),
];
const BLOCK_FIELDS: usize = 33;
const CLONE_ITEM_FIELD: usize = 32;
const PROJECTILE_HIT_FIELD: usize = 31;
const BEACON_BEAM_FIELD: usize = 25;
const EXPLOSION_FIELD: usize = 27;
const LOOT_FIELD: usize = 23;
const CAULDRON_FIELD: usize = 26;
const CAULDRONS: [(&str, &str); 5] = [("", "None"), ("EMPTY", "Empty"), ("WATER", "Water"), ("LAVA", "Lava"), ("POWDER_SNOW", "PowderSnow")];
const HOOKS: usize = 9;

pub fn generate(state_count: usize, out: &mut String) {
    let out_dir = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let extracted = Path::new(&out_dir).join(EXTRACTION.outputs[0]);
    let interactions = read_json(&extracted);
    let blocks: Vec<String> = list(&interactions["blocks"], "blocks").iter().map(block).collect();
    writeln!(out, "pub static BLOCK_INTERACTIONS: [BlockInteraction; {}] = [{}];", blocks.len(), blocks.join(",")).unwrap();
    let states = list(&interactions["states"], "states");
    assert_eq!(states.len(), state_count, "the interaction extractor and blocks.json disagree on the state count");
    let states: Vec<String> = states.iter().map(state).collect();
    writeln!(out, "pub static STATE_INTERACTIONS: [StateInteraction; {}] = [{}];", states.len(), states.join(",")).unwrap();
    let items: Vec<String> = list(&interactions["items"], "items").iter().map(item).collect();
    writeln!(out, "pub static ITEM_INTERACTIONS: [ItemInteraction; {}] = [{}];", items.len(), items.join(",")).unwrap();
    let mut waxed = pairs(&interactions["waxed"], "waxed blocks");
    waxed.sort_unstable();
    writeln!(out, "pub static WAXED: [(u16, u16); {}] = {waxed:?};", waxed.len()).unwrap();
    let mut infested = pairs(&interactions["infested"], "infested blocks");
    infested.sort_unstable();
    writeln!(out, "pub static INFESTED: [(u16, u16); {}] = {infested:?};", infested.len()).unwrap();
    let plant_heads: Vec<i64> = list(&interactions["plant_heads"], "plant heads").iter().map(number).collect();
    writeln!(out, "pub static PLANT_HEADS: [u16; {}] = {plant_heads:?};", plant_heads.len()).unwrap();
}

fn list<'a>(value: &'a Value, what: &str) -> &'a Vec<Value> {
    value.as_array().unwrap_or_else(|| panic!("extracted {what} are a list"))
}

fn number(value: &Value) -> i64 {
    value.as_i64().expect("an extracted number")
}

fn flag(value: &Value) -> bool {
    value.as_bool().expect("an extracted flag")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("an extracted class name")
}

fn float(value: &Value) -> String {
    format!("f32::from_bits({})", number(value) as u32)
}

fn pairs(value: &Value, what: &str) -> Vec<(i64, i64)> {
    list(value, what)
        .iter()
        .map(|pair| {
            let pair = list(pair, what);
            (number(&pair[0]), number(&pair[1]))
        })
        .collect()
}

fn hooked(table: &[(&str, &str)], hook: &str, class: &str) -> String {
    crate::unmapped::mapped(table, hook, class).to_owned()
}

fn after_break(fields: &[Value]) -> String {
    let rule = hooked(&AFTER_BREAK_RULES, "spawnAfterBreak", text(&fields[HOOKS + 13]));
    if rule != "Experience" {
        return format!("AfterBreakRule::{rule}");
    }
    let range = list(&fields[LOOT_FIELD + 1], "experience range");
    let [kind, min, max] = &range[..] else {
        panic!("an experience block has no experience range");
    };
    match text(kind) {
        "constant" => format!("AfterBreakRule::Experience(ExperienceRange::Constant({}))", number(min)),
        _ => format!("AfterBreakRule::Experience(ExperienceRange::Uniform({}, {}))", number(min), number(max)),
    }
}

fn explosion(fields: &[Value]) -> String {
    let hit = text(&fields[EXPLOSION_FIELD + 1]);
    let exploded = text(&fields[EXPLOSION_FIELD + 2]);
    let drops = text(&fields[EXPLOSION_FIELD + 3]);
    let rule = match (hit, exploded, drops) {
        ("BlockBehaviour", "Block", "Block") => "Plain".to_owned(),
        ("BlockBehaviour", "TntBlock", "TntBlock") => "Tnt".to_owned(),
        (hit, "Block", "Block") => match TRIGGERED_BY_EXPLOSIONS.iter().find(|(class, _)| *class == hit) {
            Some((_, trigger)) => format!("Triggered(ExplosionTrigger::{trigger})"),
            None => hooked(&EXPLOSION_HIT_RULES, "onExplosionHit", hit),
        },
        _ => {
            crate::unmapped::note("onExplosionHit, wasExploded and dropFromExplosion", &format!("{hit}, {exploded} and {drops}"));
            "Unmapped".to_owned()
        }
    };
    format!("ExplosionRule::{rule}")
}

fn clone_rule(fields: &[Value]) -> String {
    let class = text(&fields[HOOKS + 9]);
    let (_, rule) = CLONE_RULES
        .iter()
        .find(|(name, _)| *name == class)
        .unwrap_or_else(|| panic!("{class}.getCloneItemStack isn't ported"));
    match *rule {
        "Item" => format!("CloneRule::Item({})", number(&fields[CLONE_ITEM_FIELD])),
        rule => format!("CloneRule::{rule}"),
    }
}

fn projectile_hit(fields: &[Value]) -> String {
    let class = text(&fields[PROJECTILE_HIT_FIELD]);
    let (_, rule) = PROJECTILE_HIT_RULES
        .iter()
        .find(|(name, _)| *name == class)
        .unwrap_or_else(|| panic!("{class}.onProjectileHit isn't ported"));
    format!("ProjectileHitRule::{rule}")
}

fn block(value: &Value) -> String {
    let fields = list(value, "block fields");
    assert_eq!(fields.len(), BLOCK_FIELDS, "an extracted block has {BLOCK_FIELDS} fields");
    let hook = |index: usize| text(&fields[HOOKS + index]);
    let default = |index: usize, class: &str| hook(index) == class;
    format!(
        "BlockInteraction {{ destroy_time: {}, requires_tool: {}, replaceable: {}, item: {}, game_master: {}, enabled: {}, \
         open_sound: {}, close_sound: {}, opens_by_hand: {}, opens_by_wind: {}, place: PlaceRule::{}, replace: ReplaceRule::{}, use_without_item: UseRule::{}, \
         use_item_on: UseItemRule::{}, will_destroy: WillDestroyRule::{}, attack: AttackRule::{}, default_progress: {}, placed_by: PlacedByRule::{}, \
         clone: {}, player_destroy: PlayerDestroyRule::{}, destroy: DestroyRule::{}, drops: DropsRule::{}, after_break: {}, loot: {:?}, beacon_beam: {}, cauldron: CauldronKind::{}, explosion_resistance: {}, explosion: {}, projectile_hit: {} }}",
        float(&fields[0]),
        flag(&fields[1]),
        flag(&fields[2]),
        number(&fields[3]),
        flag(&fields[4]),
        flag(&fields[5]),
        number(&fields[6]),
        number(&fields[7]),
        number(&fields[8]) & 1 != 0,
        number(&fields[8]) & 2 != 0,
        hooked(&PLACE_RULES, "getStateForPlacement", hook(0)),
        hooked(&REPLACE_RULES, "canBeReplaced", hook(1)),
        hooked(&USE_RULES, "useWithoutItem", hook(2)),
        hooked(&USE_ITEM_RULES, "useItemOn", hook(3)),
        hooked(&WILL_DESTROY_RULES, "playerWillDestroy", hook(4)),
        hooked(&ATTACK_RULES, "attack", hook(5)),
        default(6, DEFAULT_PROGRESS),
        hooked(&PLACED_BY_RULES, "setPlacedBy", hook(7)),
        clone_rule(fields),
        hooked(&PLAYER_DESTROY_RULES, "playerDestroy", hook(10)),
        hooked(&DESTROY_RULES, "destroy", hook(11)),
        hooked(&DROPS_RULES, "getDrops", hook(12)),
        after_break(fields),
        text(&fields[LOOT_FIELD]),
        flag(&fields[BEACON_BEAM_FIELD]),
        hooked(&CAULDRONS, "the cauldron interactions", text(&fields[CAULDRON_FIELD])),
        float(&fields[EXPLOSION_FIELD]),
        explosion(fields),
        projectile_hit(fields),
    )
}

fn state(value: &Value) -> String {
    let fields = list(value, "state fields");
    let [center, rigid, fluid] = &fields[..] else {
        panic!("an extracted state is [center, rigid, fluid]");
    };
    format!(
        "StateInteraction {{ center: {}, rigid: {}, fluid: {} }}",
        number(center),
        number(rigid),
        number(fluid),
    )
}

fn item(value: &Value) -> String {
    let fields = list(value, "item fields");
    let [class, block, wall, attachment, enabled, places_fluid, use_class, use_on_class, duration_class, fixed_duration, cleaning, steered, steer_damage, place_sound, name_class, description, destroyed_class, click_class, applies_to_signs, map, banner] = &fields[..] else {
        panic!("an extracted item is [class, block, wall, attachment, enabled, places fluid, use, useOn, getUseDuration, fixed duration, cauldron cleaning, steered type, steer damage, place sound, getName, description id, onDestroyed, overrideStackedOnOther, is a sign applicator, is a map, is a banner]");
    };
    let name = match hooked(&ITEM_NAME_RULES, "getName", text(name_class)) {
        rule if rule == "Default" || rule == "Air" || rule == "Compass" => rule,
        rule => format!("{rule}({:?})", text(description)),
    };
    let destroyed = match text(destroyed_class) {
        "Item" => "None",
        "BlockItem" => "Container",
        "BundleItem" => "Bundle",
        other => panic!("{other}.onDestroyed isn't ported"),
    };
    let bundle_clicks = match text(click_class) {
        "Item" => false,
        "BundleItem" => true,
        other => panic!("{other}.overrideStackedOnOther isn't ported"),
    };
    let place_sound = u32::try_from(number(place_sound)).map_or("None".to_owned(), |sound| format!("Some({sound})"));
    let steering = if number(steered) < 0 { "None".to_owned() } else { format!("Some(Steering {{ entity_type: {}, damage: {} }})", number(steered), number(steer_damage)) };
    let use_duration = match text(duration_class) {
        "Item" => "UseDuration::Components".to_owned(),
        "InstrumentItem" => "UseDuration::Instrument".to_owned(),
        _ => format!("UseDuration::Fixed({})", number(fixed_duration)),
    };
    let place = if number(block) < 0 {
        "None".to_owned()
    } else {
        hooked(&ITEM_PLACE_RULES, "the item placement", text(class))
    };
    format!(
        "ItemInteraction {{ block: {}, wall: {}, attachment: {}, enabled: {}, places_fluid: {}, spawn_egg: {}, place: ItemPlaceRule::{place}, use_rule: ItemUseRule::{}, use_on: ItemUseOnRule::{}, use_duration: {use_duration}, cleaning: CauldronCleaning::{}, steering: {steering}, sign_applicator: SignApplicator::{}, place_sound: {place_sound}, name: ItemNameRule::{name}, destroyed: DestroyedRule::{destroyed}, bundle_clicks: {bundle_clicks}, map: {}, banner: {} }}",
        number(block),
        number(wall),
        number(attachment),
        flag(enabled),
        flag(places_fluid),
        text(class) == "SpawnEggItem",
        hooked(&ITEM_USE_RULES, "Item.use", text(use_class)),
        hooked(&ITEM_USE_ON_RULES, "Item.useOn", text(use_on_class)),
        text(cleaning),
        if flag(applies_to_signs) { hooked(&SIGN_APPLICATORS, "tryApplyToSign", text(class)) } else { "None".to_owned() },
        flag(map),
        flag(banner),
    )
}
