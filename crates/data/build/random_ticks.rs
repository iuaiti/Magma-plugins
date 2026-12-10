use std::env;
use std::fmt::Write;
use std::path::Path;

use serde_json::Value;

use crate::extractor::Extraction;
use crate::read_json;

pub const EXTRACTION: Extraction = Extraction { source: "build/RandomTicks.java", outputs: &["random_ticks.json"] };
const RANDOM_RULES: &[(&str, &str)] = &[
    ("BlockBehaviour", "None"),
    ("CropBlock", "Crop"),
    ("BeetrootBlock", "GatedCrop"),
    ("TorchflowerCropBlock", "GatedCrop"),
    ("NetherWartBlock", "NetherWart"),
    ("CocoaBlock", "Cocoa"),
    ("SweetBerryBushBlock", "SweetBerryBush"),
    ("StemBlock", "Stem"),
    ("SugarCaneBlock", "SugarCane"),
    ("CactusBlock", "Cactus"),
    ("BambooStalkBlock", "Bamboo"),
    ("BambooSaplingBlock", "BambooSapling"),
    ("PitcherCropBlock", "PitcherCrop"),
    ("SaplingBlock", "Sapling"),
    ("LeavesBlock", "Leaves"),
    ("LiquidBlock", "Liquid"),
    ("MushroomBlock", "Mushroom"),
    ("NyliumBlock", "Nylium"),
    ("MangrovePropaguleBlock", "Propagule"),
    ("GrowingPlantHeadBlock", "GrowingPlant"),
    ("VineBlock", "Vine"),
    ("SpreadingSnowyBlock", "Spreading"),
    ("FarmlandBlock", "Farmland"),
    ("SnowLayerBlock", "SnowLayer"),
    ("IceBlock", "Ice"),
    ("WeatheringCopperFullBlock", "Weathering"),
    ("WeatheringCopperSlabBlock", "Weathering"),
    ("WeatheringCopperStairBlock", "Weathering"),
    ("WeatheringCopperDoorBlock", "Weathering"),
    ("WeatheringCopperTrapDoorBlock", "Weathering"),
    ("WeatheringCopperBulbBlock", "Weathering"),
    ("WeatheringCopperGrateBlock", "Weathering"),
    ("WeatheringCopperBarsBlock", "Weathering"),
    ("WeatheringCopperChainBlock", "Weathering"),
    ("WeatheringCopperGolemStatueBlock", "Weathering"),
    ("WeatheringLanternBlock", "Weathering"),
    ("WeatheringLightningRodBlock", "Weathering"),
    ("WeatheringCopperChestBlock", "WeatheringChest"),
    ("SpeleothemBlock", "Speleothem"),
    ("PointedDripstoneBlock", "PointedDripstone"),
    ("IcicleBlock", "Icicle"),
    ("RedStoneOreBlock", "RedstoneOre"),
    ("BuddingAmethystBlock", "BuddingAmethyst"),
    ("ChorusFlowerBlock", "ChorusFlower"),
    ("EyeblossomBlock", "Eyeblossom"),
    ("FlowerPotBlock", "FlowerPot"),
    ("TurtleEggBlock", "TurtleEgg"),
    ("DriedGhastBlock", "DriedGhast"),
    ("NetherPortalBlock", "NetherPortal"),
];
const BONEMEAL_RULES: &[(&str, &str)] = &[
    ("", "None"),
    ("StemBlock", "Stem"),
    ("SaplingBlock", "Sapling"),
    ("MangrovePropaguleBlock", "Propagule"),
    ("AzaleaBlock", "Azalea"),
    ("SweetBerryBushBlock", "SweetBerry"),
    ("CocoaBlock", "Cocoa"),
    ("TallGrassBlock", "TallGrass"),
    ("TallFlowerBlock", "TallFlower"),
    ("GrassBlock", "Grass"),
    ("MushroomBlock", "Mushroom"),
    ("NyliumBlock", "Nylium"),
    ("NetherrackBlock", "Netherrack"),
    ("BonemealableFeaturePlacerBlock", "FeaturePlacer"),
    ("SeagrassBlock", "Seagrass"),
    ("NetherFungusBlock", "Fungus"),
    ("BambooStalkBlock", "Bamboo"),
    ("BambooSaplingBlock", "BambooSapling"),
    ("GrowingPlantHeadBlock", "GrowingHead"),
    ("GrowingPlantBodyBlock", "GrowingBody"),
    ("CaveVinesBlock", "Berries"),
    ("CaveVinesPlantBlock", "Berries"),
    ("SeaPickleBlock", "SeaPickle"),
    ("RootedDirtBlock", "RootedDirt"),
    ("GlowLichenBlock", "GlowLichen"),
    ("BigDripleafBlock", "BigDripleaf"),
    ("BigDripleafStemBlock", "BigDripleafStem"),
    ("SmallDripleafBlock", "SmallDripleaf"),
    ("FlowerBedBlock", "FlowerBed"),
    ("MossyCarpetBlock", "MossyCarpet"),
    ("BushBlock", "SpreadSelf"),
    ("FireflyBushBlock", "SpreadSelf"),
    ("TallDryGrassBlock", "TallDryGrass"),
    ("ShortDryGrassBlock", "ShortDryGrass"),
    ("HangingMossBlock", "HangingMoss"),
    ("MangroveLeavesBlock", "MangroveLeaves"),
    ("PitcherCropBlock", "PitcherCrop"),
    ("ShelfMushroomBlock", "ShelfMushroom"),
];
const CROP_INCREASES: &[(&str, &str)] = &[("CropBlock", "Crop"), ("BeetrootBlock", "CropThird"), ("TorchflowerCropBlock", "CropOne")];
const PRECIPITATION_RULES: &[(&str, &str)] = &[
    ("Block", "Ignore"),
    ("CauldronBlock", "Cauldron"),
    ("LayeredCauldronBlock", "Layered"),
];

