use std::env;
use std::fs;
use std::fmt::Write;
use std::path::Path;

use serde_json::Value;

use crate::extractor::Extraction;

pub const EXTRACTION: Extraction = Extraction { source: "build/EnvironmentAttributes.java", outputs: &["environment_attributes.json"] };

pub fn generate(out: &mut String) {
    let out_dir = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let extracted = Path::new(&out_dir).join(EXTRACTION.outputs[0]);
    let text = fs::read_to_string(&extracted).expect("the extracted attributes are readable");
    let json: Value = serde_json::from_str(&text).expect("the extracted attributes are JSON");
    let attributes = json.as_array().expect("the extracted attributes are a list");
    let mut table = String::new();
    let mut ids = String::new();
    for (index, attribute) in attributes.iter().enumerate() {
        let fields = attribute.as_array().expect("an extracted attribute is a list");
        let text = |index: usize| fields[index].as_str().expect("attribute names and types are text");
        let flag = |index: usize| fields[index].as_bool().expect("attribute flags are booleans");
        let range = match fields.get(5..7) {
            Some([min, max]) => format!("Some((f32::from_bits({}), f32::from_bits({})))", bits(min), bits(max)),
            _ => "None".to_owned(),
        };
        write!(
            table,
            "EnvironmentAttributeData {{ name: {:?}, kind: {:?}, syncable: {}, positional: {}, default: {:?}, range: {range} }},",
            text(0),
            text(1),
            flag(2),
            flag(3),
            text(4)
        )
        .unwrap();
        writeln!(ids, "pub const {}: usize = {index};", constant(text(0))).unwrap();
    }
    writeln!(out, "pub static ENVIRONMENT_ATTRIBUTES: [EnvironmentAttributeData; {}] = [{table}];", attributes.len()).unwrap();
    writeln!(out, "pub mod environment_attribute_ids {{ {ids} }}").unwrap();
}

fn constant(name: &str) -> String {
    let (_, path) = name.rsplit_once('/').expect("environment attribute names have a category");
    path.to_uppercase()
}

fn bits(value: &Value) -> u32 {
    value.as_i64().expect("float bits are integers") as i32 as u32
}
