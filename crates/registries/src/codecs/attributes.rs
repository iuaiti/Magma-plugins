use calcite_codec::{DataResult, Either, Fields, either, json};
use calcite_data::{EnvironmentAttributeData, environment_attribute};
use calcite_java::float_to_string;
use calcite_java::json::JsonElement;
use calcite_nbt::{Compound, Tag};

use super::attribute_values::{argument_schema, value_schema};
use crate::decode::{Decoding, decode};
use crate::encode::encode;
use crate::references::identifier;
use crate::schema::{Custom, Schema};
use crate::value::Value;

const REGISTRY: &str = "minecraft:environment_attribute";
const ROOT: &str = "minecraft:root";
const OPERATIONS: [&str; 16] = [
    "override", "alpha_blend", "add", "subtract", "multiply", "blend_to_gray", "minimum", "maximum", "and", "nand", "or", "nor", "xor", "xnor", "append", "overlay",
];

pub struct AttributeMap {
    pub network: bool,
}

pub const ATTRIBUTES: Schema = Schema::Custom(&AttributeMap { network: false });
pub const NETWORK_ATTRIBUTES: Schema = Schema::Custom(&AttributeMap { network: true });

pub fn attribute<'a>(name: String) -> DataResult<'a, &'static EnvironmentAttributeData> {
    match environment_attribute(&name) {
        Some(data) => DataResult::Success(data),
        None => DataResult::error(move || format!("Unknown registry key in ResourceKey[{ROOT} / {REGISTRY}]: {name}")),
    }
}

pub fn ranged<'a>(data: &'static EnvironmentAttributeData, value: Value) -> DataResult<'a, Value> {
    match (data.range, &value) {
        (Some((min, max)), Value::Float(number)) if !(*number >= min && *number <= max) => {
            let number = *number;
            DataResult::error(move || format!("{} is not in range [{}; {}]", float_to_string(number), float_to_string(min), float_to_string(max)))
        }
        _ => DataResult::Success(value),
    }
}

pub fn attribute_value<'a>(decoding: &Decoding, data: &'static EnvironmentAttributeData, input: &'a JsonElement) -> DataResult<'a, Value> {
    decode(decoding, value_schema(data.kind), input).flat_map(move |value| ranged(data, value))
}

pub fn operation<'a>(data: &'static EnvironmentAttributeData, input: &'a JsonElement) -> DataResult<'a, &'static str> {
    json::string(input).flat_map(move |name| match OPERATIONS.iter().find(|candidate| **candidate == name) {
        None => DataResult::error(move || format!("Unknown element name: {name}")),
        Some(found) if *found == "override" || argument_schema(data.kind, found).is_some() => DataResult::Success(*found),
        Some(found) => {
            let shown = found.to_uppercase();
            DataResult::error(move || format!("Unknown element id: {shown}"))
        }
    })
}

fn modified<'a>(decoding: &Decoding, data: &'static EnvironmentAttributeData, input: &'a JsonElement) -> DataResult<'a, Value> {
    json::map(input).flat_map(move |members| {
        let Some(kind) = json::get(members, "modifier") else {
            return json::no_key(members, "modifier");
        };
        operation(data, kind).flat_map(move |found| {
            let argument = |value: &'a JsonElement| match found {
                "override" => attribute_value(decoding, data, value),
                _ => decode(decoding, argument_schema(data.kind, found).expect("the operation was checked"), value),
            };
            json::field(members, "argument", argument).map(move |argument| Value::Record(vec![Some(Value::String(found.to_owned())), Some(argument)]))
        })
    })
}

pub fn entry<'a>(decoding: &Decoding, data: &'static EnvironmentAttributeData, input: &'a JsonElement) -> DataResult<'a, Value> {
    either(attribute_value(decoding, data, input), || modified(decoding, data, input)).map(|found| match found {
        Either::Left(value) => Value::First(Box::new(value)),
        Either::Right(full) if full.at(0).text() == "override" => Value::First(Box::new(full.at(1).clone())),
        Either::Right(full) => Value::Second(Box::new(full)),
    })
}

pub fn encode_entry(data: &EnvironmentAttributeData, value: &Value) -> Tag {
    match value {
        Value::Second(full) => {
            let operation = full.at(0).text();
            let mut compound = Compound::new();
            compound.insert("modifier".to_owned(), Tag::String(operation.to_owned()));
            let schema = argument_schema(data.kind, operation).expect("a decoded operation has an argument");
            compound.insert("argument".to_owned(), encode(schema, full.at(1)));
            Tag::Compound(compound)
        }
        Value::First(plain) => encode(value_schema(data.kind), plain),
        other => panic!("an attribute entry decodes to an override or a modifier, not {other:?}"),
    }
}

impl Custom for AttributeMap {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        json::map(input).flat_map(|members| {
            let mut results = Fields::new();
            let mut entries = Vec::new();
            for (key, value) in members {
                let Some(data) = results.take(identifier(&JsonElement::String(key.clone())).detach().flat_map(attribute)) else {
                    continue;
                };
                if let Some(entry) = results.take(entry(decoding, data, value)) {
                    entries.push((Value::String(data.name.to_owned()), entry));
                }
            }
            results.finish(|| Some(Value::Map(entries)))
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        let Value::Map(entries) = value else {
            panic!("an attribute map decodes to a map");
        };
        let mut compound = Compound::new();
        for (name, entry) in entries {
            let data = environment_attribute(name.text()).expect("decoded attributes exist");
            if self.network && !data.syncable {
                continue;
            }
            compound.insert(name.text().to_owned(), encode_entry(data, entry));
        }
        Tag::Compound(compound)
    }
}
