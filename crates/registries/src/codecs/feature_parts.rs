use calcite_codec::{DataResult, json};
use calcite_java::json::JsonElement;
use calcite_nbt::{Compound, Tag};

use super::block_states::block_named;
use crate::decode::{Decoding, decode};
use crate::schema::{Custom, Schema, by_name};
use crate::value::Value;

const MULTIFACE_SPREADEABLE: [&str; 2] = ["minecraft:glow_lichen", "minecraft:sculk_vein"];
const FLUIDS: Schema = by_name("minecraft:fluid");

pub struct Unported(pub &'static str);

impl Custom for Unported {
    fn decode<'a>(&self, _: &Decoding, _: &'a JsonElement) -> DataResult<'a, Value> {
        let what = self.0;
        DataResult::error(move || format!("Calcite has not ported {what} yet"))
    }

    fn encode(&self, _: &Value) -> Tag {
        panic!("unported values never decode")
    }
}

pub struct Multiface;

impl Custom for Multiface {
    fn decode<'a>(&self, _: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        block_named(input).flat_map(|block| {
            if MULTIFACE_SPREADEABLE.contains(&block.name()) {
                DataResult::Success(Value::String(block.name().to_owned()))
            } else {
                DataResult::fixed("Growth block should be a multiface spreadeable block")
            }
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        Tag::String(value.text().to_owned())
    }
}

pub struct FluidState;

fn property<'a>(properties: Option<&'a JsonElement>, name: &str) -> Option<&'a str> {
    let Some(JsonElement::Object(members)) = properties else {
        return None;
    };
    match json::get(members, name) {
        Some(JsonElement::String(text)) => Some(text),
        _ => None,
    }
}

impl Custom for FluidState {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        json::map(input).flat_map(|members| {
            let Some(id) = json::get(members, "id") else {
                return json::no_key(members, "id");
            };
            decode(decoding, &FLUIDS, id).map(|fluid| {
                let properties = json::get(members, "properties");
                let source = property(properties, "source") != Some("false");
                let level = property(properties, "level").and_then(|level| level.parse::<i32>().ok()).filter(|level| (1..=8).contains(level)).unwrap_or(8);
                Value::Record(vec![Some(fluid), Some(Value::Bool(source)), Some(Value::Int(level))])
            })
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        let mut compound = Compound::new();
        compound.insert("id".to_owned(), Tag::String(value.at(0).text().to_owned()));
        Tag::Compound(compound)
    }
}
