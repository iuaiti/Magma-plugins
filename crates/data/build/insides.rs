use std::env;
use std::fmt::Write;
use std::path::Path;

use serde_json::Value;

use crate::extractor::Extraction;
use crate::read_json;

pub const EXTRACTION: Extraction = Extraction { source: "build/BlockInsides.java", outputs: &["block_insides.json"] };
const INSIDE_RULES: &[(&str, &str)] = &[
    ("BlockBehaviour", "None"),
    ("BaseFireBlock", "Fire"),
    ("WebBlock", "Web"),
    ("SweetBerryBushBlock", "SweetBerryBush"),
    ("PowderSnowBlock", "PowderSnow"),
    ("HoneyBlock", "Honey"),
    ("BubbleColumnBlock", "BubbleColumn"),
    ("CactusBlock", "Cactus"),
    ("WitherRoseBlock", "WitherRose"),
    ("CampfireBlock", "Campfire"),
    ("BasePressurePlateBlock", "PressurePlate"),
    ("TripWireBlock", "Tripwire"),
    ("DetectorRailBlock", "DetectorRail"),
    ("EndPortalBlock", "EndPortal"),
    ("NetherPortalBlock", "NetherPortal"),
    ("EndGatewayBlock", "EndGateway"),
    ("LavaCauldronBlock", "LavaCauldron"),
    ("LayeredCauldronBlock", "LayeredCauldron"),
    ("HopperBlock", "Hopper"),
    ("FrogspawnBlock", "Frogspawn"),
    ("LilyPadBlock", "LilyPad"),
    ("BigDripleafBlock", "BigDripleaf"),
    ("ButtonBlock", "Button"),
    ("CropBlock", "Crop"),
    ("PitcherCropBlock", "Crop"),
    ("EyeblossomBlock", "Eyeblossom"),
];
const STEP_RULES: &[(&str, &str)] = &[
    ("Block", "None"),
    ("MagmaBlock", "Magma"),
    ("SlimeBlock", "Slime"),
    ("SculkShriekerBlock", "Shrieker"),
    ("RedStoneOreBlock", "RedstoneOre"),
    ("TurtleEggBlock", "TurtleEgg"),
    ("SculkSensorBlock", "SculkSensor"),
    ("BrittleIceBlock", "BrittleIce"),
];
const SHAPE_RULES: &[(&str, &str)] = &[
    ("BlockBehaviour", "Block"),
    ("EndPortalBlock", "Outline"),
    ("TripWireBlock", "Outline"),
    ("PowderSnowBlock", "PowderSnow"),
    ("LavaCauldronBlock", "Boxes"),
    ("LayeredCauldronBlock", "Boxes"),
];

pub fn generate(out: &mut String) {
    let out_dir = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let extracted = Path::new(&out_dir).join(EXTRACTION.outputs[0]);
    let insides = read_json(&extracted);
    let blocks: Vec<String> = list(&insides["blocks"]).iter().map(block).collect();
    writeln!(out, "pub static BLOCK_INSIDES: [BlockInside; {}] = [{}];", blocks.len(), blocks.join(",")).unwrap();
    let shapes: Vec<String> = list(&insides["shapes"]).iter().map(shape).collect();
    writeln!(out, "pub static INSIDE_BOXES: [(u16, &[[f64; 6]]); {}] = [{}];", shapes.len(), shapes.join(",")).unwrap();
}

fn block(value: &Value) -> String {
    let [inside, step, shape, damage, plate] = &list(value)[..] else {
        panic!("an extracted block is [inside class, step class, inside shape class, fire damage, plate]");
    };
    let [kind, pressed, on, off, weight] = &list(plate)[..] else {
        panic!("an extracted plate is [sensitivity, pressed ticks, click on, click off, max weight]");
    };
    let kind = match text(kind) {
        "none" => "None",
        "everything" => "Everything",
        "mobs" => "Mobs",
        "weighted" => "Weighted",
        other => panic!("{other} is not a known pressure plate sensitivity"),
    };
    format!(
        "BlockInside {{ inside: InsideRule::{}, step: StepRule::{}, shape: InsideShape::{}, fire_damage: f32::from_bits({}), plate: Plate {{ kind: PlateKind::{kind}, pressed_ticks: {}, click_on: {}, click_off: {}, max_weight: {} }} }}",
        crate::unmapped::mapped(INSIDE_RULES, "entityInside", text(inside)),
        crate::unmapped::mapped(STEP_RULES, "stepOn", text(step)),
        known(SHAPE_RULES, text(shape)),
        number(damage) as u32,
        number(pressed),
        number(on),
        number(off),
        number(weight)
    )
}

fn shape(value: &Value) -> String {
    let [state, boxes] = &list(value)[..] else {
        panic!("an extracted inside shape is [state, boxes]");
    };
    let boxes: Vec<String> = list(boxes)
        .iter()
        .map(|part| {
            let bounds: Vec<String> = list(part).iter().map(|bits| format!("f64::from_bits({})", number(bits) as u64)).collect();
            format!("[{}]", bounds.join(","))
        })
        .collect();
    format!("({}, &[{}])", number(state), boxes.join(","))
}

fn known(rules: &[(&str, &'static str)], class: &str) -> &'static str {
    rules
        .iter()
        .find(|(name, _)| *name == class)
        .map(|(_, rule)| *rule)
        .unwrap_or_else(|| panic!("{class} has its own entity inside shape, which is not ported"))
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().expect("extracted inside data are lists")
}

fn number(value: &Value) -> i64 {
    value.as_i64().expect("an extracted number")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("an extracted class name")
}
