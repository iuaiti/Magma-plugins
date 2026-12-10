use std::fmt::Write;
use std::path::Path;

use serde_json::Value;

use crate::extractor::Extraction;

pub const EXTRACTION: Extraction = Extraction { source: "build/MobEffectDefinitions.java", outputs: &["mob_effects.json", "potions.json", "suspicious_effects.json"] };

fn kind(name: &str, entry: &Value) -> &'static str {
    match entry["class"].as_str() {
        Some("MobEffect") => "EffectKind::Plain",
        Some("RegenerationMobEffect") => "EffectKind::Regeneration",
        Some("PoisonMobEffect") => "EffectKind::Poison",
        Some("WitherMobEffect") => "EffectKind::Wither",
        Some("HealOrHarmMobEffect") if entry["harm"].as_bool() == Some(true) => "EffectKind::Harm",
        Some("HealOrHarmMobEffect") => "EffectKind::Heal",
        Some("HungerMobEffect") => "EffectKind::Hunger",
        Some("SaturationMobEffect") => "EffectKind::Saturation",
        Some("AbsorptionMobEffect") => "EffectKind::Absorption",
        Some("BadOmenMobEffect") => "EffectKind::BadOmen",
        Some("RaidOmenMobEffect") => "EffectKind::RaidOmen",
        Some("WindChargedMobEffect") => "EffectKind::WindCharged",
        Some("WeavingMobEffect") => "EffectKind::Weaving",
        Some("OozingMobEffect") => "EffectKind::Oozing",
        Some("InfestedMobEffect") => "EffectKind::Infested",
        Some("FreezingMobEffect") => "EffectKind::Freezing",
        other => panic!("mob effect {name} is a {other:?}, whose behavior is not ported"),
    }
}

pub fn generate(out_dir: &Path, out: &mut String) {
    let extracted = out_dir.join(EXTRACTION.outputs[0]);
    let potions = out_dir.join(EXTRACTION.outputs[1]);
    let holders = out_dir.join(EXTRACTION.outputs[2]);
    write_potions(&potions, out);
    write_suspicious_effects(&holders, out);
    let text = std::fs::read_to_string(&extracted).expect("the extractor wrote its output");
    let effects: Vec<Value> = serde_json::from_str(&text).expect("extracted mob effects are JSON");
    let mut table = String::new();
    let mut ids = String::new();
    for (id, entry) in effects.iter().enumerate() {
        let name = entry["id"].as_str().expect("mob effect ids are text");
        let int = |key: &str| {
            entry[key]
                .as_i64()
                .unwrap_or_else(|| panic!("mob effect {name} lacks {key}"))
        };
        let flag = |key: &str| {
            entry[key]
                .as_bool()
                .unwrap_or_else(|| panic!("mob effect {name} lacks {key}"))
        };
        let modifiers: Vec<String> = entry["modifiers"]
            .as_array()
            .expect("modifiers are a list")
            .iter()
            .map(|modifier| {
                let attribute = modifier["attribute"].as_str().expect("modifier attributes are text");
                let constant = attribute
                    .strip_prefix("minecraft:")
                    .expect("vanilla attributes are in the minecraft namespace")
                    .to_uppercase();
                let amount: i64 = modifier["amount"]
                    .as_str()
                    .and_then(|bits| bits.parse().ok())
                    .unwrap_or_else(|| panic!("mob effect {name} has a modifier without an amount"));
                format!(
                    "EffectModifier {{ attribute: attribute_ids::{constant}, id: {:?}, amount: f64::from_bits({}u64), operation: {} }}",
                    modifier["id"].as_str().expect("modifier ids are text"),
                    amount as u64,
                    modifier["operation"].as_u64().expect("operations are numbers")
                )
            })
            .collect();
        let sound = match entry.get("sound").and_then(Value::as_str) {
            Some(sound) => format!("Some({sound:?})"),
            None => "None".to_owned(),
        };
        write!(
            table,
            "MobEffectDefinition {{ name: {name:?}, kind: {}, instantaneous: {}, sound: {sound}, particle: {}, colored: {}, plain_color: {}, ambient_color: {}, modifiers: &[{}] }},",
            kind(name, entry),
            flag("instantaneous"),
            int("particle"),
            flag("colored"),
            int("plain_color"),
            int("ambient_color"),
            modifiers.join(", ")
        )
        .expect("writing to a string");
        let constant = name
            .strip_prefix("minecraft:")
            .expect("vanilla mob effects are in the minecraft namespace")
            .to_uppercase();
        write!(ids, "pub const {constant}: usize = {id};").expect("writing to a string");
    }
    writeln!(
        out,
        "pub static MOB_EFFECTS: [MobEffectDefinition; {}] = [{table}];",
        effects.len()
    )
    .expect("writing to a string");
    writeln!(out, "pub mod effect_ids {{ {ids} }}").expect("writing to a string");
}

fn write_potions(extracted: &Path, out: &mut String) {
    let text = std::fs::read_to_string(extracted).expect("the extractor wrote the potions");
    let potions: Vec<Value> = serde_json::from_str(&text).expect("extracted potions are JSON");
    let mut table = String::new();
    let mut names = String::new();
    for potion in &potions {
        let name = potion["name"].as_str().expect("potion names are text");
        write!(names, "{name:?},").expect("writing to a string");
        let effects: Vec<Vec<Value>> = serde_json::from_value(potion["effects"].clone()).expect("potion effects are lists");
        let instances: Vec<String> = effects
            .iter()
            .map(|fields| {
                let [effect, duration, amplifier, ambient, visible, show_icon] = &fields[..] else {
                    panic!("a potion effect is [effect, duration, amplifier, ambient, visible, show icon]");
                };
                let number = |value: &Value| value.as_i64().expect("potion numbers are integers");
                let flag = |value: &Value| value.as_bool().expect("potion flags are booleans");
                format!(
                    "PotionEffect {{ effect: {}, duration: {}, amplifier: {}, ambient: {}, visible: {}, show_icon: {} }}",
                    number(effect),
                    number(duration),
                    number(amplifier),
                    flag(ambient),
                    flag(visible),
                    flag(show_icon)
                )
            })
            .collect();
        write!(table, "&[{}],", instances.join(", ")).expect("writing to a string");
    }
    writeln!(out, "pub static POTIONS: [&[PotionEffect]; {}] = [{table}];", potions.len()).expect("writing to a string");
    writeln!(out, "pub static POTION_NAMES: [&str; {}] = [{names}];", potions.len()).expect("writing to a string");
}

fn write_suspicious_effects(extracted: &Path, out: &mut String) {
    let text = std::fs::read_to_string(extracted).expect("the extractor wrote the suspicious effect holders");
    let holders: Vec<(u32, Vec<(u32, i32)>)> = serde_json::from_str(&text).expect("extracted suspicious effects are [item, [[effect, duration]]] pairs");
    let entries: Vec<String> = holders
        .iter()
        .map(|(item, effects)| {
            let effects: Vec<String> = effects.iter().map(|(effect, duration)| format!("SuspiciousEffect {{ effect: {effect}, duration: {duration} }}")).collect();
            format!("({item}, &[{}])", effects.join(", "))
        })
        .collect();
    writeln!(out, "pub static SUSPICIOUS_EFFECTS: [(u32, &[SuspiciousEffect]); {}] = [{}];", entries.len(), entries.join(",")).expect("writing to a string");
}
