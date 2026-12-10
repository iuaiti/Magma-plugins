use calcite_codec::{DataResult, Fields, json};
use calcite_items::{Context, Stored, component_id, decode_component, encode_component, is_persistent};
use calcite_java::json::JsonElement;
use calcite_nbt::{Compound, Tag};

use crate::decode::Decoding;
use crate::references::identifier;
use crate::schema::{Custom, Schema};
use crate::text::{converted, dynamic};
use crate::value::Value;

const ROOT: &str = "minecraft:root";
const COMPONENT_TYPES: &str = "minecraft:data_component_type";

pub struct SlotRange;
pub struct ExactComponents;
pub struct NbtPredicate;

pub static SLOT_RANGE: Schema = Schema::Custom(&SlotRange);
pub static EXACT_COMPONENTS: Schema = Schema::Custom(&ExactComponents);
pub static NBT_PREDICATE: Schema = Schema::Custom(&NbtPredicate);

impl Custom for SlotRange {
    fn decode<'a>(&self, _: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        json::string(input).flat_map(|name| match calcite_data::slot_range(name) {
            Some(range) => DataResult::Success(Value::String(range.name.to_owned())),
            None => DataResult::error(move || format!("Unknown element name: {name}")),
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        Tag::String(value.text().to_owned())
    }
}

fn component<'a>(key: &str) -> DataResult<'a, u16> {
    identifier(&JsonElement::String(key.to_owned())).detach().flat_map(|id| match component_id(&id) {
        Some(component) if is_persistent(component) => DataResult::Success(component),
        Some(_) => DataResult::error(move || format!("Encountered transient component {id}")),
        None => DataResult::error(move || format!("Unknown registry key in ResourceKey[{ROOT} / {COMPONENT_TYPES}]: {id}")),
    })
}

fn entries<'a>(input: &'a JsonElement, mut entry: impl FnMut(&str, &'a JsonElement) -> DataResult<'a, (Value, Value)>) -> DataResult<'a, Value> {
    json::map(input).flat_map(|members| {
        let mut results = Fields::new();
        let mut found = Vec::with_capacity(members.len());
        for (key, element) in members {
            found.extend(results.take(entry(key, element)));
        }
        results.finish(|| Some(Value::Map(found)))
    })
}

fn compound(value: &Value) -> Tag {
    let Value::Map(entries) = value else {
        panic!("a component map decodes to a map");
    };
    Tag::Compound(entries.iter().map(|(name, tag)| (name.text().to_owned(), tag.nbt().clone())).collect::<Compound>())
}

impl Custom for ExactComponents {
    fn decode<'a>(&self, _: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        entries(input, |key, element| {
            component(key).flat_map(move |id| {
                let tag = converted(element);
                decode_component(&Stored, id, &tag).detach().map(move |value| {
                    (Value::String(calcite_items::component_name(id).to_owned()), Value::Nbt(encode_component(id, &value)))
                })
            })
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        compound(value)
    }
}

impl Custom for NbtPredicate {
    fn decode<'a>(&self, _: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        match input {
            JsonElement::String(text) => match Stored.snbt(text) {
                Ok(parsed @ Tag::Compound(_)) => DataResult::Success(Value::String(parsed.to_string())),
                Ok(parsed) => DataResult::error(move || format!("Expected compound tag, got {parsed}")),
                Err(message) => DataResult::error(move || message),
            },
            JsonElement::Object(_) => DataResult::Success(Value::String(dynamic(input).into_java_order().to_string())),
            other => DataResult::error(move || format!("Not a string: {other}")),
        }
    }

    fn encode(&self, value: &Value) -> Tag {
        Tag::String(value.text().to_owned())
    }
}
