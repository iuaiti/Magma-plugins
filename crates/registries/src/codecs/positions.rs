use calcite_codec::{DataResult, json};
use calcite_java::json::JsonElement;
use calcite_nbt::Tag;

use crate::decode::{Decoding, decode};
use crate::encode::encode;
use crate::schema::{Custom, Preset, Schema, codec_int_range};
use crate::value::Value;

pub const DIMENSION_MIN_Y: i32 = -2032;
pub const DIMENSION_MAX_Y: i32 = 2031;

pub const DIRECTION: Schema = Schema::Enum(&["down", "up", "north", "south", "west", "east"]);
pub const ZERO: Preset = Preset::Built(|| Value::List(vec![Value::Int(0), Value::Int(0), Value::Int(0)]));

pub struct Vec3i {
    limit: Option<i32>,
}

pub const VEC3I: Schema = Schema::Custom(&Vec3i { limit: None });
pub const OFFSET_16: Schema = Schema::Custom(&Vec3i { limit: Some(16) });

pub fn int_stream<'a>(input: &'a JsonElement, size: usize) -> DataResult<'a, Vec<i32>> {
    let JsonElement::Array(items) = input else {
        return DataResult::error(move || format!("Not a json array: {input}"));
    };
    if !items.iter().all(|item| matches!(item, JsonElement::Number(_))) {
        return DataResult::error(move || format!("Some elements are not ints: {input}"));
    }
    let ints: Vec<i32> = items.iter().take(size + 1).map(|item| json::int(item).into_result().unwrap_or(0)).collect();
    if ints.len() == size {
        return DataResult::Success(ints);
    }
    let message = move || format!("Input is not a list of {size} ints");
    match ints.len() > size {
        true => DataResult::Error(calcite_codec::Message::new(message), Some(ints[..size].to_vec())),
        false => DataResult::error(message),
    }
}

pub fn vec3i_text(axes: &[i32]) -> String {
    format!("Vec3i{{x={}, y={}, z={}}}", axes[0], axes[1], axes[2])
}

impl Custom for Vec3i {
    fn decode<'a>(&self, _: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        let limit = self.limit;
        int_stream(input, 3).flat_map(move |axes| match limit {
            Some(limit) if axes.iter().any(|axis| axis.unsigned_abs() > limit.unsigned_abs()) => {
                let text = vec3i_text(&axes);
                DataResult::error(move || format!("Position out of range, expected at most {limit}: {text}"))
            }
            _ => DataResult::Success(Value::List(axes.into_iter().map(Value::Int).collect())),
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        Tag::IntArray(value.items().iter().map(Value::int).collect())
    }
}

const ANCHOR_Y: Schema = codec_int_range(DIMENSION_MIN_Y, DIMENSION_MAX_Y);
const ANCHORS: [&str; 4] = ["absolute", "above_bottom", "below_top", "relative_to_sea_level"];

pub struct VerticalAnchor;

pub const VERTICAL_ANCHOR: Schema = Schema::Custom(&VerticalAnchor);

pub fn anchor_text(value: &Value) -> String {
    let (kind, body) = value.case();
    format!("{} {}", body.at(0).int(), ANCHORS[usize::from(kind)])
}

impl Custom for VerticalAnchor {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        json::map(input).flat_map(move |members| {
            let [(key, offset)] = members else {
                let count = members.len();
                return DataResult::error(move || format!("Expected one field, got {count} in {}", json::nbt_source(input).unwrap_or_else(|| input.to_string())));
            };
            let Some(kind) = ANCHORS.iter().position(|name| name == key) else {
                return DataResult::error(move || format!("Unknown element name: {key}"));
            };
            decode(decoding, &ANCHOR_Y, offset).map(move |offset| Value::Case(kind as u16, Box::new(Value::Record(vec![Some(offset)]))))
        })
    }

    fn encode(&self, value: &Value) -> Tag {
        let (kind, body) = value.case();
        let mut compound = calcite_nbt::Compound::new();
        compound.insert(ANCHORS[usize::from(kind)].to_owned(), encode(&ANCHOR_Y, body.at(0)));
        Tag::Compound(compound)
    }
}

pub fn xor<'a>(first: DataResult<'a, Value>, second: DataResult<'a, Value>) -> DataResult<'a, Value> {
    match (first, second) {
        (DataResult::Success(_), DataResult::Success(_)) => DataResult::fixed("Both alternatives read successfully, can not pick the correct one"),
        (DataResult::Success(value), _) | (_, DataResult::Success(value)) => DataResult::Success(value),
        (DataResult::Error(first, _), DataResult::Error(second, _)) => DataResult::Error(second.append(first), None),
    }
}

pub fn decode_xor<'a>(decoding: &Decoding, first: &'static Schema, second: &'static Schema, input: &'a JsonElement) -> DataResult<'a, Value> {
    xor(
        decode(decoding, first, input).map(|value| Value::First(Box::new(value))),
        decode(decoding, second, input).map(|value| Value::Second(Box::new(value))),
    )
}
