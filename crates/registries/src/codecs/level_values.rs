use calcite_codec::{DataResult, Either, either, json};
use calcite_java::float_to_string;
use calcite_java::json::JsonElement;
use calcite_nbt::Tag;

use crate::decode::{Decoding, decode};
use crate::encode::encode;
use crate::schema::{Custom, Dispatch, FLOAT, Kinds, Schema, case, list, required};
use crate::value::Value;

const CLAMPED: u16 = 0;
const FRACTION: u16 = 1;
const LEVELS_SQUARED: u16 = 2;
const LINEAR: u16 = 3;
const EXPONENT: u16 = 4;
const FLOATS: Schema = list(&FLOAT);

static DISPATCHED: Schema = Schema::Dispatch(Dispatch {
    key: "type",
    kinds: Kinds::Registry("minecraft:enchantment_level_based_value_type"),
    cases: &[
        case("minecraft:clamped", &Schema::Record(&[required("value", &LEVEL_BASED_VALUE), required("min", &FLOAT), required("max", &FLOAT)])),
        case("minecraft:fraction", &Schema::Record(&[required("numerator", &LEVEL_BASED_VALUE), required("denominator", &LEVEL_BASED_VALUE)])),
        case("minecraft:levels_squared", &Schema::Record(&[required("added", &FLOAT)])),
        case("minecraft:linear", &Schema::Record(&[required("base", &FLOAT), required("per_level_above_first", &FLOAT)])),
        case("minecraft:exponent", &Schema::Record(&[required("base", &LEVEL_BASED_VALUE), required("power", &LEVEL_BASED_VALUE)])),
        case("minecraft:lookup", &Schema::Record(&[required("values", &FLOATS), required("fallback", &LEVEL_BASED_VALUE)])),
    ],
});

pub struct LevelBasedValue;

pub static LEVEL_BASED_VALUE: Schema = Schema::Custom(&LevelBasedValue);

fn checked<'a>(value: Value) -> DataResult<'a, Value> {
    if let Value::Case(CLAMPED, body) = &value {
        let (min, max) = (body.at(1).float(), body.at(2).float());
        if max <= min {
            return DataResult::error(move || format!("Max must be larger than min, min: {}, max: {}", float_to_string(min), float_to_string(max)));
        }
    }
    DataResult::Success(value)
}

impl Custom for LevelBasedValue {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        either(json::float(input).map(Value::Float), || decode(decoding, &DISPATCHED, input).flat_map(checked)).map(Either::unwrap)
    }

    fn encode(&self, value: &Value) -> Tag {
        match value {
            Value::Float(constant) => Tag::Float(*constant),
            dispatched => encode(&DISPATCHED, dispatched),
        }
    }
}

pub fn decode_level_value(input: &JsonElement) -> DataResult<'_, Value> {
    LevelBasedValue.decode(&Decoding::detached(), input)
}

pub fn calculate(value: &Value, level: i32) -> Result<f32, String> {
    let Value::Case(kind, body) = value else {
        return Ok(value.float());
    };
    let inner = |index: usize| calculate(body.at(index), level);
    Ok(match *kind {
        CLAMPED => calcite_math::java_clamp(inner(0)?, body.at(1).float(), body.at(2).float()),
        FRACTION => {
            let denominator = inner(1)?;
            if denominator == 0.0 { 0.0 } else { inner(0)? / denominator }
        }
        LEVELS_SQUARED => level.wrapping_mul(level) as f32 + body.at(0).float(),
        LINEAR => body.at(0).float() + body.at(1).float() * level.wrapping_sub(1) as f32,
        EXPONENT => calcite_math::pow(f64::from(inner(0)?), f64::from(inner(1)?)) as f32,
        _ => lookup(body, level)?,
    })
}

fn lookup(body: &Value, level: i32) -> Result<f32, String> {
    let Value::List(values) = body.at(0) else {
        unreachable!("a lookup's values are a list");
    };
    if level > values.len() as i32 {
        return calculate(body.at(1), level);
    }
    let index = level.wrapping_sub(1);
    usize::try_from(index).map(|index| values[index].float()).map_err(|_| immutable_list_index(index, values.len()))
}

fn immutable_list_index(index: i32, size: usize) -> String {
    match size {
        1 | 2 => format!("Index: {index} Size: {size}"),
        _ => format!("Index {index} out of bounds for length {size}"),
    }
}
