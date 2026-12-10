use std::fmt::Write;
use std::path::Path;

use serde_json::Value;

use crate::extractor::Extraction;

pub const EXTRACTION: Extraction = Extraction { source: "build/GameRuleDefinitions.java", outputs: &["game_rules.json"] };

pub fn generate(out_dir: &Path, out: &mut String) {
    let extracted = out_dir.join(EXTRACTION.outputs[0]);
    let text = std::fs::read_to_string(&extracted).expect("the extractor wrote its output");
    let rules: Vec<Value> = serde_json::from_str(&text).expect("extracted game rules are JSON");
    let mut table = String::new();
    let mut ids = String::new();
    for (id, entry) in rules.iter().enumerate() {
        let name = entry["id"].as_str().expect("game rule ids are text");
        let int = |key: &str| {
            entry[key]
                .as_i64()
                .and_then(|value| i32::try_from(value).ok())
                .unwrap_or_else(|| panic!("game rule {name} lacks an int {key}"))
        };
        let bound = |key: &str| match &entry[key] {
            Value::Null => "None".to_owned(),
            value => format!("Some({})", value.as_i64().and_then(|value| i32::try_from(value).ok()).unwrap_or_else(|| panic!("game rule {name} has a non-int {key}"))),
        };
        let kind = match entry["type"].as_str() {
            Some("bool") => format!(
                "GameRuleKind::Bool {{ default: {} }}",
                entry["default"].as_bool().expect("boolean rules default to a flag")
            ),
            Some("int") => format!(
                "GameRuleKind::Int(IntRule {{ default: {}, min: {}, max: {} }})",
                int("default"),
                bound("min"),
                bound("max")
            ),
            other => panic!("game rule {name} has an unknown type {other:?}"),
        };
        let enabled = entry["enabled"].as_bool().expect("enabled is a flag");
        let features: Vec<&str> = entry["features"].as_array().expect("features are a list").iter().map(|feature| feature.as_str().expect("feature names are text")).collect();
        write!(table, "GameRuleDefinition {{ name: {name:?}, kind: {kind}, enabled: {enabled}, features: &{features:?} }},")
            .expect("writing to a string");
        write!(ids, "pub const {}: usize = {id};", name.to_uppercase()).expect("writing to a string");
    }
    writeln!(
        out,
        "pub static GAME_RULES: [GameRuleDefinition; {}] = [{table}];",
        rules.len()
    )
    .expect("writing to a string");
    writeln!(out, "pub mod game_rule_ids {{ {ids} }}").expect("writing to a string");
}