pub fn generate(state_count: usize, out: &mut String) {
    let out_dir = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let extracted = Path::new(&out_dir).join(EXTRACTION.outputs[0]);
    let ticks = read_json(&extracted);
    let blocks: Vec<String> = list(&ticks["blocks"]).iter().map(block).collect();
    writeln!(out, "pub static RANDOM_TICK_BLOCKS: [RandomTickBlock; {}] = [{}];", blocks.len(), blocks.join(",")).unwrap();
    let states = list(&ticks["states"]);
    assert_eq!(states.len(), state_count, "the random tick extractor and blocks.json disagree on the state count");
    let states: Vec<String> = states.iter().map(|flags| number(flags).to_string()).collect();
    writeln!(out, "pub static RANDOM_TICK_STATES: [u8; {}] = [{}];", states.len(), states.join(",")).unwrap();
    let growers: Vec<String> = list(&ticks["growers"]).iter().map(grower).collect();
    writeln!(out, "pub static TREE_GROWERS: [TreeGrower; {}] = [{}];", growers.len(), growers.join(",")).unwrap();
}

fn features(value: &Value) -> String {
    let entries: Vec<String> = list(value)
        .iter()
        .map(|entry| {
            let [feature, weight] = &list(entry)[..] else {
                panic!("a grower's feature is [feature, weight]");
            };
            format!("({:?}, {})", text(feature), number(weight))
        })
        .collect();
    format!("&[{}]", entries.join(","))
}

fn grower(value: &Value) -> String {
    let [name, trees, mega_trees, flower_trees, shortest] = &list(value)[..] else {
        panic!("an extracted grower is [name, trees, mega trees, flower trees, shortest tree]");
    };
    let shortest = match text(shortest) {
        "" => "None".to_owned(),
        feature => format!("Some({feature:?})"),
    };
    format!(
        "TreeGrower {{ name: {:?}, trees: {}, mega_trees: {}, flower_trees: {}, shortest: {shortest} }}",
        text(name),
        features(trees),
        features(mega_trees),
        features(flower_trees)
    )
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().expect("extracted random tick data are lists")
}

fn number(value: &Value) -> i64 {
    value.as_i64().expect("an extracted number")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("an extracted name")
}

fn rule(rules: &[(&str, &'static str)], class: &str) -> &'static str {
    rules
        .iter()
        .find(|(name, _)| *name == class)
        .map(|(_, rule)| *rule)
        .unwrap_or_else(|| panic!("{class} is not a known rule class"))
}

fn block(value: &Value) -> String {
    let fields = list(value);
    let [random, _tick, precipitation, numbers, chance, name, bonemeal, increase, grown] = &fields[..] else {
        panic!("an extracted block is [random tick class, tick class, precipitation class, numbers, chance, name, bonemeal class, crop increase class, grown block]");
    };
    let bonemeal = match text(bonemeal) {
        "CropBlock" => crate::unmapped::mapped(CROP_INCREASES, "getBonemealAgeIncrease", text(increase)),
        class => crate::unmapped::mapped(BONEMEAL_RULES, "performBonemeal", class),
    };
    let random = crate::unmapped::mapped(RANDOM_RULES, "randomTick", text(random));
    let precipitation = match rule(PRECIPITATION_RULES, text(precipitation)) {
        "Layered" if text(name) == "rain" => "RainCauldron",
        "Layered" if text(name) == "snow" => "SnowCauldron",
        "Layered" => panic!("a layered cauldron fills from {}", text(name)),
        other => other,
    };
    let numbers: Vec<String> = list(numbers).iter().map(|value| number(value).to_string()).collect();
    format!(
        "RandomTickBlock {{ rule: RandomTickRule::{random}, precipitation: PrecipitationRule::{precipitation}, numbers: &[{}], chance: f64::from_bits({}), name: {:?}, bonemeal: BonemealRule::{bonemeal}, grown: {} }}",
        numbers.join(","),
        number(chance) as u64,
        text(name),
        number(grown)
    )
}
